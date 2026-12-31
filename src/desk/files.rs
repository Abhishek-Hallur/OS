//! Files view (Windows 11 / KDE-inspired list + inspector pane).
//! Hit testing uses the exact same scaled geometry helpers as painting.
use super::*;
const ACTIONS: [u8; 6] = [13, b'r', b'd', b'c', b'p', 144];
fn fit(s: &str, max: i32, sc: usize) -> &str {
    let mut width = 0;
    for (i, b) in s.bytes().enumerate() {
        width += Canvas::text_width_scaled(
            core::str::from_utf8(core::slice::from_ref(&b)).unwrap_or(" "),
            0,
            sc,
        );
        if width > max {
            return &s[..i];
        }
    }
    s
}
impl Desk {
    fn visible_files(&self) -> impl Iterator<Item = (usize, &File)> {
        self.vol
            .files
            .iter()
            .enumerate()
            .filter(|(_, f)| f.name.len > 0 && f.trash == self.trash)
    }
    pub(super) fn file_click(&mut self, a: i32, b: i32, w: i32, h: i32) {
        let s = |v: i32| self.sc(v);
        let foot_h = s(54);
        let foot_top = h - foot_h;
        if self.mode != 0 {
            if b >= foot_top && a > w - s(106) {
                self.key(13)
            }
            return;
        }
        let insp_w = (w * 34 / 100).clamp(s(216).min(w / 2), s(360).min(w / 2));
        let list_right = w - insp_w - 28;
        let bar_y0 = s(56);
        let bar_y1 = bar_y0 + s(34);
        let list_y0 = bar_y1 + s(10);
        let row_step = s(36);
        if (bar_y0..bar_y1).contains(&b) {
            let trash_w = s(92);
            let new_x = 16 + trash_w + 8;
            let new_w = s(108);
            if a >= 16 && a < 16 + trash_w {
                self.key(b't')
            } else if !self.trash && a >= new_x && a < new_x + new_w {
                self.key(b'n')
            }
        } else if b >= list_y0 && b < foot_top - 10 && a > 16 && a < list_right {
            let row = ((b - list_y0) / row_step) as usize;
            let chosen = self.visible_files().nth(row).map(|(j, _)| j);
            if let Some(j) = chosen {
                if self.sel == j {
                    self.key(13)
                } else {
                    self.sel = j
                }
            }
        } else if b >= foot_top && b < foot_top + s(38) && a >= 16 && a < w - 16 {
            let n = ((a - 16) / ((w - 32) / 6)) as usize;
            if let Some(&key) = ACTIONS.get(n) {
                if !self.trash || matches!(n, 0 | 4 | 5) {
                    self.key(key)
                }
            }
        }
    }
    pub(super) fn file_paint(
        &self,
        g: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        c: u32,
        sub: u32,
        accent: u32,
    ) {
        let sc = g.scale_pct.max(100);
        let s = |v: i32| self.sc(v);
        let dark = self.vol.theme == 1;
        let soft = if dark { 0x222c47 } else { 0xe9eef9 };
        let card = if dark { 0x1a2238 } else { 0xfefeff };
        let active = if dark { 0x2f4884 } else { 0xdbe7ff };
        let foot_h = s(54);
        let foot_top = y + h - foot_h;
        let insp_w = (w * 34 / 100).clamp(s(216).min(w / 2), s(360).min(w / 2));
        let list_w = (w - insp_w - 44).max(120);

        // Toolbar row
        let bar_y = y + s(56);
        let btn_h = s(31);
        let trash_lbl = if self.trash { "< Home" } else { "Trash  T" };
        let trash_w = Canvas::text_width_scaled(trash_lbl, 0, sc) + s(24);
        ui::button(g, x + 16, bar_y, trash_w, btn_h, 9, trash_lbl, soft, 256, accent, sub, 30);
        let new_x = x + 16 + trash_w + 8;
        let new_lbl = "+  New file";
        let new_w = Canvas::text_width_scaled(new_lbl, 0, sc) + s(24);
        if !self.trash {
            ui::button(g, new_x, bar_y, new_w, btn_h, 9, new_lbl, 0x3864e6, 256, WHITE, 0x8fb4ff, 95);
        }
        let slot_info = fmt(format_args!(
            "{}  /  {} of 8",
            self.store.status(),
            self.vol.files.iter().filter(|f| f.name.len > 0).count()
        ));
        let sw = Canvas::text_width_scaled(slot_info.str(), 0, sc);
        let min_slot_x = if self.trash { new_x } else { new_x + new_w + 10 };
        if x + w - sw - 20 >= min_slot_x {
            g.text(x + w - sw - 20, bar_y + (btn_h - s(18)) / 2, slot_info.str(), 0, sub);
        }

        // File list rows
        let list_y0 = bar_y + btn_h + s(13);
        let row_step = s(36);
        let row_h = s(32);
        for (k, (j, f)) in self.visible_files().enumerate() {
            let v = list_y0 + row_step * k as i32;
            if v + row_h > foot_top - 10 {
                break;
            }
            if j == self.sel {
                g.border_rect(x + 16, v, list_w, row_h, 10, active, 256, accent, 85);
            } else if k % 2 == 0 {
                g.rect(x + 16, v, list_w, row_h, 9, soft, 70);
            }
            let col = if f.locked {
                3
            } else if f.compressed {
                4
            } else {
                0
            };
            let ic_w = s(14).min(row_h - 8);
            let ic_h = s(18).min(row_h - 6);
            g.rect(x + 26, v + (row_h - ic_h) / 2, ic_w, ic_h, 3, ACC[col], 256);
            let n = if f.compressed {
                crate::codec::pack(f.data.str().as_bytes(), &mut [0; 2048])
            } else {
                f.data.len
            };
            let btxt = fmt(format_args!("{} B", n));
            let bw = Canvas::text_width_scaled(btxt.str(), 0, sc);
            let name_x = x + 32 + ic_w;
            let name_max = (list_w - (name_x - (x + 16)) - bw - 20).max(20);
            g.text(name_x, v + (row_h - s(18)) / 2, fit(f.name.str(), name_max, sc), 0, c);
            g.text(x + 16 + list_w - bw - 12, v + (row_h - s(18)) / 2, btxt.str(), 0, sub);
        }
        if self.visible_files().next().is_none() {
            g.text(
                x + 24,
                list_y0 + 18,
                if self.trash {
                    "Trash is empty"
                } else {
                    "Choose New file to begin"
                },
                0,
                sub,
            );
        }

        // Right inspector preview pane
        let px = x + w - insp_w - 16;
        let py = list_y0;
        let ph = (foot_top - py - 14).max(160);
        let f = &self.vol.files[self.sel];
        let selected = f.name.len > 0 && f.trash == self.trash;
        g.border_rect(px, py, insp_w, ph, 14, soft, 256, sub, 38);
        if selected {
            let meta_h = s(96).min(ph / 2);
            let preview_h = (ph - meta_h - 14).max(60);
            g.border_rect(px + 12, py + 12, insp_w - 24, preview_h, 10, card, 256, sub, 24);
            if let Some(image) = crate::media::Bitmaps::parse(f.data.str()) {
                image.paint(
                    g,
                    px + insp_w / 2,
                    py + 12 + preview_h / 2,
                    0,
                    (insp_w - 44).max(0) as usize,
                    (preview_h - 20).max(0) as usize,
                );
            } else {
                let mut j = 0;
                let max_w = (insp_w - 48).max(40);
                let line_h = s(22);
                let max_lines = ((preview_h - 24) / line_h).max(1);
                for line in f.data.str().lines() {
                    if j >= max_lines {
                        break;
                    }
                    let mut rest = line;
                    loop {
                        if j >= max_lines {
                            break;
                        }
                        let mut part = fit(rest, max_w, sc);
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
                            if j == 0 { accent } else { c },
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
                if f.data.len == 0 {
                    g.text(px + 22, py + 24, "Empty document", 0, sub);
                }
            }
            let meta_y = py + preview_h + 18;
            if meta_y + s(20) <= py + ph - 4 {
                g.text(px + 14, meta_y, fit(f.name.str(), insp_w - 28, sc), 0, c);
            }
            if meta_y + s(44) <= py + ph - 4 {
                g.text(
                    px + 14,
                    meta_y + s(24),
                    fit(
                        if f.locked {
                            "Read only"
                        } else if f.compressed {
                            "Compressed text"
                        } else {
                            "Editable document"
                        },
                        insp_w - 28,
                        sc,
                    ),
                    0,
                    sub,
                );
            }
            if meta_y + s(68) <= py + ph - 4 {
                let stats = fmt(format_args!(
                    "{} words  /  {} B",
                    f.data.str().split_ascii_whitespace().count(),
                    f.data.len
                ));
                g.text(px + 14, meta_y + s(48), fit(stats.str(), insp_w - 28, sc), 0, sub);
            }
        } else {
            g.text(px + 22, py + 28, fit("Select a file", insp_w - 36, sc), 0, sub);
        }

        // Bottom action bar
        ui::divider(g, x + 16, foot_top - 8, w - 32, sub, 42);
        let ab_h = s(34).min(foot_h - 10);
        if self.mode != 0 {
            let label = match self.mode {
                b'd' => "Copy to",
                b'r' => "Move to",
                _ => "New file",
            };
            g.text(x + 20, foot_top + (ab_h - s(18)) / 2, label, 0, sub);
            let field_x = x + 28 + Canvas::text_width_scaled(label, 0, sc);
            let apply_w = s(86);
            ui::card(g, field_x, foot_top + 2, (x + w - apply_w - 24 - field_x).max(60), ab_h, 9, card, 256, accent, 80);
            g.text(
                field_x + 10,
                foot_top + (ab_h - s(18)) / 2,
                fmt(format_args!("{}_", self.name.str())).str(),
                0,
                c,
            );
            ui::button(g, x + w - apply_w - 16, foot_top + 2, apply_w, ab_h, 10, "Apply", 0x3864e6, 256, WHITE, 0x8fb4ff, 95);
        } else if selected {
            let labels = [
                if self.trash { "Restore" } else { "Open" },
                "Move",
                "Copy",
                if f.compressed { "Unpack" } else { "Pack" },
                if f.locked { "Unlock" } else { "Lock" },
                if self.trash { "Erase" } else { "Trash" },
            ];
            let step = (w - 32) / 6;
            for (j, label) in labels.iter().enumerate() {
                if self.trash && matches!(j, 1..=3) {
                    continue;
                }
                let u = x + 16 + step * j as i32;
                let bw = step - 6;
                let danger = j == 5;
                ui::button(
                    g,
                    u,
                    foot_top + 2,
                    bw,
                    ab_h,
                    10,
                    label,
                    if danger && dark {
                        0x3a2029
                    } else if danger {
                        0xfbe9ec
                    } else {
                        soft
                    },
                    256,
                    if danger {
                        if dark {
                            0xff9ea3
                        } else {
                            0xb53143
                        }
                    } else {
                        accent
                    },
                    if danger { 0xd96b78 } else { sub },
                    if danger { 70 } else { 28 },
                );
            }
        }
    }
}
