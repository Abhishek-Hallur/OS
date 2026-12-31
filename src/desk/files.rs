//! Files view (Windows 11 / KDE-inspired list + inspector pane).
//! Hit testing uses the exact same geometry helpers as painting.
use super::*;
const ACTIONS: [u8; 6] = [13, b'r', b'd', b'c', b'p', 144];
fn fit(s: &str, max: i32) -> &str {
    let mut width = 0;
    for (i, b) in s.bytes().enumerate() {
        width += advance(b);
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
        let foot_top = h - 54;
        if self.mode != 0 {
            if b >= foot_top && a > w - 106 {
                self.key(13)
            }
            return;
        }
        let insp_w = (w * 34 / 100).clamp(216, 286);
        let list_right = w - insp_w - 28;
        if (58..94).contains(&b) {
            match a {
                16..=108 => self.key(b't'),
                110..=222 if !self.trash => self.key(b'n'),
                _ => {}
            }
        } else if b >= 100 && b < foot_top - 12 && a > 16 && a < list_right {
            let row = ((b - 100) / 36) as usize;
            let chosen = self.visible_files().nth(row).map(|(j, _)| j);
            if let Some(j) = chosen {
                if self.sel == j {
                    self.key(13)
                } else {
                    self.sel = j
                }
            }
        } else if b >= foot_top && b < foot_top + 38 && a >= 16 && a < w - 16 {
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
        let dark = self.vol.theme == 1;
        let soft = if dark { 0x222c47 } else { 0xe9eef9 };
        let card = if dark { 0x1a2238 } else { 0xfefeff };
        let active = if dark { 0x2f4884 } else { 0xdbe7ff };
        let foot_top = y + h - 54;
        let insp_w = (w * 34 / 100).clamp(216, 286);
        let list_w = w - insp_w - 44;

        // Toolbar row
        g.border_rect(x + 16, y + 59, 92, 31, 9, soft, 256, sub, 30);
        g.text(
            x + 29,
            y + 65,
            if self.trash { "< Home" } else { "Trash   T" },
            0,
            accent,
        );
        if !self.trash {
            g.border_rect(x + 116, y + 59, 102, 31, 9, 0x3864e6, 256, 0x8fb4ff, 95);
            g.text(x + 129, y + 65, "+  New file", 0, WHITE);
        }
        let slot_info = fmt(format_args!(
            "{}   /   {} of 8 slots",
            self.store.status(),
            self.vol.files.iter().filter(|f| f.name.len > 0).count()
        ));
        let sw = Canvas::text_width(slot_info.str(), 0);
        g.text(x + w - sw - 20, y + 65, slot_info.str(), 0, sub);

        // File list rows
        for (k, (j, f)) in self.visible_files().enumerate() {
            let v = y + 100 + 36 * k as i32;
            if v + 32 > foot_top - 10 {
                break;
            }
            if j == self.sel {
                g.border_rect(x + 16, v, list_w, 33, 10, active, 256, accent, 85);
            } else if k % 2 == 0 {
                g.rect(x + 16, v, list_w, 33, 9, soft, 70);
            }
            let col = if f.locked {
                3
            } else if f.compressed {
                4
            } else {
                0
            };
            g.rect(x + 27, v + 7, 15, 19, 4, ACC[col], 256);
            for r in 0..3 {
                g.rect(x + 30, v + 11 + r * 4, 9, 1, 0, WHITE, 200)
            }
            g.text(x + 52, v + 6, fit(f.name.str(), list_w - 118), 0, c);
            let n = if f.compressed {
                crate::codec::pack(f.data.str().as_bytes(), &mut [0; 2048])
            } else {
                f.data.len
            };
            let btxt = fmt(format_args!("{} B", n));
            let bw = Canvas::text_width(btxt.str(), 0);
            g.text(x + 16 + list_w - bw - 12, v + 6, btxt.str(), 0, sub);
        }
        if self.visible_files().next().is_none() {
            g.text(
                x + 24,
                y + 126,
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
        let py = y + 100;
        let ph = (foot_top - py - 14).max(240);
        let f = &self.vol.files[self.sel];
        let selected = f.name.len > 0 && f.trash == self.trash;
        g.border_rect(px, py, insp_w, ph, 14, soft, 256, sub, 38);
        if selected {
            let preview_h = (ph - 102).max(140);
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
                let max_w = insp_w - 48;
                let max_lines = ((preview_h - 32) / 22).max(1);
                for line in f.data.str().lines() {
                    if j >= max_lines {
                        break;
                    }
                    let mut rest = line;
                    loop {
                        if j >= max_lines {
                            break;
                        }
                        let mut part = fit(rest, max_w);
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
                            py + 22 + j * 22,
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
                    g.text(px + 24, py + 28, "Empty document", 0, sub);
                }
            }
            let meta_y = py + preview_h + 22;
            g.text(px + 14, meta_y, fit(f.name.str(), insp_w - 28), 0, c);
            g.text(
                px + 14,
                meta_y + 24,
                if f.locked {
                    "Read only"
                } else if f.compressed {
                    "Compressed text"
                } else {
                    "Editable document"
                },
                0,
                sub,
            );
            g.text(
                px + 14,
                meta_y + 46,
                fmt(format_args!(
                    "{} words   /   {} bytes",
                    f.data.str().split_ascii_whitespace().count(),
                    f.data.len
                ))
                .str(),
                0,
                sub,
            );
        } else {
            g.text(px + 22, py + 34, "Select a document", 0, sub);
        }

        // Bottom action bar
        g.rect(x + 16, foot_top - 8, w - 32, 1, 0, sub, 42);
        if self.mode != 0 {
            let label = match self.mode {
                b'd' => "Copy to",
                b'r' => "Move to",
                _ => "New file",
            };
            g.text(x + 20, foot_top + 9, label, 0, sub);
            g.border_rect(x + 92, foot_top + 2, w - 208, 32, 9, card, 256, accent, 80);
            g.text(
                x + 104,
                foot_top + 8,
                fmt(format_args!("{}_", self.name.str())).str(),
                0,
                c,
            );
            g.border_rect(x + w - 102, foot_top + 2, 86, 33, 10, 0x3864e6, 256, 0x8fb4ff, 95);
            let aw = Canvas::text_width("Apply", 0);
            g.text(x + w - 102 + (86 - aw) / 2, foot_top + 8, "Apply", 0, WHITE);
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
                g.border_rect(
                    u,
                    foot_top + 2,
                    bw,
                    34,
                    10,
                    if danger && dark {
                        0x3a2029
                    } else if danger {
                        0xfbe9ec
                    } else {
                        soft
                    },
                    256,
                    if danger { 0xd96b78 } else { sub },
                    if danger { 70 } else { 28 },
                );
                let len = Canvas::text_width(label, 0);
                g.text(
                    u + (bw - len) / 2,
                    foot_top + 9,
                    label,
                    0,
                    if danger {
                        if dark {
                            0xff9ea3
                        } else {
                            0xb53143
                        }
                    } else {
                        accent
                    },
                );
            }
        }
    }
}
