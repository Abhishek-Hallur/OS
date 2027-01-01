#![no_std]
#![no_main]

#[path = "../gui_sdk/mod.rs"]
mod sdk;

use sdk::gfx::{fmt, theme_accent, Surface, TITLE_H, WHITE};
use sdk::proto::*;
use sdk::{run_app, GuiApp};

struct SettingsRows {
    appearance: i32,
    access: i32,
    toggles: [i32; 2],
    services: i32,
    display: i32,
    scale: i32,
    resolution: i32,
    note: i32,
    height: i32,
    end: i32,
}

fn settings_rows(scale_pct: usize) -> SettingsRows {
    let sc = scale_pct.max(100) as i32;
    let s = |v: i32| (v * sc + 50) / 100;
    let appearance = (TITLE_H + 14 + s(30)).max(96);
    let access = appearance + s(106);
    let first = access + s(32) - 4;
    let services = access + s(116);
    let display = services + s(134);
    let scale = display + s(42);
    let resolution = scale + s(32) + s(12);
    let note = resolution + s(32) + s(12);
    SettingsRows {
        appearance,
        access,
        toggles: [first, first + s(38)],
        services,
        display,
        scale,
        resolution,
        note,
        height: s(32),
        end: note + s(30),
    }
}

fn settings_scroll_max(snap: &GuiSnapshot) -> i32 {
    (settings_rows(snap.scale_pct as usize).end + 12 - snap.win_h).max(0)
}

#[derive(Default)]
struct SettingsApp;

impl GuiApp for SettingsApp {
    const APP_ID: u8 = 3;

