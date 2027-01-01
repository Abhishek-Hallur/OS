#![no_std]
#![no_main]

#[path = "../gui_sdk/mod.rs"]
mod sdk;

use sdk::gfx::{fault_label, fmt, theme_accent, FmtBuf, Surface, TITLE_H, WHITE};
use sdk::proto::*;
use sdk::{run_app, GuiApp};

#[derive(Default)]
struct MonitorApp;

impl GuiApp for MonitorApp {
    const APP_ID: u8 = 6;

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

        let canvas_kib = (snap.screen_w as usize) * (snap.screen_h as usize) * 4 / 1024;
        let open_cnt = snap.windows_desk.iter().filter(|&&d| d < 2).count();
        let gui_runs: u32 = snap.gui_runs.iter().sum();
        let gui_crashes: u32 = snap.gui_crashes.iter().sum();
        let stats: [FmtBuf<96>; 9] = [
            fmt(format_args!(
                "Display resolution     {} x {}   (last damage {}%)",
                snap.screen_w, snap.screen_h, snap.last_damage_pct
            )),
            fmt(format_args!(
                "Conventional memory at boot     {} KiB",
                snap.ram_kib
            )),
            fmt(format_args!(
                "Framebuffer canvas     {} KiB   (VMM {}/{} frames)",
                canvas_kib, snap.vmm_used, snap.vmm_total
            )),
            fmt(format_args!(
                "Online CPUs     {}",
                if snap.smp_online != 0 { 2 } else { 1 }
            )),
            fmt(format_args!("PIT ticks     {}", snap.ticks)),
            fmt(format_args!("Compositions     {}", snap.frames)),
            fmt(format_args!("Open windows     {}", open_cnt)),
            fmt(format_args!(
                "User procs     calc {}/{} ({})  wc {}/{} ({})",
                snap.proc_runs[0],
                snap.proc_crashes[0],
                fault_label(snap.proc_fault[0]),
                snap.proc_runs[1],
                snap.proc_crashes[1],
                fault_label(snap.proc_fault[1])
            )),
            fmt(format_args!(
                "Ring-3 GUI     runs {}  crashes {}  (11 isolated apps)",
                gui_runs, gui_crashes
            )),
        ];
        g.text(a, b, "System telemetry", 1, accent);
        g.button(
            w - s(96),
            b - 4,
            s(76),
            s(26),
            8,
            "Refresh",
            accent,
            235,
            WHITE,
            sub,
            28,
        );
        for (j, st) in stats.iter().enumerate() {
            let ry = row(j);
            if ry + s(25) > (win_h - TITLE_H) - 10 {
                break;
            }
            g.border_rect(18, ry - 5, w - 36, s(30), 9, card_bg, 220, sub, 22);
            g.text(a + 6, ry, g.fit(st.str(), w - 58), 0, c);
        }
    }

    fn on_key(&mut self, _snap: &GuiSnapshot, sid: u32, code: u8, _mods: u8, ipc_h: usize) {
        if code == 32 || code == b'r' {
            send_intent(ipc_h, sid, INTENT_MONITOR_REFRESH, 0, 0, &[]);
        }
    }

    fn on_click(&mut self, snap: &GuiSnapshot, sid: u32, a: i32, b: i32, ipc_h: usize) {
        let sc = snap.scale_pct.max(100) as i32;
        let s = |v: i32| (v * sc + 50) / 100;
        let cy = b - TITLE_H;
        if cy < s(48) && a >= snap.win_w - s(100) {
            send_intent(ipc_h, sid, INTENT_MONITOR_REFRESH, 0, 0, &[]);
        }
    }
}

#[no_mangle]
pub extern "C" fn app_entry() -> ! {
    let mut app = MonitorApp;
    run_app(&mut app)
}
