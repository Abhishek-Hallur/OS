#![no_std]
#![no_main]
mod alloc;
mod block;
mod codec;
mod crypto;
mod desk;
mod display_proto;
mod elf;
mod fat;
mod fs;
mod gfx;
mod hal;
mod input;
mod ipc;
mod linux;
mod media;
mod net;
#[path = "../apps/gui_sdk/palette.rs"]
mod palette;
mod process;
mod sched;
mod segments;
mod services;
mod smp;
mod storage;
mod task;
mod virtio_net;
mod vm;
mod vmm;
use core::arch::asm;
use hal::*;
#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    #[cfg(user_probe)]
    {
        use core::fmt::Write;
        let mut msg = fs::Text::<160>::empty();
        let _ = write!(msg, "PANIC {}", _info);
        log(msg.str());
        log("\n");
    }
    #[cfg(not(user_probe))]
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
    let guard = screen.pool.alloc(82).unwrap();
    init(&mut screen.pool, guard, screen.trampoline);
    log("PAGING\n");
    #[cfg(fault_probe)]
    asm!("xor rax,rax","mov rax,[rax]",out("rax")_);
    // Reserve the native kernel stack, including the Win64 home area.
    let state = screen.pool.alloc(1).unwrap() as *mut Screen;
    state.write(screen);
    asm!("mov rsp, {end}","sub rsp,32","call {entry}","ud2",
        end=in(reg)guard+82*4096,entry=sym desktop,in("rcx")state,in("rdx")guard,options(noreturn))
}
unsafe extern "C" fn desktop(state: *mut Screen, guard: usize) -> ! {
    let mut screen = state.read();
    log("KSTACK\n");
    input::start();
    let w = screen.width;
    let h = screen.height;
    let mut io = input::Input::new(w as i32, h as i32);
    task::setup(guard + 4096, 65536);
    sched::init(&mut screen.pool);
    vmm::init(&mut screen.pool, screen.ram);
    alloc::init(&mut screen.pool, screen.ram);
    gfx::init_glyph_atlas(&mut screen.pool);
    process::init_surface_pool(&mut screen.pool, screen.ram);
    elf::register_kernel_range(guard, 82 * 4096);
    if screen.trampoline != 0 {
        elf::register_kernel_range(screen.trampoline, 4096);
    }
    process::init(&mut screen.pool);
    #[cfg(user_probe)]
    {
        codec::tests();
        storage::tests();
        fs::command_tests();
        ipc::tests();
        sched::tests();
        vmm::tests();
        elf::tests();
        linux::tests();
        display_proto::tests();
        gfx::tests();
        fat::tests();
        crypto::tests();
        net::smoltcp_tests();
        process::probe();
        assert!(process::run(0, "(12+4)*3").str() == "48");
        assert!(process::run(0, "8/0").str().starts_with("Invalid"));
        assert!(process::run(1, "one two three").str() == "3");
        let mut line = [b'x'; 1024];
        line[129] = 32;
        line[511] = 32;
        assert!(process::run(1, core::str::from_utf8(&line).unwrap()).str() == "3");
        assert!(media::Bitmaps::parse("P1 200 2 10").is_none());
        assert!(media::Bitmaps::parse("P1 2 2 01").is_none());
        assert!(media::Bitmaps::parse("P1 2 2 0101 P1 1 1 1").is_none());
        assert!(
            media::Bitmaps::parse("P1 2 2 0101 P1 2 2 1010")
                .unwrap()
                .frames()
                == 2
        );
        log("USER_OK\n");
    }
    net::init(&mut screen.pool);
    net::test();
    smp::start(screen.trampoline);
    net::submit();
    #[cfg(user_probe)]
    {
        if smp::online() {
            process::probe_smp();
        } else {
            while net::DONE.load(core::sync::atomic::Ordering::Acquire)
                < net::REQUEST.load(core::sync::atomic::Ordering::Acquire)
            {
                idle();
            }
        }
        crate::linux::probe_posix();
    }
    let canvas_pages = (w * h * 4).div_ceil(4096);
    let canvas_ptr = screen.pool.alloc(canvas_pages).unwrap() as *mut u32;
    let pixels = core::slice::from_raw_parts_mut(canvas_ptr, w * h);
    let mut canvas = gfx::Canvas::new(pixels, w, h);
    let store = storage::Storage::new(&mut screen.pool);
    let mut ui = desk::Desk::new(screen.ram, store, w as i32, h as i32);
    ui.set_modes(&screen.modes[..screen.mode_count]);
    let mut presented_scale = 0;
    let mut dirty = true;
    let mut second = 0;
    let mut first = true;
    let mut timer = false;
    let mut prev_scale = if ui.large() { 2 } else { 1 };
    loop {
        let mut key = false;
        let (x, y) = (io.x, io.y);
        for _ in 0..96 {
            let down = io.down;
            let Some(c) = io.poll() else { break };
            if c != 0 {
                key = true;
                ui.key(c);
                dirty = true;
            }
            if !down && io.down {
                ui.click(io.x, io.y);
                dirty = true;
            } else if down && !io.down {
                if (x, y) != (io.x, io.y) && ui.pointer_move(io.x, io.y) {
                    dirty = true;
                }
                if ui.pointer_up(io.x, io.y) {
                    dirty = true;
                }
            }
        }
        if io.down && (x, y) != (io.x, io.y) {
            if ui.pointer_move(io.x, io.y) {
                dirty = true;
            }
        }
        if dirty {
            ui.save();
        }
        dirty |= ui.hover(io.x, io.y);
        dirty |= ui.step();
        let now = ticks() / 100;
        let clock = second != now;
        second = now;
        let scale = if ui.large() { 2 } else { 1 };
        let moved = (x, y) != (io.x, io.y);
        let resized = scale != prev_scale;
        if dirty {
            if moved || resized {
                ui.damage
                    .add(x, y, 24 * prev_scale as i32, 42 * prev_scale as i32);
            }
            if clock {
                ui.clock(&mut canvas);
                let (cx, cy, cw, ch) = ui.clock_rect();
                ui.damage.add(cx, cy, cw, ch);
            }
            ui.draw_damaged(&mut canvas);
            ui.flush_damage(&canvas, &mut screen);
            // Report the canvas actually copied to the screen, not a requested setting.
            if canvas.scale_pct != presented_scale {
                presented_scale = canvas.scale_pct;
                log("UI_SCALE ");
                hal::log_usize(presented_scale);
                log("\n");
            }
            if first {
                log("FRAME\n");
                first = false
            }
        } else {
            if clock {
                ui.clock(&mut canvas);
                let (cx, cy, cw, ch) = ui.clock_rect();
                canvas.show(&mut screen, cx, cy, cw, ch)
            }
            if moved || resized {
                canvas.show(&mut screen, x, y, 24 * prev_scale as i32, 42 * prev_scale as i32)
            }
        }
        if clock || dirty || moved || resized {
            gfx::pointer(&mut screen, io.x, io.y, scale == 2)
        }
        prev_scale = scale;
        if key {
            log("PRESENT\n")
        }
        dirty = ui.take_redraw_pending();
        idle();
        if ticks() >= 20 && !timer {
            timer = true;
            log("TIMER\n")
        }
    }
}