    fn paint(&mut self, snap: &GuiSnapshot, g: &mut Surface) {
        let dark = snap.theme == 1;
        let accent = theme_accent(snap.theme, dark);
        let (c, sub) = if dark {
            (crate::sdk::palette::TEXT, crate::sdk::palette::SECONDARY)
        } else {
            (0x172038, 0x5b6a88)
        };
        let card = if dark { crate::sdk::palette::CARD } else { 0xedf1fa };
        let x = 0;
        let y = -TITLE_H;
        let w = snap.win_w;
        let h = snap.win_h;
        let top = y + TITLE_H;
        let bot = y + h - 12;
        let rows = settings_rows(snap.scale_pct as usize);
        let scroll = snap.set_scroll.min(settings_scroll_max(snap));
        let oy = y - scroll;
        let sc = g.scale_pct as i32;
        let s = |v: i32| (v * sc + 50) / 100;
        let visible = |vy: i32, vh: i32| vy >= top && vy + vh <= bot;
        const BLUE: u32 = crate::sdk::palette::PRIMARY;

        if visible(oy + TITLE_H + 14, s(24)) {
            g.text(x + 24, oy + TITLE_H + 14, "Appearance", 2, c);
        }
        let card_w = (w - 64) / 3;
        if visible(oy + rows.appearance, s(92)) {
            for (i, label) in ["Daylight", "Night", "Lagoon"].iter().enumerate() {
                let a = x + 20 + (card_w + 12) * i as i32;
                let v = oy + rows.appearance;
                let active = snap.theme as usize == i;
                g.border_rect(
                    a,
                    v,
                    card_w,
                    s(92),
                    14,
                    if active { accent } else { card },
                    if active { 34 } else { 256 },
                    if active { accent } else { sub },
                    if active { 140 } else { 30 },
                );
                g.rect(
                    a + 14,
                    v + 16,
                    card_w - 28,
                    s(32),
                    8,
                    [0x4c6ef5, crate::sdk::palette::CARD, 0x2a8c8f][i],
                    256,
                );
                let lt = fmt::<32>(format_args!("{}   {}", i + 1, label));
                g.text(a + 14, v + s(58), lt.str(), 0, c);
                if active {
                    g.text(a + card_w - s(62), v + s(58), "Active", 0, accent);
                }
            }
        }
        let ay = oy + rows.access;
        if visible(ay, s(22)) {
            g.text(x + 24, ay, "Accessibility", 1, c);
        }
        for (j, (label, on)) in [
            ("4    Reduce motion", snap.reduced != 0),
            ("5    Large pointer", snap.large != 0),
        ]
        .iter()
        .enumerate()
        {
            let v = oy + rows.toggles[j] + 4;
            if visible(v - 4, s(32)) {
                g.card(x + 20, v - 4, w - 40, s(32), 9, card, 200, sub, 24);
                g.text(x + 32, v + s(2), label, 0, c);
                let tx = x + w - s(76);
                g.toggle(tx, v, s(44), s(22), *on, BLUE);
            }
        }
        let sy = oy + rows.services;
        if visible(sy, 2) {
            g.divider(x + 24, sy, w - 48, sub, 48);
        }
        if visible(sy + s(10), s(22)) {
            g.text(x + 24, sy + s(10), "System services", 1, c);
        }
        let val_x = x + s(240).min(w / 2);
        for (j, (label, value)) in [
            ("Storage", snap.store_status_str()),
            (
                "Network",
                if snap.online != 0 {
                    "Loopback / NIC"
                } else {
                    "Offline"
                },
            ),
            ("Default browser", "Unsupported"),
        ]
        .iter()
        .enumerate()
        {
            let v = sy + s(40) + j as i32 * s(30);
            if visible(v, s(22)) {
                g.text(x + 26, v, label, 0, sub);
                g.text(val_x, v, value, 0, if j < 2 { accent } else { c });
            }
        }
        let dy = oy + rows.display;
        if visible(dy, 2) {
            g.divider(x + 24, dy, w - 48, sub, 48);
        }
        if visible(dy + s(10), s(24)) {
            let dl = fmt::<64>(format_args!(
                "Display   {}x{}   (Scale {}%)",
                snap.screen_w, snap.screen_h, snap.scale_pct
            ));
            g.text(x + 24, dy + s(10), dl.str(), 1, c);
        }
        let bh = rows.height;
        let r1 = oy + rows.scale;
        if visible(r1, bh) {
            let labels = ["Auto", "100%", "125%", "150%", "200%"];
            let step = (w - 40) / 5;
            for (k, label) in labels.iter().enumerate() {
                let bx = x + 20 + step * k as i32;
                let picked = snap.ui_scale as usize == k;
                g.button(
                    bx,
                    r1,
                    step - 6,
                    bh,
                    8,
                    label,
                    if picked { BLUE } else { card },
                    256,
                    if picked { WHITE } else { c },
                    if picked { crate::sdk::palette::ACCENT } else { sub },
                    if picked { 130 } else { 30 },
                );
            }
        }
        let r2 = oy + rows.resolution;
        if visible(r2, bh) {
            let count = (snap.mode_count as usize).min(4) + 1;
            let step = (w - 40) / count as i32;
            for k in 0..count {
                let bx = x + 20 + step * k as i32;
                let (mw, mh) = if k == 0 { (0, 0) } else { snap.modes[k - 1] };
                let picked = snap.pref_w == mw && snap.pref_h == mh;
                let txt = if k == 0 {
                    fmt::<24>(format_args!("Auto"))
                } else {
                    fmt::<24>(format_args!("{}x{}", mw, mh))
                };
                g.button(
                    bx,
                    r2,
                    step - 6,
                    bh,
                    8,
                    txt.str(),
                    if picked { BLUE } else { card },
                    256,
                    if picked { WHITE } else { c },
                    if picked { crate::sdk::palette::ACCENT } else { sub },
                    if picked { 130 } else { 30 },
                );
            }
        }
        let note_y = oy + rows.note;
        if visible(note_y, s(22)) {
            g.text(
                x + 24,
                note_y,
                "Saved resolution applies on restart (UEFI GOP). Up/Down scrolls.",
                0,
                sub,
            );
        }
        let content_h = rows.end - TITLE_H;
        let view_h = (bot - top).max(1);
        if content_h > view_h {
            let track_h = view_h - 16;
            let thumb_h = (track_h * view_h / content_h).max(28);
            let max_s = (content_h - view_h).max(1);
            let thumb_y = top + 8 + (track_h - thumb_h) * scroll / max_s;
            g.rect(x + w - 10, top + 8, 4, track_h, 2, sub, 30);
            g.rect(x + w - 10, thumb_y, 4, thumb_h, 2, accent, 165);
        }
    }

