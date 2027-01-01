//! Bounded preemptive multi-CPU thread and ring-3 process scheduler.
//! Slot 0 is the BSP desktop thread, slot 1 is the AP1 service/idle thread,
//! and slots 2..MAX_THREADS are spawnable kernel threads or ring-3 processes
//! with private 16 KiB kernel stacks, per-CPU runqueues, and work-stealing.
use crate::hal::{idle, log, ticks, Pool};
use core::{
    arch::asm,
    sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering::*},
};

pub use crate::segments::MAX_CPUS;
pub const MAX_THREADS: usize = 16;
pub const STACK_PAGES: usize = 4; // 16 KiB per worker/process thread
pub const STACK_BYTES: usize = STACK_PAGES * 4096;
pub const QUANTUM_TICKS: u32 = 2;

pub const STATE_FREE: u8 = 0;
pub const STATE_READY: u8 = 1;
pub const STATE_RUNNING: u8 = 2;
pub const STATE_EXITED: u8 = 3;
pub const STATE_BLOCKED: u8 = 4;

pub const ERR_NO_THREAD: i32 = -3;
pub const ERR_NO_MEM: i32 = -12;
pub const ERR_INVALID: i32 = -22;
pub const ERR_DEADLOCK: i32 = -35;
pub const ERR_TIMEOUT: i32 = -110;

pub type ThreadFn = extern "C" fn(usize) -> i32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum TaskAbi {
    Kernel = 0,
    Pe = 1,
    Elf = 2,
}

impl TaskAbi {
    fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::Pe,
            2 => Self::Elf,
            _ => Self::Kernel,
        }
    }
}

// Slot numbers alone are unsafe join handles: an old waiter could otherwise
// reap a replacement after another caller joined the original thread.
const ID_STEP: usize = 256;
const SLOT_MASK: usize = ID_STEP - 1;

struct Thread {
    state: AtomicU8,
    generation: usize,
    sp: usize,
    cpu_affinity: i8, // -1 = any online CPU, 0..MAX_CPUS = pinned CPU
    quantum: u32,
    ticks_run: u64,
    switches: u64,
    entry: usize,
    arg: usize,
    exit_code: i32,
    stack_base: usize,
    // Ring-3 & process lifecycle metadata:
    abi: TaskAbi,
    #[allow(dead_code)]
    pid: usize,
    #[allow(dead_code)]
    parent_pid: usize,
    #[allow(dead_code)]
    uid: u32,
    cr3: usize,
    kstack_top: usize,
    fault_code: u8,
    exit_status: isize,
    budget: u32,
    user_active: u32,
    fs_base: u64,
    user_gs_base: u64,
    gs_is_kernel: bool,
    syscall_rsp: usize,
    kernel_sp: usize,
    task_slot: u32,
    linux_task: usize,
    elf_proc: usize,
    cpu_mask: u8,
    tgid: usize,
    is_clone_thread: bool,
    kill_pending: bool,
    wake_pending: bool,
    timed_out: bool,
    wake_deadline: u64,
    last_cpu: u8,
    vfork_parent: usize,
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
            abi: TaskAbi::Kernel,
            pid: 0,
            parent_pid: 0,
            uid: 0,
            cr3: 0,
            kstack_top: 0,
            fault_code: 0,
            exit_status: 0,
            budget: 0,
            user_active: 0,
            fs_base: 0,
            user_gs_base: 0,
            gs_is_kernel: false,
            syscall_rsp: 0,
            kernel_sp: 0,
            task_slot: u32::MAX,
            linux_task: 0,
            elf_proc: 0,
            cpu_mask: 0,
            tgid: 0,
            is_clone_thread: false,
            kill_pending: false,
            wake_pending: false,
            timed_out: false,
            wake_deadline: 0,
            last_cpu: 0,
            vfork_parent: 0,
        }
    }
}

#[derive(Clone, Copy)]
struct ReadyQueue {
    buf: [u8; MAX_THREADS],
    head: usize,
    len: usize,
}

impl ReadyQueue {
    const fn empty() -> Self {
        Self {
            buf: [0; MAX_THREADS],
            head: 0,
            len: 0,
        }
    }

    fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn contains(&self, slot: usize) -> bool {
        for i in 0..self.len {
            if self.buf[(self.head + i) % MAX_THREADS] as usize == slot {
                return true;
            }
        }
        false
    }

    fn push_back(&mut self, slot: usize) {
        if self.len < MAX_THREADS && !self.contains(slot) {
            let tail = (self.head + self.len) % MAX_THREADS;
            self.buf[tail] = slot as u8;
            self.len += 1;
        }
    }

    fn pop_front(&mut self) -> Option<usize> {
        if self.len == 0 {
            return None;
        }
        let slot = self.buf[self.head] as usize;
        self.head = (self.head + 1) % MAX_THREADS;
        self.len -= 1;
        Some(slot)
    }

    fn remove_at(&mut self, rel_idx: usize) -> usize {
        let slot = self.buf[(self.head + rel_idx) % MAX_THREADS] as usize;
        for i in rel_idx..self.len - 1 {
            let dst = (self.head + i) % MAX_THREADS;
            let src = (self.head + i + 1) % MAX_THREADS;
            self.buf[dst] = self.buf[src];
        }
        self.len -= 1;
        slot
    }

    fn steal_candidate(&mut self, ts: &[Thread; MAX_THREADS]) -> Option<usize> {
        if self.len <= 1 {
            return None;
        }
        for i in 0..self.len {
            let slot = self.buf[(self.head + i) % MAX_THREADS] as usize;
            if slot >= 2
                && ts[slot].state.load(Acquire) == STATE_READY
                && ts[slot].cpu_affinity == -1
            {
                return Some(self.remove_at(i));
            }
        }
        None
    }

