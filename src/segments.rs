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
