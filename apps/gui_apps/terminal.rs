#![no_std]
#![no_main]

#[path = "../gui_sdk/mod.rs"]
mod sdk;

use sdk::gfx::{atlas_text_width, fmt, theme_accent, Surface, TITLE_H, WHITE};
use sdk::proto::*;
use sdk::{run_app, GuiApp};

#[derive(Default)]
struct TerminalApp;

impl TerminalApp {
    fn toolbar_rects(w: i32, sc: i32) -> [(i32, i32, i32, &'static str); 3] {
        let s = |v: i32| (v * sc + 50) / 100;
        let bw = s(52);
        let gap = s(6);
        let labels = ["Copy", "Paste", "Clear"];
        let total = 3 * bw + 2 * gap;
        let mut x0 = (w - total - 18).max(160);
        let mut out = [(0, 0, 0, ""); 3];
        for i in 0..3 {
            out[i] = (x0, bw, s(24), labels[i]);
            x0 += bw + gap;
        }
        out
    }
}

impl GuiApp for TerminalApp {
    const APP_ID: u8 = 2;

    fn paint(&mut self, snap: &GuiSnapshot, g: &mut Surface) {
        let accent = theme_accent(snap.theme, true);
        let (c, sub) = (0xf2f5fc, 0x9ba9c6);
        let soft = 0x222c47;
        let w = snap.win_w;
        let win_h = snap.win_h;
        let sc = g.scale_pct as i32;
        let s = |v: i32| (v * sc + 50) / 100;
        let a = 24;
        let b = 14;
        let row0 = s(52);
        let foot_y = (win_h - TITLE_H) - s(38);
        let text_s = snap.output_str();

        g.text(a, b, "Luma shell", 1, accent);
        let btns = Self::toolbar_rects(w, sc);
        let title_end = a + g.text_width("Luma shell", 1) + 12;
        for (bx, bw, bh, lbl) in btns {
            if bx >= title_end {
                g.button(bx, b - 4, bw, bh, 7, lbl, soft, 256, c, sub, 36);
            }
        }

        let mut u = a;
        let mut v = row0;
        let line_h = s(21);
        let bottom_limit = foot_y - s(26);
        for (j, ch) in text_s.bytes().enumerate() {
            if u > w - 44 {
                u = a;
                v += line_h;
            }
            if v > bottom_limit {
                break;
            }
            if ch == 10 {
                u = a;
                v += line_h;
            } else {
                u = g.text(u, v, &text_s[j..j + 1], 0, c);
            }
        }

        g.divider(18, foot_y - 10, w - 36, sub, 40);
        let run_w = s(54);
        let box_w = (w - 36 - run_w - 8).max(80);
        g.card(18, foot_y - 4, box_w, 30, 8, 0x1a2238, 256, accent, 55);
        let line = fmt::<96>(format_args!("> {}_", snap.cmd_str()));
        g.text(a + 4, foot_y + 1, g.fit(line.str(), box_w - 16), 0, 0x6ee7c0);
        g.button(
            18 + box_w + 8,
            foot_y - 4,
            run_w,
            30,
            8,
            "Run",
            accent,
            245,
            WHITE,
            sub,
            36,
        );
    }

