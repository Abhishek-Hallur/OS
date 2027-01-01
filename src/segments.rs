//! Private per-CPU long-mode segments. Each CPU gets its own GDT, TSS and
//! IST1 emergency stack so faults and ring-3 traps never share stack memory.
use crate::hal::log;
use core::arch::{asm, global_asm, x86_64::__cpuid};

pub const MAX_CPUS: usize = 8;

const BASE_GDT: [u64; 7] = [
    0,
    0x00af9a000000ffff,
    0x00cf92000000ffff,
    0,
    0,
    0x00cff2000000ffff,
    0x00affa000000ffff,
];
static mut GDT: [[u64; 7]; MAX_CPUS] = [BASE_GDT; MAX_CPUS];
static mut TSS: [[u8; 104]; MAX_CPUS] = [[0; 104]; MAX_CPUS];
static mut EMERGENCY: [usize; MAX_CPUS] = [0; MAX_CPUS];
static mut HOME_RSP0: [usize; MAX_CPUS] = [0; MAX_CPUS];

#[no_mangle]
pub static mut APIC_TO_CPU: [u8; 256] = {
    let mut t = [0xffu8; 256];
    t[0] = 0;
    t
};
static mut CPU_TO_APIC: [u8; MAX_CPUS] = {
    let mut t = [0xffu8; MAX_CPUS];
    t[0] = 0;
    t
};

const IA32_EFER: u32 = 0xC000_0080;
const IA32_STAR: u32 = 0xC000_0081;
const IA32_LSTAR: u32 = 0xC000_0082;
const IA32_FMASK: u32 = 0xC000_0084;
pub const IA32_FS_BASE: u32 = 0xC000_0100;
pub const IA32_GS_BASE: u32 = 0xC000_0101;
pub const IA32_KERNEL_GS_BASE: u32 = 0xC000_0102;

pub unsafe fn register_apic(apic_id: u8, cpu: usize) {
    if cpu < MAX_CPUS {
        (&mut *(&raw mut APIC_TO_CPU))[apic_id as usize] = cpu as u8;
        (&mut *(&raw mut CPU_TO_APIC))[cpu] = apic_id;
    }
}

#[inline]
pub fn cpu_idx() -> usize {
    let apic_id = (__cpuid(1).ebx >> 24) as usize & 0xff;
    let idx = unsafe { (&*(&raw const APIC_TO_CPU))[apic_id] as usize };
    if idx < MAX_CPUS {
        idx
    } else {
        0
    }
}

#[inline]
pub fn cpu_to_apic(cpu: usize) -> Option<u8> {
    if cpu >= MAX_CPUS {
        return None;
    }
    let apic = unsafe { (&*(&raw const CPU_TO_APIC))[cpu] };
    (apic != 0xff).then_some(apic)
}

#[inline]
pub unsafe fn set_rsp0(cpu: usize, rsp0: usize) {
    if cpu < MAX_CPUS {
        let base = (&raw mut TSS[cpu]) as usize;
        ((base + 4) as *mut usize).write_unaligned(rsp0);
    }
}

#[inline]
pub fn home_rsp0(cpu: usize) -> usize {
    if cpu < MAX_CPUS {
        unsafe { (&*(&raw const HOME_RSP0))[cpu] }
    } else {
        0
    }
}

#[inline]
pub unsafe fn rdmsr(msr: u32) -> u64 {
    let lo: u32;
    let hi: u32;
    asm!("rdmsr", in("ecx") msr, out("eax") lo, out("edx") hi);
    ((hi as u64) << 32) | (lo as u64)
}

#[inline]
pub unsafe fn wrmsr(msr: u32, val: u64) {
    let lo = val as u32;
    let hi = (val >> 32) as u32;
    asm!("wrmsr", in("ecx") msr, in("eax") lo, in("edx") hi);
}

pub unsafe fn init_syscall_msrs() {
    let efer = rdmsr(IA32_EFER) | 1 | (1 << 11); // SCE | NXE
    wrmsr(IA32_EFER, efer);
    let star = (0x0020u64 << 48) | (0x0008u64 << 32);
    wrmsr(IA32_STAR, star);
    wrmsr(IA32_LSTAR, syscall_entry as *const () as usize as u64);
    wrmsr(IA32_FMASK, 0x4700);
    wrmsr(IA32_FS_BASE, 0);
    wrmsr(IA32_GS_BASE, 0);
    wrmsr(IA32_KERNEL_GS_BASE, 0);
}

pub unsafe fn ranges() -> [(usize, usize); MAX_CPUS * 2] {
    let mut out = [(0usize, 0usize); MAX_CPUS * 2];
    for c in 0..MAX_CPUS {
        let e = EMERGENCY[c];
        let t = (&raw const TSS[c]) as usize;
        out[c * 2] = (e, if e != 0 { e + 16384 } else { 0 });
        out[c * 2 + 1] = (t, t + 104);
    }
    out
}

pub unsafe fn install(cpu: usize, stack: usize, rsp0: usize) {
    assert!(cpu < MAX_CPUS);
    let apic_id = (__cpuid(1).ebx >> 24) as u8;
    register_apic(apic_id, cpu);
    EMERGENCY[cpu] = stack;
    HOME_RSP0[cpu] = rsp0;
    let base = (&raw mut TSS[cpu]) as u64;
    ((base + 4) as *mut usize).write_unaligned(rsp0);
    ((base + 36) as *mut usize).write_unaligned(stack + 16384);
    ((base + 102) as *mut u16).write_unaligned(104);
    GDT[cpu][3] = 103 | ((base & 0xffffff) << 16) | (0x89 << 40) | ((base & 0xff000000) << 32);
    GDT[cpu][4] = base >> 32;
    let desc = [55u64 | ((&raw const GDT[cpu] as u64) << 16), 0];
    asm!(
        "lgdt [{table}]","push 8","lea rax,[rip+2f]","push rax","retfq",
        "2:","mov ax,16","mov ss,ax","mov ds,ax","mov es,ax",
        "xor eax,eax","mov fs,ax","mov gs,ax","mov ax,24","ltr ax",
        table=in(reg)&desc,out("rax")_);
    init_syscall_msrs();
    wrmsr(
        IA32_KERNEL_GS_BASE,
        (&raw const crate::process::CPU_FRAMES[cpu]) as usize as u64,
    );
    if cpu == 0 {
        log("GDT\n")
    } else if cpu == 1 {
        log("AP1_TSS\n")
    }
}

global_asm!(
    ".global page_fault",
    "page_fault:",
    "test byte ptr [rsp+16],3",
    "jnz user_pf_abort",
    "cld",
    "mov rcx,rsp",
    "mov rdx,cr2",
    "and rsp,-16",
    "sub rsp,32",
    "call report_page_fault",
    "ud2"
);
extern "C" {
    pub fn page_fault();
    fn syscall_entry();
}
#[no_mangle]
unsafe extern "C" fn report_page_fault(frame: *const usize, address: usize) -> ! {
    let sp = frame as usize;
    if (sp >= EMERGENCY[0] && sp < EMERGENCY[0] + 16384)
        || (EMERGENCY[1] != 0 && sp >= EMERGENCY[1] && sp < EMERGENCY[1] + 16384)
    {
        log("IST1\n")
    }
    let detail = crate::fs::fmt(format_args!(
        "PAGE_FAULT address={:x} error={:x} rip={:x}\n",
        address,
        *frame,
        *frame.add(1)
    ));
    log(detail.str());
    loop {
        asm!("cli; hlt")
    }
}
