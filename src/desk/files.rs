//! Kernel-side validation & state transitions for Files intents.
use super::*;
#[path = "../../apps/gui_sdk/file_kind.rs"]
mod file_kind;

pub(super) struct FilePage {
    pub slots: [usize; 8],
    pub number: u8,
    pub count: u8,
}

impl Desk {
    // Sort display indices only. Writer, clipboard and storage hold stable slots.
    fn file_order(&self) -> ([usize; 8], usize) {
        let mut order = [8; 8];
        let mut sizes = [0; 8];
        let mut len = 0;
        let column = self.file_sort & 3;
        for (slot, file) in self.vol.files.iter().enumerate() {
            if file.name.len == 0 || file.trash != self.trash { continue; }
            order[len] = slot;
            len += 1;
            if column == 3 {
                sizes[slot] = if file.compressed {
                    crate::codec::pack(file.data.str().as_bytes(), &mut [0; 2048])
                } else { file.data.len };
            }
        }
        if column != 0 {
            order[..len].sort_unstable_by(|&a, &b| {
                let left = self.vol.files[a].name.str();
                let right = self.vol.files[b].name.str();
                let names = left.bytes().map(|c| c.to_ascii_lowercase())
                    .cmp(right.bytes().map(|c| c.to_ascii_lowercase()));
                let result = match column {
                    2 => file_kind::label(left).cmp(file_kind::label(right)).then(names),
                    3 => sizes[a].cmp(&sizes[b]).then(names),
                    _ => names,
                }.then(a.cmp(&b));
                if self.file_sort & 4 != 0 { result.reverse() } else { result }
            });
        }
        (order, len)
    }

    pub(super) fn file_page(&self) -> FilePage {
        let (order, len) = self.file_order();
        let pos = order[..len].iter().position(|&i| i == self.sel).unwrap_or(0);
        let space = self.win_height(0) - self.sc(54) - 10 - self.sc(100) - self.sc(32);
        let rows = (1 + space.max(0) / self.sc(36)).min(8) as usize;
        let start = pos / rows * rows;
        let n = rows.min(len - start);
        let mut slots = [8; 8];
        slots[..n].copy_from_slice(&order[start..start + n]);
        FilePage { slots, number: (pos / rows + 1) as u8, count: len.div_ceil(rows) as u8 }
    }

    pub(super) fn apply_file_select(&mut self, sel: usize) {
        if sel < 8 {
            let f = &self.vol.files[sel];
            if f.name.len > 0 && f.trash == self.trash {
                self.sel = sel;
            }
        }
    }

    pub(super) fn apply_file_name_edit(&mut self, mode: u8, name: &[u8]) {
        if matches!(mode, 0 | b'n' | b'd' | b'r') {
            self.mode = mode;
            if let Ok(s) = core::str::from_utf8(name) {
                self.name.set(s);
            }
        }
    }

    pub(super) fn apply_file_key(&mut self, c: u8) {
        if self.mode != 0 {
            if c == 27 {
                self.mode = 0;
                return;
            }
            if c != 13 {
                self.name.edit(c);
                return;
            }
            let s = self.name.str();
            if self.vol.valid(s) {
                if self.mode == b'r' {
                    self.vol.files[self.sel].name.set(s)
                } else {
                    let data = self.vol.files[self.sel].data;
                    if let Some(i) = self
                        .vol
                        .add(s, if self.mode == b'd' { data.str() } else { "" })
                    {
                        self.sel = i
                    } else {
                        self.notice.set("Volume full.");
                        self.mode = 0;
                        self.raise(7);
                        return;
                    }
                }
                self.mode = 0;
                log("FILE\n")
            } else {
                self.notice
                    .set("Choose a unique name without empty path parts.");
                self.raise(7)
            }
            return;
        }
        if (b'1'..=b'3').contains(&c) {
            let col = c - b'0';
            self.file_sort = if self.file_sort == col { col | 4 } else { col };
            log("FILE_SORT\n");
            return;
        }
        if matches!(c, 142 | 143) {
            let (order, len) = self.file_order();
            if len > 0 {
                let next = match order[..len].iter().position(|&i| i == self.sel) {
                    Some(pos) if c == 142 => (pos + len - 1) % len,
                    Some(pos) => (pos + 1) % len,
                    None => 0,
                };
                self.sel = order[next];
            }
            return;
        }
        let f = &mut self.vol.files[self.sel];
        let valid = f.name.len > 0 && f.trash == self.trash;
        if valid && c == b'p' {
            f.locked = !f.locked;
            log("ATTR\n");
            return;
        }
        if valid && f.locked && (c == 144 || c == b'r' || c == b'c') {
            self.notice.set("Read only. Press P in Files to unlock.");
            self.raise(7);
            return;
        }
        match c {
            b'c' if valid && !self.trash => {
                f.compressed = !f.compressed;
                log("COMPRESSION\n")
            }
            b't' => {
                self.trash = !self.trash;
                self.sel = self
                    .vol
                    .files
                    .iter()
                    .position(|f| f.name.len > 0 && f.trash == self.trash)
                    .unwrap_or(0)
            }
            b'n' | b'd' | b'r' if !self.trash && (c == b'n' || valid) => {
                self.mode = c;
                self.name.len = 0
            }
            144 if valid => {
                if self.trash {
                    f.name.len = 0;
                    f.data.len = 0;
                    f.trash = false
                } else {
                    f.trash = true
                }
                if self.sel == self.doc {
                    self.close(1)
                }
            }
            13 if valid => {
                if self.trash {
                    f.trash = false
                } else {
                    self.open_default(self.sel)
                }
            }
            _ => {}
        }
    }
}
