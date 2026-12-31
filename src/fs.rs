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
    pub locked: bool,
    pub compressed: bool,
}
pub struct Volume {
    pub files: [File; 8],
    pub installed: [bool; 2],
    pub large: bool,
    pub reduced: bool,
    pub theme: usize,
    pub ui_scale: u8,
    pub pref_w: u16,
    pub pref_h: u16,
    pub online: bool,
    pub enabled: [bool; 11],
}
impl Volume {
    pub fn empty() -> Self {
        Self {
            installed: [true; 2],
            large: false,
            reduced: false,
            theme: 0,
            ui_scale: 0,
            pref_w: 0,
            pref_h: 0,
            online: true,
            enabled: [true; 11],
            files: [File {
                name: Text::empty(),
                data: Text::empty(),
                trash: false,
                locked: false,
                compressed: false,
            }; 8],
        }
    }
    pub fn new() -> Self {
        let mut v = Self::empty();
        crate::fat::import(include_bytes!("../out/seed.img"), &mut v).expect("bad boot volume");
        crate::hal::log("FAT12\n");
        v
    }
    pub fn find(&self, s: &str) -> Option<usize> {
        self.files
            .iter()
            .position(|f| f.name.len > 0 && f.name.str() == s)
    }
    pub fn valid(&self, s: &str) -> bool {
        !s.is_empty()
            && s.len() <= 24
            && s.bytes().all(|c| (32..127).contains(&c))
            && s.split('/').all(|x| !matches!(x, "" | "." | ".."))
            && self.find(s).is_none()
    }
    pub fn add(&mut self, name: &str, s: &str) -> Option<usize> {
        if !self.valid(name) {
            return None;
        }
        let i = self.files.iter().position(|f| f.name.len == 0)?;
        self.files[i].locked = false;
        self.files[i].compressed = false;
        self.files[i].name.set(name);
        self.files[i].data.set(s);
        Some(i)
    }
}