    fn has_stealable(&self, ts: &[Thread; MAX_THREADS]) -> bool {
        if self.len <= 1 {
            return false;
        }
        for i in 0..self.len {
            let slot = self.buf[(self.head + i) % MAX_THREADS] as usize;
            if slot >= 2
                && ts[slot].state.load(Acquire) == STATE_READY
                && ts[slot].cpu_affinity == -1
            {
                return true;
            }
        }
        false
    }
}

static mut THREADS: [Thread; MAX_THREADS] = [const { Thread::empty() }; MAX_THREADS];
static mut READY_Q: [ReadyQueue; MAX_CPUS] = [const { ReadyQueue::empty() }; MAX_CPUS];
static mut BLOCK_ON_YIELD: [bool; MAX_CPUS] = [false; MAX_CPUS];
static LOCK: AtomicBool = AtomicBool::new(false);
static CURRENT: [AtomicUsize; MAX_CPUS] = [const { AtomicUsize::new(0) }; MAX_CPUS];
static KERNEL_CR3: AtomicUsize = AtomicUsize::new(0);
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
    crate::segments::cpu_idx()
}

pub fn current_id() -> usize {
    CURRENT[current_cpu()].load(Acquire)
}

pub unsafe fn init(pool: &mut Pool) {
    if INITIALIZED {
        return;
    }
    let cr3: usize;
    asm!("mov {}, cr3", out(reg) cr3);
    KERNEL_CR3.store(cr3 & !4095, Release);

    let ts = &mut *(&raw mut THREADS);
    CURRENT[0].store(0, Release);
    CURRENT[1].store(1, Release);
    ts[0].state.store(STATE_RUNNING, Release);
    ts[0].cpu_affinity = 0;
    ts[0].quantum = QUANTUM_TICKS;
    ts[0].kstack_top = crate::segments::home_rsp0(0);
    ts[1].state.store(STATE_RUNNING, Release);
    ts[1].cpu_affinity = 1;
    ts[1].quantum = QUANTUM_TICKS;

    if let Some(contiguous) = pool.alloc((MAX_THREADS - 2) * STACK_PAGES) {
        crate::elf::register_kernel_range(contiguous, (MAX_THREADS - 2) * STACK_BYTES);
        for slot in 2..MAX_THREADS {
            ts[slot].stack_base = contiguous + (slot - 2) * STACK_BYTES;
        }
    } else {
        for slot in 2..MAX_THREADS {
            let base = pool.alloc(STACK_PAGES).unwrap();
            crate::elf::register_kernel_range(base, STACK_BYTES);
            ts[slot].stack_base = base;
        }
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

unsafe fn build_ring3_frame(stack_base: usize, entry_ip: usize, user_sp: usize) -> usize {
    let top = stack_base + STACK_BYTES;
    let frame = (top - 40) as *mut usize;
    frame.write(entry_ip);
    frame.add(1).write(51); // 0x33: user CS
    frame.add(2).write(0x202); // IF = 1
    frame.add(3).write(user_sp);
    frame.add(4).write(43); // 0x2b: user SS
    let sp = frame as usize - 632; // top - 672, 16-byte aligned for FXRSTOR64
    core::ptr::write_bytes(sp as *mut u8, 0, 632);
    (sp as *mut u16).write(0x037f); // clean x87 FCW
    ((sp + 24) as *mut u32).write(0x1f80); // clean SSE MXCSR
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
    if !(-1..=1).contains(&affinity) || (affinity == 1 && !crate::smp::online()) {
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
        let caller = current_id();
        let cur_cpu = current_cpu();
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
                ts[slot].abi = TaskAbi::Kernel;
                ts[slot].pid = generation | slot;
                ts[slot].parent_pid = caller;
                ts[slot].uid = 0;
                ts[slot].cr3 = 0;
                ts[slot].kstack_top = ts[slot].stack_base + STACK_BYTES;
                ts[slot].fault_code = 0;
                ts[slot].exit_status = 0;
                ts[slot].budget = 0;
                ts[slot].user_active = 0;
                ts[slot].fs_base = 0;
                ts[slot].user_gs_base = 0;
                ts[slot].gs_is_kernel = false;
                ts[slot].syscall_rsp = 0;
                ts[slot].kernel_sp = 0;
                ts[slot].task_slot = u32::MAX;
                ts[slot].linux_task = 0;
                ts[slot].elf_proc = 0;
                ts[slot].cpu_mask = 0;
                ts[slot].tgid = generation | slot;
                ts[slot].is_clone_thread = false;
                ts[slot].kill_pending = false;
                ts[slot].wake_pending = false;
                ts[slot].timed_out = false;
                ts[slot].wake_deadline = 0;
                ts[slot].last_cpu = cur_cpu as u8;
                ts[slot].vfork_parent = 0;
                ts[slot].sp = build_frame(
                    ts[slot].stack_base,
                    thread_trampoline as *const () as usize,
                    slot,
                );
                ts[slot].state.store(STATE_READY, Release);
                let target_cpu = if affinity >= 0 {
                    affinity as usize
                } else {
                    cur_cpu
                };
                (&mut *(&raw mut READY_Q))[target_cpu].push_back(slot);
                if target_cpu != cur_cpu && crate::smp::online() {
                    crate::smp::notify_cpu(target_cpu);
                }
                return Ok(generation | slot);
            }
        }
        Err(ERR_NO_MEM)
    }
}

