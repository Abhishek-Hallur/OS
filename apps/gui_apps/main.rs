#![no_std]
#![no_main]

#[path = "../abi.rs"]
mod abi;
#[path = "../services.rs"]
mod services;

mod apps;
mod gfx;
mod proto;

use core::mem::size_of;
use gfx::Surface;
use proto::*;

const SURFACE_VA: usize = 0x1_0020_0000;
const ATLAS_VA: usize = 0x1_00A0_0000;
const ATLAS_BYTES: usize = 128 * 4096;

#[no_mangle]
pub extern "C" fn app_entry() -> ! {
    // Argument page layout (read-only at 0x100100000):
    // [0..4]: arg_len = 8
    // [4..8]: ipc_handle (u32 LE)
    // [8..12]: surface_id (u32 LE)
    let arg = abi::input();
    if arg.len() < 8 {
        abi::exit(2);
    }
    let ipc_h = u32::from_le_bytes([arg[0], arg[1], arg[2], arg[3]]) as usize;
    let sid = u32::from_le_bytes([arg[4], arg[5], arg[6], arg[7]]);

    let snap_bytes_len = size_of::<GuiSnapshot>();
    let heap_pages = snap_bytes_len.div_ceil(4096);
    let heap_addr = unsafe { services::call(6, 0, heap_pages, 2) };
    if heap_addr < 0 {
        abi::exit(3);
    }
    let snap_buf = unsafe { core::slice::from_raw_parts_mut(heap_addr as *mut u8, snap_bytes_len) };

    let mut off = 0usize;
    while off < snap_bytes_len {
        let want = (snap_bytes_len - off).min(4096);
        let Ok(n) = services::read_at(off, &mut snap_buf[off..off + want]) else {
            abi::exit(4);
        };
        if n == 0 {
            break;
        }
        off += n;
    }
    let _ = services::close();
    if off < snap_bytes_len {
        abi::exit(5);
    }

    let snap = unsafe { &*(heap_addr as *const GuiSnapshot) };
    if snap.magic != DISP_MAGIC || snap.version != DISP_VERSION {
        abi::exit(6);
    }

    match snap.event_kind {
        EVENT_FAULT_PROBE => {
            // Emit an intent first so kernel verifies all pending intents from a faulting invocation are discarded.
            let _ = send_intent(ipc_h, sid, INTENT_DESK_CLOSE_SELF, 0, 0, &[]);
            unsafe {
                let p = 0x10usize as *const u8;
                let _ = core::ptr::read_volatile(p);
            }
            abi::exit(7);
        }
        EVENT_PAINT => {
            let sw = snap.surf_w.max(0) as usize;
            let sh = snap.surf_h.max(0) as usize;
            let px_count = sw.saturating_mul(sh);
            if sw == 0 || sh == 0 || px_count > (8 * 1024 * 1024 / 4) {
                abi::exit(8);
            }
            if !send_create_surface(ipc_h, sid, sw as u16, sh as u16) {
                abi::exit(9);
            }
            let pixels = unsafe { core::slice::from_raw_parts_mut(SURFACE_VA as *mut u32, px_count) };
            let bg = apps::client_bg(snap.app_id, snap.theme);
            pixels.fill(bg);
            let atlas = unsafe { core::slice::from_raw_parts(ATLAS_VA as *const u8, ATLAS_BYTES) };
            let mut surf = Surface {
                pixels,
                w: sw,
                h: sh,
                scale_pct: snap.scale_pct.max(100) as usize,
                atlas,
            };
            apps::paint_app(snap, &mut surf);
            if !send_commit_damage(ipc_h, sid, 0, 0, sw as u16, sh as u16) {
                abi::exit(10);
            }
        }
        EVENT_KEY => {
            apps::handle_key(snap, sid, snap.event_a as u8, ipc_h);
        }
        EVENT_CLICK => {
            apps::handle_click(snap, sid, snap.event_a, snap.event_b, ipc_h);
        }
        _ => {
            abi::exit(11);
        }
    }

    abi::exit(0);
}
