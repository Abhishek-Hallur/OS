//! Kernel-side validation & state transitions for Files intents.
use super::*;

impl Desk {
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
            142 | 143 => {
                for _ in 0..8 {
                    self.sel = (self.sel + if c == 142 { 7 } else { 1 }) % 8;
                    let f = &self.vol.files[self.sel];
                    if f.name.len > 0 && f.trash == self.trash {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
}
