//! Bounded preemptive kernel thread scheduler for up to 2 CPUs.
//! Slot 0 is the BSP desktop thread, slot 1 is the AP1 worker thread (or
//! single-CPU loopback slot), and slots 2..MAX_THREADS are spawnable kernel
//! threads with fixed 16 KiB stacks and round-robin time-slice preemption.
//! No heap allocation is used.
use crate::hal::{idle, log, ticks, Pool};
use core::{
    arch::asm,
    sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering::*},
};

pub const MAX_THREADS: usize = 8;
pub const STACK_PAGES: usize = 4; // 16 KiB per worker thread
pub const STACK_BYTES: usize = STACK_PAGES * 4096;
pub const QUANTUM_TICKS: u32 = 2;

pub const STATE_FREE: u8 = 0;
pub const STATE_READY: u8 = 1;
pub const STATE_RUNNING: u8 = 2;
pub const STATE_EXITED: u8 = 3;

pub const ERR_NO_THREAD: i32 = -3;
pub const ERR_NO_MEM: i32 = -12;
pub const ERR_INVALID: i32 = -22;
pub const ERR_DEADLOCK: i32 = -35;
pub const ERR_TIMEOUT: i32 = -110;

pub type ThreadFn = extern "C" fn(usize) -> i32;

// Slot numbers alone are unsafe join handles: an old waiter could otherwise
// reap a replacement after another caller joined the original thread.
const ID_STEP: usize = 256;
const SLOT_MASK: usize = ID_STEP - 1;

struct Thread {
    state: AtomicU8,
    generation: usize,
    sp: usize,
    cpu_affinity: i8, // -1 = any online CPU, 0 = BSP, 1 = AP1
    quantum: u32,
    ticks_run: u64,
    switches: u64,
    entry: usize,
    arg: usize,
    exit_code: i32,
    stack_base: usize,
}

impl Thread {
    const fn empty() -> Self {
        Self {
            state: AtomicU8::new(STATE_FREE),
            generation: 0,
            sp: 0,
            cpu_affinity: -1,
            quantum: QUANTUM_TICKS,
            ticks_run: 0,
            switches: 0,
            entry: 0,
            arg: 0,
            exit_code: 0,
            stack_base: 0,
        }
    }
}

static mut THREADS: [Thread; MAX_THREADS] = [const { Thread::empty() }; MAX_THREADS];
static LOCK: AtomicBool = AtomicBool::new(false);
static CURRENT: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(1)];
static mut LAST_PICK: usize = 1;
static mut AP_LAST_PICK: usize = 1;
static mut INITIALIZED: bool = false;

// A timer interrupt on the same CPU also takes LOCK. Mask it before acquiring
// the lock in thread context, and restore IF only after releasing the lock.
struct ThreadGuard(usize);

impl ThreadGuard {
    fn acquire() -> Self {
        let flags: usize;
        unsafe { asm!("pushfq", "pop {}", "cli", out(reg) flags) };
        lock();
        Self(flags)
    }
}

impl Drop for ThreadGuard {
    fn drop(&mut self) {
        unlock();
        if self.0 & 0x200 != 0 {
            unsafe { asm!("sti") };
        }
    }
}

#[inline]
fn lock() {
    while LOCK
        .compare_exchange_weak(false, true, Acquire, Relaxed)
        .is_err()
    {
        core::hint::spin_loop();
    }
}

#[inline]
fn unlock() {
    LOCK.store(false, Release);
}

#[inline]
pub fn current_cpu() -> usize {
    ((core::arch::x86_64::__cpuid(1).ebx >> 24) & 1) as usize
}

pub fn current_id() -> usize {
    CURRENT[current_cpu()].load(Acquire)
}

pub unsafe fn init(pool: &mut Pool) {
    if INITIALIZED {
        return;
    }
    let ts = &mut *(&raw mut THREADS);
    ts[0].state.store(STATE_RUNNING, Release);
    ts[0].cpu_affinity = 0;
    ts[0].quantum = QUANTUM_TICKS;
    ts[1].state.store(STATE_READY, Release);
    ts[1].cpu_affinity = 1;
    for slot in 2..MAX_THREADS {
        ts[slot].stack_base = pool.alloc(STACK_PAGES).unwrap();
    }
    INITIALIZED = true;
    log("SCHED_OK\n");
}