#[allow(dead_code)]
pub unsafe fn spawn_ring3(
    cr3: usize,
    entry_ip: usize,
    user_sp: usize,
    abi: TaskAbi,
    affinity: i8,
    budget: u32,
    linux_task: usize,
    elf_proc: usize,
) -> Result<usize, i32> {
    if !(-1..=1).contains(&affinity) || (affinity == 1 && !crate::smp::online()) || cr3 == 0 {
        return Err(ERR_INVALID);
    }
    if !INITIALIZED {
        return Err(ERR_NO_MEM);
    }
    let caller = current_id();
    let cur_cpu = current_cpu();
    let _guard = ThreadGuard::acquire();
    let ts = &mut *(&raw mut THREADS);
    for slot in 2..MAX_THREADS {
        if ts[slot].state.load(Acquire) == STATE_FREE {
            let Some(generation) = ts[slot].generation.checked_add(ID_STEP) else {
                continue;
            };
            let ktop = ts[slot].stack_base + STACK_BYTES;
            ts[slot].generation = generation;
            ts[slot].entry = entry_ip;
            ts[slot].arg = 0;
            ts[slot].exit_code = 0;
            ts[slot].cpu_affinity = affinity;
            ts[slot].quantum = QUANTUM_TICKS;
            ts[slot].ticks_run = 0;
            ts[slot].switches = 0;
            ts[slot].abi = abi;
            ts[slot].pid = generation | slot;
            ts[slot].parent_pid = caller;
            ts[slot].uid = 0;
            ts[slot].cr3 = cr3;
            ts[slot].kstack_top = ktop;
            ts[slot].fault_code = 0;
            ts[slot].exit_status = 0;
            ts[slot].budget = budget;
            ts[slot].user_active = 1;
            ts[slot].fs_base = 0;
            ts[slot].user_gs_base = 0;
            ts[slot].gs_is_kernel = false;
            ts[slot].syscall_rsp = ktop;
            ts[slot].kernel_sp = 0;
            ts[slot].task_slot = slot as u32;
            ts[slot].linux_task = linux_task;
            ts[slot].elf_proc = elf_proc;
            ts[slot].cpu_mask = 0;
            ts[slot].tgid = generation | slot;
            ts[slot].is_clone_thread = false;
            ts[slot].kill_pending = false;
            ts[slot].wake_pending = false;
            ts[slot].timed_out = false;
            ts[slot].wake_deadline = 0;
            ts[slot].last_cpu = 0;
            ts[slot].vfork_parent = 0;
            ts[slot].sp = build_ring3_frame(ts[slot].stack_base, entry_ip, user_sp);
            if linux_task != 0 {
                let lt = &mut *(linux_task as *mut crate::linux::LinuxTask);
                lt.pid = generation | slot;
                lt.tid = generation | slot;
                lt.tgid = generation | slot;
            }
            ts[slot].state.store(STATE_READY, Release);
            let target_cpu = if affinity >= 0 {
                affinity as usize
            } else {
                cur_cpu
            };
            (&mut *(&raw mut READY_Q))[target_cpu].push_back(slot);
            if target_cpu != cur_cpu && crate::smp::online() {
                crate::smp::notify_cpu(target_cpu);
            }
            return Ok(generation | slot);
        }
    }
    Err(ERR_NO_MEM)
}

pub fn yield_now() {
    unsafe { asm!("int 129") }
}

pub fn exit_current(code: i32) -> ! {
    let cpu = current_cpu();
    unsafe {
        asm!("cli");
        lock();
        let tid = CURRENT[cpu].load(Acquire) & SLOT_MASK;
        let t = &mut (&mut *(&raw mut THREADS))[tid];
        t.exit_code = code;
        t.exit_status = code as isize;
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
        let still_on_cpu = (0..MAX_CPUS).any(|c| CURRENT[c].load(Acquire) == tid);
        if st == STATE_EXITED && !still_on_cpu {
            let code = t.exit_code;
            t.state.store(STATE_FREE, Release);
            t.entry = 0;
            t.arg = 0;
            t.sp = 0;
            t.cr3 = 0;
            t.linux_task = 0;
            t.elf_proc = 0;
            unlock();
            restore(saved_flags);
            return Ok(code);
        }
        unlock();
        if timeout_ticks == 0 || ticks() >= deadline {
            restore(saved_flags);
            return Err(ERR_TIMEOUT);
        }
        yield_now();
        idle();
    }
}

