#![allow(dead_code)]

#[path = "../abi.rs"]
pub mod abi;
#[path = "../services.rs"]
pub mod services;

pub mod gfx;
pub mod proto;
pub mod toolbar;
pub mod file_kind;
pub mod palette;

use core::mem::size_of;
use gfx::{ATLAS_BYTES, ATLAS_VA, Surface};
use proto::*;

const SURFACE_VA: usize = 0x1_0020_0000;

pub trait GuiApp {
    const APP_ID: u8;
    fn paint(&mut self, snap: &GuiSnapshot, surf: &mut Surface);
    fn on_key(&mut self, snap: &GuiSnapshot, sid: u32, code: u8, mods: u8, ipc_h: usize);
    fn on_click(&mut self, snap: &GuiSnapshot, sid: u32, x: i32, y: i32, ipc_h: usize);
    fn on_dnd(
        &mut self,
        _snap: &GuiSnapshot,
        _sid: u32,
        _kind: u8,
        _src_app: u8,
        _x: i16,
        _y: i16,
        _data: &[u8],
        _ipc_h: usize,
    ) {
    }
    fn on_win_geom(
        &mut self,
        _snap: &GuiSnapshot,
        _sid: u32,
        _x: i16,
        _y: i16,
        _w: u16,
        _h: u16,
        _flags: u8,
        _ipc_h: usize,
    ) {
    }
}

pub fn run_app<A: GuiApp>(app: &mut A) -> ! {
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
    if snap.magic != DISP_MAGIC || (snap.version != DISP_VERSION && snap.version != 1) {
        abi::exit(6);
    }

    let mut dnd_handled = false;
    match snap.event_kind {
        EVENT_FAULT_PROBE => {
            let _ = send_intent(ipc_h, sid, INTENT_DESK_CLOSE_SELF, 0, 0, &[]);
            unsafe {
                let p = 0x10usize as *const u8;
                let _ = core::ptr::read_volatile(p);
            }
            abi::exit(7);
        }
        EVENT_PAINT | EVENT_WIN_GEOM => {
            paint_surface(app, snap, sid, ipc_h);
        }
        EVENT_KEY => {
            app.on_key(snap, sid, snap.event_a as u8, snap.event_b as u8, ipc_h);
        }
        EVENT_CLICK => {
            app.on_click(snap, sid, snap.event_a, snap.event_b, ipc_h);
        }
        EVENT_DND => {
            dnd_handled = true;
            app.on_dnd(
                snap,
                sid,
                snap.dnd_kind,
                snap.dnd_src,
                snap.event_a as i16,
                snap.event_b as i16,
                snap.dnd_slice(),
                ipc_h,
            );
        }
        _ => {
            abi::exit(11);
        }
    }

    // Drain any queued display_proto v2 messages in our IPC event loop.
    let mut wire = [0u8; MAX_WIRE];
    while let Ok((len, _)) = services::ipc_recv(ipc_h, &mut wire, 0) {
        if let Some(msg) = decode_msg(&wire[..len]) {
            match msg {
                WireMsg::InputKey { code, mods } => app.on_key(snap, sid, code, mods, ipc_h),
                WireMsg::InputPointer { x, y, .. } => {
                    app.on_click(snap, sid, x as i32, y as i32, ipc_h)
                }
                WireMsg::WinGeom { x, y, w, h, flags } => {
                    app.on_win_geom(snap, sid, x, y, w, h, flags, ipc_h)
                }
                WireMsg::DndEvent {
                    kind,
                    src_app,
                    x,
                    y,
                    len,
                    data,
                    ..
                } => {
                    if !dnd_handled {
                        dnd_handled = true;
                        app.on_dnd(
                            snap,
                            sid,
                            kind,
                            src_app,
                            x,
                            y,
                            &data[..(len as usize).min(96)],
                            ipc_h,
                        );
                    }
                }
                WireMsg::ClipboardGet { .. } => {}
                WireMsg::CloseSurface => break,
            }
        }
    }

    abi::exit(0);
}

fn paint_surface<A: GuiApp>(app: &mut A, snap: &GuiSnapshot, sid: u32, ipc_h: usize) {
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
    let bg = gfx::client_bg(A::APP_ID, snap.theme);
    pixels.fill(bg);
    let atlas = unsafe { core::slice::from_raw_parts(ATLAS_VA as *const u8, ATLAS_BYTES) };
    let mut surf = Surface {
        pixels,
        w: sw,
        h: sh,
        scale_pct: snap.scale_pct.max(100) as usize,
        atlas,
    };
    app.paint(snap, &mut surf);
    if !send_commit_damage(ipc_h, sid, 0, 0, sw as u16, sh as u16) {
        abi::exit(10);
    }
}