unsafe fn build_frame(stack_base: usize, entry: usize, arg: usize) -> usize {
    let end = stack_base + STACK_BYTES - 40; // Win64 home space + sentinel return
    let frame = (end - 48) as *mut usize;
    let cs: u16;
    let ss: u16;
    asm!("mov {0:x},cs", "mov {1:x},ss", out(reg) cs, out(reg) ss);
    frame.write(entry);
    frame.add(1).write(cs as usize);
    frame.add(2).write(0x202); // IF = 1
    frame.add(3).write(end);
    frame.add(4).write(ss as usize);
    let sp = frame as usize - 632; // 15 GPRs (120) + FXSAVE (512)
    core::ptr::write_bytes(sp as *mut u8, 0, 632);
    // Zero FXSAVE area then populate valid default state from current CPU.
    asm!("fxsave64 [{}]", in(reg) sp);
    // Place `arg` in saved RCX slot for Win64 calling convention.
    // Stack layout above FXSAVE (at sp+512): r15, r14, r13, r12, r11, r10, r9, r8, rbp, rdi, rsi, rdx, rcx, rbx, rax
    ((sp + 512 + 12 * 8) as *mut usize).write(arg);
    sp
}

extern "C" fn thread_trampoline(tid: usize) {
    let (entry, arg) = unsafe {
        let _guard = ThreadGuard::acquire();
        let t = &(&*(&raw const THREADS))[tid];
        (t.entry, t.arg)
    };
    let f: ThreadFn = unsafe { core::mem::transmute(entry) };
    let code = f(arg);
    exit_current(code);
}

pub fn spawn(entry: ThreadFn, arg: usize, affinity: i8) -> Result<usize, i32> {
    if !(-1..=1).contains(&affinity) {
        return Err(ERR_INVALID);
    }
    let addr = entry as *const () as usize;
    if addr == 0 {
        return Err(ERR_INVALID);
    }
    unsafe {
        if !INITIALIZED {
            return Err(ERR_NO_MEM);
        }
        let _guard = ThreadGuard::acquire();
        let ts = &mut *(&raw mut THREADS);
        for slot in 2..MAX_THREADS {
            if ts[slot].state.load(Acquire) == STATE_FREE {
                // Retire exhausted slots instead of recycling a live identifier.
                let Some(generation) = ts[slot].generation.checked_add(ID_STEP) else {
                    continue;
                };
                ts[slot].generation = generation;
                ts[slot].entry = addr;
                ts[slot].arg = arg;
                ts[slot].exit_code = 0;
                ts[slot].cpu_affinity = affinity;
                ts[slot].quantum = QUANTUM_TICKS;
                ts[slot].ticks_run = 0;
                ts[slot].switches = 0;
                ts[slot].sp = build_frame(
                    ts[slot].stack_base,
                    thread_trampoline as *const () as usize,
                    slot,
                );
                ts[slot].state.store(STATE_READY, Release);
                return Ok(generation | slot);
            }
        }
        Err(ERR_NO_MEM)
    }
}

pub fn yield_now() {
    // AP1 runs callbacks inline and its IDT has no yield gate.
    if current_cpu() == 0 {
        unsafe { asm!("int 129") }
    }
}

pub fn exit_current(code: i32) -> ! {
    let cpu = current_cpu();
    unsafe {
        asm!("cli");
        lock();
        let tid = CURRENT[cpu].load(Acquire) & SLOT_MASK;
        let t = &mut (&mut *(&raw mut THREADS))[tid];
        t.exit_code = code;
        t.state.store(STATE_EXITED, Release);
        unlock();
        loop {
            asm!("int 129");
            idle();
        }
    }
}