#[allow(dead_code)]
pub unsafe fn reap_ring3(
    pid: usize,
    timeout_ticks: u64,
) -> Result<(isize, u8, usize, usize, u8), i32> {
    let slot = pid & SLOT_MASK;
    if slot < 2 || slot >= MAX_THREADS {
        return Err(ERR_INVALID);
    }
    if pid == current_id() {
        return Err(ERR_DEADLOCK);
    }
    let start = ticks();
    let deadline = start.saturating_add(timeout_ticks.min(500));
    let mut saved_flags: usize;
    asm!("pushfq; pop {}", out(reg) saved_flags);
    let restore = |flags: usize| {
        if flags & 0x200 != 0 {
            asm!("sti");
        } else {
            asm!("cli");
        }
    };
    loop {
        asm!("cli");
        lock();
        let t = &mut (&mut *(&raw mut THREADS))[slot];
        let st = t.state.load(Acquire);
        if st == STATE_FREE || (t.generation | slot) != pid {
            unlock();
            restore(saved_flags);
            return Err(ERR_NO_THREAD);
        }
        let still_on_cpu = (0..MAX_CPUS).any(|c| CURRENT[c].load(Acquire) == pid);
        let mut to_drop = [0usize; MAX_THREADS];
        let mut drop_n = 0usize;
        let mut active_clones = false;
        let ts = &mut *(&raw mut THREADS);
        let leader_exited = st == STATE_EXITED && !still_on_cpu;
        for s in 2..MAX_THREADS {
            if s == slot {
                continue;
            }
            let cs = ts[s].state.load(Acquire);
            if cs == STATE_FREE {
                continue;
            }
            // A live process owns its children's exit statuses. Polling the
            // leader from the kernel must not consume them before wait4.
            let belongs = (ts[s].is_clone_thread && ts[s].tgid == pid)
                || (leader_exited && ts[s].parent_pid == pid);
            if !belongs {
                continue;
            }
            let c_tid = ts[s].generation | s;
            let c_on_cpu = (0..MAX_CPUS).any(|c| CURRENT[c].load(Acquire) == c_tid);
            if cs == STATE_EXITED && !c_on_cpu {
                if ts[s].linux_task != 0 && drop_n < MAX_THREADS {
                    to_drop[drop_n] = ts[s].linux_task;
                    drop_n += 1;
                }
                ts[s].state.store(STATE_FREE, Release);
                ts[s].entry = 0;
                ts[s].arg = 0;
                ts[s].sp = 0;
                ts[s].cr3 = 0;
                ts[s].linux_task = 0;
                ts[s].elf_proc = 0;
                ts[s].cpu_mask = 0;
                ts[s].tgid = 0;
                ts[s].is_clone_thread = false;
                ts[s].parent_pid = 0;
                ts[s].vfork_parent = 0;
            } else {
                active_clones = true;
                if leader_exited {
                    ts[s].kill_pending = true;
                    if cs == STATE_BLOCKED {
                        wake_slot_locked(s);
                    }
                }
            }
        }
        let main_done = leader_exited && !active_clones;
        let mut status = 0isize;
        let mut fault = 0u8;
        let mut lt = 0usize;
        let mut ep = 0usize;
        let mut mask = 0u8;
        if main_done {
            status = ts[slot].exit_status;
            fault = ts[slot].fault_code;
            lt = ts[slot].linux_task;
            ep = ts[slot].elf_proc;
            mask = ts[slot].cpu_mask;
            ts[slot].state.store(STATE_FREE, Release);
            ts[slot].entry = 0;
            ts[slot].arg = 0;
            ts[slot].sp = 0;
            ts[slot].cr3 = 0;
            ts[slot].linux_task = 0;
            ts[slot].elf_proc = 0;
            ts[slot].cpu_mask = 0;
            ts[slot].tgid = 0;
        }
        unlock();
        for &ptr in &to_drop[..drop_n] {
            crate::linux::drop_boxed_task(ptr);
        }
        if main_done {
            restore(saved_flags);
            return Ok((status, fault, lt, ep, mask));
        }
        if timeout_ticks == 0 || ticks() >= deadline {
            restore(saved_flags);
            return Err(ERR_TIMEOUT);
        }
        yield_now();
        idle();
    }
}

#[allow(dead_code)]
pub fn task_cpu_mask(tid: usize) -> u8 {
    let slot = tid & SLOT_MASK;
    if slot >= MAX_THREADS {
        return 0;
    }
    let _guard = ThreadGuard::acquire();
    let t = unsafe { &(&*(&raw const THREADS))[slot] };
    if (t.generation | slot) == tid {
        t.cpu_mask
    } else {
        0
    }
}

#[allow(dead_code)]
pub fn task_switches(tid: usize) -> u64 {
    let slot = tid & SLOT_MASK;
    if slot >= MAX_THREADS {
        return 0;
    }
    let _guard = ThreadGuard::acquire();
    let t = unsafe { &(&*(&raw const THREADS))[slot] };
    if (t.generation | slot) == tid {
        t.switches
    } else {
        0
    }
}

unsafe fn steal_work(cpu: usize) -> Option<usize> {
    if !crate::smp::online() {
        return None;
    }
    let ts = &*(&raw const THREADS);
    let rqs = &mut *(&raw mut READY_Q);
    for peer in 0..MAX_CPUS {
        if peer == cpu || crate::segments::cpu_to_apic(peer).is_none() {
            continue;
        }
        if let Some(slot) = rqs[peer].steal_candidate(ts) {
            return Some(slot);
        }
    }
    None
}

unsafe fn can_steal_locked(cpu: usize) -> bool {
    if !crate::smp::online() {
        return false;
    }
    let ts = &*(&raw const THREADS);
    let rqs = &*(&raw const READY_Q);
    for peer in 0..MAX_CPUS {
        if peer == cpu || crate::segments::cpu_to_apic(peer).is_none() {
            continue;
        }
        if rqs[peer].has_stealable(ts) {
            return true;
        }
    }
    false
}

pub fn has_work(cpu: usize) -> bool {
    if cpu >= MAX_CPUS {
        return false;
    }
    unsafe {
        if !INITIALIZED {
            return false;
        }
        let _guard = ThreadGuard::acquire();
        !(&*(&raw const READY_Q))[cpu].is_empty() || can_steal_locked(cpu)
    }
}

unsafe fn save_current(cpu: usize, sp: usize) {
    let ts = &mut *(&raw mut THREADS);
    let cur = CURRENT[cpu].load(Acquire) & SLOT_MASK;
    ts[cur].sp = sp;
    let cf = &crate::process::CPU_FRAMES[cpu];
    ts[cur].budget = cf.budget;
    ts[cur].user_active = cf.user_active;
    ts[cur].fs_base = crate::segments::rdmsr(crate::segments::IA32_FS_BASE);
    let cur_gs = crate::segments::rdmsr(crate::segments::IA32_GS_BASE);
    let cur_kgs = crate::segments::rdmsr(crate::segments::IA32_KERNEL_GS_BASE);
    let cpu_frame_addr = (cf as *const crate::process::CpuFrame) as usize as u64;
    if cur_gs == cpu_frame_addr {
        ts[cur].gs_is_kernel = true;
        ts[cur].user_gs_base = cur_kgs;
    } else {
        ts[cur].gs_is_kernel = false;
        ts[cur].user_gs_base = cur_gs;
    }
    ts[cur].syscall_rsp = cf.syscall_rsp;
    ts[cur].kernel_sp = cf.kernel_sp;
    ts[cur].task_slot = cf.task_slot;
    if cf.user_active != 0 {
        ts[cur].abi = TaskAbi::from_u32(cf.abi);
    }
    ts[cur].linux_task = crate::linux::active_task_ptr(cpu);
}