    fn on_key(&mut self, snap: &GuiSnapshot, sid: u32, code: u8, _mods: u8, ipc_h: usize) {
        if code == 3 {
            // Ctrl+C copies command if non-empty, else output
            let src = if snap.cmd_len > 0 {
                snap.cmd_str().as_bytes()
            } else {
                snap.output_str().as_bytes()
            };
            write_clipboard(ipc_h, sid, snap, src);
            return;
        }
        if code == 24 {
            // Ctrl+X cuts command to clipboard
            if snap.cmd_len > 0 && write_clipboard(ipc_h, sid, snap, snap.cmd_str().as_bytes()) {
                send_intent(ipc_h, sid, INTENT_TERMINAL_CMD_EDIT, 0, 0, &[]);
            }
            return;
        }
        if code == 22 {
            // Ctrl+V pastes clipboard into command line
            send_clipboard_get(ipc_h, sid, 1, snap.clip_seq);
            let clip = read_clipboard(snap);
            let n = (snap.cmd_len as usize).min(64);
            let mut buf = [0u8; 64];
            buf[..n].copy_from_slice(&snap.cmd[..n]);
            let mut cur = n;
            for &b in clip {
                if cur >= 64 || b == 10 || b == 13 {
                    break;
                }
                if (32..127).contains(&b) {
                    buf[cur] = b;
                    cur += 1;
                }
            }
            send_intent(ipc_h, sid, INTENT_TERMINAL_CMD_EDIT, 0, 0, &buf[..cur]);
            return;
        }
        if code == 13 {
            send_intent(
                ipc_h,
                sid,
                INTENT_TERMINAL_EXEC,
                1,
                0,
                snap.cmd_str().as_bytes(),
            );
        } else if code == 8 {
            let n = (snap.cmd_len as usize).min(64);
            if n > 0 {
                send_intent(
                    ipc_h,
                    sid,
                    INTENT_TERMINAL_CMD_EDIT,
                    0,
                    0,
                    &snap.cmd[..n - 1],
                );
            }
        } else if (32..127).contains(&code) {
            let n = (snap.cmd_len as usize).min(64);
            if n < 64 {
                let mut buf = [0u8; 64];
                buf[..n].copy_from_slice(&snap.cmd[..n]);
                buf[n] = code;
                send_intent(ipc_h, sid, INTENT_TERMINAL_CMD_EDIT, 0, 0, &buf[..n + 1]);
            }
        }
    }

    fn on_click(&mut self, snap: &GuiSnapshot, sid: u32, a: i32, b: i32, ipc_h: usize) {
        let cy = b - TITLE_H;
        let sc = snap.scale_pct.max(100) as i32;
        let s = |v: i32| (v * sc + 50) / 100;
        let foot_y = (snap.win_h - TITLE_H) - s(38);
        if (10..10 + s(24)).contains(&cy) {
            let btns = Self::toolbar_rects(snap.win_w, sc);
            let title_end = 24 + atlas_text_width("Luma shell", 1) + 12;
            for (idx, (bx, bw, _, _)) in btns.iter().enumerate() {
                if *bx >= title_end && a >= *bx && a < *bx + *bw {
                    match idx {
                        0 => {
                            let src = if snap.cmd_len > 0 {
                                snap.cmd_str().as_bytes()
                            } else {
                                snap.output_str().as_bytes()
                            };
                            write_clipboard(ipc_h, sid, snap, src);
                        }
                        1 => self.on_key(snap, sid, 22, 0, ipc_h),
                        _ => {
                            send_intent(ipc_h, sid, INTENT_TERMINAL_EXEC, 1, 0, b"clear");
                        }
                    }
                    return;
                }
            }
        }
        let run_w = s(54);
        let box_w = (snap.win_w - 36 - run_w - 8).max(80);
        let run_x = 18 + box_w + 8;
        if (foot_y - 4..foot_y + 26).contains(&cy) && (run_x..run_x + run_w).contains(&a) {
            send_intent(
                ipc_h,
                sid,
                INTENT_TERMINAL_EXEC,
                1,
                0,
                snap.cmd_str().as_bytes(),
            );
        }
    }

    fn on_dnd(
        &mut self,
        snap: &GuiSnapshot,
        sid: u32,
        _kind: u8,
        _src_app: u8,
        _x: i16,
        _y: i16,
        data: &[u8],
        ipc_h: usize,
    ) {
        if data.is_empty() {
            return;
        }
        let n = (snap.cmd_len as usize).min(64);
        let mut buf = [0u8; 64];
        buf[..n].copy_from_slice(&snap.cmd[..n]);
        let mut cur = n;
        if cur > 0 && cur < 64 && buf[cur - 1] != b' ' {
            buf[cur] = b' ';
            cur += 1;
        }
        for &b in data {
            if cur >= 64 {
                break;
            }
            if (32..127).contains(&b) {
                buf[cur] = b;
                cur += 1;
            }
        }
        send_intent(ipc_h, sid, INTENT_TERMINAL_CMD_EDIT, 0, 0, &buf[..cur]);
        send_intent(ipc_h, sid, INTENT_DND_OPEN_FILE, 0, 0, data);
    }
}

#[no_mangle]
pub extern "C" fn app_entry() -> ! {
    let mut app = TerminalApp;
    run_app(&mut app)
}
