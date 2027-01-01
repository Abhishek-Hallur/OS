//! Multi-CPU xAPIC transport for QEMU TCG. BSP owns legacy PIC & device I/O;
//! AP1 runs a full IDT with exception/syscall/preemption support.
use crate::{
    hal::{idle, log, ticks, Pool},
    net,
};
use core::{
    arch::{asm, global_asm, x86_64::__cpuid},
    ptr::{read_volatile, write_volatile},
    sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::*},
};
static STATE: AtomicU32 = AtomicU32::new(0);
static CROSS_REQ: AtomicU32 = AtomicU32::new(0);
static CROSS_CH: AtomicU32 = AtomicU32::new(u32::MAX);
static mut AP_IDT: [u128; 256] = [0; 256];
static mut AP_IST1: usize = 0;
static mut AP_RSP0: usize = 0;
static TLB_SHOOTDOWN_LOCK: AtomicBool = AtomicBool::new(false);
static TLB_SHOOTDOWN_CR3: AtomicUsize = AtomicUsize::new(0);
static TLB_SHOOTDOWN_VA: AtomicUsize = AtomicUsize::new(0);
static TLB_SHOOTDOWN_END: AtomicUsize = AtomicUsize::new(0);
static TLB_SHOOTDOWN_ACK: [AtomicU32; crate::segments::MAX_CPUS] =
    [const { AtomicU32::new(0) }; crate::segments::MAX_CPUS];