unsafe fn activate_task(cpu: usize, pick: usize) {
    let ts = &mut *(&raw mut THREADS);
    if ts[pick].abi == TaskAbi::Kernel && ts[pick].cpu_affinity == -1 {
        ts[pick].cpu_affinity = cpu as i8;
    }
    ts[pick].state.store(STATE_RUNNING, Release);
    ts[pick].quantum = QUANTUM_TICKS;
    ts[pick].switches += 1;
    ts[pick].cpu_mask |= 1 << (cpu as u8);
    ts[pick].last_cpu = cpu as u8;
    CURRENT[cpu].store(ts[pick].generation | pick, Release);

    let rsp0 = if ts[pick].kstack_top != 0 {
        ts[pick].kstack_top
    } else {
        crate::segments::home_rsp0(cpu)
    };
    crate::segments::set_rsp0(cpu, rsp0);

    let cf = &mut crate::process::CPU_FRAMES[cpu];
    cf.kernel_sp = ts[pick].kernel_sp;
    cf.budget = ts[pick].budget;
    cf.task_slot = ts[pick].task_slot;
    cf.user_active = ts[pick].user_active;
    cf.syscall_exit = 0;
    cf.fs_base = ts[pick].fs_base;
    cf.kernel_gs_base = (cf as *const crate::process::CpuFrame) as u64;
    cf.syscall_rsp = if ts[pick].syscall_rsp != 0 {
        ts[pick].syscall_rsp
    } else {
        rsp0
    };
    cf.abi = ts[pick].abi as u32;

    crate::segments::wrmsr(crate::segments::IA32_FS_BASE, ts[pick].fs_base);
    if ts[pick].gs_is_kernel {
        crate::segments::wrmsr(crate::segments::IA32_GS_BASE, cf.kernel_gs_base);
        crate::segments::wrmsr(crate::segments::IA32_KERNEL_GS_BASE, ts[pick].user_gs_base);
    } else {
        crate::segments::wrmsr(crate::segments::IA32_GS_BASE, ts[pick].user_gs_base);
        crate::segments::wrmsr(crate::segments::IA32_KERNEL_GS_BASE, cf.kernel_gs_base);
    }
    crate::linux::set_active_task(cpu, ts[pick].linux_task);

    let target_cr3 = if ts[pick].cr3 != 0 {
        ts[pick].cr3
    } else {
        KERNEL_CR3.load(Acquire)
    };
    if target_cr3 != 0 {
        let cur_cr3: usize;
        asm!("mov {}, cr3", out(reg) cur_cr3);
        if (cur_cr3 & !4095) != target_cr3 {
            asm!("mov cr3, {}", in(reg) target_cr3);
        }
    }
}

unsafe fn pop_next(cpu: usize) -> Option<usize> {
    let ts = &*(&raw const THREADS);
    let rqs = &mut *(&raw mut READY_Q);
    while let Some(slot) = rqs[cpu].pop_front() {
        if ts[slot].state.load(Acquire) == STATE_READY
            && (ts[slot].cpu_affinity == -1 || ts[slot].cpu_affinity == cpu as i8)
        {
            return Some(slot);
        }
    }
    steal_work(cpu)
}

pub unsafe fn preempt(cpu: usize, sp: usize, is_tick: bool) -> Option<usize> {
    if !INITIALIZED || cpu >= MAX_CPUS {
        return None;
    }
    lock();
    save_current(cpu, sp);
    let ts = &mut *(&raw mut THREADS);
    let cur = CURRENT[cpu].load(Acquire) & SLOT_MASK;
    if is_tick {
        ts[cur].ticks_run += 1;
        if ts[cur].quantum > 0 {
            ts[cur].quantum -= 1;
        }
        if cpu == 0 {
            let now = ticks();
            for s in 2..MAX_THREADS {
                if ts[s].state.load(Acquire) == STATE_BLOCKED
                    && ts[s].wake_deadline != 0
                    && now >= ts[s].wake_deadline
                {
                    ts[s].timed_out = true;
                    ts[s].wake_deadline = 0;
                    ts[s].state.store(STATE_READY, Release);
                    let target_cpu = if ts[s].cpu_affinity >= 0 {
                        ts[s].cpu_affinity as usize
                    } else if (ts[s].last_cpu as usize) < MAX_CPUS
                        && crate::segments::cpu_to_apic(ts[s].last_cpu as usize).is_some()
                    {
                        ts[s].last_cpu as usize
                    } else {
                        0
                    };
                    (&mut *(&raw mut READY_Q))[target_cpu].push_back(s);
                    if target_cpu != 0 && crate::smp::online() {
                        crate::smp::notify_cpu(target_cpu);
                    }
                }
            }
        }
    }
    let want_block = (&mut *(&raw mut BLOCK_ON_YIELD))[cpu];
    if want_block {
        (&mut *(&raw mut BLOCK_ON_YIELD))[cpu] = false;
        if ts[cur].wake_pending || ts[cur].kill_pending {
            ts[cur].wake_deadline = 0;
            ts[cur].quantum = QUANTUM_TICKS;
            unlock();
            return Some(sp);
        }
        ts[cur].state.store(STATE_BLOCKED, Release);
    }
    let cur_state = ts[cur].state.load(Acquire);
    let should_switch = !is_tick || cur_state != STATE_RUNNING || ts[cur].quantum == 0;
    if !should_switch {
        unlock();
        return Some(sp);
    }

    let picked = pop_next(cpu);
    let pick = match picked {
        Some(n) => {
            if cur_state == STATE_RUNNING {
                ts[cur].state.store(STATE_READY, Release);
                (&mut *(&raw mut READY_Q))[cpu].push_back(cur);
            }
            n
        }
        None => {
            if cur_state == STATE_RUNNING {
                ts[cur].quantum = QUANTUM_TICKS;
                unlock();
                return Some(sp);
            }
            cpu
        }
    };

    activate_task(cpu, pick);
    let next_sp = ts[pick].sp;
    unlock();
    Some(next_sp)
}

