//! Files view. Hit testing uses the same geometry as the row and action painters.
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
    pub(super) fn file_click(&mut self, a: i32, b: i32, w: i32) {
        if self.mode != 0 {
            if b >= 389 && a > w - 98 {
                self.key(13)
            }
            return;
        }
        if (59..93).contains(&b) {
            match a {
                14..=102 => self.key(b't'),
                104..=207 if !self.trash => self.key(b'n'),
                _ => {}
            }
        } else if (100..372).contains(&b) && a > 14 && a < w - 242 {
            let row = ((b - 100) / 34) as usize;
            let chosen = self.visible_files().nth(row).map(|(j, _)| j);
            if let Some(j) = chosen {
                if self.sel == j {
                    self.key(13)
                } else {
                    self.sel = j
                }
            }
        } else if (389..429).contains(&b) && a >= 14 && a < w - 14 {
            let n = ((a - 14) / ((w - 28) / 6)) as usize;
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
        c: u32,
        sub: u32,
        accent: u32,
    ) {
        let dark = self.vol.theme == 1;
        let soft = if dark { 0x29324e } else { 0xe9eef9 };
        let card = if dark { 0x212b44 } else { 0xfefeff };
        let active = if dark { 0x375292 } else { 0xdee8ff };
        g.rect(x + 14, y + 61, 87, 30, 9, soft, 256);
        g.text(
            x + 27,
            y + 66,
            if self.trash { "< Home" } else { "Trash   T" },
            0,
            accent,
        );
        if !self.trash {
            g.rect(x + 108, y + 61, 97, 30, 9, 0x3a62db, 256);
            g.text(x + 121, y + 66, "+  New file", 0, WHITE);
        }
        g.text(
            x + w - 223,
            y + 66,
            fmt(format_args!(
                "{}   /   {} of 8 slots",
                self.store.status(),
                self.vol.files.iter().filter(|f| f.name.len > 0).count()
            ))
            .str(),
            0,
            sub,
        );
        let width = w - 258;
        for (k, (j, f)) in self.visible_files().enumerate() {
            let v = y + 100 + 34 * k as i32;
            if j == self.sel {
                g.rect(x + 14, v, width, 32, 9, active, 256)
            }
            let col = if f.locked {
                3
            } else if f.compressed {
                4
            } else {
                0
            };
            g.rect(x + 25, v + 7, 14, 18, 3, ACC[col], 256);
            for r in 0..3 {
                g.rect(x + 28, v + 11 + r * 4, 8, 1, 0, WHITE, 205)
            }
            g.text(x + 50, v + 6, fit(f.name.str(), width - 115), 0, c);
            let n = if f.compressed {
                crate::codec::pack(f.data.str().as_bytes(), &mut [0; 2048])
            } else {
                f.data.len
            };
            g.text(
                x + width - 48,
                v + 6,
                fmt(format_args!("{} B", n)).str(),
                0,
                sub,
            );
        }
        if self.visible_files().next().is_none() {
            g.text(
                x + 22,
                y + 125,
                if self.trash {
                    "Trash is empty"
                } else {
                    "Choose New file to begin"
                },
                0,
                sub,
            );
        }
        let a = x + w - 231;
        let f = &self.vol.files[self.sel];
        let selected = f.name.len > 0 && f.trash == self.trash;
        g.rect(a - 4, y + 101, 219, 269, 14, soft, 256);
        if selected {
            g.rect(a + 9, y + 114, 193, 162, 9, card, 256);
            if let Some(image) = crate::media::Bitmaps::parse(f.data.str()) {
                image.paint(g, a + 105, y + 193, 0, 166, 142);
            } else {
                let mut j = 0;
                for line in f.data.str().lines().take(6) {
                    let mut line = line;
                    loop {
                        if j == 6 {
                            break;
                        }
                        let part = fit(line, 164);
                        g.text(
                            a + 21,
                            y + 126 + j * 23,
                            part,
                            0,
                            if j == 0 { accent } else { c },
                        );
                        j += 1;
                        if part.len() == line.len() {
                            break;
                        }
                        line = &line[part.len()..];
                    }
                }
                if f.data.len == 0 {
                    g.text(a + 24, y + 132, "Empty document", 0, sub);
                }
            }
            g.text(a + 12, y + 287, fit(f.name.str(), 183), 0, c);
            g.text(
                a + 12,
                y + 311,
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
                a + 12,
                y + 335,
                fmt(format_args!(
                    "{} words    /    {} bytes",
                    f.data.str().split_ascii_whitespace().count(),
                    f.data.len
                ))
                .str(),
                0,
                sub,
            );
        } else {
            g.text(a + 20, y + 134, "Select a document", 0, sub);
        }
        g.rect(x + 16, y + 380, w - 32, 1, 0, sub, 45);
        if self.mode != 0 {
            let label = match self.mode {
                b'd' => "Copy to",
                b'r' => "Move to",
                _ => "New file",
            };
            g.text(x + 18, y + 399, label, 0, sub);
            g.text(
                x + 94,
                y + 399,
                fmt(format_args!("{}_", self.name.str())).str(),
                0,
                c,
            );
            g.rect(x + w - 95, y + 392, 79, 33, 10, 0x3864db, 256);
            g.text(x + w - 78, y + 398, "Apply", 0, WHITE);
        } else if selected {
            let labels = [
                if self.trash { "Restore" } else { "Open" },
                "Move",
                "Copy",
                if f.compressed { "Unpack" } else { "Pack" },
                if f.locked { "Unlock" } else { "Lock" },
                if self.trash { "Erase" } else { "Trash" },
            ];
            let step = (w - 28) / 6;
            for (j, label) in labels.iter().enumerate() {
                if self.trash && matches!(j, 1..=3) {
                    continue;
                }
                let u = x + 14 + step * j as i32;
                g.rect(u, y + 392, step - 5, 34, 10, soft, 256);
                let len: i32 = label.bytes().map(advance).sum();
                g.text(
                    u + (step - 5 - len) / 2,
                    y + 399,
                    label,
                    0,
                    if j == 5 {
                        if dark {
                            0xff9a91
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