    fn on_key(&mut self, snap: &GuiSnapshot, sid: u32, code: u8, _mods: u8, ipc_h: usize) {
        if code == 52 {
            send_intent(ipc_h, sid, INTENT_SETTINGS_ACTION, 2, 0, &[]);
        } else if code == 53 {
            send_intent(ipc_h, sid, INTENT_SETTINGS_ACTION, 3, 0, &[]);
        } else if (49..=51).contains(&code) {
            send_intent(
                ipc_h,
                sid,
                INTENT_SETTINGS_ACTION,
                1,
                (code - 49) as u32,
                &[],
            );
        } else if code == 142 {
            let next = (snap.set_scroll - 36).max(0);
            send_intent(ipc_h, sid, INTENT_SETTINGS_ACTION, 4, next as u32, &[]);
        } else if code == 143 {
            let next = (snap.set_scroll + 36).min(settings_scroll_max(snap));
            send_intent(ipc_h, sid, INTENT_SETTINGS_ACTION, 4, next as u32, &[]);
        }
    }

    fn on_click(&mut self, snap: &GuiSnapshot, sid: u32, a: i32, b: i32, ipc_h: usize) {
        let w = snap.win_w;
        let wh = snap.win_h;
        let sc = snap.scale_pct.max(100) as i32;
        let s = |v: i32| (v * sc + 50) / 100;
        let rows = settings_rows(snap.scale_pct as usize);
        let scroll = snap.set_scroll.min(settings_scroll_max(snap));
        let hit = |start: i32, height: i32| {
            let top = start - scroll;
            top >= TITLE_H && top + height <= wh - 12 && (top..top + height).contains(&b)
        };
        let column = |step: i32, gap: i32, count: usize| {
            let offset = a - 20;
            (offset >= 0 && offset < step * count as i32 && offset % step < step - gap)
                .then(|| (offset / step) as usize)
        };
        if hit(rows.appearance, s(92)) {
            if let Some(col) = column((w - 64) / 3 + 12, 12, 3) {
                send_intent(ipc_h, sid, INTENT_SETTINGS_ACTION, 1, col as u32, &[]);
            }
        } else if let Some(j) = rows.toggles.iter().position(|&v| hit(v, rows.height)) {
            if (20..w - 20).contains(&a) {
                send_intent(ipc_h, sid, INTENT_SETTINGS_ACTION, 2 + j as u32, 0, &[]);
            }
        } else if hit(rows.services + s(40), s(24)) {
            send_intent(ipc_h, sid, INTENT_OPEN_APP, 0, 0, &[]);
        } else if hit(rows.services + s(70), s(24)) {
            send_intent(ipc_h, sid, INTENT_OPEN_APP, 9, 0, &[]);
        } else if hit(rows.scale, rows.height) {
            if let Some(col) = column((w - 40) / 5, 6, 5) {
                send_intent(ipc_h, sid, INTENT_SETTINGS_ACTION, 5, col as u32, &[]);
            }
        } else if hit(rows.resolution, rows.height) {
            let n = (snap.mode_count as usize).min(4) + 1;
            if let Some(col) = column((w - 40) / n as i32, 6, n) {
                let (mw, mh) = if col == 0 { (0, 0) } else { snap.modes[col - 1] };
                let mut d = [0u8; 4];
                d[0..2].copy_from_slice(&mw.to_le_bytes());
                d[2..4].copy_from_slice(&mh.to_le_bytes());
                send_intent(ipc_h, sid, INTENT_SETTINGS_ACTION, 6, col as u32, &d);
            }
        }
    }
}

#[no_mangle]
pub extern "C" fn app_entry() -> ! {
    let mut app = SettingsApp;
    run_app(&mut app)
}
