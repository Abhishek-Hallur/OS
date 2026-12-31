#![no_std]
#![no_main]
mod desk;
mod fs;
mod gfx;
mod hal;
mod input;
mod net;
mod task;
use core::arch::asm;
use hal::*;
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    log("PANIC\n");
    loop {
        unsafe { asm!("cli; hlt") }
    }
}

#[no_mangle]
unsafe extern "efiapi" fn efi_main(handle: usize, system: *const usize) -> usize {
    log("ENTRY\n");
    let mut screen = boot(handle, system);
    log("EXIT\n");
    init();
    log("PAGING\n");
    input::start();
    let mut io = input::Input::new();
    task::setup(screen.pool.alloc(16).unwrap(), 65536);
    net::test();
    net::REQUEST.store(1, core::sync::atomic::Ordering::Release);
    let canvas = &mut *(screen.pool.alloc(768).unwrap() as *mut gfx::Canvas);
    let mut ui = desk::Desk::new(screen.ram);
    let mut dirty = true;
    let mut first = true;
    let mut timer = false;
    loop {
        let (x, y) = (io.x, io.y);
        for _ in 0..96 {
            let down = io.down;
            let Some(c) = io.poll() else { break };
            if c != 0 {
                ui.key(c);
                dirty = true
            }
            if !down && io.down {
                ui.click(io.x, io.y);
                dirty = true
            }
            if !io.down {
                ui.drag = None
            }
        }
        if let Some((a, b)) = ui.drag {
            if (x, y) != (io.x, io.y) {
                ui.move_to(io.x - a, io.y - b);
                dirty = true
            }
        }
        dirty |= ui.step();
        if dirty {
            ui.draw(canvas);
            canvas.show(&mut screen, 0, 0, 1024, 768);
            if first {
                log("FRAME\n");
                first = false
            }
        } else if (x, y) != (io.x, io.y) {
            canvas.show(&mut screen, x, y, 12, 21)
        }
        if dirty || (x, y) != (io.x, io.y) {
            gfx::pointer(&mut screen, io.x, io.y)
        }
        dirty = false;
        idle();
        if ticks() >= 20 && !timer {
            timer = true;
            log("TIMER\n")
        }
    }
}
