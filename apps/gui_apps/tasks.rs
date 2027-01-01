#![no_std]
#![no_main]

#[path = "../gui_sdk/mod.rs"]
mod sdk;

use sdk::gfx::{app_name, theme_accent, Surface, TITLE_H, WHITE};
use sdk::proto::*;
use sdk::{run_app, GuiApp};

#[derive(Default)]
struct TasksApp;

impl GuiApp for TasksApp {
    const APP_ID: u8 = 4;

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

        g.text(a, b, "Select to focus   /   End closes the window", 0, sub);
        for j in 0..10 {
            let ry = row(j);
            if ry + s(24) > foot_y {
                break;
            }
            let desk = snap.windows_desk[j] as usize;
            if j % 2 == 0 {
                g.rect(18, ry - 5, w - 36, s(30), 8, sub, 16);
            }
            g.text(a, ry, app_name(j), 0, c);
            let status = match desk {
                0 => "Desk 01",
                1 => "Desk 02",
                _ => "Closed",
            };
            g.text(a + s(185), ry, status, 0, sub);
            if desk < 2 {
                g.button(w - s(86), ry - 2, s(62), s(24), 7, "End", 0x3b2a3c, 190, WHITE, sub, 24);
            } else {
                g.button(w - s(86), ry - 2, s(62), s(24), 7, "Open", soft, 256, accent, sub, 24);
            }
        }
    }

    fn on_key(&mut self, _snap: &GuiSnapshot, _sid: u32, _code: u8, _mods: u8, _ipc_h: usize) {}

    fn on_click(&mut self, snap: &GuiSnapshot, sid: u32, a: i32, b: i32, ipc_h: usize) {
        let sc = snap.scale_pct.max(100) as i32;
        let s = |v: i32| (v * sc + 50) / 100;
        let cy = b - TITLE_H;
        let start = s(52) - 5;
        if cy < start {
            return;
        }
        let row = ((cy - start) / s(36).max(1)) as usize;
        if row < 10 {
            let desk = snap.windows_desk[row] as usize;
            let end_click = desk < 2 && a >= snap.win_w - s(92);
            send_intent(ipc_h, sid, INTENT_TASK_ACTION, row as u32, u32::from(end_click), &[]);
        }
    }
}

#[no_mangle]
pub extern "C" fn app_entry() -> ! {
    let mut app = TasksApp;
    run_app(&mut app)
}
