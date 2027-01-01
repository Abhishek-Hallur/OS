#![no_std]
#![no_main]

#[path = "../gui_sdk/mod.rs"]
mod sdk;

use sdk::gfx::{fmt, theme_accent, Bitmaps, Surface, TITLE_H, WHITE};
use sdk::proto::*;
use sdk::{run_app, GuiApp};

#[derive(Default)]
struct PlayerApp;

impl GuiApp for PlayerApp {
    const APP_ID: u8 = 8;

    fn paint(&mut self, snap: &GuiSnapshot, g: &mut Surface) {
        let dark = snap.theme == 1;
        let accent = theme_accent(snap.theme, dark);
        let (c, sub) = if dark {
            (crate::sdk::palette::TEXT, crate::sdk::palette::SECONDARY)
        } else {
            (0x172038, 0x5b6a88)
        };
        let soft = if dark { crate::sdk::palette::CARD } else { 0xedf1fa };
        let w = snap.win_w;
        let win_h = snap.win_h;
        let sc = g.scale_pct as i32;
        let s = |v: i32| (v * sc + 50) / 100;
        let a = 24;
        let b = 14;
        let row = |j: usize| s(52) + j as i32 * s(36);
        let foot_y = (win_h - TITLE_H) - s(38);

        let f = &snap.files[(snap.doc as usize).min(7)];
        let parsed = if !f.trash() && f.name_len > 0 {
            Bitmaps::parse(f.data_str())
        } else {
            None
        };
        if let Some(m) = parsed {
            g.text(a, b, f.name_str(), 1, c);
            let stage_h = (foot_y - row(0) - 16).max(120);
            g.border_rect(a, row(0), w - 48, stage_h, 14, 0x12192e, 256, sub, 40);
            m.paint(g, w / 2, row(0) + stage_h / 2, snap.frame, 432, 240);
            let action = if m.frames() == 1 {
                "Still image"
            } else if snap.playing != 0 {
                "Space to pause"
            } else {
                "Space to play"
            };
            let status = fmt::<96>(format_args!(
                "{} of {}    /    {}",
                snap.frame % m.frames() + 1,
                m.frames(),
                action
            ));
            g.text(a, foot_y, status.str(), 0, c);
            if m.frames() > 1 && w >= 420 {
                let bw = s(58);
                let bx = w - bw * 3 - 34;
                g.button(bx, foot_y - 4, bw, s(26), 7, "Prev", soft, 256, c, sub, 28);
                g.button(
                    bx + bw + 6,
                    foot_y - 4,
                    bw,
                    s(26),
                    7,
                    if snap.playing != 0 { "Pause" } else { "Play" },
                    accent,
                    245,
                    WHITE,
                    sub,
                    28,
                );
                g.button(
                    bx + (bw + 6) * 2,
                    foot_y - 4,
                    bw,
                    s(26),
                    7,
                    "Next",
                    soft,
                    256,
                    c,
                    sub,
                    28,
                );
            }
        } else {
            g.text(a, b, "Open a bitmap in Writer or drop from Files", 1, c);
            g.text(
                a,
                row(1),
                "Supports plain PBM (P1) images up to 128 x 96.",
                0,
                sub,
            );
            g.text(
                a,
                row(2),
                "Join frames of equal size for 4 fps playback.",
                0,
                sub,
            );
            g.button(
                a,
                row(3) + 6,
                s(124),
                s(30),
                8,
                "Open Files",
                accent,
                245,
                WHITE,
                sub,
                28,
            );
        }
    }

    fn on_key(&mut self, snap: &GuiSnapshot, sid: u32, code: u8, _mods: u8, ipc_h: usize) {
        let f = &snap.files[(snap.doc as usize).min(7)];
        if !f.trash() && f.name_len > 0 {
            if let Some(m) = Bitmaps::parse(f.data_str()) {
                match code {
                    32 if m.frames() > 1 => {
                        send_intent(ipc_h, sid, INTENT_PLAYER_ACTION, 1, 0, &[]);
                    }
                    140 => {
                        let nf = snap.frame.saturating_sub(1);
                        send_intent(ipc_h, sid, INTENT_PLAYER_ACTION, 2, nf as u32, &[]);
                    }
                    141 => {
                        let nf = (snap.frame + 1) % m.frames();
                        send_intent(ipc_h, sid, INTENT_PLAYER_ACTION, 2, nf as u32, &[]);
                    }
                    _ => {}
                }
            }
        }
    }

    fn on_click(&mut self, snap: &GuiSnapshot, sid: u32, a: i32, b: i32, ipc_h: usize) {
        let sc = snap.scale_pct.max(100) as i32;
        let s = |v: i32| (v * sc + 50) / 100;
        let cy = b - TITLE_H;
        let foot_y = (snap.win_h - TITLE_H) - s(38);
        let f = &snap.files[(snap.doc as usize).min(7)];
        let parsed = if !f.trash() && f.name_len > 0 {
            Bitmaps::parse(f.data_str())
        } else {
            None
        };
        if let Some(m) = parsed {
            if m.frames() > 1 && cy >= foot_y - 6 && snap.win_w >= 420 {
                let bw = s(58);
                let bx = snap.win_w - bw * 3 - 34;
                if a >= bx && a < bx + bw {
                    self.on_key(snap, sid, 140, 0, ipc_h);
                    return;
                } else if a >= bx + bw + 6 && a < bx + bw * 2 + 6 {
                    self.on_key(snap, sid, 32, 0, ipc_h);
                    return;
                } else if a >= bx + (bw + 6) * 2 && a < bx + bw * 3 + 12 {
                    self.on_key(snap, sid, 141, 0, ipc_h);
                    return;
                }
            }
            self.on_key(snap, sid, 32, 0, ipc_h);
        } else {
            let row3 = s(52) + 3 * s(36) + 6;
            if cy >= row3 && cy <= row3 + s(32) && a >= 24 && a <= 24 + s(124) {
                send_intent(ipc_h, sid, INTENT_OPEN_APP, 0, 0, &[]);
            }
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
    let mut app = PlayerApp;
    run_app(&mut app)
}
