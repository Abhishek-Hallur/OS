use core::fmt::{Arguments, Write};
#[derive(Clone, Copy)]
pub struct Text<const N: usize> {
    buf: [u8; N],
    pub len: usize,
}
impl<const N: usize> Text<N> {
    pub const fn empty() -> Self {
        Self {
            buf: [0; N],
            len: 0,
        }
    }
    pub fn str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap()
    }
    pub fn insert(&mut self, pos: usize, c: u8) {
        if self.len < N && pos <= self.len && (c.is_ascii_graphic() || c == 32 || c == 10) {
            self.buf.copy_within(pos..self.len, pos + 1);
            self.buf[pos] = c;
            self.len += 1
        }
    }
    pub fn remove(&mut self, pos: usize) {
        if pos < self.len {
            self.buf.copy_within(pos + 1..self.len, pos);
            self.len -= 1
        }
    }
    pub fn edit(&mut self, c: u8) {
        if c == 8 {
            self.remove(self.len.wrapping_sub(1))
        } else if (32..127).contains(&c) {
            self.insert(self.len, c)
        }
    }
    pub fn set(&mut self, s: &str) {
        self.len = 0;
        let _ = self.write_str(s);
    }
}
impl<const N: usize> Write for Text<N> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for b in s.bytes() {
            self.insert(self.len, b)
        }
        Ok(())
    }
}
pub fn fmt(a: Arguments) -> Text<96> {
    let mut t = Text::empty();
    let _ = t.write_fmt(a);
    t
}
#[derive(Clone, Copy)]
pub struct File {
    pub name: Text<24>,
    pub data: Text<2048>,
    pub trash: bool,
}
pub struct Volume {
    pub files: [File; 8],
}
impl Volume {
    pub fn new() -> Self {
        let mut v = Self {
            files: [File {
                name: Text::empty(),
                data: Text::empty(),
                trash: false,
            }; 8],
        };
        for (name,s) in [
        ("Welcome.txt","Welcome to Luma\n\nF1 through F10 open the dock apps.\nF11 switches desks. F12 finds apps and files.\n\nDrag a title bar or use Ctrl+L / Ctrl+R to snap.\nTab raises the next window. Esc closes it.\n\nThis session lives in RAM. Reboot clears edits."),
        ("Shortcuts.txt","Files\nN creates a file. R renames. D duplicates.\nDelete moves a file to Trash. T opens Trash.\nReturn opens a file or restores it from Trash.\n\nWriter\nChanges are live. Use Left and Right to edit."),
        ("Ideas.md","# Ideas\n\n- Explore the second desktop\n- Try help in Terminal"),
        ("Journal.txt","Today I built a new world.\n")
    ]{v.add(name,s);}
        v
    }
    pub fn find(&self, s: &str) -> Option<usize> {
        self.files
            .iter()
            .position(|f| f.name.len > 0 && f.name.str() == s)
    }
    pub fn valid(&self, s: &str) -> bool {
        !s.is_empty() && s.len() <= 24 && !s.contains('/') && self.find(s).is_none()
    }
    pub fn add(&mut self, name: &str, s: &str) -> Option<usize> {
        if !self.valid(name) {
            return None;
        }
        let i = self.files.iter().position(|f| f.name.len == 0)?;
        self.files[i].name.set(name);
        self.files[i].data.set(s);
        Some(i)
    }
}
