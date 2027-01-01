#![no_std]
#![no_main]

#[path = "../gui_sdk/mod.rs"]
mod sdk;

use sdk::gfx::{theme_accent, Surface, TITLE_H};
use sdk::proto::*;
use sdk::{run_app, GuiApp};

#[derive(Default)]
struct AlertsApp;

impl GuiApp for AlertsApp {
    const APP_ID: u8 = 7;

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

        let label = if snap.notice_count == 0 {
            "No notifications"
        } else {
            "Click to dismiss   /   Space clears all"
        };
        g.text(24, 14, label, 0, sub);
        if snap.notice_count != 0 {
            g.button(
                w - s(104),
                10,
                s(84),
                s(26),
                8,
                "Clear all",
                card_bg,
                256,
                accent,
                sub,
                32,
            );
        }
        let client_h = win_h - TITLE_H;
        let count = (snap.notice_count as usize).min(6);
        for k in 0..count {
            let v = 98 - TITLE_H + k as i32 * s(56);
            if v + s(48) > client_h - 14 {
                break;
            }
            let blue = crate::sdk::palette::PRIMARY;
            g.card(18, v, w - 36, s(48), 12, blue, 26, blue, 52);
            g.rect(34, v + s(20), 8, 8, 4, blue, 256);
            let ns = snap.notice_str(k);
            g.text(52, v + s(14), g.fit(ns, w - 96), 0, c);
        }
    }

    fn on_key(&mut self, _snap: &GuiSnapshot, sid: u32, code: u8, _mods: u8, ipc_h: usize) {
        if code == 32 {
            send_intent(ipc_h, sid, INTENT_ALERT_ACTION, 1, 0, &[]);
        } else if code == 13 {
            send_intent(ipc_h, sid, INTENT_ALERT_ACTION, 2, 0, &[]);
        }
    }

    fn on_click(&mut self, snap: &GuiSnapshot, sid: u32, a: i32, b: i32, ipc_h: usize) {
        let sc = snap.scale_pct.max(100) as i32;
        let s = |v: i32| (v * sc + 50) / 100;
        let cy = b - TITLE_H;
        if cy < 98 - TITLE_H {
            if snap.notice_count != 0 && a >= snap.win_w - s(110) {
                send_intent(ipc_h, sid, INTENT_ALERT_ACTION, 1, 0, &[]);
            }
            return;
        }
        send_intent(
            ipc_h,
            sid,
            INTENT_ALERT_ACTION,
            2,
            ((cy - (98 - TITLE_H)) / s(56).max(1)) as u32,
            &[],
        );
    }
}

#[no_mangle]
pub extern "C" fn app_entry() -> ! {
    let mut app = AlertsApp;
    run_app(&mut app)
}
