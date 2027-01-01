//! Preemptive interrupt context switch across CPUs.
//! Interrupt frame is 5 qwords, then 15 general registers plus FXSAVE.
//! x86-64 aligns RSP on interrupt, so the 20 stacked words preserve FXSAVE alignment.
use crate::{hal::TICKS, net};
use core::{
    arch::{asm, global_asm},
    sync::atomic::Ordering::*,
};
extern "C" {
    pub fn ap_tick();
    pub fn yield_worker();
}
static mut SP: [usize; 2] = [0; 2];
static mut ACTIVE: usize = 0;
#[no_mangle]
unsafe extern "C" fn schedule(sp: usize, irq: usize) -> usize {
    let cpu = crate::segments::cpu_idx();
    if irq != 0 && cpu == 0 {
        TICKS.fetch_add(1, Relaxed);
        if crate::smp::online() {
            crate::smp::send_tick_ipi();
        }
    }
    if cpu == 0 {
        if ACTIVE == 1 {
            SP[1] = sp;
            ACTIVE = 0;
            return SP[0];
        }
        if !crate::smp::online() && net::DONE.load(Acquire) < net::REQUEST.load(Acquire) {
            SP[0] = sp;
            ACTIVE = 1;
            return SP[1];
        }
    }
    if let Some(next) = crate::sched::preempt(cpu, sp, irq != 0) {
        return next;
    }
    sp
}
pub unsafe fn setup(stack: usize, bytes: usize) {
    let end = stack + bytes - 40; // ABI home space plus sentinel return address
    let frame = (end - 48) as *mut usize;
    let cs: u16;
    let ss: u16;
    asm!("mov {0:x},cs","mov {1:x},ss",out(reg)cs,out(reg)ss);
    frame.write(net::worker as *const () as usize);
    frame.add(1).write(cs as usize);
    frame.add(2).write(0x202);
    frame.add(3).write(end);
    frame.add(4).write(ss as usize);
    SP[1] = frame as usize - 632;
    asm!("fxsave64 [{}]",in(reg)SP[1]);
}
global_asm!(
    ".global tick",
    "tick:",
    "push rax",
    "mov al,32",
    "out 32,al",
    "test byte ptr [rsp+16],3",
    "jz 2f",
    "push rbx",
    "push rcx",
    "push rdx",
    "mov eax,1",
    "cpuid",
    "shr ebx,24",
    "and ebx,0xff",
    "lea rcx,[rip+APIC_TO_CPU]",
    "movzx ebx,byte ptr [rcx+rbx]",
    "cmp ebx,8",
    "jb 10f",
    "xor ebx,ebx",
    "10:",
    "shl rbx,6",
    "lea rcx,[rip+CPU_FRAMES]",
    "add rcx,rbx",
    "dec dword ptr [rcx+8]",
    "pop rdx",
    "pop rcx",
    "pop rbx",
    "jz user_timeout_abort",
    "2:",
    "mov eax,1",
    "jmp dispatch",
    ".global ap_tick",
    "ap_tick:",
    "push rax",
    "mov eax,0xfee000b0",
    "mov dword ptr [rax],0",
    "test byte ptr [rsp+16],3",
    "jz 3f",
    "push rbx",
    "push rcx",
    "push rdx",
    "mov eax,1",
    "cpuid",
    "shr ebx,24",
    "and ebx,0xff",
    "lea rcx,[rip+APIC_TO_CPU]",
    "movzx ebx,byte ptr [rcx+rbx]",
    "cmp ebx,8",
    "jb 11f",
    "xor ebx,ebx",
    "11:",
    "shl rbx,6",
    "lea rcx,[rip+CPU_FRAMES]",
    "add rcx,rbx",
    "dec dword ptr [rcx+8]",
    "pop rdx",
    "pop rcx",
    "pop rbx",
    "jz user_timeout_abort",
    "3:",
    "mov eax,1",
    "jmp dispatch",
    ".global yield_worker",
    "yield_worker:",
    "push rax",
    "xor eax,eax",
    "dispatch:",
    "push rbx",
    "push rcx",
    "push rdx",
    "push rsi",
    "push rdi",
    "push rbp",
    "push r8",
    "push r9",
    "push r10",
    "push r11",
    "push r12",
    "push r13",
    "push r14",
    "push r15",
    "sub rsp,512",
    "fxsave64 [rsp]",
    "mov rcx,rsp",
    "mov rdx,rax",
    "sub rsp,32",
    "cld",
    "call schedule",
    ".global restore_and_iretq",
    "restore_and_iretq:",
    "mov rsp,rax",
    "fxrstor64 [rsp]",
    "add rsp,512",
    "pop r15",
    "pop r14",
    "pop r13",
    "pop r12",
    "pop r11",
    "pop r10",
    "pop r9",
    "pop r8",
    "pop rbp",
    "pop rdi",
    "pop rsi",
    "pop rdx",
    "pop rcx",
    "pop rbx",
    "pop rax",
    "iretq"
);