unsafe fn wake_slot_locked(slot: usize) {
    let ts = &mut *(&raw mut THREADS);
    let t = &mut ts[slot];
    t.wake_pending = true;
    if t.state.load(Acquire) == STATE_BLOCKED {
        t.state.store(STATE_READY, Release);
        let cur_cpu = current_cpu();
        let target_cpu = if t.cpu_affinity >= 0 {
            t.cpu_affinity as usize
        } else if (t.last_cpu as usize) < MAX_CPUS
            && crate::segments::cpu_to_apic(t.last_cpu as usize).is_some()
        {
            t.last_cpu as usize
        } else {
            cur_cpu
        };
        (&mut *(&raw mut READY_Q))[target_cpu].push_back(slot);
        if target_cpu != cur_cpu && crate::smp::online() {
            crate::smp::notify_cpu(target_cpu);
        }
    }
}

/// Called from `user_resume` when a scheduled preemptive ring-3 task exits or faults.
/// Never frees physical VMM frames or heap allocations here (deferred to non-IRQ `wait`).
#[no_mangle]
pub unsafe extern "C" fn exit_ring3_task(code: isize) -> usize {
    let cpu = crate::segments::cpu_idx();
    lock();
    let ts = &mut *(&raw mut THREADS);
    let cur = CURRENT[cpu].load(Acquire) & SLOT_MASK;
    ts[cur].exit_status = code;
    ts[cur].exit_code = code as i32;
    ts[cur].fault_code = match code {
        -2 => 2,
        -3 => 3,
        -4 => 4,
        -5 => 5,
        _ => 0,
    };
    ts[cur].user_active = 0;
    ts[cur].kernel_sp = 0;
    ts[cur].state.store(STATE_EXITED, Release);

    let parent_tid = ts[cur].parent_pid;
    let vfork_tid = ts[cur].vfork_parent;
    ts[cur].vfork_parent = 0;
    if parent_tid != 0 {
        let ps = parent_tid & SLOT_MASK;
        if ps < MAX_THREADS && (ts[ps].generation | ps) == parent_tid {
            wake_slot_locked(ps);
        }
    }
    if vfork_tid != 0 && vfork_tid != parent_tid {
        let vs = vfork_tid & SLOT_MASK;
        if vs < MAX_THREADS && (ts[vs].generation | vs) == vfork_tid {
            wake_slot_locked(vs);
        }
    }

    let pick = pop_next(cpu).unwrap_or(cpu);
    activate_task(cpu, pick);
    let next_sp = ts[pick].sp;
    unlock();
    next_sp
}

pub fn prepare_block() {
    let cur_tid = current_id();
    let slot = cur_tid & SLOT_MASK;
    if slot >= MAX_THREADS {
        return;
    }
    let _guard = ThreadGuard::acquire();
    let ts = unsafe { &mut *(&raw mut THREADS) };
    if (ts[slot].generation | slot) == cur_tid {
        ts[slot].wake_pending = false;
        ts[slot].timed_out = false;
        ts[slot].wake_deadline = 0;
    }
}

pub fn commit_block(deadline: Option<u64>) -> bool {
    let cpu = current_cpu();
    let cur_tid = current_id();
    let slot = cur_tid & SLOT_MASK;
    if slot >= MAX_THREADS {
        return false;
    }
    let saved_flags: usize;
    unsafe { asm!("pushfq; pop {}", out(reg) saved_flags) };
    unsafe { asm!("cli") };
    lock();
    let ts = unsafe { &mut *(&raw mut THREADS) };
    if (ts[slot].generation | slot) != cur_tid || ts[slot].wake_pending || ts[slot].kill_pending {
        let timed_out = ts[slot].timed_out && !ts[slot].wake_pending;
        ts[slot].wake_pending = false;
        ts[slot].timed_out = false;
        ts[slot].wake_deadline = 0;
        unlock();
        if saved_flags & 0x200 != 0 {
            unsafe { asm!("sti") };
        }
        return timed_out;
    }
    if let Some(dl) = deadline {
        if ticks() >= dl {
            ts[slot].wake_deadline = 0;
            unlock();
            if saved_flags & 0x200 != 0 {
                unsafe { asm!("sti") };
            }
            return true;
        }
        ts[slot].wake_deadline = dl;
    } else {
        ts[slot].wake_deadline = 0;
    }
    if slot < 2 {
        unlock();
        loop {
            unsafe { asm!("cli") };
            lock();
            let hit_dl = deadline.is_some_and(|d| ticks() >= d);
            let done = ts[slot].wake_pending || ts[slot].kill_pending || hit_dl;
            let timed_out = hit_dl && !ts[slot].wake_pending;
            if done {
                ts[slot].wake_pending = false;
                ts[slot].timed_out = false;
                ts[slot].wake_deadline = 0;
                unlock();
                if saved_flags & 0x200 != 0 {
                    unsafe { asm!("sti") };
                }
                return timed_out;
            }
            unlock();
            idle();
        }
    }
    unsafe { (&mut *(&raw mut BLOCK_ON_YIELD))[cpu] = true };
    unlock();
    unsafe { asm!("int 129") };
    unsafe { asm!("cli") };
    lock();
    let timed_out = ts[slot].timed_out && !ts[slot].wake_pending;
    ts[slot].wake_pending = false;
    ts[slot].timed_out = false;
    ts[slot].wake_deadline = 0;
    unlock();
    if saved_flags & 0x200 != 0 {
        unsafe { asm!("sti") };
    }
    timed_out
}

