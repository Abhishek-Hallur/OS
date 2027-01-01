#![no_std]
#![no_main]

#[path = "../gui_sdk/mod.rs"]
mod sdk;

use sdk::gfx::{app_name, fmt, theme_accent, Surface, TITLE_H, WHITE};
use sdk::proto::*;
use sdk::{run_app, GuiApp};

#[derive(Default)]
struct SoftwareApp;

impl GuiApp for SoftwareApp {
    const APP_ID: u8 = 5;

    fn paint(&mut self, snap: &GuiSnapshot, g: &mut Surface) {
        let dark = snap.theme == 1;
        let accent = theme_accent(snap.theme, dark);
        let (c, sub) = if dark {
            (crate::sdk::palette::TEXT, crate::sdk::palette::SECONDARY)
        } else {
            (0x172038, 0x5b6a88)
        };
        let card_bg = if dark { crate::sdk::palette::CARD } else { 0xedf1fa };
        let w = snap.win_w;
        let win_h = snap.win_h;
        let sc = g.scale_pct as i32;
        let s = |v: i32| (v * sc + 50) / 100;
        let a = 24;
        let b = 14;
        let row = |j: usize| s(52) + j as i32 * s(36);
        let foot_y = (win_h - TITLE_H) - s(38);

        if snap.packages != 0 {
            g.text(a, b, "Local packages", 1, accent);
            g.button(
                w - s(138),
                b - 4,
                s(118),
                s(26),
                8,
                "Components",
                card_bg,
                256,
                c,
                sub,
                36,
            );
            for j in 0..2 {
                let ry = row(j);
                g.card(18, ry - 6, w - 36, s(34), 10, card_bg, 256, sub, 28);
                g.text(
                    a + 6,
                    ry,
                    if j == 0 {
                        "1    Calculator   (calc)"
                    } else {
                        "2    Word count   (wc)"
                    },
                    0,
                    c,
                );
                let bin_sz = if j == 0 {
                    snap.calc_size
                } else {
                    snap.words_size
                };
                let sz = fmt::<32>(format_args!("{} B", bin_sz));
                g.text(w - s(180), ry, sz.str(), 0, sub);
                let inst = snap.installed[j] != 0;
                let act = if inst { "Remove" } else { "Install" };
                g.button(
                    w - s(102),
                    ry - 2,
                    s(74),
                    s(26),
                    8,
                    act,
                    if inst { 0x3b2a3c } else { accent },
                    if inst { 190 } else { 245 },
                    WHITE,
                    sub,
                    24,
                );
            }
            g.text(a, foot_y - 26, "Run installed commands in Terminal.", 0, sub);
            g.text(a, foot_y, snap.store_status_str(), 0, sub);
        } else {
            g.text(a, b, "Desktop components", 1, accent);
            g.button(
                w - s(138),
                b - 4,
                s(118),
                s(26),
                8,
                "Packages",
                card_bg,
                256,
                c,
                sub,
                36,
            );
            for j in 0..10 {
                let ry = row(j);
                if ry + s(24) > foot_y {
                    break;
                }
                if j % 2 == 0 {
                    g.rect(18, ry - 5, w - 36, s(30), 8, sub, 16);
                }
                g.text(a, ry, app_name(j), 0, c);
                if j == 5 || j == 7 {
                    g.text(a + s(185), ry, "Required", 0, sub);
                } else {
                    let en = snap.enabled[j] != 0;
                    g.text(
                        a + s(185),
                        ry,
                        if en { "Enabled" } else { "Disabled" },
                        0,
                        if en { accent } else { sub },
                    );
                    g.toggle(w - s(76), ry - 1, s(44), s(22), en, accent);
                }
            }
        }
    }

    fn on_key(&mut self, snap: &GuiSnapshot, sid: u32, code: u8, _mods: u8, ipc_h: usize) {
        match code {
            32 => {
                send_intent(ipc_h, sid, INTENT_SOFTWARE_ACTION, 1, 0, &[]);
            }
            49 | 50 if snap.packages != 0 => {
                send_intent(
                    ipc_h,
                    sid,
                    INTENT_SOFTWARE_ACTION,
                    2,
                    (code - 49) as u32,
                    &[],
                );
            }
            _ => {}
        }
    }

    fn on_click(&mut self, snap: &GuiSnapshot, sid: u32, _a: i32, b: i32, ipc_h: usize) {
        let sc = snap.scale_pct.max(100) as i32;
        let s = |v: i32| (v * sc + 50) / 100;
        let cy = b - TITLE_H;
        let start = s(52) - 6;
        if cy < start {
            send_intent(ipc_h, sid, INTENT_SOFTWARE_ACTION, 1, 0, &[]);
            return;
        }
        let row = ((cy - start) / s(36).max(1)) as usize;
        if snap.packages != 0 {
            if row < 2 {
                send_intent(ipc_h, sid, INTENT_SOFTWARE_ACTION, 2, row as u32, &[]);
            }
        } else if row < 10 && row != 5 && row != 7 {
            send_intent(ipc_h, sid, INTENT_SOFTWARE_ACTION, 3, row as u32, &[]);
        }
    }
}

#[no_mangle]
pub extern "C" fn app_entry() -> ! {
    let mut app = SoftwareApp;
    run_app(&mut app)
}
