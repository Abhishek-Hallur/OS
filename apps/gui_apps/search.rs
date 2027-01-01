#![no_std]
#![no_main]

#[path = "../gui_sdk/mod.rs"]
mod sdk;

use sdk::gfx::{app_name, fmt, theme_accent, Surface, TITLE_H};
use sdk::proto::*;
use sdk::{run_app, GuiApp};

fn match_at(snap: &GuiSnapshot, i: usize) -> bool {
    let q = snap.query_str();
    if i < 11 {
        let name = app_name(i);
        q.is_empty()
            || name
                .as_bytes()
                .windows(q.len())
                .any(|a| a.eq_ignore_ascii_case(q.as_bytes()))
    } else {
        let f = &snap.files[i - 11];
        if f.trash() || f.name_len == 0 {
            return false;
        }
        if !q.is_empty()
            && f.data_str()
                .as_bytes()
                .windows(q.len())
                .any(|a| a.eq_ignore_ascii_case(q.as_bytes()))
        {
            return true;
        }
        q.is_empty()
            || f.name_str()
                .as_bytes()
                .windows(q.len())
                .any(|a| a.eq_ignore_ascii_case(q.as_bytes()))
    }
}

fn matches_count(snap: &GuiSnapshot) -> usize {
    (0..19).filter(|&i| match_at(snap, i)).count()
}

fn matches_nth(snap: &GuiSnapshot, idx: usize) -> Option<usize> {
    (0..19).filter(|&i| match_at(snap, i)).nth(idx)
}

#[derive(Default)]
struct SearchApp;

impl GuiApp for SearchApp {
    const APP_ID: u8 = 10;

    fn paint(&mut self, snap: &GuiSnapshot, g: &mut Surface) {
        let dark = snap.theme == 1;
        let accent = theme_accent(snap.theme, dark);
        let (c, sub) = if dark {
            (crate::sdk::palette::TEXT, crate::sdk::palette::SECONDARY)
        } else {
            (0x172038, 0x5b6a88)
        };
        let box_bg = if dark { crate::sdk::palette::CARD } else { 0xedf1fa };
        let w = snap.win_w;
        let win_h = snap.win_h;
        let sc = g.scale_pct as i32;
        let s = |v: i32| (v * sc + 50) / 100;
        let a = 24;
        let b = 14;
        let row = |j: usize| s(52) + j as i32 * s(36);

        g.border_rect(18, b - 4, w - 36, s(36), 10, box_bg, 256, accent, 85);
        let qline = fmt::<96>(format_args!("Find   /   {}_", snap.query_str()));
        g.text(a + 4, b + 3, g.fit(qline.str(), w - 120), 1, accent);
        if snap.query_len != 0 {
            g.button(w - s(86), b + 1, s(60), s(26), 7, "Clear", box_bg, 256, sub, sub, 32);
        }
        let skip_n = (snap.choice as usize).saturating_sub(8);
        let mut idx = 0usize;
        for j in 0..9 {
            let Some(n) = matches_nth(snap, skip_n + j) else {
                break;
            };
            let ry = row(j);
            if ry + s(24) > (win_h - TITLE_H) - 10 {
                break;
            }
            if idx == (snap.choice as usize).min(8) {
                g.border_rect(18, ry - 5, w - 36, s(32), 9, accent, 38, accent, 70);
            }
            let lbl = if n < 11 {
                app_name(n)
            } else {
                snap.files[n - 11].name_str()
            };
            g.text(a + 4, ry, lbl, 0, c);
            idx += 1;
        }
    }

    fn on_key(&mut self, snap: &GuiSnapshot, sid: u32, code: u8, _mods: u8, ipc_h: usize) {
        match code {
            3 => {
                // Ctrl+C copies query (or selected match name) to clipboard
                if snap.query_len > 0 {
                    write_clipboard(ipc_h, sid, snap, snap.query_str().as_bytes());
                } else if let Some(n) = matches_nth(snap, snap.choice as usize) {
                    let lbl = if n < 11 {
                        app_name(n)
                    } else {
                        snap.files[n - 11].name_str()
                    };
                    write_clipboard(ipc_h, sid, snap, lbl.as_bytes());
                }
            }
            24 => {
                // Ctrl+X cuts query to clipboard
                if snap.query_len > 0 && write_clipboard(ipc_h, sid, snap, snap.query_str().as_bytes()) {
                    send_intent(ipc_h, sid, INTENT_SEARCH_ACTION, 1, 0, &[]);
                }
            }
            22 => {
                // Ctrl+V pastes clipboard into query
                send_clipboard_get(ipc_h, sid, 1, snap.clip_seq);
                let clip = read_clipboard(snap);
                let n = (snap.query_len as usize).min(24);
                let mut buf = [0u8; 24];
                buf[..n].copy_from_slice(&snap.query[..n]);
                let mut cur = n;
                for &b in clip {
                    if cur >= 24 || b == 10 || b == 13 {
                        break;
                    }
                    if (32..=126).contains(&b) {
                        buf[cur] = b;
                        cur += 1;
                    }
                }
                send_intent(ipc_h, sid, INTENT_SEARCH_ACTION, 1, 0, &buf[..cur]);
            }
            13 => {
                send_intent(
                    ipc_h,
                    sid,
                    INTENT_SEARCH_ACTION,
                    2,
                    snap.choice as u32,
                    &[],
                );
            }
            142 => {
                send_intent(
                    ipc_h,
                    sid,
                    INTENT_SEARCH_ACTION,
                    3,
                    (snap.choice as u32).saturating_sub(1),
                    &[],
                );
            }
            143 => {
                let count = matches_count(snap);
                let next = (snap.choice as usize + 1).min(count.saturating_sub(1));
                send_intent(ipc_h, sid, INTENT_SEARCH_ACTION, 3, next as u32, &[]);
            }
            8 => {
                let n = (snap.query_len as usize).min(24);
                let new_len = n.saturating_sub(1);
                send_intent(
                    ipc_h,
                    sid,
                    INTENT_SEARCH_ACTION,
                    1,
                    0,
                    &snap.query[..new_len],
                );
            }
            32..=126 => {
                let n = (snap.query_len as usize).min(24);
                if n < 24 {
                    let mut buf = [0u8; 24];
                    buf[..n].copy_from_slice(&snap.query[..n]);
                    buf[n] = code;
                    send_intent(ipc_h, sid, INTENT_SEARCH_ACTION, 1, 0, &buf[..n + 1]);
                } else {
                    send_intent(ipc_h, sid, INTENT_SEARCH_ACTION, 1, 0, &snap.query[..n]);
                }
            }
            _ => {}
        }
    }

    fn on_click(&mut self, snap: &GuiSnapshot, sid: u32, a: i32, b: i32, ipc_h: usize) {
        let sc = snap.scale_pct.max(100) as i32;
        let s = |v: i32| (v * sc + 50) / 100;
        let cy = b - TITLE_H;
        let start = s(52) - 5;
        if cy < start {
            if snap.query_len != 0 && a >= snap.win_w - s(92) {
                send_intent(ipc_h, sid, INTENT_SEARCH_ACTION, 1, 0, &[]);
            }
            return;
        }
        let row = ((cy - start) / s(36).max(1)) as usize;
        if row < 9 {
            let target = (snap.choice as usize).saturating_sub(8) + row;
            send_intent(ipc_h, sid, INTENT_SEARCH_ACTION, 2, target as u32, &[]);
        }
    }
}

#[no_mangle]
pub extern "C" fn app_entry() -> ! {
    let mut app = SearchApp;
    run_app(&mut app)
}
