//! FAT12/16/32 filesystem access backed by `fatfs` (`starry-fatfs` `no_std` + `alloc`).
use crate::fs::{Text, Volume};
use fatfs::{FileSystem, FsOptions, IoBase, Read, Seek, SeekFrom, Write};

struct SliceReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> SliceReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }
}

impl IoBase for SliceReader<'_> {
    type Error = ();
}

impl Read for SliceReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, Self::Error> {
        let avail = self.data.len().saturating_sub(self.pos);
        let n = avail.min(buf.len());
        buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

impl Write for SliceReader<'_> {
    fn write(&mut self, _buf: &[u8]) -> Result<usize, Self::Error> {
        Err(())
    }
    fn flush(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }
}

impl Seek for SliceReader<'_> {
    fn seek(&mut self, pos: SeekFrom) -> Result<u64, Self::Error> {
        let next = match pos {
            SeekFrom::Start(n) => n as i64,
            SeekFrom::End(n) => self.data.len() as i64 + n,
            SeekFrom::Current(n) => self.pos as i64 + n,
        };
        if next < 0 || next as usize > self.data.len() {
            return Err(());
        }
        self.pos = next as usize;
        Ok(self.pos as u64)
    }
}

fn title_case_83(raw: &str) -> Option<Text<24>> {
    if raw.is_empty() || raw.len() > 24 {
        return None;
    }
    let mut name = Text::<24>::empty();
    for (i, b) in raw.bytes().enumerate() {
        name.edit(if i == 0 {
            b.to_ascii_uppercase()
        } else {
            b.to_ascii_lowercase()
        });
    }
    Some(name)
}

pub fn import(d: &[u8], v: &mut Volume) -> Option<()> {
    let fs = FileSystem::new(SliceReader::new(d), FsOptions::new()).ok()?;
    let root = fs.root_dir();
    for entry in root.iter() {
        let entry = entry.ok()?;
        if !entry.is_file() {
            continue;
        }
        let fname = entry.file_name();
        let name = title_case_83(&fname)?;
        let len = entry.len() as usize;
        if len > 2048 {
            return None;
        }
        let mut buf = [0u8; 2048];
        let mut file = entry.to_file();
        let mut read_total = 0usize;
        while read_total < len {
            let n = file.read(&mut buf[read_total..len]).ok()?;
            if n == 0 {
                return None;
            }
            read_total += n;
        }
        v.add(name.str(), core::str::from_utf8(&buf[..len]).ok()?)?;
    }
    Some(())
}

#[cfg(user_probe)]
struct SliceCursor<'a> {
    data: &'a mut [u8],
    pos: usize,
}

#[cfg(user_probe)]
impl<'a> SliceCursor<'a> {
    fn new(data: &'a mut [u8]) -> Self {
        Self { data, pos: 0 }
    }
}

#[cfg(user_probe)]
impl IoBase for SliceCursor<'_> {
    type Error = ();
}

#[cfg(user_probe)]
impl Read for SliceCursor<'_> {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, Self::Error> {
        let avail = self.data.len().saturating_sub(self.pos);
        let n = avail.min(buf.len());
        buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

#[cfg(user_probe)]
impl Write for SliceCursor<'_> {
    fn write(&mut self, buf: &[u8]) -> Result<usize, Self::Error> {
        let avail = self.data.len().saturating_sub(self.pos);
        let n = avail.min(buf.len());
        if n == 0 && !buf.is_empty() {
            return Err(());
        }
        self.data[self.pos..self.pos + n].copy_from_slice(&buf[..n]);
        self.pos += n;
        Ok(n)
    }

    fn flush(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }
}

#[cfg(user_probe)]
impl Seek for SliceCursor<'_> {
    fn seek(&mut self, pos: SeekFrom) -> Result<u64, Self::Error> {
        let next = match pos {
            SeekFrom::Start(n) => n as i64,
            SeekFrom::End(n) => self.data.len() as i64 + n,
            SeekFrom::Current(n) => self.pos as i64 + n,
        };
        if next < 0 || next as usize > self.data.len() {
            return Err(());
        }
        self.pos = next as usize;
        Ok(self.pos as u64)
    }
}

#[cfg(user_probe)]
pub fn tests() {
    extern crate alloc;
    let mut disk = alloc::vec![0u8; 128 * 512];
    {
        let mut cursor = SliceCursor::new(&mut disk);
        fatfs::format_volume(&mut cursor, fatfs::FormatVolumeOptions::new()).unwrap();
    }
    let fs = FileSystem::new(SliceCursor::new(&mut disk), FsOptions::new()).unwrap();
    let root = fs.root_dir();
    root.create_dir("DOCS").unwrap();
    {
        let mut f = root.create_file("DOCS/HELLO.TXT").unwrap();
        f.write_all(b"luma-fatfs").unwrap();
    }
    {
        let mut f = root.open_file("DOCS/HELLO.TXT").unwrap();
        let mut out = [0u8; 16];
        let n = f.read(&mut out).unwrap();
        assert_eq!(&out[..n], b"luma-fatfs");
    }
    crate::hal::log("FATFS_OK\n");
}
