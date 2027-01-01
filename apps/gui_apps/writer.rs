#![no_std]
#![no_main]

#[path = "../gui_sdk/mod.rs"]
mod sdk;

use sdk::gfx::{atlas_text_width, fmt, theme_accent, Surface, TITLE_H, WHITE};
use sdk::proto::*;
use sdk::{run_app, GuiApp};

#[derive(Default)]
struct WriterApp;

impl WriterApp {
    fn toolbar_rects(w: i32, sc: i32) -> [(i32, i32, i32, &'static str); 5] {
        let s = |v: i32| (v * sc + 50) / 100;
        let bw = s(48);
        let gap = s(5);
        let labels = ["Undo", "Redo", "Copy", "Paste", "Save"];
        let total = 5 * bw + 4 * gap;
        let mut x0 = (w - total - 18).max(160);
        let mut out = [(0, 0, 0, ""); 5];
        for i in 0..5 {
            out[i] = (x0, bw, s(24), labels[i]);
            x0 += bw + gap;
        }
        out
    }
}

impl GuiApp for WriterApp {
    const APP_ID: u8 = 1;

    fn paint(&mut self, snap: &GuiSnapshot, g: &mut Surface) {
        let dark = snap.theme == 1;
        let accent = theme_accent(snap.theme, dark);
        let (c, sub) = if dark {
            (0xf2f5fc, 0x9ba9c6)
        } else {
            (0x172038, 0x5b6a88)
        };
        let soft = if dark { 0x222c47 } else { 0xe9eef9 };
        let w = snap.win_w;
        let win_h = snap.win_h;
        let sc = g.scale_pct as i32;
        let s = |v: i32| (v * sc + 50) / 100;
        let a = 24;
        let b = 14;
        let row0 = s(52);
        let foot_y = (win_h - TITLE_H) - s(38);

        let f = &snap.files[(snap.doc as usize).min(7)];
        let text_s = f.data_str();
        let pos = snap.cursor as usize;
        g.text(a, b, f.name_str(), 1, accent);

        // Compact clickable toolbar on the right of the header strip (keeps (24, 52) text origin untouched!)
        if w >= 360 {
            let btns = Self::toolbar_rects(w, sc);
            let title_end = a + g.text_width(f.name_str(), 1) + 12;
            for (bx, bw, bh, lbl) in btns {
                if bx >= title_end {
                    let is_save = lbl == "Save" && snap.dirty_doc != 0;
                    g.button(
                        bx,
                        b - 4,
                        bw,
                        bh,
                        7,
                        lbl,
                        if is_save { accent } else { soft },
                        256,
                        if is_save { WHITE } else { c },
                        sub,
                        32,
                    );
                }
            }
        }

        let mut u = a;
        let mut v = row0;
        let line_h = s(21);
        let bottom_limit = foot_y - s(26);
        let max_lines = ((bottom_limit - row0) / line_h).max(1);
        {
            let mut col = a;
            let mut lines = 0;
            for ch in text_s.bytes().take(pos).chain([0]) {
                if col > w - 44 {
                    col = a;
                    lines += 1;
                }
                if ch == 10 {
                    col = a;
                    lines += 1;
                } else if ch != 0 {
                    col += g.glyph_entry(0, ch).advance as i32;
                }
            }
            v -= (lines - (max_lines - 1)).max(0) * line_h;
        }
        let sel_all = snap.writer_sel_all != 0;
        for (j, ch) in text_s.bytes().chain([0]).enumerate() {
            if u > w - 44 {
                u = a;
                v += line_h;
            }
            if v > bottom_limit {
                break;
            }
            if v < row0 {
                if ch == 10 {
                    u = a;
                    v += line_h;
                } else if ch != 0 {
                    u += g.glyph_entry(0, ch).advance as i32;
                }
                continue;
            }
            if j == pos {
                g.rect(u, v, 2, s(19), 1, accent, 256);
            }
            if ch == 10 {
                u = a;
                v += line_h;
            } else if ch != 0 {
                let adv = g.glyph_entry(0, ch).advance as i32;
                if sel_all {
                    g.rect(u, v, adv.max(2), s(19), 2, accent, 68);
                }
                u = g.text(u, v, &text_s[j..j + 1], 0, c);
            }
        }
        g.divider(18, foot_y - 10, w - 36, sub, 40);
        let state = if snap.dirty_doc != 0 { "Unsaved" } else { "Saved" };
        let full = fmt::<96>(format_args!(
            "{}  /  {}  /  {}/2048 B  /  cur {}  /  Ctrl+Z/Y/S",
            state,
            snap.store_status_str(),
            text_s.len(),
            pos
        ));
        let max_w = (w - 48).max(80);
        let foot_s = if g.text_width(full.str(), 0) <= max_w {
            full
        } else {
            let mid = fmt::<96>(format_args!(
                "{}  /  {}/2048 B  /  cur {}  /  ^Z/^Y/^S",
                state,
                text_s.len(),
                pos
            ));
            if g.text_width(mid.str(), 0) <= max_w {
                mid
            } else {
                fmt::<96>(format_args!("{}  /  {}/2048 B", state, text_s.len()))
            }
        };
        g.text(
            a,
            foot_y + 2,
            foot_s.str(),
            0,
            if snap.dirty_doc != 0 { accent } else { sub },
        );
    }