pub fn wake_task(tid: usize) {
    let slot = tid & SLOT_MASK;
    if slot >= MAX_THREADS {
        return;
    }
    let _guard = ThreadGuard::acquire();
    unsafe {
        let ts = &*(&raw const THREADS);
        if (ts[slot].generation | slot) == tid {
            wake_slot_locked(slot);
        }
    }
}

pub fn kill_thread_group(tgid: usize, caller_tid: usize) {
    if tgid == 0 {
        return;
    }
    let _guard = ThreadGuard::acquire();
    unsafe {
        let ts = &mut *(&raw mut THREADS);
        for slot in 2..MAX_THREADS {
            let st = ts[slot].state.load(Acquire);
            if st == STATE_FREE {
                continue;
            }
            let tid = ts[slot].generation | slot;
            if tid != caller_tid && ts[slot].tgid == tgid && ts[slot].is_clone_thread {
                ts[slot].kill_pending = true;
                if st == STATE_BLOCKED {
                    wake_slot_locked(slot);
                }
            }
        }
    }
}

pub fn is_kill_pending_current() -> bool {
    let tid = current_id();
    let slot = tid & SLOT_MASK;
    if slot < 2 || slot >= MAX_THREADS {
        return false;
    }
    let _guard = ThreadGuard::acquire();
    let ts = unsafe { &*(&raw const THREADS) };
    (ts[slot].generation | slot) == tid && ts[slot].kill_pending
}

pub unsafe fn reap_finished_clones() {
    let mut to_drop = [0usize; MAX_THREADS];
    let mut drop_n = 0usize;
    {
        let _guard = ThreadGuard::acquire();
        let ts = &mut *(&raw mut THREADS);
        for slot in 2..MAX_THREADS {
            if ts[slot].state.load(Acquire) == STATE_EXITED && ts[slot].is_clone_thread {
                let tid = ts[slot].generation | slot;
                let still_on_cpu = (0..MAX_CPUS).any(|c| CURRENT[c].load(Acquire) == tid);
                if !still_on_cpu {
                    if ts[slot].linux_task != 0 && drop_n < MAX_THREADS {
                        to_drop[drop_n] = ts[slot].linux_task;
                        drop_n += 1;
                    }
                    ts[slot].state.store(STATE_FREE, Release);
                    ts[slot].entry = 0;
                    ts[slot].arg = 0;
                    ts[slot].sp = 0;
                    ts[slot].cr3 = 0;
                    ts[slot].linux_task = 0;
                    ts[slot].elf_proc = 0;
                    ts[slot].cpu_mask = 0;
                    ts[slot].tgid = 0;
                    ts[slot].is_clone_thread = false;
                    ts[slot].parent_pid = 0;
                    ts[slot].vfork_parent = 0;
                }
            }
        }
    }
    for &ptr in &to_drop[..drop_n] {
        crate::linux::drop_boxed_task(ptr);
    }
}

pub unsafe fn spawn_clone_thread(
    cr3: usize,
    entry_ip: usize,
    user_sp: usize,
    user_rflags: usize,
    fs_base: u64,
    regs: [usize; 6], // rdi, rsi, rdx, r8, r9, r10
    is_thread: bool,
    tgid: usize,
    parent_tid: usize,
    vfork_wait: bool,
    linux_task: usize,
) -> Result<usize, i32> {
    reap_finished_clones();
    if !INITIALIZED || cr3 == 0 {
        return Err(ERR_NO_MEM);
    }
    let cur_cpu = current_cpu();
    let _guard = ThreadGuard::acquire();
    let ts = &mut *(&raw mut THREADS);
    for slot in 2..MAX_THREADS {
        if ts[slot].state.load(Acquire) == STATE_FREE {
            let Some(generation) = ts[slot].generation.checked_add(ID_STEP) else {
                continue;
            };
            let tid = generation | slot;
            let ktop = ts[slot].stack_base + STACK_BYTES;
            ts[slot].generation = generation;
            ts[slot].entry = entry_ip;
            ts[slot].arg = 0;
            ts[slot].exit_code = 0;
            ts[slot].cpu_affinity = -1;
            ts[slot].quantum = QUANTUM_TICKS;
            ts[slot].ticks_run = 0;
            ts[slot].switches = 0;
            ts[slot].abi = TaskAbi::Elf;
            ts[slot].pid = if is_thread { tgid } else { tid };
            ts[slot].parent_pid = parent_tid;
            ts[slot].uid = 0;
            ts[slot].cr3 = cr3;
            ts[slot].kstack_top = ktop;
            ts[slot].fault_code = 0;
            ts[slot].exit_status = 0;
            ts[slot].budget = 0;
            ts[slot].user_active = 1;
            ts[slot].fs_base = fs_base;
            ts[slot].user_gs_base = 0;
            ts[slot].gs_is_kernel = false;
            ts[slot].syscall_rsp = ktop;
            ts[slot].kernel_sp = 0;
            ts[slot].task_slot = slot as u32;
            ts[slot].linux_task = linux_task;
            ts[slot].elf_proc = 0;
            ts[slot].cpu_mask = 0;
            ts[slot].tgid = if is_thread { tgid } else { tid };
            ts[slot].is_clone_thread = is_thread;
            ts[slot].kill_pending = false;
            ts[slot].wake_pending = false;
            ts[slot].timed_out = false;
            ts[slot].wake_deadline = 0;
            ts[slot].last_cpu = cur_cpu as u8;
            ts[slot].vfork_parent = if vfork_wait { parent_tid } else { 0 };

            let sp = build_ring3_frame(ts[slot].stack_base, entry_ip, user_sp);
            let frame_top = ts[slot].stack_base + STACK_BYTES - 40;
            ((frame_top + 16) as *mut usize).write((user_rflags & 0x0cd5) | 0x202);
            // Copy rdi, rsi, rdx, r8, r9, r10; keep rax = 0
            ((sp + 512 + 9 * 8) as *mut usize).write(regs[0]); // rdi
            ((sp + 512 + 10 * 8) as *mut usize).write(regs[1]); // rsi
            ((sp + 512 + 11 * 8) as *mut usize).write(regs[2]); // rdx
            ((sp + 512 + 7 * 8) as *mut usize).write(regs[3]); // r8
            ((sp + 512 + 6 * 8) as *mut usize).write(regs[4]); // r9
            ((sp + 512 + 5 * 8) as *mut usize).write(regs[5]); // r10
            ((sp + 512 + 14 * 8) as *mut usize).write(0); // rax = 0
            ts[slot].sp = sp;

            if linux_task != 0 {
                let lt = &mut *(linux_task as *mut crate::linux::LinuxTask);
                lt.pid = ts[slot].pid;
                lt.tid = tid;
                lt.tgid = ts[slot].tgid;
            }
            ts[slot].state.store(STATE_READY, Release);
            let target_cpu = if crate::smp::online() { 1 - cur_cpu } else { cur_cpu };
            (&mut *(&raw mut READY_Q))[target_cpu].push_back(slot);
            if target_cpu != cur_cpu && crate::smp::online() {
                crate::smp::notify_cpu(target_cpu);
            }
            return Ok(tid);
        }
    }
    Err(ERR_NO_MEM)
}