pub fn join(tid: usize, timeout_ticks: u64) -> Result<i32, i32> {
    let slot = tid & SLOT_MASK;
    if slot < 2 || slot >= MAX_THREADS {
        return Err(ERR_INVALID);
    }
    if tid == current_id() {
        return Err(ERR_DEADLOCK);
    }
    let start = ticks();
    let deadline = start.saturating_add(timeout_ticks.min(200));
    let mut saved_flags: usize;
    unsafe { asm!("pushfq; pop {}", out(reg) saved_flags) };
    let restore = |flags: usize| unsafe {
        if flags & 0x200 != 0 {
            asm!("sti");
        } else {
            asm!("cli");
        }
    };
    loop {
        unsafe { asm!("cli") };
        lock();
        let t = unsafe { &mut (&mut *(&raw mut THREADS))[slot] };
        let st = t.state.load(Acquire);
        if st == STATE_FREE || (t.generation | slot) != tid {
            unlock();
            restore(saved_flags);
            return Err(ERR_NO_THREAD);
        }
        if st == STATE_EXITED && CURRENT[0].load(Acquire) != tid {
            let code = t.exit_code;
            t.state.store(STATE_FREE, Release);
            t.entry = 0;
            t.arg = 0;
            t.sp = 0;
            unlock();
            restore(saved_flags);
            return Ok(code);
        }
        unlock();
        // AP1 has neither timer preemption nor a wakeup on BSP exit. A
        // blocking join there would strand all queued AP work indefinitely.
        if current_cpu() != 0 {
            restore(saved_flags);
            return Err(if timeout_ticks == 0 { ERR_TIMEOUT } else { ERR_DEADLOCK });
        }
        if timeout_ticks == 0 || ticks() >= deadline {
            restore(saved_flags);
            return Err(ERR_TIMEOUT);
        }
        yield_now();
        idle();
    }
}

/// Run one ready thread compatible with CPU 1 inline (called from AP1 loop).
pub unsafe fn run_one_ap() -> bool {
    if !INITIALIZED {
        return false;
    }
    lock();
    let ts = &mut *(&raw mut THREADS);
    for offset in 1..=MAX_THREADS {
        let slot = (AP_LAST_PICK + offset) % MAX_THREADS;
        if slot < 2 {
            continue;
        }
        let t = &mut ts[slot];
        if t.state.load(Acquire) == STATE_READY && (t.cpu_affinity == -1 || t.cpu_affinity == 1) {
            AP_LAST_PICK = slot;
            CURRENT[1].store(t.generation | slot, Release);
            t.state.store(STATE_RUNNING, Release);
            t.switches += 1;
            let entry = t.entry;
            let arg = t.arg;
            unlock();
            let f: ThreadFn = core::mem::transmute(entry);
            let code = f(arg);
            lock();
            let t = &mut (&mut *(&raw mut THREADS))[slot];
            t.exit_code = code;
            CURRENT[1].store(1, Release);
            t.state.store(STATE_EXITED, Release);
            unlock();
            return true;
        }
    }
    unlock();
    false
}

/// Called by `task::schedule` on timer tick or cooperative yield on CPU 0.
pub unsafe fn preempt(cpu: usize, sp: usize, is_tick: bool) -> Option<usize> {
    if !INITIALIZED {
        return None;
    }
    lock();
    let ts = &mut *(&raw mut THREADS);
    let cur = CURRENT[cpu].load(Acquire) & SLOT_MASK;
    ts[cur].sp = sp;
    if is_tick {
        ts[cur].ticks_run += 1;
        if ts[cur].quantum > 0 {
            ts[cur].quantum -= 1;
        }
    }
    let cur_state = ts[cur].state.load(Acquire);
    let should_switch = !is_tick || cur_state != STATE_RUNNING || ts[cur].quantum == 0;
    if !should_switch {
        unlock();
        return Some(sp);
    }
    if cur_state == STATE_RUNNING {
        ts[cur].state.store(STATE_READY, Release);
    }
    let mut next = None;
    for off in 1..=MAX_THREADS {
        let cand = (LAST_PICK + off) % MAX_THREADS;
        if cand == 1 || (cand == 0 && cpu != 0) {
            continue;
        }
        let t = &ts[cand];
        if t.state.load(Acquire) == STATE_READY
            && (t.cpu_affinity == -1 || t.cpu_affinity == cpu as i8)
        {
            next = Some(cand);
            LAST_PICK = cand;
            break;
        }
    }
    let pick = match next {
        Some(n) => n,
        None => {
            if ts[cur].state.load(Acquire) == STATE_READY {
                cur
            } else {
                0
            }
        }
    };
    // AP1 can start a fresh callback, but cannot resume a BSP stack. Pin
    // unbound work on first dispatch so a later yield cannot restart it.
    if ts[pick].cpu_affinity == -1 {
        ts[pick].cpu_affinity = cpu as i8;
    }
    ts[pick].state.store(STATE_RUNNING, Release);
    ts[pick].quantum = QUANTUM_TICKS;
    ts[pick].switches += 1;
    CURRENT[cpu].store(ts[pick].generation | pick, Release);
    let next_sp = ts[pick].sp;
    unlock();
    Some(next_sp)
}