    fn on_key(&mut self, snap: &GuiSnapshot, sid: u32, code: u8, _mods: u8, ipc_h: usize) {
        let f = &snap.files[(snap.doc as usize).min(7)];
        let p = snap.cursor as usize;
        match code {
            1 => {
                // Ctrl+A select all
                send_intent(ipc_h, sid, INTENT_WRITER_SELECT_ALL, 1, 0, &[]);
            }
            3 => {
                // Ctrl+C copy doc to system clipboard
                let data = f.data_str().as_bytes();
                write_clipboard(ipc_h, sid, snap, data);
            }
            24 => {
                // Ctrl+X cut doc to system clipboard
                let data = f.data_str().as_bytes();
                if !data.is_empty() && write_clipboard(ipc_h, sid, snap, data) {
                    send_intent(ipc_h, sid, INTENT_WRITER_CUT, 0, 0, &[]);
                }
            }
            22 => {
                // Ctrl+V paste from system clipboard
                send_clipboard_get(ipc_h, sid, 1, snap.clip_seq);
                send_intent(ipc_h, sid, INTENT_WRITER_PASTE, snap.clip_len, p as u32, &[]);
            }
            140 => {
                send_intent(
                    ipc_h,
                    sid,
                    INTENT_WRITER_SET_CURSOR,
                    p.saturating_sub(1) as u32,
                    0,
                    &[],
                );
            }
            141 => {
                send_intent(
                    ipc_h,
                    sid,
                    INTENT_WRITER_SET_CURSOR,
                    (p + 1).min(f.data_len as usize) as u32,
                    0,
                    &[],
                );
            }
            26 => {
                send_intent(ipc_h, sid, INTENT_WRITER_UNDO, 0, 0, &[]);
            }
            25 => {
                send_intent(ipc_h, sid, INTENT_WRITER_REDO, 0, 0, &[]);
            }
            19 => {
                send_intent(ipc_h, sid, INTENT_WRITER_SAVE, 0, 0, &[]);
            }
            8 | 144 | 13 | 32..=126 => {
                let (op, ch) = match code {
                    8 if p > 0 || f.locked() => (1u32, 0u8),
                    144 => (2u32, 0u8),
                    13 => (0u32, 10u8),
                    32..=126 => (0u32, code),
                    _ => return,
                };
                send_intent(ipc_h, sid, INTENT_WRITER_EDIT, op, p as u32, &[ch]);
            }
            _ => {}
        }
    }

    fn on_click(&mut self, snap: &GuiSnapshot, sid: u32, a: i32, b: i32, ipc_h: usize) {
        let cy = b - TITLE_H;
        let sc = snap.scale_pct.max(100) as i32;
        let s = |v: i32| (v * sc + 50) / 100;
        let btns = Self::toolbar_rects(snap.win_w, sc);
        let doc = &snap.files[(snap.doc as usize).min(7)];
        let title_end = 24 + atlas_text_width(doc.name_str(), 1) + 12;
        if snap.win_w >= 360 {
            for (idx, (bx, bw, bh, _)) in btns.iter().enumerate() {
                if *bx >= title_end && (10..10 + *bh).contains(&cy) && a >= *bx && a < *bx + *bw {
                    match idx {
                        0 => {
                            send_intent(ipc_h, sid, INTENT_WRITER_UNDO, 0, 0, &[]);
                        }
                        1 => {
                            send_intent(ipc_h, sid, INTENT_WRITER_REDO, 0, 0, &[]);
                        }
                        2 => {
                            let f = &snap.files[(snap.doc as usize).min(7)];
                            write_clipboard(ipc_h, sid, snap, f.data_str().as_bytes());
                        }
                        3 => {
                            send_clipboard_get(ipc_h, sid, 1, snap.clip_seq);
                            send_intent(
                                ipc_h,
                                sid,
                                INTENT_WRITER_PASTE,
                                snap.clip_len,
                                snap.cursor as u32,
                                &[],
                            );
                        }
                        _ => {
                            send_intent(ipc_h, sid, INTENT_WRITER_SAVE, 0, 0, &[]);
                        }
                    }
                    return;
                }
            }
        }
        // Click inside editor area moves cursor to end (or toggles selection off)
        let f = &snap.files[(snap.doc as usize).min(7)];
        if cy >= s(48) && cy < snap.win_h - TITLE_H - s(38) {
            send_intent(
                ipc_h,
                sid,
                INTENT_WRITER_SET_CURSOR,
                f.data_len as u32,
                0,
                &[],
            );
        }
    }

    fn on_dnd(
        &mut self,
        _snap: &GuiSnapshot,
        sid: u32,
        _kind: u8,
        _src_app: u8,
        _x: i16,
        _y: i16,
        data: &[u8],
        ipc_h: usize,
    ) {
        if !data.is_empty() {
            send_intent(ipc_h, sid, INTENT_DND_OPEN_FILE, 0, 0, data);
        }
    }
}

#[no_mangle]
pub extern "C" fn app_entry() -> ! {
    let mut app = WriterApp;
    run_app(&mut app)
}
