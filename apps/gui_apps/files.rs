#![no_std]
#![no_main]

#[path = "../gui_sdk/mod.rs"]
mod sdk;
mod preview;

use sdk::gfx::{atlas_text_width, fmt, theme_accent, Surface, ACC, TITLE_H, WHITE};
use sdk::proto::*;
use sdk::{run_app, GuiApp};

#[derive(Default)]
struct FilesApp;

// The kernel routes drag starts from row zero at 100 scaled pixels. Keep
// column captions above that boundary, even on a narrow or scaled window.
struct Commands {
    top: i32,
    height: i32,
    trash_w: i32,
    new_x: i32,
    new_w: i32,
    actions_x: i32,
    actions_y: i32,
    step: i32,
    inline: bool,
}

impl Commands {
    fn layout(w: i32, h: i32, sc: i32, trash: bool) -> Self {
        let s = |v| (v * sc + 50) / 100;
        let trash_w = atlas_text_width(if trash { "< Home" } else { "Trash  T" }, 0) + s(24);
        let new_x = 16 + trash_w + 8;
        let new_w = atlas_text_width("+  New file", 0) + s(24);
        let left = if trash { new_x } else { new_x + new_w } + s(20);
        let inline = w - left - 16 >= s(72) * 6;
        let top = TITLE_H + (s(100) - TITLE_H - s(48)) / 2;
        let actions_x = if inline { left } else { 16 };
        Self {
            top, height: s(25), trash_w, new_x, new_w, actions_x, inline,
            actions_y: if inline { top } else { h - s(54) + 2 },
            step: ((w - actions_x - 10) / 6).min(s(98)),
        }
    }
}

fn header(sort: u8, col: u8) -> &'static str {
    let labels = match col {
        1 => ["Name", "Name +", "Name -"],
        2 => ["Type", "Type +", "Type -"],
        _ => ["Size", "Size +", "Size -"],
    };
    labels[if sort == col { 1 } else if sort == col | 4 { 2 } else { 0 }]
}

impl GuiApp for FilesApp {
    const APP_ID: u8 = 0;

