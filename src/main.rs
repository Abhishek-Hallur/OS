#![no_std]
#![no_main]
mod hal;
use core::arch::asm;
use hal::*;
#[panic_handler]
fn panic(_: &core::panic::PanicInfo)->! { log("PANIC\n"); loop {unsafe{asm!("cli; hlt")}} }
#[no_mangle]
unsafe extern "efiapi" fn efi_main(handle:usize,system:*const usize)->usize{
    log("ENTRY\n");
    let screen=boot(handle,system);
    log("EXIT\n");
    init();
    log("PAGING\n");
    for p in screen.fb.iter_mut(){*p=0x183765}
    log("FRAME\n");
    loop{idle();if ticks()==20 {log("TIMER\n")}}
}