#[cfg(user_probe)]
pub unsafe fn tests() {
    use core::sync::atomic::AtomicUsize;
    static COUNTS: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];

    extern "C" fn worker(idx: usize) -> i32 {
        for _ in 0..4 {
            COUNTS[idx].fetch_add(1, Relaxed);
            yield_now();
        }
        if idx == 0 {
            42
        } else {
            77
        }
    }

    extern "C" fn sleeper(_: usize) -> i32 {
        let start = ticks();
        while ticks().saturating_sub(start) < 20 {
            yield_now();
        }
        9
    }

    // Failure tests first: invalid affinity, self-join, bad tid, free slot.
    assert!(spawn(worker, 0, 9) == Err(ERR_INVALID));
    assert!(join(current_id(), 5) == Err(ERR_INVALID)); // slot 0 < 2
    assert!(join(99, 5) == Err(ERR_INVALID));
    assert!(join(2, 1) == Err(ERR_NO_THREAD));

    // Success: two concurrent threads round-robin preempted/yielded on CPU 0.
    let t0 = spawn(worker, 0, 0).unwrap();
    let t1 = spawn(worker, 1, 0).unwrap();
    assert!(join(t0, 60) == Ok(42));
    assert!(join(t1, 60) == Ok(77));
    assert!(COUNTS[0].load(Relaxed) == 4 && COUNTS[1].load(Relaxed) == 4);

    // Slot 2 is reused immediately. The expired handle cannot join, inspect
    // or consume the new worker, even after it has finished.
    extern "C" fn unbound(_: usize) -> i32 {
        let id = current_id();
        yield_now();
        assert!(current_id() == id);
        let _guard = ThreadGuard::acquire();
        let slot = id & SLOT_MASK;
        let pinned = unsafe { (&*(&raw const THREADS))[slot].cpu_affinity };
        assert!(pinned == 0);
        33
    }
    let replacement = spawn(unbound, 0, -1).unwrap();
    assert!((t0 & SLOT_MASK) == (replacement & SLOT_MASK) && t0 != replacement);
    assert!(join(t0, 0) == Err(ERR_NO_THREAD));
    assert!(join(replacement, 60) == Ok(33));
    assert!(join(replacement, 0) == Err(ERR_NO_THREAD));
    log("THREAD_REUSE_OK\n");

    // Failure: self-join on a real worker thread returns ERR_DEADLOCK.
    extern "C" fn self_joiner(_: usize) -> i32 {
        let r = join(current_id(), 2);
        assert!(r == Err(ERR_DEADLOCK));
        11
    }
    let sj = spawn(self_joiner, 0, 0).unwrap();
    assert!(join(sj, 40) == Ok(11));

    // Failure: bounded join timeout on a slow thread, then clean join afterward.
    let sl = spawn(sleeper, 0, 0).unwrap();
    assert!(join(sl, 1) == Err(ERR_TIMEOUT));
    assert!(join(sl, 80) == Ok(9));

    // Failure: exhausting MAX_THREADS cleanly returns ERR_NO_MEM, then reclaims all.
    let mut held = [0usize; MAX_THREADS];
    let mut count = 0usize;
    for _ in 0..MAX_THREADS {
        match spawn(worker, 0, 0) {
            Ok(id) => {
                held[count] = id;
                count += 1;
            }
            Err(ERR_NO_MEM) => break,
            Err(_) => panic!("unexpected spawn error"),
        }
    }
    assert!(count == MAX_THREADS - 2);
    assert!(spawn(worker, 0, 0) == Err(ERR_NO_MEM));
    for &id in &held[..count] {
        assert!(join(id, 80) == Ok(42));
    }

    log("THREAD_OK\n");
}
