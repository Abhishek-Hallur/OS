//! Private per-CPU long-mode segments. Each CPU gets its own GDT, TSS and
//! IST1 emergency stack so faults and ring-3 traps never share stack memory.
use crate::hal::log;
use core::arch::{asm, global_asm};

const BASE_GDT: [u64; 7] = [
    0,
    0x00af9a000000ffff,
    0x00cf92000000ffff,
    0,
    0,
    0x00cff2000000ffff,
    0x00affa000000ffff,
];
static mut GDT: [[u64; 7]; 2] = [BASE_GDT; 2];
static mut TSS: [[u8; 104]; 2] = [[0; 104]; 2];
static mut EMERGENCY: [usize; 2] = [0; 2];

const IA32_EFER: u32 = 0xC000_0080;
const IA32_STAR: u32 = 0xC000_0081;
const IA32_LSTAR: u32 = 0xC000_0082;
const IA32_FMASK: u32 = 0xC000_0084;
pub const IA32_FS_BASE: u32 = 0xC000_0100;
pub const IA32_GS_BASE: u32 = 0xC000_0101;
pub const IA32_KERNEL_GS_BASE: u32 = 0xC000_0102;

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

pub unsafe fn ranges() -> [(usize, usize); 4] {
    let e0 = EMERGENCY[0];
    let e1 = EMERGENCY[1];
    let t0 = (&raw const TSS[0]) as usize;
    let t1 = (&raw const TSS[1]) as usize;
    [
        (e0, if e0 != 0 { e0 + 16384 } else { 0 }),
        (e1, if e1 != 0 { e1 + 16384 } else { 0 }),
        (t0, t0 + 104),
        (t1, t1 + 104),
    ]
}

pub unsafe fn install(cpu: usize, stack: usize, rsp0: usize) {
    assert!(cpu < 2);
    EMERGENCY[cpu] = stack;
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
    if cpu == 0 {
        log("GDT\n")
    } else {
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