pub fn online() -> bool {
    STATE.load(Acquire) == 1
}
pub fn supported() -> bool {
    let id = __cpuid(0x40000000);
    let info = __cpuid(1);
    id.ebx == u32::from_le_bytes(*b"TCGT")
        && id.ecx == u32::from_le_bytes(*b"CGTC")
        && id.edx == u32::from_le_bytes(*b"GTCG")
        && (info.ebx >> 16) & 255 >= 2
        && info.ebx >> 24 == 0
        && info.edx & 512 != 0
}
global_asm!(
    ".code16",
    ".global ap_blob",
    "ap_blob:",
    "cli",
    "cld",
    "mov ax,cs",
    "mov ds,ax",
    "lgdt [0x100]",
    "mov eax,0x620",
    "mov cr4,eax",
    "mov eax,dword ptr [0x110]",
    "mov cr3,eax",
    "mov ecx,0xc0000080",
    "rdmsr",
    "or eax,0x900",
    "wrmsr",
    "mov ebx,dword ptr [0x114]",
    "mov eax,0x80010033",
    "mov cr0,eax",
    ".byte 0x66,0xea",
    ".global jump_target",
    "jump_target:",
    ".long 0",
    ".word 8",
    ".code64",
    ".global long_entry",
    "long_entry:",
    "mov ax,16",
    "mov ds,ax",
    "mov es,ax",
    "mov ss,ax",
    "mov rsp,[rbx+0x118]",
    "sub rsp,32",
    "call qword ptr [rbx+0x120]",
    "ud2",
    ".global ap_end",
    "ap_end:",
    ".global ipi",
    "ipi:",
    "push rax",
    "mov eax,0xfee000b0",
    "mov dword ptr [rax],0",
    "pop rax",
    "iretq",
    ".global spurious",
    "spurious:",
    "iretq",
    ".global tlb_shootdown_isr",
    "tlb_shootdown_isr:",
    "push rax",
    "push rcx",
    "push rdx",
    "push rbx",
    "push rsi",
    "push rdi",
    "push r8",
    "push r9",
    "push r10",
    "push r11",
    // An IPI can interrupt user code. Save SIMD/x87 registers before the
    // Rust call, with 32 bytes of Win64 shadow space and 8 bytes of padding.
    "sub rsp,552",
    "fxsave64 [rsp+32]",
    "cld",
    "call tlb_shootdown_handler",
    "fxrstor64 [rsp+32]",
    "add rsp,552",
    "mov eax,0xfee000b0",
    "mov dword ptr [rax],0",
    "pop r11",
    "pop r10",
    "pop r9",
    "pop r8",
    "pop rdi",
    "pop rsi",
    "pop rbx",
    "pop rdx",
    "pop rcx",
    "pop rax",
    "iretq",
    ".global ap_fault",
    "ap_fault:",
    "mov al,33",
    "out 233,al",
    "cli",
    "2: hlt",
    "jmp 2b"
);
extern "C" {
    static ap_blob: u8;
    static ap_end: u8;
    static jump_target: u8;
    static long_entry: u8;
    fn ipi();
    fn spurious();
    fn tlb_shootdown_isr();
    fn ap_fault();
}
#[no_mangle]
unsafe extern "C" fn tlb_shootdown_handler() {
    let cpu = crate::segments::cpu_idx();
    let target_cr3 = TLB_SHOOTDOWN_CR3.load(Acquire);
    let cur_cr3: usize;
    asm!("mov {}, cr3", out(reg) cur_cr3);
    if target_cr3 == 0 || (cur_cr3 & !4095) == target_cr3 {
        let va = TLB_SHOOTDOWN_VA.load(Acquire);
        let end = TLB_SHOOTDOWN_END.load(Acquire);
        if va == 0 || end <= va || end.saturating_sub(va) > 32 * 4096 {
            asm!("mov cr3, {}", in(reg) cur_cr3);
        } else {
            let mut p = va & !4095;
            while p < end {
                asm!("invlpg [{}]", in(reg) p);
                p += 4096;
            }
        }
    }
    if cpu < crate::segments::MAX_CPUS {
        TLB_SHOOTDOWN_ACK[cpu].store(1, Release);
    }
}
pub unsafe fn tlb_shootdown(cr3: usize, start_va: usize, end_va: usize) {
    if !online() {
        return;
    }
    let saved_flags: usize;
    asm!("pushfq; pop {}", out(reg) saved_flags);
    // Keep the issuer on one CPU until all targets have acknowledged.
    // A contender must still accept the current issuer's shootdown IPI.
    loop {
        asm!("cli");
        if TLB_SHOOTDOWN_LOCK
            .compare_exchange_weak(false, true, Acquire, Relaxed)
            .is_ok()
        {
            break;
        }
        asm!("sti; pause");
    }
    let me = crate::segments::cpu_idx();
    TLB_SHOOTDOWN_CR3.store(cr3 & !4095, Release);
    TLB_SHOOTDOWN_VA.store(start_va, Release);
    TLB_SHOOTDOWN_END.store(end_va, Release);
    for cpu in 0..crate::segments::MAX_CPUS {
        if cpu != me && crate::segments::cpu_to_apic(cpu).is_some() {
            TLB_SHOOTDOWN_ACK[cpu].store(0, Release);
        }
    }
    for cpu in 0..crate::segments::MAX_CPUS {
        if cpu != me {
            if let Some(apic_id) = crate::segments::cpu_to_apic(cpu) {
                // Never wait for an acknowledgement of an unsent IPI.
                assert!(send_to(apic_id, 0x40f2, 100_000), "TLB IPI delivery stalled");
            }
        }
    }
    for cpu in 0..crate::segments::MAX_CPUS {
        if cpu != me && crate::segments::cpu_to_apic(cpu).is_some() {
            while TLB_SHOOTDOWN_ACK[cpu].load(Acquire) == 0 {
                core::hint::spin_loop();
            }
        }
    }
    TLB_SHOOTDOWN_LOCK.store(false, Release);
    if saved_flags & 0x200 != 0 {
        asm!("sti");
    }
}
pub unsafe fn prepare(page: usize, root: usize, pool: &mut Pool) {
    crate::segments::register_apic(0, 0);
    crate::segments::register_apic(1, 1);
    let code = &raw const ap_blob as usize;
    let size = &raw const ap_end as usize - code;
    assert!(size < 256);
    core::ptr::copy_nonoverlapping(code as *const u8, page as *mut u8, size);
    let put = |off: usize, value: usize| ((page + off) as *mut usize).write_unaligned(value);
    ((page + (&raw const jump_target as usize - code)) as *mut u32)
        .write_unaligned((page + (&raw const long_entry as usize - code)) as u32);
    put(0x100, 23 | ((page + 0x130) << 16));
    put(0x110, root | (page << 32));
    put(0x118, pool.alloc(16).unwrap() + 65536);
    AP_IST1 = pool.alloc(4).unwrap();
    AP_RSP0 = pool.alloc(8).unwrap() + 32768;
    put(0x120, secondary as *const () as usize);
    put(0x130, 0);
    put(0x138, 0x00af9b000000ffff);
    put(0x140, 0x00cf93000000ffff);
}
#[repr(C, packed)]
struct Idtr {
    limit: u16,
    base: u64,
}
unsafe fn install_bsp_ipi_vectors() {
    let mut idtr = Idtr { limit: 0, base: 0 };
    asm!("sidt [{}]", in(reg) &mut idtr);
    let cs: u16;
    asm!("mov {0:x}, cs", out(reg) cs);
    let idt = idtr.base as *mut u128;
    let encode = |addr: usize| -> u128 {
        let a = addr as u128;
        (a & 65535) | ((cs as u128) << 16) | (0x8e00u128 << 32) | ((a & !65535) << 32)
    };
    idt.add(241).write(encode(ipi as *const () as usize));
    idt.add(242).write(encode(tlb_shootdown_isr as *const () as usize));
    idt.add(255).write(encode(spurious as *const () as usize));
}
unsafe fn apic(r: usize, v: u32) {
    write_volatile((0xfee00000 + r) as *mut u32, v)
}
unsafe fn send_to(apic_id: u8, v: u32, max_spins: usize) -> bool {
    for _ in 0..max_spins {
        if read_volatile(0xfee00300 as *const u32) & 4096 == 0 {
            apic(0x310, (apic_id as u32) << 24);
            apic(0x300, v);
            return true;
        }
        core::hint::spin_loop()
    }
    false
}
unsafe fn send(v: u32) {
    send_to(1, v, 100000);
}
pub unsafe fn send_tick_ipi() {
    if let Some(apic_id) = crate::segments::cpu_to_apic(1) {
        send_to(apic_id, 0x40f0, 64);
    }
}
pub fn notify_cpu(target_cpu: usize) {
    if online() && target_cpu != crate::segments::cpu_idx() {
        if let Some(apic_id) = crate::segments::cpu_to_apic(target_cpu) {
            unsafe { send_to(apic_id, 0x40f1, 100000); }
        }
    }
}
pub unsafe fn start(page: usize) {
    if page == 0 {
        return;
    }
    install_bsp_ipi_vectors();
    log("AP_INIT\n");
    send(0xc500);
    let t = ticks();
    while ticks() - t < 2 {
        idle()
    }
    send(0x4600 | (page >> 12) as u32);
    while !online() && ticks() - t < 30 {
        idle()
    }
    if STATE.compare_exchange(0, 2, AcqRel, Acquire).is_ok() {
        log("AP_FALLBACK\n");
        return;
    }
    // Verify cross-CPU bounded IPC channel delivery and reply.
    if let Ok(ch) = crate::ipc::create() {
        CROSS_CH.store(ch as u32, Release);
        if crate::ipc::send(ch, 0, b"PING", None).is_ok() {
            CROSS_REQ.store(1, Release);
            notify();
            let mut reply = [0u8; 8];
            if let Ok((4, None)) = crate::ipc::recv(ch, 0, &mut reply, 25) {
                if &reply[..4] == b"PONG" {
                    log("CROSS_IPC_OK\n");
                }
            }
        }
        crate::ipc::close_endpoint(ch, 0);
        crate::ipc::close_endpoint(ch, 1);
        CROSS_CH.store(u32::MAX, Release);
    }
    // Verify a spawned kernel thread executes on APIC ID 1 and joins cleanly.
    extern "C" fn ap_thread_probe(seed: usize) -> i32 {
        let apic_id = (__cpuid(1).ebx >> 24) as i32;
        apic_id * 100 + seed as i32
    }
    if let Ok(tid) = crate::sched::spawn(ap_thread_probe, 7, 1) {
        notify();
        if crate::sched::join(tid, 40) == Ok(107) {
            log("AP1_THREAD_OK\n");
        }
    }
}
pub fn notify() {
    notify_cpu(1);
}
unsafe extern "C" fn secondary() -> ! {
    crate::segments::install(1, AP_IST1, AP_RSP0);
    for i in 0..256 {
        let (addr, gate) = match i {
            0 | 6 => (crate::process::invalid_instruction as *const (), 0x8e01u128),
            13 => (crate::process::protection_fault as *const (), 0x8e01u128),
            14 => (crate::segments::page_fault as *const (), 0x8e01u128),
            0..=31 => (ap_fault as *const (), 0x8e01u128),
            128 => (crate::process::user_exit as *const (), 0xee00u128),
            129 => (crate::task::yield_worker as *const (), 0x8e00u128),
            240 => (crate::task::ap_tick as *const (), 0x8e00u128),
            241 => (ipi as *const (), 0x8e00u128),
            242 => (tlb_shootdown_isr as *const (), 0x8e00u128),
            255 => (spurious as *const (), 0x8e00u128),
            _ => (ap_fault as *const (), 0x8e00u128),
        };
        let a = addr as u128;
        AP_IDT[i] = (a & 65535) | (8 << 16) | (gate << 32) | ((a & !65535) << 32);
    }
    let desc = [4095u64 | ((&raw const AP_IDT as u64) << 16), 0];
    asm!("lidt [{}]",in(reg)&desc);
    apic(0x80, 0);
    apic(0xf0, 0x1ff);
    if (__cpuid(1).ebx >> 24) != 1 || STATE.compare_exchange(0, 1, AcqRel, Acquire).is_err() {
        loop {
            asm!("cli; hlt")
        }
    }
    log("AP1_READY\n");
    loop {
        // Disable interrupts before checking queues. STI and HLT then form an atomic wait.
        asm!("cli");
        if CROSS_REQ.swap(0, AcqRel) == 1 {
            let ch = CROSS_CH.load(Acquire);
            if ch != u32::MAX {
                let mut buf = [0u8; 8];
                if let Ok((4, None)) = crate::ipc::recv(ch as u8, 1, &mut buf, 0) {
                    if &buf[..4] == b"PING" {
                        let _ = crate::ipc::send(ch as u8, 1, b"PONG", None);
                    }
                }
            }
        } else if net::DONE.load(Acquire) < net::REQUEST.load(Acquire) {
            log("AP1_WORK\n");
            net::service()
        } else if crate::sched::has_work(1) {
            crate::sched::yield_now();
        } else {
            idle()
        }
    }
}