    fn paint(&mut self, snap: &GuiSnapshot, g: &mut Surface) {
        let dark = snap.theme == 1;
        let accent = theme_accent(snap.theme, dark);
        let (c, sub) = if dark {
            (crate::sdk::palette::TEXT, crate::sdk::palette::SECONDARY)
        } else {
            (0x172038, 0x52627d)
        };
        let soft = if dark { crate::sdk::palette::CARD } else { 0xe9eef9 };
        let card = if dark { crate::sdk::palette::FIELD } else { 0xfefeff };
        let active = if dark { crate::sdk::palette::SELECTED } else { 0xdbe7ff };
        let sc = g.scale_pct as i32;
        let s = |v: i32| (v * sc + 50) / 100;
        let w = snap.win_w;
        let h = snap.win_h;
        let x = 0;
        let y = -TITLE_H;
        let foot_h = s(54);
        let foot_top = y + h - foot_h;
        let insp_w = (w * 34 / 100).clamp(s(216).min(w / 2), s(360).min(w / 2));
        let list_w = (w - insp_w - 44).max(120);
        let want_trash = snap.trash != 0;

        let layout = Commands::layout(w, h, sc, want_trash);
        let bar_y = y + layout.top;
        let btn_h = layout.height;
        let trash_lbl = if want_trash { "< Home" } else { "Trash  T" };
        g.button(x + 16, bar_y, layout.trash_w, btn_h, 5, trash_lbl, soft, 256, c, sub, 30);
        let new_lbl = "+  New file";
        if !want_trash {
            g.button(layout.new_x, bar_y, layout.new_w, btn_h, 5, new_lbl, crate::sdk::palette::PRIMARY, 256, WHITE, crate::sdk::palette::ACCENT, 95);
        }
        let used_count = snap.files.iter().filter(|f| f.name_len > 0).count();
        let list_y0 = y + s(100);
        let row_step = s(36);
        let row_h = s(32);
        let ic_sz = s(18).min(row_h - 6);
        let name_x = x + 32 + ic_sz;
        let size_right = x + 16 + list_w - 12;
        let type_x = size_right - s(188);
        let show_type = type_x - name_x >= s(130);
        let header_y = list_y0 - s(21);
        g.text(name_x, header_y, header(snap.file_sort, 1), 0, sub);
        if show_type {
            g.text(type_x, header_y, header(snap.file_sort, 2), 0, sub);
        }
        if size_right - name_x >= s(100) {
            let size = header(snap.file_sort, 3);
            g.text(size_right - g.text_width(size, 0), header_y, size, 0, sub);
        }
        g.text(w - insp_w - 4, header_y, "Preview", 0, sub);
        g.divider(16, list_y0 - 2, list_w, sub, 50);
        let mut k = 0i32;
        for (j, f) in snap.files.iter().enumerate() {
            if f.display_row == 0 || f.name_len == 0 || f.trash() != want_trash {
                continue;
            }
            let v = list_y0 + row_step * (i32::from(f.display_row) - 1);
            k += 1;
            if v + row_h > foot_top - 10 {
                break;
            }
            if j == snap.sel as usize {
                g.rect(x + 16, v, list_w, row_h, 5, active, 256);
                g.rect(x + 16, v + s(6), s(3), row_h - s(12), s(2), accent, 256);
            }
            let table_sep = preview::separator(f.name_str());
            let col = if f.locked() {
                3
            } else if f.compressed() {
                4
            } else if table_sep.is_some() {
                6
            } else if preview::markdown(f.name_str()) {
                8
            } else {
                0
            };
            g.vector_badge(
                x + 24,
                v + (row_h - ic_sz) / 2,
                ic_sz,
                ACC[col],
                WHITE,
                if f.locked() { 3 } else { 0 },
            );
            let n = if f.compressed() {
                f.packed_len as usize
            } else {
                f.data_len as usize
            };
            let btxt = fmt::<32>(format_args!("{} B", n));
            let bw = g.text_width(btxt.str(), 0);
            let show_size = size_right - name_x >= s(100);
            let right = if show_type { type_x - 10 } else if show_size { size_right - bw - 8 } else { size_right };
            let name_max = (right - name_x).max(1);
            g.text(
                name_x,
                v + (row_h - s(18)) / 2,
                g.fit(f.name_str(), name_max),
                0,
                c,
            );
            if show_type {
                g.text(type_x, v + (row_h - s(18)) / 2, sdk::file_kind::label(f.name_str()), 0, sub);
            }
            if show_size {
                g.text(size_right - bw, v + (row_h - s(18)) / 2, btxt.str(), 0, sub);
            }
        }
        if k == 0 {
            g.text(
                x + 24,
                list_y0 + 18,
                if want_trash {
                    "Trash is empty"
                } else {
                    "Choose New file to begin"
                },
                0,
                sub,
            );
        }

        let px = x + w - insp_w - 16;
        let py = list_y0;
        let ph = (foot_top - py - 14).max(120);
        let f = &snap.files[(snap.sel as usize).min(7)];
        let selected = f.name_len > 0 && f.trash() == want_trash;
        g.border_rect(px, py, insp_w, ph, 14, soft, 256, sub, 38);
        if selected {
            let meta_h = s(96).min(ph / 2);
            let preview_h = (ph - meta_h - 14).max(50);
            g.border_rect(px + 12, py + 12, insp_w - 24, preview_h, 10, card, 256, sub, 24);
            let table = preview::separator(f.name_str()).and_then(|sep| {
                preview::table(f.data_str(), sep, |_, _, _| {}).map(|size| (sep, size))
            });
            let is_md = preview::markdown(f.name_str());
            if let Some(image) = sdk::gfx::Bitmaps::parse(f.data_str()) {
                image.paint(
                    g,
                    px + insp_w / 2,
                    py + 12 + preview_h / 2,
                    0,
                    (insp_w - 44).max(0) as usize,
                    (preview_h - 20).max(0) as usize,
                );
            } else if let Some((sep, (_, cols))) = table {
                let width = insp_w - 40;
                let visible = (cols as i32).min((width / s(66)).max(1));
                let cw = width / visible;
                let rh = s(26);
                let lines = (preview_h - 12) / rh;
                let _ = preview::table(f.data_str(), sep, |row, col, value| {
                    if col as i32 >= visible || row as i32 >= lines {
                        return;
                    }
                    let cx = px + 20 + col as i32 * cw;
                    let cy = py + 18 + row as i32 * rh;
                    let bg = if row == 0 { active } else { soft };
                    g.rect(cx, cy, cw - 2, rh - 2, 4, bg, if row % 2 == 0 { 256 } else { 90 });
                    g.text(cx + 5, cy + s(3), g.fit(value, cw - 12), 0, c);
                });
            } else {
                let mut j = 0;
                let max_w = (insp_w - 48).max(40);
                let line_h = s(22);
                let max_lines = ((preview_h - 24) / line_h).max(1);
                for line in f.data_str().lines() {
                    if j >= max_lines {
                        break;
                    }
                    let title = if is_md { preview::heading(line) } else { None };
                    let mut rest = title.unwrap_or(line);
                    loop {
                        if j >= max_lines {
                            break;
                        }
                        let mut part = g.fit(rest, max_w);
                        let mut next_start = part.len();
                        if part.len() < rest.len() {
                            if let Some(sp) = part.bytes().rposition(|b| b == b' ') {
                                if sp > 0 {
                                    part = &rest[..sp];
                                    next_start = sp + 1;
                                }
                            }
                        }
                        g.text(
                            px + 22,
                            py + 20 + j * line_h,
                            part,
                            0,
                            if title.is_some() || (!is_md && j == 0) { accent } else { c },
                        );
                        j += 1;
                        if next_start >= rest.len() {
                            break;
                        }
                        rest = rest[next_start..].trim_start_matches(' ');
                        if rest.is_empty() {
                            break;
                        }
                    }
                }
                if f.data_len == 0 {
                    g.text(px + 22, py + 24, "Empty document", 0, sub);
                }
            }
            let meta_y = py + preview_h + 18;
            if meta_y + s(20) <= py + ph - 4 {
                g.text(px + 14, meta_y, g.fit(f.name_str(), insp_w - 28), 0, c);
            }
            if meta_y + s(44) <= py + ph - 4 {
                g.text(
                    px + 14,
                    meta_y + s(24),
                    g.fit(
                        if f.locked() {
                            "Read only"
                        } else if f.compressed() {
                            "Compressed text"
                        } else if table.is_some() {
                            "Table preview"
                        } else if is_md {
                            "Markdown source"
                        } else {
                            "Editable document"
                        },
                        insp_w - 28,
                    ),
                    0,
                    sub,
                );
            }
            if meta_y + s(68) <= py + ph - 4 {
                let stats = if let Some((_, (rows, cols))) = table {
                    fmt::<48>(format_args!("{} rows  /  {} columns", rows, cols))
                } else {
                    fmt::<48>(format_args!(
                        "{} words  /  {} B",
                        f.data_str().split_ascii_whitespace().count(),
                        f.data_len
                    ))
                };
                g.text(px + 14, meta_y + s(48), g.fit(stats.str(), insp_w - 28), 0, sub);
            }
        } else {
            g.text(px + 22, py + 28, g.fit("Select a file", insp_w - 36), 0, sub);
        }

        g.divider(x + 16, foot_top - 8, w - 32, sub, 42);
        let ab_h = s(34).min(foot_h - 10);
        if snap.mode == 0 {
            let location = fmt::<72>(format_args!(
                "{}   /   {}",
                snap.store_status_str(),
                if want_trash { "Trash" } else { "Home" }
            ));
            let slots = if snap.file_pages > 1 {
                fmt::<32>(format_args!("Page {} / {}    Up or Down", snap.file_page, snap.file_pages))
            } else {
                fmt::<32>(format_args!("{} of {} slots used", used_count, snap.files.len()))
            };
            let left = if layout.inline || !selected { 20 } else if want_trash {
                layout.new_x + 8
            } else {
                layout.new_x + layout.new_w + 16
            };
            let status_y = if layout.inline || !selected {
                foot_top + (ab_h - s(18)) / 2
            } else {
                bar_y + (btn_h - s(18)) / 2
            };
            let sw = g.text_width(slots.str(), 0);
            let mut right = w - 20;
            if right - left >= sw + g.text_width(location.str(), 0) + s(28) {
                right -= sw;
                g.text(right, status_y, slots.str(), 0, sub);
                right -= s(14);
            }
            if right > left {
                g.text(left, status_y, g.fit(location.str(), right - left), 0, c);
            }
        }
        if snap.mode != 0 {
            let label = match snap.mode {
                b'd' => "Copy to",
                b'r' => "Move to",
                _ => "New file",
            };
            g.text(x + 20, foot_top + (ab_h - s(18)) / 2, label, 0, sub);
            let field_x = x + 28 + g.text_width(label, 0);
            let apply_w = s(86);
            g.card(
                field_x,
                foot_top + 2,
                (x + w - apply_w - 24 - field_x).max(60),
                ab_h,
                9,
                card,
                256,
                accent,
                80,
            );
            let nf = fmt::<40>(format_args!("{}_", snap.name_str()));
            let field_w = (w - apply_w - field_x - 44).max(0);
            let mut visible = nf.str();
            while !visible.is_empty() && g.text_width(visible, 0) > field_w {
                visible = &visible[1..];
            }
            g.text(field_x + 10, foot_top + (ab_h - s(18)) / 2, visible, 0, c);
            g.button(
                x + w - apply_w - 16,
                foot_top + 2,
                apply_w,
                ab_h,
                10,
                "Apply",
                crate::sdk::palette::PRIMARY,
                256,
                WHITE,
                crate::sdk::palette::ACCENT,
                95,
            );
        } else if selected {
            let labels = [
                if want_trash { "Restore" } else { "Open" },
                "Move",
                "Copy",
                if f.compressed() { "Unpack" } else { "Pack" },
                if f.locked() { "Unlock" } else { "Lock" },
                if want_trash { "Erase" } else { "Trash" },
            ];
            let step = layout.step;
            let cmd_y = layout.actions_y - TITLE_H;
            let cmd_h = if layout.inline { layout.height } else { ab_h };
            if layout.inline {
                g.rect(layout.actions_x - s(10), cmd_y + 3, 1, cmd_h - 6, 0, sub, 70);
            }
            for (j, label) in labels.iter().enumerate() {
                if want_trash && matches!(j, 1..=3) {
                    continue;
                }
                let u = layout.actions_x + step * j as i32;
                let bw = step - 6;
                let danger = j == 5;
                g.button(
                    u,
                    cmd_y,
                    bw,
                    cmd_h,
                    5,
                    g.fit(label, bw - 4),
                    if danger && dark {
                        0x3a2029
                    } else if danger {
                        0xfbe9ec
                    } else {
                        soft
                    },
                    256,
                    if danger {
                        if dark { 0xff9ea3 } else { 0xb53143 }
                    } else {
                        accent
                    },
                    if danger { 0xd96b78 } else { sub },
                    if danger { 70 } else { 28 },
                );
            }
        }
    }

