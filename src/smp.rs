//! Restricted two-CPU xAPIC transport for QEMU TCG. The boot CPU owns
//! device I/O. A second CPU drains queued loopback work, then halts.
use crate::{
    hal::{idle, log, ticks, Pool},
    net,
};
use core::{
    arch::{asm, global_asm, x86_64::__cpuid},
    ptr::{read_volatile, write_volatile},
    sync::atomic::{AtomicU32, Ordering::*},
};
static STATE: AtomicU32 = AtomicU32::new(0);
static CROSS_REQ: AtomicU32 = AtomicU32::new(0);
static CROSS_CH: AtomicU32 = AtomicU32::new(u32::MAX);
static mut AP_IDT: [u128; 256] = [0; 256];
static mut AP_IST1: usize = 0;
static mut AP_RSP0: usize = 0;
pub fn online() -> bool {
    STATE.load(Acquire) == 1
}
pub fn supported() -> bool {
    let id = __cpuid(0x40000000);
    let info = __cpuid(1);
    id.ebx == u32::from_le_bytes(*b"TCGT")
        && id.ecx == u32::from_le_bytes(*b"CGTC")
        && id.edx == u32::from_le_bytes(*b"GTCG")
        && (info.ebx >> 16) & 255 == 2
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
    fn ap_fault();
}
pub unsafe fn prepare(page: usize, root: usize, pool: &mut Pool) {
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
unsafe fn apic(r: usize, v: u32) {
    write_volatile((0xfee00000 + r) as *mut u32, v)
}
unsafe fn send(v: u32) {
    for _ in 0..100000 {
        if read_volatile(0xfee00300 as *const u32) & 4096 == 0 {
            apic(0x310, 1 << 24);
            apic(0x300, v);
            return;
        }
        core::hint::spin_loop()
    }
}
pub unsafe fn start(page: usize) {
    if page == 0 {
        return;
    }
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
    if online() {
        unsafe { send(0x40f1) }
    }
}
unsafe extern "C" fn secondary() -> ! {
    crate::segments::install(1, AP_IST1, AP_RSP0);
    for i in 0..256 {
        let addr = match i {
            241 => ipi as *const (),
            255 => spurious as *const (),
            _ => ap_fault as *const (),
        } as u128;
        AP_IDT[i] = (addr & 65535) | (8 << 16) | (0x8e00 << 32) | ((addr & !65535) << 32);
    }
    let desc = [4095u64 | ((&raw const AP_IDT as u64) << 16), 0];
    asm!("lidt [{}]",in(reg)&desc);
    apic(0x80, 0);
    apic(0xf0, 0x1ff);
    if __cpuid(1).ebx >> 24 != 1 || STATE.compare_exchange(0, 1, AcqRel, Acquire).is_err() {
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
        } else if crate::sched::run_one_ap() {
            // Executed one ready AP-affine kernel thread; re-check queues immediately.
        } else {
            idle()
        }
    }
}