pub unsafe fn wait_vfork_child(child_tid: usize) {
    let slot = child_tid & SLOT_MASK;
    if slot < 2 || slot >= MAX_THREADS {
        return;
    }
    loop {
        prepare_block();
        let wait_needed = {
            let _guard = ThreadGuard::acquire();
            let ts = &*(&raw const THREADS);
            let st = ts[slot].state.load(Acquire);
            st != STATE_FREE
                && st != STATE_EXITED
                && (ts[slot].generation | slot) == child_tid
                && ts[slot].vfork_parent != 0
        };
        if !wait_needed {
            break;
        }
        let _ = commit_block(None);
    }
}

pub unsafe fn clear_vfork_parent_current() {
    let tid = current_id();
    let slot = tid & SLOT_MASK;
    if slot < 2 || slot >= MAX_THREADS {
        return;
    }
    let _guard = ThreadGuard::acquire();
    let ts = &mut *(&raw mut THREADS);
    if (ts[slot].generation | slot) == tid {
        let vp = ts[slot].vfork_parent;
        ts[slot].vfork_parent = 0;
        if vp != 0 {
            let ps = vp & SLOT_MASK;
            if ps < MAX_THREADS && (ts[ps].generation | ps) == vp {
                wake_slot_locked(ps);
            }
        }
    }
}

pub unsafe fn set_current_cr3(cr3: usize) {
    let tid = current_id();
    let slot = tid & SLOT_MASK;
    if slot < MAX_THREADS {
        let _guard = ThreadGuard::acquire();
        let ts = &mut *(&raw mut THREADS);
        if (ts[slot].generation | slot) == tid {
            ts[slot].cr3 = cr3;
            ts[slot].fs_base = 0;
        }
    }
}

/// Wait for a non-thread child process (`!is_clone_thread`) matching `target_pid`
/// (`-1` for any child, `> 0` for specific PID).
/// Returns `Ok(Some((child_pid, exit_status, fault_code)))` on reap, `Ok(None)` on `WNOHANG`,
/// or `Err(-10)` (`ECHILD`) if no matching child exists.
pub unsafe fn wait_child_pid(
    parent_pid: usize,
    target_pid: isize,
    nohang: bool,
) -> Result<Option<(usize, isize, u8)>, isize> {
    loop {
        prepare_block();
        let mut found_any = false;
        let mut exited_on_cpu = false;
        let mut reaped: Option<(usize, isize, u8, usize)> = None;
        {
            let _guard = ThreadGuard::acquire();
            let ts = &mut *(&raw mut THREADS);
            for slot in 2..MAX_THREADS {
                let st = ts[slot].state.load(Acquire);
                if st == STATE_FREE || ts[slot].is_clone_thread || ts[slot].parent_pid != parent_pid {
                    continue;
                }
                let cpid = ts[slot].generation | slot;
                if target_pid > 0 && cpid != target_pid as usize {
                    continue;
                }
                found_any = true;
                let still_on_cpu = (0..MAX_CPUS).any(|c| CURRENT[c].load(Acquire) == cpid);
                if st == STATE_EXITED {
                    if still_on_cpu {
                        exited_on_cpu = true;
                        continue;
                    }
                    let status = ts[slot].exit_status;
                    let fault = ts[slot].fault_code;
                    let lt = ts[slot].linux_task;
                    ts[slot].state.store(STATE_FREE, Release);
                    ts[slot].entry = 0;
                    ts[slot].arg = 0;
                    ts[slot].sp = 0;
                    ts[slot].cr3 = 0;
                    ts[slot].linux_task = 0;
                    ts[slot].elf_proc = 0;
                    ts[slot].cpu_mask = 0;
                    ts[slot].tgid = 0;
                    ts[slot].parent_pid = 0;
                    ts[slot].vfork_parent = 0;
                    reaped = Some((cpid, status, fault, lt));
                    break;
                }
            }
        }
        if let Some((cpid, status, fault, lt)) = reaped {
            if lt != 0 {
                crate::linux::drop_boxed_task(lt);
            }
            return Ok(Some((cpid, status, fault)));
        }
        if !found_any {
            return Err(-10); // ECHILD
        }
        if exited_on_cpu {
            yield_now();
            continue;
        }
        if nohang {
            return Ok(None);
        }
        // Wait for child exit (or brief tick in case child just exited on peer CPU)
        let _ = commit_block(Some(ticks().saturating_add(5)));
        if is_kill_pending_current() {
            return Err(-4); // EINTR
        }
    }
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
    if !crate::smp::online() {
        assert!(spawn(worker, 0, 1) == Err(ERR_INVALID));
    }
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