    fn on_key(&mut self, snap: &GuiSnapshot, sid: u32, code: u8, _mods: u8, ipc_h: usize) {
        if snap.mode == 0 {
            let f = &snap.files[(snap.sel as usize).min(7)];
            let valid = f.name_len > 0 && f.trash() == (snap.trash != 0);
            if code == 3 || code == 24 {
                if valid {
                    write_clipboard(ipc_h, sid, snap, f.name_str().as_bytes());
                }
                return;
            }
            if code == 22 {
                send_clipboard_get(ipc_h, sid, 1, snap.clip_seq);
                send_intent(ipc_h, sid, INTENT_FILE_PASTE, 0, 0, &[]);
                return;
            }
        }
        send_intent(ipc_h, sid, INTENT_FILE_KEY, code as u32, 0, &[]);
    }

    fn on_click(&mut self, snap: &GuiSnapshot, sid: u32, a: i32, b: i32, ipc_h: usize) {
        let w = snap.win_w;
        let wh = snap.win_h;
        let sc = snap.scale_pct.max(100) as i32;
        let s = |v: i32| (v * sc + 50) / 100;
        let foot_h = s(54);
        let foot_top = wh - foot_h;
        if snap.mode != 0 {
            let apply_w = s(86);
            if b >= foot_top && a >= w - apply_w - 16 {
                send_intent(ipc_h, sid, INTENT_FILE_KEY, 13, 0, &[]);
            }
            return;
        }
        let insp_w = (w * 34 / 100).clamp(s(216).min(w / 2), s(360).min(w / 2));
        let list_right = w - insp_w - 28;
        let list_y0 = s(100);
        let row_step = s(36);
        let want_trash = snap.trash != 0;
        let layout = Commands::layout(w, wh, sc, want_trash);
        let cmd_h = if layout.inline { layout.height } else { s(34).min(foot_h - 10) };
        if (layout.actions_y..layout.actions_y + cmd_h).contains(&b) && a >= layout.actions_x {
            let f = &snap.files[(snap.sel as usize).min(7)];
            let offset = a - layout.actions_x;
            if f.name_len == 0 || f.trash() != want_trash || offset % layout.step >= layout.step - 6 {
                return;
            }
            let n = (offset / layout.step) as usize;
            let actions = [13u8, b'r', b'd', b'c', b'p', 144];
            if let Some(&key) = actions.get(n) {
                if !want_trash || matches!(n, 0 | 4 | 5) {
                    send_intent(ipc_h, sid, INTENT_FILE_KEY, key as u32, 0, &[]);
                }
            }
        } else if (layout.top..layout.top + layout.height).contains(&b) {
            if a >= 16 && a < 16 + layout.trash_w {
                send_intent(ipc_h, sid, INTENT_FILE_KEY, b't' as u32, 0, &[]);
            } else if !want_trash && a >= layout.new_x && a < layout.new_x + layout.new_w {
                send_intent(ipc_h, sid, INTENT_FILE_KEY, b'n' as u32, 0, &[]);
            }
        } else if (list_y0 - s(21)..list_y0).contains(&b) && (16..list_right).contains(&a) {
            let name_x = 32 + s(18).min(s(32) - 6);
            let right = list_right - 12;
            let type_x = right - s(188);
            let column = if right - name_x >= s(100) && a >= right - s(72) {
                b'3'
            } else if type_x - name_x >= s(130) && a >= type_x - 6 {
                b'2'
            } else { b'1' };
            send_intent(ipc_h, sid, INTENT_FILE_KEY, column as u32, 0, &[]);
        } else if b >= list_y0 && b < foot_top - 10 && a > 16 && a < list_right {
            let row = (b - list_y0) / row_step + 1;
            if let Some(j) = snap.files.iter().position(|f| i32::from(f.display_row) == row) {
                if snap.sel as usize == j {
                    send_intent(ipc_h, sid, INTENT_FILE_KEY, 13, 0, &[]);
                } else {
                    send_intent(ipc_h, sid, INTENT_FILE_SELECT, j as u32, 0, &[]);
                }
            }
        }
    }
}

#[no_mangle]
pub extern "C" fn app_entry() -> ! {
    let mut app = FilesApp;
    run_app(&mut app)
}
