#![allow(dead_code)]
extern crate alloc;
use alloc::{
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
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
    pub fn file_command(&mut self, op: &str, args: &str) -> &'static str {
        // One whitespace-free source followed by the full destination path.
        let (src, dst) = if matches!(op, "cp" | "mv") {
            let Some((src, dst)) = args.split_once(' ') else {
                return "Expected source and destination";
            };
            (src, dst.trim())
        } else {
            (args, "")
        };
        let Some(i) = self.find(src) else { return "File unavailable" };
        if self.files[i].trash != (op == "restore") {
            return "File unavailable";
        }
        if self.files[i].locked && op != "cp" {
            return "Read only";
        }
        if matches!(op, "cp" | "mv") && !self.valid(dst) {
            return "Invalid or existing destination";
        }
        match op {
            "cp" => {
                let data = self.files[i].data;
                if self.add(dst, data.str()).is_none() {
                    return "Volume full";
                }
                "Copied"
            }
            "mv" => {
                self.files[i].name.set(dst);
                "Moved"
            }
            "trash" => {
                self.files[i].trash = true;
                "Moved to Trash"
            }
            "restore" => {
                self.files[i].trash = false;
                "Restored"
            }
            _ => "Invalid command",
        }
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

// ============================================================================
// LumaFS v2: Journaled Extent-Based Hierarchical Filesystem (Zone B, LBA 128+)
// ============================================================================

pub const SECTOR_SIZE: usize = 512;
pub const BLOCK_SIZE: usize = 4096;
pub const SECTORS_PER_BLOCK: u64 = 8;

pub const SB_PRIMARY_LBA: u64 = 128;
pub const SB_MIRROR_LBA: u64 = 129;
pub const WAL_START_LBA: u64 = 136;
pub const WAL_BLOCKS: usize = 8;
pub const WAL_DATA_BLOCKS: usize = 6;
pub const DATA_START_LBA: u64 = 200;

pub const LUMAV2_MAGIC: [u8; 8] = *b"LUMAV2\0\0";
pub const LUMAV2_VERSION: u32 = 1;
const WAL_BEGIN_MAGIC: [u8; 8] = *b"LUMAWALB";
const WAL_COMMIT_MAGIC: [u8; 8] = *b"LUMAWALC";

pub const BITMAP_BLK: u32 = 0;
pub const INODE_TABLE_BLK: u32 = 1;
pub const INODE_BLOCKS: u32 = 8;
pub const INODES_PER_BLOCK: usize = BLOCK_SIZE / 256; // 16
pub const MAX_INODES: usize = (INODE_BLOCKS as usize) * INODES_PER_BLOCK; // 128
pub const DATA_FIRST_BLK: u32 = INODE_TABLE_BLK + INODE_BLOCKS; // 9

pub const ROOT_INO: u32 = 1;
pub const TRASH_INO: u32 = 2;

pub const MAX_PATH_LEN: usize = 255;
pub const MAX_NAME_LEN: usize = 96;
pub const INLINE_EXTENTS: usize = 13;
pub const INDIRECT_EXTENTS: usize = BLOCK_SIZE / 8; // 512

pub const FLAG_TRASH: u8 = 1 << 0;
pub const FLAG_LOCKED: u8 = 1 << 1;
pub const FLAG_COMPRESSED: u8 = 1 << 2;

pub trait BlockDevice {
    fn capacity_sectors(&self) -> u64;
    fn read_sectors(&mut self, lba: u64, buf: &mut [u8]) -> bool;
    fn write_sectors(&mut self, lba: u64, buf: &mut [u8]) -> bool;
    fn flush(&mut self) -> bool;
}

impl BlockDevice for crate::block::Disk {
    fn capacity_sectors(&self) -> u64 {
        crate::block::Disk::capacity_sectors(self)
    }
    fn read_sectors(&mut self, lba: u64, buf: &mut [u8]) -> bool {
        self.transfer_no_flush(lba, buf, false)
    }
    fn write_sectors(&mut self, lba: u64, buf: &mut [u8]) -> bool {
        self.transfer_no_flush(lba, buf, true)
    }
    fn flush(&mut self) -> bool {
        crate::block::Disk::flush(self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FsError {
    IoError,
    Corrupt,
    NotFound,
    AlreadyExists,
    NotADir,
    IsADir,
    NotEmpty,
    NoSpace,
    InvalidPath,
    NameTooLong,
    PermissionDenied,
    ReadOnly,
    InvalidArchive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum InodeKind {
    Free = 0,
    File = 1,
    Dir = 2,
    Symlink = 3,
}

impl InodeKind {
    fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::Free),
            1 => Some(Self::File),
            2 => Some(Self::Dir),
            3 => Some(Self::Symlink),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallerCred {
    pub uid: u16,
    pub gid: u16,
}

impl CallerCred {
    pub const ROOT: Self = Self { uid: 0, gid: 0 };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Extent {
    pub start_blk: u32,
    pub count: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InodeInfo {
    pub ino: u32,
    pub kind: InodeKind,
    pub flags: u8,
    pub mode: u16,
    pub uid: u16,
    pub gid: u16,
    pub parent_ino: u32,
    pub orig_parent_ino: u32,
    pub orig_name: String,
    pub size: u64,
    pub ctime: u64,
    pub mtime: u64,
    pub nlink: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirEntryInfo {
    pub ino: u32,
    pub kind: InodeKind,
    pub name: String,
    pub size: u64,
    pub mode: u16,
    pub uid: u16,
    pub gid: u16,
    pub flags: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RecoveryInfo {
    pub used_mirror_sb: bool,
    pub wal_replayed: bool,
    pub wal_discarded: bool,
    pub repaired_primary_sb: bool,
}

#[derive(Clone, Copy)]
struct DiskInode {
    ino: u32,
    kind: u8,
    flags: u8,
    mode: u16,
    uid: u16,
    gid: u16,
    parent_ino: u32,
    orig_parent_ino: u32,
    orig_name_len: u8,
    size: u64,
    ctime: u64,
    mtime: u64,
    orig_name: [u8; 96],
    indirect_blk: u32,
    extent_count: u16,
    nlink: u16,
    extents: [Extent; INLINE_EXTENTS],
}

impl DiskInode {
    const fn empty() -> Self {
        Self {
            ino: 0,
            kind: 0,
            flags: 0,
            mode: 0,
            uid: 0,
            gid: 0,
            parent_ino: 0,
            orig_parent_ino: 0,
            orig_name_len: 0,
            size: 0,
            ctime: 0,
            mtime: 0,
            orig_name: [0; 96],
            indirect_blk: 0,
            extent_count: 0,
            nlink: 0,
            extents: [Extent {
                start_blk: 0,
                count: 0,
            }; INLINE_EXTENTS],
        }
    }

    fn decode(src: &[u8]) -> Option<Self> {
        if src.len() < 256 {
            return None;
        }
        let mut d = Self::empty();
        d.ino = u32::from_le_bytes(src[0..4].try_into().ok()?);
        d.kind = src[4];
        d.flags = src[5];
        d.mode = u16::from_le_bytes(src[6..8].try_into().ok()?);
        d.uid = u16::from_le_bytes(src[8..10].try_into().ok()?);
        d.gid = u16::from_le_bytes(src[10..12].try_into().ok()?);
        d.parent_ino = u32::from_le_bytes(src[12..16].try_into().ok()?);
        d.orig_parent_ino = u32::from_le_bytes(src[16..20].try_into().ok()?);
        d.orig_name_len = src[20];
        if d.orig_name_len as usize > 96 {
            return None;
        }
        d.size = u64::from_le_bytes(src[24..32].try_into().ok()?);
        d.ctime = u64::from_le_bytes(src[32..40].try_into().ok()?);
        d.mtime = u64::from_le_bytes(src[40..48].try_into().ok()?);
        d.orig_name.copy_from_slice(&src[48..144]);
        d.indirect_blk = u32::from_le_bytes(src[144..148].try_into().ok()?);
        d.extent_count = u16::from_le_bytes(src[148..150].try_into().ok()?);
        d.nlink = u16::from_le_bytes(src[150..152].try_into().ok()?);
        for i in 0..INLINE_EXTENTS {
            let off = 152 + i * 8;
            d.extents[i] = Extent {
                start_blk: u32::from_le_bytes(src[off..off + 4].try_into().ok()?),
                count: u32::from_le_bytes(src[off + 4..off + 8].try_into().ok()?),
            };
        }
        Some(d)
    }

    fn encode(&self, dst: &mut [u8]) {
        dst[..256].fill(0);
        dst[0..4].copy_from_slice(&self.ino.to_le_bytes());
        dst[4] = self.kind;
        dst[5] = self.flags;
        dst[6..8].copy_from_slice(&self.mode.to_le_bytes());
        dst[8..10].copy_from_slice(&self.uid.to_le_bytes());
        dst[10..12].copy_from_slice(&self.gid.to_le_bytes());
        dst[12..16].copy_from_slice(&self.parent_ino.to_le_bytes());
        dst[16..20].copy_from_slice(&self.orig_parent_ino.to_le_bytes());
        dst[20] = self.orig_name_len;
        dst[24..32].copy_from_slice(&self.size.to_le_bytes());
        dst[32..40].copy_from_slice(&self.ctime.to_le_bytes());
        dst[40..48].copy_from_slice(&self.mtime.to_le_bytes());
        dst[48..144].copy_from_slice(&self.orig_name);
        dst[144..148].copy_from_slice(&self.indirect_blk.to_le_bytes());
        dst[148..150].copy_from_slice(&self.extent_count.to_le_bytes());
        dst[150..152].copy_from_slice(&self.nlink.to_le_bytes());
        for i in 0..INLINE_EXTENTS {
            let off = 152 + i * 8;
            dst[off..off + 4].copy_from_slice(&self.extents[i].start_blk.to_le_bytes());
            dst[off + 4..off + 8].copy_from_slice(&self.extents[i].count.to_le_bytes());
        }
    }

    fn set_orig_name(&mut self, name: &str) {
        let bytes = name.as_bytes();
        let n = bytes.len().min(96);
        self.orig_name.fill(0);
        self.orig_name[..n].copy_from_slice(&bytes[..n]);
        self.orig_name_len = n as u8;
    }

    fn get_orig_name(&self) -> String {
        let n = (self.orig_name_len as usize).min(96);
        String::from_utf8_lossy(&self.orig_name[..n]).into_owned()
    }
}

#[derive(Clone, Copy)]
struct SuperblockV2 {
    capacity_blocks: u32,
    seq: u64,
}

impl SuperblockV2 {
    fn encode(&self, sec: &mut [u8; SECTOR_SIZE]) {
        sec.fill(0);
        sec[0..8].copy_from_slice(&LUMAV2_MAGIC);
        sec[8..12].copy_from_slice(&LUMAV2_VERSION.to_le_bytes());
        sec[12..16].copy_from_slice(&(BLOCK_SIZE as u32).to_le_bytes());
        sec[16..20].copy_from_slice(&self.capacity_blocks.to_le_bytes());
        sec[20..24].copy_from_slice(&(DATA_START_LBA as u32).to_le_bytes());
        sec[24..28].copy_from_slice(&(WAL_START_LBA as u32).to_le_bytes());
        sec[28..32].copy_from_slice(&(WAL_BLOCKS as u32).to_le_bytes());
        sec[32..36].copy_from_slice(&BITMAP_BLK.to_le_bytes());
        sec[36..40].copy_from_slice(&INODE_TABLE_BLK.to_le_bytes());
        sec[40..44].copy_from_slice(&INODE_BLOCKS.to_le_bytes());
        sec[44..48].copy_from_slice(&DATA_FIRST_BLK.to_le_bytes());
        sec[48..56].copy_from_slice(&self.seq.to_le_bytes());
        let sum = crate::codec::crc32(&sec[..60]);
        sec[60..64].copy_from_slice(&sum.to_le_bytes());
    }

    fn decode(sec: &[u8]) -> Option<Self> {
        if sec.len() < SECTOR_SIZE || sec[0..8] != LUMAV2_MAGIC {
            return None;
        }
        let ver = u32::from_le_bytes(sec[8..12].try_into().ok()?);
        let bsz = u32::from_le_bytes(sec[12..16].try_into().ok()?);
        let cap = u32::from_le_bytes(sec[16..20].try_into().ok()?);
        let d_lba = u32::from_le_bytes(sec[20..24].try_into().ok()?);
        let w_lba = u32::from_le_bytes(sec[24..28].try_into().ok()?);
        let w_blks = u32::from_le_bytes(sec[28..32].try_into().ok()?);
        let seq = u64::from_le_bytes(sec[48..56].try_into().ok()?);
        let expected = u32::from_le_bytes(sec[60..64].try_into().ok()?);
        if ver != LUMAV2_VERSION
            || bsz != BLOCK_SIZE as u32
            || d_lba != DATA_START_LBA as u32
            || w_lba != WAL_START_LBA as u32
            || w_blks != WAL_BLOCKS as u32
            || cap < DATA_FIRST_BLK + 2
            || cap > (BLOCK_SIZE * 8) as u32
            || crate::codec::crc32(&sec[..60]) != expected
        {
            return None;
        }
        Some(Self {
            capacity_blocks: cap,
            seq,
        })
    }
}

enum WalScan {
    Clean,
    TornDiscarded,
    Committed {
        seq: u64,
        blocks: Vec<(u32, Vec<u8>)>,
    },
}

fn scan_wal(dev: &mut impl BlockDevice, cap_blocks: u32) -> Result<WalScan, FsError> {
    let mut w0 = vec![0u8; BLOCK_SIZE];
    let mut w7 = vec![0u8; BLOCK_SIZE];
    if !dev.read_sectors(WAL_START_LBA, &mut w0)
        || !dev.read_sectors(WAL_START_LBA + (WAL_BLOCKS as u64 - 1) * SECTORS_PER_BLOCK, &mut w7)
    {
        return Err(FsError::IoError);
    }
    let w0_zero = w0.iter().all(|&b| b == 0);
    let w7_zero = w7.iter().all(|&b| b == 0);
    if w0_zero && w7_zero {
        return Ok(WalScan::Clean);
    }
    if w0[0..8] != WAL_BEGIN_MAGIC || w7[0..8] != WAL_COMMIT_MAGIC {
        return Ok(WalScan::TornDiscarded);
    }
    let crc0 = u32::from_le_bytes(w0[68..72].try_into().unwrap());
    let crc7 = u32::from_le_bytes(w7[BLOCK_SIZE - 4..BLOCK_SIZE].try_into().unwrap());
    if crate::codec::crc32(&w0[..68]) != crc0 || crate::codec::crc32(&w7[..BLOCK_SIZE - 4]) != crc7 {
        return Ok(WalScan::TornDiscarded);
    }
    let seq0 = u64::from_le_bytes(w0[8..16].try_into().unwrap());
    let seq7 = u64::from_le_bytes(w7[8..16].try_into().unwrap());
    let cnt0 = u32::from_le_bytes(w0[16..20].try_into().unwrap()) as usize;
    let cnt7 = u32::from_le_bytes(w7[16..20].try_into().unwrap()) as usize;
    if seq0 == 0 || seq0 != seq7 || cnt0 == 0 || cnt0 > WAL_DATA_BLOCKS || cnt0 != cnt7 {
        return Ok(WalScan::TornDiscarded);
    }
    if w0[20..68] != w7[20..68] {
        return Ok(WalScan::TornDiscarded);
    }
    let mut blocks = Vec::with_capacity(cnt0);
    for k in 0..cnt0 {
        let target = u32::from_le_bytes(w0[20 + k * 4..24 + k * 4].try_into().unwrap());
        let expected_crc = u32::from_le_bytes(w0[44 + k * 4..48 + k * 4].try_into().unwrap());
        if target >= cap_blocks {
            return Ok(WalScan::TornDiscarded);
        }
        let mut data = vec![0u8; BLOCK_SIZE];
        if !dev.read_sectors(WAL_START_LBA + ((1 + k) as u64) * SECTORS_PER_BLOCK, &mut data) {
            return Err(FsError::IoError);
        }
        if crate::codec::crc32(&data) != expected_crc {
            return Ok(WalScan::TornDiscarded);
        }
        blocks.push((target, data));
    }
    Ok(WalScan::Committed { seq: seq0, blocks })
}

// Helper to write immutable slice via BlockDevice::write_sectors(&mut [u8])
fn dev_write_block(dev: &mut impl BlockDevice, lba: u64, data: &[u8]) -> bool {
    let mut tmp = data.to_vec();
    dev.write_sectors(lba, &mut tmp)
}

fn commit_wal_tx_clean(
    dev: &mut impl BlockDevice,
    seq: u64,
    entries: &[(u32, Vec<u8>)],
) -> Result<(), FsError> {
    if entries.is_empty() || entries.len() > WAL_DATA_BLOCKS {
        return Err(FsError::Corrupt);
    }
    let mut w0 = vec![0u8; BLOCK_SIZE];
    let mut w7 = vec![0u8; BLOCK_SIZE];
    w0[0..8].copy_from_slice(&WAL_BEGIN_MAGIC);
    w0[8..16].copy_from_slice(&seq.to_le_bytes());
    w0[16..20].copy_from_slice(&(entries.len() as u32).to_le_bytes());
    for (k, (target, data)) in entries.iter().enumerate() {
        if data.len() != BLOCK_SIZE {
            return Err(FsError::Corrupt);
        }
        w0[20 + k * 4..24 + k * 4].copy_from_slice(&target.to_le_bytes());
        let dcrc = crate::codec::crc32(data);
        w0[44 + k * 4..48 + k * 4].copy_from_slice(&dcrc.to_le_bytes());
        if !dev_write_block(dev, WAL_START_LBA + ((1 + k) as u64) * SECTORS_PER_BLOCK, data) {
            return Err(FsError::IoError);
        }
    }
    let crc0 = crate::codec::crc32(&w0[..68]);
    w0[68..72].copy_from_slice(&crc0.to_le_bytes());
    if !dev.write_sectors(WAL_START_LBA, &mut w0) || !dev.flush() {
        return Err(FsError::IoError);
    }

    w7[0..8].copy_from_slice(&WAL_COMMIT_MAGIC);
    w7[8..68].copy_from_slice(&w0[8..68]);
    let crc7 = crate::codec::crc32(&w7[..BLOCK_SIZE - 4]);
    w7[BLOCK_SIZE - 4..BLOCK_SIZE].copy_from_slice(&crc7.to_le_bytes());
    if !dev.write_sectors(
        WAL_START_LBA + (WAL_BLOCKS as u64 - 1) * SECTORS_PER_BLOCK,
        &mut w7,
    ) || !dev.flush()
    {
        return Err(FsError::IoError);
    }

    for (target, data) in entries {
        if !dev_write_block(dev, DATA_START_LBA + (*target as u64) * SECTORS_PER_BLOCK, data) {
            return Err(FsError::IoError);
        }
    }
    if !dev.flush() {
        return Err(FsError::IoError);
    }

    let mut zero = vec![0u8; BLOCK_SIZE];
    if !dev.write_sectors(WAL_START_LBA, &mut zero)
        || !dev.write_sectors(
            WAL_START_LBA + (WAL_BLOCKS as u64 - 1) * SECTORS_PER_BLOCK,
            &mut zero,
        )
        || !dev.flush()
    {
        return Err(FsError::IoError);
    }
    Ok(())
}

pub fn normalize_path(cwd: &str, path: &str) -> Result<String, FsError> {
    if path.is_empty() || path.len() > MAX_PATH_LEN {
        return Err(if path.len() > MAX_PATH_LEN {
            FsError::NameTooLong
        } else {
            FsError::InvalidPath
        });
    }
    if !path.bytes().all(|b| (32..127).contains(&b)) {
        return Err(FsError::InvalidPath);
    }
    let mut parts: Vec<&str> = Vec::new();
    if !path.starts_with('/') {
        for seg in cwd.split('/') {
            if !seg.is_empty() && seg != "." {
                if seg == ".." {
                    parts.pop();
                } else {
                    parts.push(seg);
                }
            }
        }
    }
    for seg in path.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            parts.pop();
            continue;
        }
        if seg.len() > MAX_NAME_LEN {
            return Err(FsError::NameTooLong);
        }
        parts.push(seg);
    }
    if parts.is_empty() {
        return Ok(String::from("/"));
    }
    let mut out = String::new();
    for p in parts {
        out.push('/');
        out.push_str(p);
    }
    if out.len() > MAX_PATH_LEN {
        return Err(FsError::NameTooLong);
    }
    Ok(out)
}

fn split_parent(canon: &str) -> Result<(&str, &str), FsError> {
    if canon == "/" {
        return Err(FsError::InvalidPath);
    }
    let pos = canon.rfind('/').ok_or(FsError::InvalidPath)?;
    let parent = if pos == 0 { "/" } else { &canon[..pos] };
    let name = &canon[pos + 1..];
    if name.is_empty() || name.len() > MAX_NAME_LEN {
        return Err(FsError::InvalidPath);
    }
    Ok((parent, name))
}

#[derive(Clone, Copy)]
struct DirSlot {
    child_ino: u32,
    kind: u8,
    name_len: u8,
    name: [u8; 120],
}

impl DirSlot {
    const fn empty() -> Self {
        Self {
            child_ino: 0,
            kind: 0,
            name_len: 0,
            name: [0; 120],
        }
    }
    fn decode(src: &[u8]) -> Option<Self> {
        if src.len() < 128 {
            return None;
        }
        let child_ino = u32::from_le_bytes(src[0..4].try_into().ok()?);
        let kind = src[4];
        let name_len = src[5];
        if name_len as usize > 120 {
            return None;
        }
        let mut name = [0u8; 120];
        name.copy_from_slice(&src[8..128]);
        Some(Self {
            child_ino,
            kind,
            name_len,
            name,
        })
    }
    fn encode(&self, dst: &mut [u8]) {
        dst[..128].fill(0);
        dst[0..4].copy_from_slice(&self.child_ino.to_le_bytes());
        dst[4] = self.kind;
        dst[5] = self.name_len;
        dst[8..128].copy_from_slice(&self.name);
    }
    fn name_str(&self) -> Option<&str> {
        core::str::from_utf8(&self.name[..self.name_len as usize]).ok()
    }
    fn set(&mut self, child_ino: u32, kind: u8, name: &str) {
        self.child_ino = child_ino;
        self.kind = kind;
        let b = name.as_bytes();
        let n = b.len().min(120);
        self.name.fill(0);
        self.name[..n].copy_from_slice(&b[..n]);
        self.name_len = n as u8;
    }
}

const SLOTS_PER_DIR_BLK: usize = BLOCK_SIZE / 128; // 32

pub struct FsV2 {
    sb: SuperblockV2,
    bitmap: Vec<u8>,       // 4096 B
    inodes: Vec<DiskInode>, // MAX_INODES = 128
    tx_seq: u64,
    wal_overlay: Vec<(u32, Vec<u8>)>,
    pub recovery: RecoveryInfo,
}

impl FsV2 {
    pub fn capacity_blocks(&self) -> u32 {
        self.sb.capacity_blocks
    }

    pub fn probe_superblock(dev: &mut impl BlockDevice) -> Option<(bool, bool)> {
        let mut s0 = [0u8; SECTOR_SIZE];
        let mut s1 = [0u8; SECTOR_SIZE];
        if !dev.read_sectors(SB_PRIMARY_LBA, &mut s0) || !dev.read_sectors(SB_MIRROR_LBA, &mut s1) {
            return None;
        }
        let p_ok = SuperblockV2::decode(&s0).is_some();
        let m_ok = SuperblockV2::decode(&s1).is_some();
        if p_ok || m_ok {
            Some((p_ok, m_ok))
        } else {
            None
        }
    }

    pub fn format(dev: &mut impl BlockDevice) -> Result<Self, FsError> {
        let cap_sectors = dev.capacity_sectors();
        if cap_sectors < DATA_START_LBA + (DATA_FIRST_BLK as u64 + 2) * SECTORS_PER_BLOCK {
            return Err(FsError::NoSpace);
        }
        let capacity = (cap_sectors - DATA_START_LBA) / SECTORS_PER_BLOCK;
        if capacity > (BLOCK_SIZE * 8) as u64 {
            return Err(FsError::NoSpace);
        }
        let cap_blocks = capacity as u32;

        // Zero WAL blocks first.
        let mut zero = vec![0u8; BLOCK_SIZE];
        for w in 0..WAL_BLOCKS {
            if !dev.write_sectors(WAL_START_LBA + (w as u64) * SECTORS_PER_BLOCK, &mut zero) {
                return Err(FsError::IoError);
            }
        }

        let mut bitmap = vec![0u8; BLOCK_SIZE];
        for b in 0..DATA_FIRST_BLK {
            Self::bitmap_set_raw(&mut bitmap, b, true);
        }
        // Allocate block DATA_FIRST_BLK for "/" and DATA_FIRST_BLK + 1 for "/Trash".
        let root_blk = DATA_FIRST_BLK;
        let trash_blk = DATA_FIRST_BLK + 1;
        Self::bitmap_set_raw(&mut bitmap, root_blk, true);
        Self::bitmap_set_raw(&mut bitmap, trash_blk, true);

        let now = crate::hal::ticks();
        let mut inodes = vec![DiskInode::empty(); MAX_INODES];

        // Inode 1: "/"
        let root = &mut inodes[ROOT_INO as usize];
        root.ino = ROOT_INO;
        root.kind = InodeKind::Dir as u8;
        root.mode = 0o755;
        root.parent_ino = ROOT_INO;
        root.orig_parent_ino = ROOT_INO;
        root.nlink = 2;
        root.ctime = now;
        root.mtime = now;
        root.extent_count = 1;
        root.extents[0] = Extent {
            start_blk: root_blk,
            count: 1,
        };
        root.size = BLOCK_SIZE as u64;

        // Inode 2: "/Trash"
        let trash = &mut inodes[TRASH_INO as usize];
        trash.ino = TRASH_INO;
        trash.kind = InodeKind::Dir as u8;
        trash.mode = 0o755;
        trash.parent_ino = ROOT_INO;
        trash.orig_parent_ino = ROOT_INO;
        trash.nlink = 2;
        trash.ctime = now;
        trash.mtime = now;
        trash.extent_count = 1;
        trash.extents[0] = Extent {
            start_blk: trash_blk,
            count: 1,
        };
        trash.size = BLOCK_SIZE as u64;

        // Root directory block contains "Trash" -> inode 2.
        let mut root_dir_blk = vec![0u8; BLOCK_SIZE];
        let mut slot = DirSlot::empty();
        slot.set(TRASH_INO, InodeKind::Dir as u8, "Trash");
        slot.encode(&mut root_dir_blk[0..128]);
        let mut trash_dir_blk = vec![0u8; BLOCK_SIZE];

        if !dev.write_sectors(DATA_START_LBA + (BITMAP_BLK as u64) * SECTORS_PER_BLOCK, &mut bitmap.clone())
            || !dev.write_sectors(DATA_START_LBA + (root_blk as u64) * SECTORS_PER_BLOCK, &mut root_dir_blk)
            || !dev.write_sectors(DATA_START_LBA + (trash_blk as u64) * SECTORS_PER_BLOCK, &mut trash_dir_blk)
        {
            return Err(FsError::IoError);
        }

        // Write inode table blocks.
        for blk_idx in 0..INODE_BLOCKS {
            let mut blk = vec![0u8; BLOCK_SIZE];
            for j in 0..INODES_PER_BLOCK {
                let idx = (blk_idx as usize) * INODES_PER_BLOCK + j;
                inodes[idx].encode(&mut blk[j * 256..(j + 1) * 256]);
            }
            if !dev.write_sectors(
                DATA_START_LBA + ((INODE_TABLE_BLK + blk_idx) as u64) * SECTORS_PER_BLOCK,
                &mut blk,
            ) {
                return Err(FsError::IoError);
            }
        }

        let sb = SuperblockV2 {
            capacity_blocks: cap_blocks,
            seq: 1,
        };
        let mut sec = [0u8; SECTOR_SIZE];
        sb.encode(&mut sec);
        if !dev.write_sectors(SB_PRIMARY_LBA, &mut sec)
            || !dev.write_sectors(SB_MIRROR_LBA, &mut sec)
            || !dev.flush()
        {
            return Err(FsError::IoError);
        }

        Ok(Self {
            sb,
            bitmap,
            inodes,
            tx_seq: 1,
            wal_overlay: Vec::new(),
            recovery: RecoveryInfo::default(),
        })
    }

    fn read_block(&self, dev: &mut impl BlockDevice, blk: u32, buf: &mut [u8]) -> Result<(), FsError> {
        if let Some((_, data)) = self.wal_overlay.iter().rev().find(|(b, _)| *b == blk) {
            buf.copy_from_slice(data);
            return Ok(());
        }
        if !dev.read_sectors(DATA_START_LBA + (blk as u64) * SECTORS_PER_BLOCK, buf) {
            return Err(FsError::IoError);
        }
        Ok(())
    }

    /// Strictly read-only mount. Never writes to `dev`.
    pub fn mount_readonly(dev: &mut impl BlockDevice) -> Result<Self, FsError> {
        let mut s0 = [0u8; SECTOR_SIZE];
        let mut s1 = [0u8; SECTOR_SIZE];
        if !dev.read_sectors(SB_PRIMARY_LBA, &mut s0) || !dev.read_sectors(SB_MIRROR_LBA, &mut s1) {
            return Err(FsError::IoError);
        }
        let mut recovery = RecoveryInfo::default();
        let sb = if let Some(sb) = SuperblockV2::decode(&s0) {
            sb
        } else if let Some(sb) = SuperblockV2::decode(&s1) {
            recovery.used_mirror_sb = true;
            sb
        } else {
            return Err(FsError::Corrupt);
        };

        if DATA_START_LBA + sb.capacity_blocks as u64 * SECTORS_PER_BLOCK > dev.capacity_sectors() {
            return Err(FsError::Corrupt);
        }
        let mut overlay: Vec<(u32, Vec<u8>)> = Vec::new();
        let mut tx_seq = sb.seq;
        match scan_wal(dev, sb.capacity_blocks)? {
            WalScan::Clean => {}
            WalScan::TornDiscarded => {
                recovery.wal_discarded = true;
            }
            WalScan::Committed { seq, blocks } => {
                recovery.wal_replayed = true;
                tx_seq = tx_seq.max(seq);
                overlay = blocks;
            }
        }

        let read_blk = |dev: &mut dyn FnMut(u64, &mut [u8]) -> bool, blk: u32| -> Result<Vec<u8>, FsError> {
            if let Some((_, data)) = overlay.iter().rev().find(|(b, _)| *b == blk) {
                return Ok(data.clone());
            }
            let mut buf = vec![0u8; BLOCK_SIZE];
            if !dev(DATA_START_LBA + (blk as u64) * SECTORS_PER_BLOCK, &mut buf) {
                return Err(FsError::IoError);
            }
            Ok(buf)
        };

        let mut reader = |lba: u64, buf: &mut [u8]| dev.read_sectors(lba, buf);
        let bitmap = read_blk(&mut reader, BITMAP_BLK)?;
        let mut inodes = vec![DiskInode::empty(); MAX_INODES];
        for blk_idx in 0..INODE_BLOCKS {
            let blk = read_blk(&mut reader, INODE_TABLE_BLK + blk_idx)?;
            for j in 0..INODES_PER_BLOCK {
                let idx = (blk_idx as usize) * INODES_PER_BLOCK + j;
                inodes[idx] = DiskInode::decode(&blk[j * 256..(j + 1) * 256]).ok_or(FsError::Corrupt)?;
            }
        }
        if inodes[ROOT_INO as usize].kind != InodeKind::Dir as u8 {
            return Err(FsError::Corrupt);
        }

        Ok(Self {
            sb,
            bitmap,
            inodes,
            tx_seq,
            wal_overlay: overlay,
            recovery,
        })
    }

    /// Explicit recovery pass: replays valid committed WAL, discards torn WAL,
    /// and repairs a torn primary superblock from the mirror superblock.
    pub fn recover(dev: &mut impl BlockDevice) -> Result<RecoveryInfo, FsError> {
        let mut s0 = [0u8; SECTOR_SIZE];
        let mut s1 = [0u8; SECTOR_SIZE];
        if !dev.read_sectors(SB_PRIMARY_LBA, &mut s0) || !dev.read_sectors(SB_MIRROR_LBA, &mut s1) {
            return Err(FsError::IoError);
        }
        let mut info = RecoveryInfo::default();
        let p_sb = SuperblockV2::decode(&s0);
        let m_sb = SuperblockV2::decode(&s1);
        if let Some(sb) = p_sb.or(m_sb) {
            if DATA_START_LBA + sb.capacity_blocks as u64 * SECTORS_PER_BLOCK > dev.capacity_sectors() {
                return Err(FsError::Corrupt);
            }
        }
        let sb = match (p_sb, m_sb) {
            (Some(p), _) => p,
            (None, Some(m)) => {
                info.used_mirror_sb = true;
                let mut sec = [0u8; SECTOR_SIZE];
                m.encode(&mut sec);
                if !dev.write_sectors(SB_PRIMARY_LBA, &mut sec) || !dev.flush() {
                    return Err(FsError::IoError);
                }
                info.repaired_primary_sb = true;
                m
            }
            (None, None) => return Err(FsError::Corrupt),
        };
        if p_sb.is_some() && m_sb.is_none() {
            let mut sec = [0u8; SECTOR_SIZE];
            sb.encode(&mut sec);
            if !dev.write_sectors(SB_MIRROR_LBA, &mut sec) || !dev.flush() {
                return Err(FsError::IoError);
            }
        }

        match scan_wal(dev, sb.capacity_blocks)? {
            WalScan::Clean => {}
            WalScan::TornDiscarded => {
                info.wal_discarded = true;
                let mut zero = vec![0u8; BLOCK_SIZE];
                if !dev.write_sectors(WAL_START_LBA, &mut zero)
                    || !dev.write_sectors(
                        WAL_START_LBA + (WAL_BLOCKS as u64 - 1) * SECTORS_PER_BLOCK,
                        &mut zero,
                    )
                    || !dev.flush()
                {
                    return Err(FsError::IoError);
                }
            }
            WalScan::Committed { blocks, .. } => {
                info.wal_replayed = true;
                for (target, data) in &blocks {
                    if !dev_write_block(
                        dev,
                        DATA_START_LBA + (*target as u64) * SECTORS_PER_BLOCK,
                        data,
                    ) {
                        return Err(FsError::IoError);
                    }
                }
                if !dev.flush() {
                    return Err(FsError::IoError);
                }
                let mut zero = vec![0u8; BLOCK_SIZE];
                if !dev.write_sectors(WAL_START_LBA, &mut zero)
                    || !dev.write_sectors(
                        WAL_START_LBA + (WAL_BLOCKS as u64 - 1) * SECTORS_PER_BLOCK,
                        &mut zero,
                    )
                    || !dev.flush()
                {
                    return Err(FsError::IoError);
                }
            }
        }
        Ok(info)
    }

    fn bitmap_get(&self, blk: u32) -> bool {
        let idx = (blk / 8) as usize;
        let bit = blk % 8;
        idx < self.bitmap.len() && (self.bitmap[idx] & (1 << bit)) != 0
    }

    fn bitmap_set_raw(bitmap: &mut [u8], blk: u32, used: bool) {
        let idx = (blk / 8) as usize;
        let bit = blk % 8;
        if idx < bitmap.len() {
            if used {
                bitmap[idx] |= 1 << bit;
            } else {
                bitmap[idx] &= !(1 << bit);
            }
        }
    }

    fn alloc_block_from(bitmap: &mut [u8], cap_blocks: u32) -> Option<u32> {
        for blk in DATA_FIRST_BLK..cap_blocks {
            let idx = (blk / 8) as usize;
            let bit = blk % 8;
            if (bitmap[idx] & (1 << bit)) == 0 {
                bitmap[idx] |= 1 << bit;
                return Some(blk);
            }
        }
        None
    }

    fn alloc_extents_from(
        bitmap: &mut [u8],
        cap_blocks: u32,
        needed: u32,
    ) -> Result<Vec<Extent>, FsError> {
        if needed == 0 {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        let mut rem = needed;
        let mut b = DATA_FIRST_BLK;
        while b < cap_blocks && rem > 0 {
            let idx = (b / 8) as usize;
            let bit = b % 8;
            if (bitmap[idx] & (1 << bit)) == 0 {
                let start = b;
                let mut cnt = 0u32;
                while b < cap_blocks && rem > 0 {
                    let i2 = (b / 8) as usize;
                    let k2 = b % 8;
                    if (bitmap[i2] & (1 << k2)) != 0 {
                        break;
                    }
                    bitmap[i2] |= 1 << k2;
                    cnt += 1;
                    rem -= 1;
                    b += 1;
                }
                out.push(Extent {
                    start_blk: start,
                    count: cnt,
                });
            } else {
                b += 1;
            }
        }
        if rem > 0 {
            for e in &out {
                for off in 0..e.count {
                    Self::bitmap_set_raw(bitmap, e.start_blk + off, false);
                }
            }
            return Err(FsError::NoSpace);
        }
        Ok(out)
    }

    fn collect_extents(&self, dev: &mut impl BlockDevice, ino: &DiskInode) -> Result<Vec<Extent>, FsError> {
        let total = ino.extent_count as usize;
        let inline_n = total.min(INLINE_EXTENTS);
        let mut list = Vec::with_capacity(total);
        for i in 0..inline_n {
            if ino.extents[i].count > 0 {
                list.push(ino.extents[i]);
            }
        }
        if total > INLINE_EXTENTS && ino.indirect_blk != 0 {
            let mut blk = vec![0u8; BLOCK_SIZE];
            self.read_block(dev, ino.indirect_blk, &mut blk)?;
            let extra = (total - INLINE_EXTENTS).min(INDIRECT_EXTENTS);
            for i in 0..extra {
                let off = i * 8;
                let start_blk = u32::from_le_bytes(blk[off..off + 4].try_into().unwrap());
                let count = u32::from_le_bytes(blk[off + 4..off + 8].try_into().unwrap());
                if count > 0 {
                    list.push(Extent { start_blk, count });
                }
            }
        }
        Ok(list)
    }

    fn free_inode_blocks(
        &self,
        dev: &mut impl BlockDevice,
        bitmap: &mut [u8],
        ino: &DiskInode,
    ) -> Result<(), FsError> {
        let exts = self.collect_extents(dev, ino)?;
        for e in exts {
            for off in 0..e.count {
                Self::bitmap_set_raw(bitmap, e.start_blk + off, false);
            }
        }
        if ino.indirect_blk != 0 {
            Self::bitmap_set_raw(bitmap, ino.indirect_blk, false);
        }
        Ok(())
    }

    fn encode_inode_block(&self, blk_idx: u32, override_ino: Option<&DiskInode>) -> Vec<u8> {
        let mut blk = vec![0u8; BLOCK_SIZE];
        let base = ((blk_idx - INODE_TABLE_BLK) as usize) * INODES_PER_BLOCK;
        for j in 0..INODES_PER_BLOCK {
            let idx = base + j;
            let inode = match override_ino {
                Some(ov) if ov.ino as usize == idx => ov,
                _ => &self.inodes[idx],
            };
            inode.encode(&mut blk[j * 256..(j + 1) * 256]);
        }
        blk
    }

    fn encode_inode_block_multi(&self, blk_idx: u32, overrides: &[&DiskInode]) -> Vec<u8> {
        let mut blk = vec![0u8; BLOCK_SIZE];
        let base = ((blk_idx - INODE_TABLE_BLK) as usize) * INODES_PER_BLOCK;
        for j in 0..INODES_PER_BLOCK {
            let idx = base + j;
            let inode = overrides
                .iter()
                .copied()
                .find(|ov| ov.ino as usize == idx)
                .unwrap_or(&self.inodes[idx]);
            inode.encode(&mut blk[j * 256..(j + 1) * 256]);
        }
        blk
    }

    fn inode_blk_of(ino: u32) -> u32 {
        INODE_TABLE_BLK + ino / (INODES_PER_BLOCK as u32)
    }

    fn alloc_free_ino(&self) -> Result<u32, FsError> {
        for idx in 3..MAX_INODES {
            if self.inodes[idx].kind == InodeKind::Free as u8 {
                return Ok(idx as u32);
            }
        }
        Err(FsError::NoSpace)
    }

    fn check_perm(ino: &DiskInode, cred: CallerCred, need: u16) -> Result<(), FsError> {
        if (need & 2) != 0 && (ino.flags & FLAG_LOCKED) != 0 {
            return Err(FsError::ReadOnly);
        }
        if cred.uid == 0 {
            return Ok(());
        }
        let shift = if cred.uid == ino.uid {
            6
        } else if cred.gid == ino.gid {
            3
        } else {
            0
        };
        let granted = (ino.mode >> shift) & 7;
        if (granted & need) == need {
            Ok(())
        } else {
            Err(FsError::PermissionDenied)
        }
    }

    fn read_dir_slots(&self, dev: &mut impl BlockDevice, dir_ino: u32) -> Result<Vec<(u32, Vec<u8>)>, FsError> {
        let ino = &self.inodes[dir_ino as usize];
        if ino.kind != InodeKind::Dir as u8 {
            return Err(FsError::NotADir);
        }
        let exts = self.collect_extents(dev, ino)?;
        let mut blks = Vec::new();
        for e in exts {
            for off in 0..e.count {
                let blk_num = e.start_blk + off;
                let mut data = vec![0u8; BLOCK_SIZE];
                self.read_block(dev, blk_num, &mut data)?;
                blks.push((blk_num, data));
            }
        }
        Ok(blks)
    }

    fn lookup_in_dir(
        &self,
        dev: &mut impl BlockDevice,
        dir_ino: u32,
        name: &str,
    ) -> Result<Option<u32>, FsError> {
        let blks = self.read_dir_slots(dev, dir_ino)?;
        for (_, data) in blks {
            for i in 0..SLOTS_PER_DIR_BLK {
                let slot = DirSlot::decode(&data[i * 128..(i + 1) * 128]).ok_or(FsError::Corrupt)?;
                if slot.child_ino != 0 && slot.name_str() == Some(name) {
                    return Ok(Some(slot.child_ino));
                }
            }
        }
        Ok(None)
    }

    fn resolve_path(
        &self,
        dev: &mut impl BlockDevice,
        cwd: &str,
        path: &str,
        cred: CallerCred,
    ) -> Result<u32, FsError> {
        let canon = normalize_path(cwd, path)?;
        if canon == "/" {
            return Ok(ROOT_INO);
        }
        let mut cur = ROOT_INO;
        for seg in canon[1..].split('/') {
            let parent = &self.inodes[cur as usize];
            if parent.kind != InodeKind::Dir as u8 {
                return Err(FsError::NotADir);
            }
            Self::check_perm(parent, cred, 1)?;
            cur = self
                .lookup_in_dir(dev, cur, seg)?
                .ok_or(FsError::NotFound)?;
        }
        Ok(cur)
    }

    fn add_dir_entry_staged(
        &self,
        dev: &mut impl BlockDevice,
        bitmap: &mut [u8],
        dir_ino: &mut DiskInode,
        child_ino: u32,
        kind: InodeKind,
        name: &str,
    ) -> Result<(u32, Vec<u8>), FsError> {
        let mut blks = self.read_dir_slots(dev, dir_ino.ino)?;
        for (blk_num, data) in &mut blks {
            for i in 0..SLOTS_PER_DIR_BLK {
                let slot = DirSlot::decode(&data[i * 128..(i + 1) * 128]).ok_or(FsError::Corrupt)?;
                if slot.child_ino == 0 {
                    let mut new_slot = DirSlot::empty();
                    new_slot.set(child_ino, kind as u8, name);
                    new_slot.encode(&mut data[i * 128..(i + 1) * 128]);
                    return Ok((*blk_num, data.clone()));
                }
            }
        }
        // Allocate a new directory block if inline extents have room.
        let ec = dir_ino.extent_count as usize;
        if ec >= INLINE_EXTENTS {
            return Err(FsError::NoSpace);
        }
        let new_blk = Self::alloc_block_from(bitmap, self.sb.capacity_blocks).ok_or(FsError::NoSpace)?;
        dir_ino.extents[ec] = Extent {
            start_blk: new_blk,
            count: 1,
        };
        dir_ino.extent_count += 1;
        dir_ino.size += BLOCK_SIZE as u64;
        let mut data = vec![0u8; BLOCK_SIZE];
        let mut new_slot = DirSlot::empty();
        new_slot.set(child_ino, kind as u8, name);
        new_slot.encode(&mut data[0..128]);
        Ok((new_blk, data))
    }

    fn remove_dir_entry_staged(
        &self,
        dev: &mut impl BlockDevice,
        dir_ino: u32,
        child_ino: u32,
    ) -> Result<(u32, Vec<u8>), FsError> {
        let mut blks = self.read_dir_slots(dev, dir_ino)?;
        for (blk_num, data) in &mut blks {
            for i in 0..SLOTS_PER_DIR_BLK {
                let slot = DirSlot::decode(&data[i * 128..(i + 1) * 128]).ok_or(FsError::Corrupt)?;
                if slot.child_ino == child_ino {
                    let empty = DirSlot::empty();
                    empty.encode(&mut data[i * 128..(i + 1) * 128]);
                    return Ok((*blk_num, data.clone()));
                }
            }
        }
        Err(FsError::NotFound)
    }

    fn commit_entries(
        &mut self,
        dev: &mut impl BlockDevice,
        entries: Vec<(u32, Vec<u8>)>,
        new_bitmap: Option<Vec<u8>>,
        updated_inodes: Vec<DiskInode>,
    ) -> Result<(), FsError> {
        let next_seq = self.tx_seq.checked_add(1).ok_or(FsError::NoSpace)?;
        commit_wal_tx_clean(dev, next_seq, &entries)?;
        self.tx_seq = next_seq;
        self.wal_overlay.clear();
        if let Some(bm) = new_bitmap {
            self.bitmap = bm;
        }
        for ino in updated_inodes {
            self.inodes[ino.ino as usize] = ino;
        }
        Ok(())
    }

    fn create_entry(
        &mut self,
        dev: &mut impl BlockDevice,
        cwd: &str,
        path: &str,
        kind: InodeKind,
        mode: u16,
        cred: CallerCred,
    ) -> Result<u32, FsError> {
        let canon = normalize_path(cwd, path)?;
        let (parent_path, name) = split_parent(&canon)?;
        let parent_ino_num = self.resolve_path(dev, "/", parent_path, cred)?;
        let parent = self.inodes[parent_ino_num as usize];
        if parent.kind != InodeKind::Dir as u8 {
            return Err(FsError::NotADir);
        }
        Self::check_perm(&parent, cred, 2)?;
        if self.lookup_in_dir(dev, parent_ino_num, name)?.is_some() {
            return Err(FsError::AlreadyExists);
        }

        let new_ino_num = self.alloc_free_ino()?;
        let mut bitmap = self.bitmap.clone();
        let mut parent_new = parent;
        let mut child = DiskInode::empty();
        let now = crate::hal::ticks();
        child.ino = new_ino_num;
        child.kind = kind as u8;
        child.mode = mode & 0o7777;
        child.uid = cred.uid;
        child.gid = cred.gid;
        child.parent_ino = parent_ino_num;
        child.orig_parent_ino = parent_ino_num;
        child.set_orig_name(name);
        child.ctime = now;
        child.mtime = now;
        child.nlink = if kind == InodeKind::Dir { 2 } else { 1 };

        let mut tx_entries: Vec<(u32, Vec<u8>)> = Vec::new();
        if kind == InodeKind::Dir {
            let dir_blk = Self::alloc_block_from(&mut bitmap, self.sb.capacity_blocks)
                .ok_or(FsError::NoSpace)?;
            child.extent_count = 1;
            child.extents[0] = Extent {
                start_blk: dir_blk,
                count: 1,
            };
            child.size = BLOCK_SIZE as u64;
            tx_entries.push((dir_blk, vec![0u8; BLOCK_SIZE]));
            parent_new.nlink = parent_new.nlink.saturating_add(1);
        }
        parent_new.mtime = now;

        let (dir_blk_num, dir_blk_data) = self.add_dir_entry_staged(
            dev,
            &mut bitmap,
            &mut parent_new,
            new_ino_num,
            kind,
            name,
        )?;
        tx_entries.push((dir_blk_num, dir_blk_data));
        tx_entries.push((BITMAP_BLK, bitmap.clone()));

        let p_iblk = Self::inode_blk_of(parent_ino_num);
        let c_iblk = Self::inode_blk_of(new_ino_num);
        if p_iblk == c_iblk {
            tx_entries.push((p_iblk, self.encode_inode_block_multi(p_iblk, &[&parent_new, &child])));
        } else {
            tx_entries.push((p_iblk, self.encode_inode_block(p_iblk, Some(&parent_new))));
            tx_entries.push((c_iblk, self.encode_inode_block(c_iblk, Some(&child))));
        }

        self.commit_entries(dev, tx_entries, Some(bitmap), vec![parent_new, child])?;
        Ok(new_ino_num)
    }

    pub fn mkdir(
        &mut self,
        dev: &mut impl BlockDevice,
        cwd: &str,
        path: &str,
        mode: u16,
        cred: CallerCred,
    ) -> Result<u32, FsError> {
        self.create_entry(dev, cwd, path, InodeKind::Dir, mode, cred)
    }

    pub fn mkdir_p(
        &mut self,
        dev: &mut impl BlockDevice,
        cwd: &str,
        path: &str,
        mode: u16,
        cred: CallerCred,
    ) -> Result<u32, FsError> {
        let canon = normalize_path(cwd, path)?;
        if canon == "/" {
            return Ok(ROOT_INO);
        }
        let mut cur_path = String::new();
        let mut cur_ino = ROOT_INO;
        for seg in canon[1..].split('/') {
            cur_path.push('/');
            cur_path.push_str(seg);
            match self.resolve_path(dev, "/", &cur_path, cred) {
                Ok(ino) => {
                    if self.inodes[ino as usize].kind != InodeKind::Dir as u8 {
                        return Err(FsError::NotADir);
                    }
                    cur_ino = ino;
                }
                Err(FsError::NotFound) => {
                    cur_ino = self.mkdir(dev, "/", &cur_path, mode, cred)?;
                }
                Err(e) => return Err(e),
            }
        }
        Ok(cur_ino)
    }

    pub fn rmdir(
        &mut self,
        dev: &mut impl BlockDevice,
        cwd: &str,
        path: &str,
        cred: CallerCred,
    ) -> Result<(), FsError> {
        let canon = normalize_path(cwd, path)?;
        if canon == "/" || canon == "/Trash" {
            return Err(FsError::PermissionDenied);
        }
        let target_ino_num = self.resolve_path(dev, "/", &canon, cred)?;
        let target = self.inodes[target_ino_num as usize];
        if target.kind != InodeKind::Dir as u8 {
            return Err(FsError::NotADir);
        }
        Self::check_perm(&target, cred, 2)?;
        let blks = self.read_dir_slots(dev, target_ino_num)?;
        for (_, data) in blks {
            for i in 0..SLOTS_PER_DIR_BLK {
                let slot = DirSlot::decode(&data[i * 128..(i + 1) * 128]).ok_or(FsError::Corrupt)?;
                if slot.child_ino != 0 {
                    return Err(FsError::NotEmpty);
                }
            }
        }
        let parent_ino_num = target.parent_ino;
        let mut parent = self.inodes[parent_ino_num as usize];
        Self::check_perm(&parent, cred, 2)?;
        let (dir_blk, dir_data) = self.remove_dir_entry_staged(dev, parent_ino_num, target_ino_num)?;

        let mut bitmap = self.bitmap.clone();
        self.free_inode_blocks(dev, &mut bitmap, &target)?;
        let mut cleared = DiskInode::empty();
        cleared.ino = target_ino_num;
        parent.nlink = parent.nlink.saturating_sub(1).max(2);
        parent.mtime = crate::hal::ticks();

        let mut tx_entries = vec![
            (dir_blk, dir_data),
            (BITMAP_BLK, bitmap.clone()),
        ];
        let p_iblk = Self::inode_blk_of(parent_ino_num);
        let c_iblk = Self::inode_blk_of(target_ino_num);
        if p_iblk == c_iblk {
            tx_entries.push((p_iblk, self.encode_inode_block_multi(p_iblk, &[&parent, &cleared])));
        } else {
            tx_entries.push((p_iblk, self.encode_inode_block(p_iblk, Some(&parent))));
            tx_entries.push((c_iblk, self.encode_inode_block(c_iblk, Some(&cleared))));
        }
        self.commit_entries(dev, tx_entries, Some(bitmap), vec![parent, cleared])
    }

    pub fn readdir(
        &self,
        dev: &mut impl BlockDevice,
        cwd: &str,
        path: &str,
        cred: CallerCred,
    ) -> Result<Vec<DirEntryInfo>, FsError> {
        let dir_ino = self.resolve_path(dev, cwd, path, cred)?;
        let dir = &self.inodes[dir_ino as usize];
        if dir.kind != InodeKind::Dir as u8 {
            return Err(FsError::NotADir);
        }
        Self::check_perm(dir, cred, 4)?;
        let blks = self.read_dir_slots(dev, dir_ino)?;
        let mut entries = Vec::new();
        for (_, data) in blks {
            for i in 0..SLOTS_PER_DIR_BLK {
                let slot = DirSlot::decode(&data[i * 128..(i + 1) * 128]).ok_or(FsError::Corrupt)?;
                if slot.child_ino == 0 {
                    continue;
                }
                let child = &self.inodes[slot.child_ino as usize];
                let kind = InodeKind::from_u8(child.kind).ok_or(FsError::Corrupt)?;
                if kind == InodeKind::Free {
                    continue;
                }
                entries.push(DirEntryInfo {
                    ino: child.ino,
                    kind,
                    name: slot.name_str().ok_or(FsError::Corrupt)?.to_string(),
                    size: child.size,
                    mode: child.mode,
                    uid: child.uid,
                    gid: child.gid,
                    flags: child.flags,
                });
            }
        }
        Ok(entries)
    }

    pub fn cd(
        &self,
        dev: &mut impl BlockDevice,
        cwd: &mut String,
        path: &str,
        cred: CallerCred,
    ) -> Result<(), FsError> {
        let canon = normalize_path(cwd, path)?;
        let ino = self.resolve_path(dev, "/", &canon, cred)?;
        if self.inodes[ino as usize].kind != InodeKind::Dir as u8 {
            return Err(FsError::NotADir);
        }
        *cwd = canon;
        Ok(())
    }

    pub fn stat(
        &self,
        dev: &mut impl BlockDevice,
        cwd: &str,
        path: &str,
        cred: CallerCred,
    ) -> Result<InodeInfo, FsError> {
        let ino_num = self.resolve_path(dev, cwd, path, cred)?;
        let d = &self.inodes[ino_num as usize];
        let kind = InodeKind::from_u8(d.kind).ok_or(FsError::Corrupt)?;
        Ok(InodeInfo {
            ino: d.ino,
            kind,
            flags: d.flags,
            mode: d.mode,
            uid: d.uid,
            gid: d.gid,
            parent_ino: d.parent_ino,
            orig_parent_ino: d.orig_parent_ino,
            orig_name: d.get_orig_name(),
            size: d.size,
            ctime: d.ctime,
            mtime: d.mtime,
            nlink: d.nlink,
        })
    }

    pub fn chmod(
        &mut self,
        dev: &mut impl BlockDevice,
        cwd: &str,
        path: &str,
        mode: u16,
        cred: CallerCred,
    ) -> Result<(), FsError> {
        let ino_num = self.resolve_path(dev, cwd, path, cred)?;
        let mut d = self.inodes[ino_num as usize];
        if cred.uid != 0 && cred.uid != d.uid {
            return Err(FsError::PermissionDenied);
        }
        if (d.flags & FLAG_LOCKED) != 0 {
            return Err(FsError::ReadOnly);
        }
        d.mode = mode & 0o7777;
        d.mtime = crate::hal::ticks();
        let iblk = Self::inode_blk_of(ino_num);
        let blk_data = self.encode_inode_block(iblk, Some(&d));
        self.commit_entries(dev, vec![(iblk, blk_data)], None, vec![d])
    }

    pub fn chown(
        &mut self,
        dev: &mut impl BlockDevice,
        cwd: &str,
        path: &str,
        uid: u16,
        gid: u16,
        cred: CallerCred,
    ) -> Result<(), FsError> {
        if cred.uid != 0 {
            return Err(FsError::PermissionDenied);
        }
        let ino_num = self.resolve_path(dev, cwd, path, cred)?;
        let mut d = self.inodes[ino_num as usize];
        d.uid = uid;
        d.gid = gid;
        d.mtime = crate::hal::ticks();
        let iblk = Self::inode_blk_of(ino_num);
        let blk_data = self.encode_inode_block(iblk, Some(&d));
        self.commit_entries(dev, vec![(iblk, blk_data)], None, vec![d])
    }

    pub fn set_locked(
        &mut self,
        dev: &mut impl BlockDevice,
        cwd: &str,
        path: &str,
        locked: bool,
        cred: CallerCred,
    ) -> Result<(), FsError> {
        let ino_num = self.resolve_path(dev, cwd, path, cred)?;
        let mut d = self.inodes[ino_num as usize];
        if cred.uid != 0 && cred.uid != d.uid {
            return Err(FsError::PermissionDenied);
        }
        if locked {
            d.flags |= FLAG_LOCKED;
        } else {
            d.flags &= !FLAG_LOCKED;
        }
        d.mtime = crate::hal::ticks();
        let iblk = Self::inode_blk_of(ino_num);
        let blk_data = self.encode_inode_block(iblk, Some(&d));
        self.commit_entries(dev, vec![(iblk, blk_data)], None, vec![d])
    }

    pub fn create_file(
        &mut self,
        dev: &mut impl BlockDevice,
        cwd: &str,
        path: &str,
        mode: u16,
        cred: CallerCred,
    ) -> Result<u32, FsError> {
        self.create_entry(dev, cwd, path, InodeKind::File, mode, cred)
    }

    fn write_extents_data(
        dev: &mut impl BlockDevice,
        exts: &[Extent],
        offset_bytes: u64,
        data: &[u8],
    ) -> Result<(), FsError> {
        if data.is_empty() {
            return Ok(());
        }
        let mut written = 0usize;
        let start_blk_idx = (offset_bytes / BLOCK_SIZE as u64) as usize;
        let mut cur_file_blk = 0usize;
        let mut scratch = vec![0u8; BLOCK_SIZE];
        for e in exts {
            for off in 0..e.count {
                if cur_file_blk >= start_blk_idx && written < data.len() {
                    let phys_blk = e.start_blk + off;
                    let lba = DATA_START_LBA + (phys_blk as u64) * SECTORS_PER_BLOCK;
                    let blk_off = if cur_file_blk == start_blk_idx {
                        (offset_bytes % BLOCK_SIZE as u64) as usize
                    } else {
                        0
                    };
                    let take = (BLOCK_SIZE - blk_off).min(data.len() - written);
                    if blk_off != 0 || take < BLOCK_SIZE {
                        if !dev.read_sectors(lba, &mut scratch) {
                            return Err(FsError::IoError);
                        }
                    } else {
                        scratch.fill(0);
                    }
                    scratch[blk_off..blk_off + take].copy_from_slice(&data[written..written + take]);
                    if !dev.write_sectors(lba, &mut scratch) {
                        return Err(FsError::IoError);
                    }
                    written += take;
                }
                cur_file_blk += 1;
                if written >= data.len() {
                    break;
                }
            }
            if written >= data.len() {
                break;
            }
        }
        if written != data.len() {
            return Err(FsError::Corrupt);
        }
        if !dev.flush() {
            return Err(FsError::IoError);
        }
        Ok(())
    }

    fn store_extents_on_inode(
        bitmap: &mut [u8],
        cap_blocks: u32,
        ino: &mut DiskInode,
        exts: &[Extent],
    ) -> Result<Option<(u32, Vec<u8>)>, FsError> {
        if exts.len() > INLINE_EXTENTS + INDIRECT_EXTENTS {
            return Err(FsError::NoSpace);
        }
        ino.extents = [Extent::default(); INLINE_EXTENTS];
        let inline_n = exts.len().min(INLINE_EXTENTS);
        ino.extents[..inline_n].copy_from_slice(&exts[..inline_n]);
        ino.extent_count = exts.len() as u16;
        if exts.len() > INLINE_EXTENTS {
            let ind_blk = if ino.indirect_blk != 0 {
                ino.indirect_blk
            } else {
                let b = Self::alloc_block_from(bitmap, cap_blocks).ok_or(FsError::NoSpace)?;
                ino.indirect_blk = b;
                b
            };
            let mut blk = vec![0u8; BLOCK_SIZE];
            for (i, e) in exts[INLINE_EXTENTS..].iter().enumerate() {
                let off = i * 8;
                blk[off..off + 4].copy_from_slice(&e.start_blk.to_le_bytes());
                blk[off + 4..off + 8].copy_from_slice(&e.count.to_le_bytes());
            }
            Ok(Some((ind_blk, blk)))
        } else {
            if ino.indirect_blk != 0 {
                Self::bitmap_set_raw(bitmap, ino.indirect_blk, false);
                ino.indirect_blk = 0;
            }
            Ok(None)
        }
    }

    pub fn write_file(
        &mut self,
        dev: &mut impl BlockDevice,
        cwd: &str,
        path: &str,
        data: &[u8],
        cred: CallerCred,
    ) -> Result<(), FsError> {
        let canon = normalize_path(cwd, path)?;
        let ino_num = match self.resolve_path(dev, "/", &canon, cred) {
            Ok(n) => n,
            Err(FsError::NotFound) => self.create_file(dev, "/", &canon, 0o644, cred)?,
            Err(e) => return Err(e),
        };
        let mut d = self.inodes[ino_num as usize];
        if d.kind != InodeKind::File as u8 {
            return Err(FsError::IsADir);
        }
        Self::check_perm(&d, cred, 2)?;

        let blocks_needed = (data.len().div_ceil(BLOCK_SIZE)) as u32;
        let old_ino = d;
        // Never recycle committed data on ENOSPC. The metadata WAL cannot
        // restore the original bytes after a failed in-place replacement.
        let mut bitmap = self.bitmap.clone();
        let exts = Self::alloc_extents_from(&mut bitmap, self.sb.capacity_blocks, blocks_needed)?;
        self.free_inode_blocks(dev, &mut bitmap, &old_ino)?;
        d.indirect_blk = 0;
        d.extent_count = 0;
        d.extents = [Extent::default(); INLINE_EXTENTS];
        let indirect_entry = Self::store_extents_on_inode(&mut bitmap, self.sb.capacity_blocks, &mut d, &exts)?;

        // Ordered-data journaling: write & flush new data blocks BEFORE WAL metadata commit!
        Self::write_extents_data(dev, &exts, 0, data)?;

        d.size = data.len() as u64;
        d.mtime = crate::hal::ticks();
        let iblk = Self::inode_blk_of(ino_num);
        let mut tx_entries = vec![
            (BITMAP_BLK, bitmap.clone()),
            (iblk, self.encode_inode_block(iblk, Some(&d))),
        ];
        if let Some(ind) = indirect_entry {
            tx_entries.push(ind);
        }
        self.commit_entries(dev, tx_entries, Some(bitmap), vec![d])
    }

    pub fn write_at(
        &mut self,
        dev: &mut impl BlockDevice,
        cwd: &str,
        path: &str,
        offset: u64,
        data: &[u8],
        cred: CallerCred,
    ) -> Result<usize, FsError> {
        let end = offset.checked_add(data.len() as u64).ok_or(FsError::NoSpace)?;
        if end > self.sb.capacity_blocks as u64 * BLOCK_SIZE as u64 {
            return Err(FsError::NoSpace);
        }
        let canon = normalize_path(cwd, path)?;
        let ino_num = match self.resolve_path(dev, "/", &canon, cred) {
            Ok(n) => n,
            Err(FsError::NotFound) => self.create_file(dev, "/", &canon, 0o644, cred)?,
            Err(e) => return Err(e),
        };
        let mut d = self.inodes[ino_num as usize];
        if d.kind != InodeKind::File as u8 {
            return Err(FsError::IsADir);
        }
        Self::check_perm(&d, cred, 2)?;
        if data.is_empty() {
            return Ok(0);
        }

        let cur_exts = self.collect_extents(dev, &d)?;
        let cur_blks: u32 = cur_exts.iter().map(|e| e.count).sum();
        let need_blks = (end.div_ceil(BLOCK_SIZE as u64)) as u32;

        let mut bitmap = self.bitmap.clone();
        let mut new_exts = cur_exts;
        let mut grew = false;
        if need_blks > cur_blks {
            grew = true;
            let extra = Self::alloc_extents_from(&mut bitmap, self.sb.capacity_blocks, need_blks - cur_blks)?;
            for e in extra {
                if let Some(last) = new_exts.last_mut() {
                    if last.start_blk + last.count == e.start_blk {
                        last.count += e.count;
                        continue;
                    }
                }
                new_exts.push(e);
            }
        }

        let indirect_entry = if grew {
            Self::store_extents_on_inode(&mut bitmap, self.sb.capacity_blocks, &mut d, &new_exts)?
        } else {
            None
        };
        // Zero the entire gap, including stale bytes after EOF in a retained
        // partial block. The data flush below also covers these writes.
        if offset > d.size {
            let mut scratch = vec![0u8; BLOCK_SIZE];
            for i in (d.size / BLOCK_SIZE as u64)..offset.div_ceil(BLOCK_SIZE as u64) {
                let phys = Self::nth_phys_blk(&new_exts, i as u32).ok_or(FsError::Corrupt)?;
                let lba = DATA_START_LBA + phys as u64 * SECTORS_PER_BLOCK;
                let keep = d.size.saturating_sub(i * BLOCK_SIZE as u64) as usize;
                if keep != 0 && !dev.read_sectors(lba, &mut scratch) {
                    return Err(FsError::IoError);
                }
                scratch[keep..].fill(0);
                if !dev.write_sectors(lba, &mut scratch) {
                    return Err(FsError::IoError);
                }
            }
        }
        Self::write_extents_data(dev, &new_exts, offset, data)?;
        d.size = d.size.max(end);
        d.mtime = crate::hal::ticks();
        let iblk = Self::inode_blk_of(ino_num);
        let mut tx_entries = vec![(iblk, self.encode_inode_block(iblk, Some(&d)))];
        if grew {
            tx_entries.push((BITMAP_BLK, bitmap.clone()));
            if let Some(ind) = indirect_entry {
                tx_entries.push(ind);
            }
        }
        self.commit_entries(dev, tx_entries, if grew { Some(bitmap) } else { None }, vec![d])?;
        Ok(data.len())
    }

    fn nth_phys_blk(exts: &[Extent], mut logical_blk: u32) -> Option<u32> {
        for e in exts {
            if logical_blk < e.count {
                return Some(e.start_blk + logical_blk);
            }
            logical_blk -= e.count;
        }
        None
    }

    pub fn read_at(
        &self,
        dev: &mut impl BlockDevice,
        cwd: &str,
        path: &str,
        offset: u64,
        buf: &mut [u8],
        cred: CallerCred,
    ) -> Result<usize, FsError> {
        let ino_num = self.resolve_path(dev, cwd, path, cred)?;
        let d = &self.inodes[ino_num as usize];
        if d.kind != InodeKind::File as u8 {
            return Err(FsError::IsADir);
        }
        Self::check_perm(d, cred, 4)?;
        if offset >= d.size || buf.is_empty() {
            return Ok(0);
        }
        let avail = (d.size - offset).min(buf.len() as u64) as usize;
        let exts = self.collect_extents(dev, d)?;

        let mut read = 0usize;
        let mut scratch = vec![0u8; BLOCK_SIZE];
        while read < avail {
            let cur_off = offset + read as u64;
            let l_blk = (cur_off / BLOCK_SIZE as u64) as u32;
            let in_blk = (cur_off % BLOCK_SIZE as u64) as usize;
            let take = (BLOCK_SIZE - in_blk).min(avail - read);
            let phys = Self::nth_phys_blk(&exts, l_blk).ok_or(FsError::Corrupt)?;
            self.read_block(dev, phys, &mut scratch)?;
            buf[read..read + take].copy_from_slice(&scratch[in_blk..in_blk + take]);
            read += take;
        }
        Ok(read)
    }

    pub fn read_file(
        &self,
        dev: &mut impl BlockDevice,
        cwd: &str,
        path: &str,
        cred: CallerCred,
    ) -> Result<Vec<u8>, FsError> {
        let info = self.stat(dev, cwd, path, cred)?;
        if info.kind != InodeKind::File {
            return Err(FsError::IsADir);
        }
        let mut out = vec![0u8; info.size as usize];
        let mut pos = 0usize;
        while pos < out.len() {
            let n = self.read_at(dev, cwd, path, pos as u64, &mut out[pos..], cred)?;
            if n == 0 {
                break;
            }
            pos += n;
        }
        Ok(out)
    }

    pub fn truncate(
        &mut self,
        dev: &mut impl BlockDevice,
        cwd: &str,
        path: &str,
        new_size: u64,
        cred: CallerCred,
    ) -> Result<(), FsError> {
        let ino_num = self.resolve_path(dev, cwd, path, cred)?;
        let mut d = self.inodes[ino_num as usize];
        if d.kind != InodeKind::File as u8 {
            return Err(FsError::IsADir);
        }
        Self::check_perm(&d, cred, 2)?;
        if new_size == d.size {
            return Ok(());
        }
        if new_size > d.size {
            // write_at zeroes the gap and publishes one metadata transaction.
            self.write_at(dev, cwd, path, new_size - 1, &[0], cred)?;
            return Ok(());
        }
        let need_blks = (new_size.div_ceil(BLOCK_SIZE as u64)) as u32;
        let old_exts = self.collect_extents(dev, &d)?;
        let mut bitmap = self.bitmap.clone();
        let mut kept_exts = Vec::new();
        let mut acc = 0u32;
        for e in old_exts {
            if acc >= need_blks {
                for off in 0..e.count {
                    Self::bitmap_set_raw(&mut bitmap, e.start_blk + off, false);
                }
            } else if acc + e.count <= need_blks {
                kept_exts.push(e);
                acc += e.count;
            } else {
                let keep = need_blks - acc;
                kept_exts.push(Extent {
                    start_blk: e.start_blk,
                    count: keep,
                });
                for off in keep..e.count {
                    Self::bitmap_set_raw(&mut bitmap, e.start_blk + off, false);
                }
                acc = need_blks;
            }
        }
        let indirect_entry = Self::store_extents_on_inode(&mut bitmap, self.sb.capacity_blocks, &mut d, &kept_exts)?;
        d.size = new_size;
        d.mtime = crate::hal::ticks();
        let iblk = Self::inode_blk_of(ino_num);
        let mut tx_entries = vec![
            (BITMAP_BLK, bitmap.clone()),
            (iblk, self.encode_inode_block(iblk, Some(&d))),
        ];
        if let Some(ind) = indirect_entry {
            tx_entries.push(ind);
        }
        self.commit_entries(dev, tx_entries, Some(bitmap), vec![d])
    }

    pub fn cp(
        &mut self,
        dev: &mut impl BlockDevice,
        cwd: &str,
        src: &str,
        dst: &str,
        cred: CallerCred,
    ) -> Result<(), FsError> {
        let src_canon = normalize_path(cwd, src)?;
        let dst_canon = normalize_path(cwd, dst)?;
        let info = self.stat(dev, "/", &src_canon, cred)?;
        if info.kind != InodeKind::File {
            return Err(FsError::IsADir);
        }
        if self.resolve_path(dev, "/", &dst_canon, cred).is_ok() {
            return Err(FsError::AlreadyExists);
        }
        self.create_file(dev, "/", &dst_canon, info.mode, cred)?;
        let mut chunk = vec![0u8; 16384];
        let mut off = 0u64;
        while off < info.size {
            let n = self.read_at(dev, "/", &src_canon, off, &mut chunk, cred)?;
            if n == 0 {
                break;
            }
            self.write_at(dev, "/", &dst_canon, off, &chunk[..n], cred)?;
            off += n as u64;
        }
        Ok(())
    }

    pub fn mv(
        &mut self,
        dev: &mut impl BlockDevice,
        cwd: &str,
        src: &str,
        dst: &str,
        cred: CallerCred,
    ) -> Result<(), FsError> {
        let src_canon = normalize_path(cwd, src)?;
        let dst_canon = normalize_path(cwd, dst)?;
        if src_canon == "/" || src_canon == "/Trash" || src_canon == dst_canon {
            return Err(FsError::InvalidPath);
        }
        if dst_canon.len() > src_canon.len()
            && dst_canon.starts_with(&src_canon)
            && dst_canon.as_bytes()[src_canon.len()] == b'/'
        {
            return Err(FsError::InvalidPath);
        }
        let target_ino_num = self.resolve_path(dev, "/", &src_canon, cred)?;
        let mut target = self.inodes[target_ino_num as usize];
        Self::check_perm(&target, cred, 2)?;
        if self.resolve_path(dev, "/", &dst_canon, cred).is_ok() {
            return Err(FsError::AlreadyExists);
        }
        let (dst_parent_path, dst_name) = split_parent(&dst_canon)?;
        let dst_parent_ino_num = self.resolve_path(dev, "/", dst_parent_path, cred)?;
        let mut dst_parent = self.inodes[dst_parent_ino_num as usize];
        if dst_parent.kind != InodeKind::Dir as u8 {
            return Err(FsError::NotADir);
        }
        Self::check_perm(&dst_parent, cred, 2)?;

        let src_parent_ino_num = target.parent_ino;
        let mut src_parent = self.inodes[src_parent_ino_num as usize];
        Self::check_perm(&src_parent, cred, 2)?;

        let mut bitmap = self.bitmap.clone();
        let now = crate::hal::ticks();
        target.parent_ino = dst_parent_ino_num;
        target.orig_parent_ino = dst_parent_ino_num;
        target.set_orig_name(dst_name);
        target.mtime = now;
        let kind = InodeKind::from_u8(target.kind).ok_or(FsError::Corrupt)?;

        let mut tx_entries: Vec<(u32, Vec<u8>)> = Vec::new();
        let mut updated_inodes: Vec<DiskInode> = Vec::new();

        if src_parent_ino_num == dst_parent_ino_num {
            // Rename within the same directory block(s).
            let mut blks = self.read_dir_slots(dev, src_parent_ino_num)?;
            let mut modified_blk = None;
            for (blk_num, data) in &mut blks {
                for i in 0..SLOTS_PER_DIR_BLK {
                    let mut slot = DirSlot::decode(&data[i * 128..(i + 1) * 128]).ok_or(FsError::Corrupt)?;
                    if slot.child_ino == target_ino_num {
                        slot.set(target_ino_num, target.kind, dst_name);
                        slot.encode(&mut data[i * 128..(i + 1) * 128]);
                        modified_blk = Some((*blk_num, data.clone()));
                        break;
                    }
                }
                if modified_blk.is_some() {
                    break;
                }
            }
            tx_entries.push(modified_blk.ok_or(FsError::NotFound)?);
            src_parent.mtime = now;
            updated_inodes.push(src_parent);
            updated_inodes.push(target);
        } else {
            let (sblk, sdata) = self.remove_dir_entry_staged(dev, src_parent_ino_num, target_ino_num)?;
            let (dblk, ddata) = self.add_dir_entry_staged(
                dev,
                &mut bitmap,
                &mut dst_parent,
                target_ino_num,
                kind,
                dst_name,
            )?;
            tx_entries.push((sblk, sdata));
            tx_entries.push((dblk, ddata));
            if kind == InodeKind::Dir {
                src_parent.nlink = src_parent.nlink.saturating_sub(1).max(2);
                dst_parent.nlink = dst_parent.nlink.saturating_add(1);
            }
            src_parent.mtime = now;
            dst_parent.mtime = now;
            updated_inodes.push(src_parent);
            updated_inodes.push(dst_parent);
            updated_inodes.push(target);
        }

        tx_entries.push((BITMAP_BLK, bitmap.clone()));
        let mut touched_iblks: Vec<u32> = Vec::new();
        for ino in &updated_inodes {
            let ib = Self::inode_blk_of(ino.ino);
            if !touched_iblks.contains(&ib) {
                touched_iblks.push(ib);
            }
        }
        let refs: Vec<&DiskInode> = updated_inodes.iter().collect();
        for ib in touched_iblks {
            tx_entries.push((ib, self.encode_inode_block_multi(ib, &refs)));
        }
        self.commit_entries(dev, tx_entries, Some(bitmap), updated_inodes)
    }

    pub fn unlink(
        &mut self,
        dev: &mut impl BlockDevice,
        cwd: &str,
        path: &str,
        cred: CallerCred,
    ) -> Result<(), FsError> {
        let canon = normalize_path(cwd, path)?;
        let target_ino_num = self.resolve_path(dev, "/", &canon, cred)?;
        let target = self.inodes[target_ino_num as usize];
        if target.kind == InodeKind::Dir as u8 {
            return Err(FsError::IsADir);
        }
        Self::check_perm(&target, cred, 2)?;
        let parent_ino_num = target.parent_ino;
        let mut parent = self.inodes[parent_ino_num as usize];
        Self::check_perm(&parent, cred, 2)?;

        let (dir_blk, dir_data) = self.remove_dir_entry_staged(dev, parent_ino_num, target_ino_num)?;
        let mut bitmap = self.bitmap.clone();
        self.free_inode_blocks(dev, &mut bitmap, &target)?;

        let mut cleared = DiskInode::empty();
        cleared.ino = target_ino_num;
        parent.mtime = crate::hal::ticks();

        let mut tx_entries = vec![(dir_blk, dir_data), (BITMAP_BLK, bitmap.clone())];
        let p_iblk = Self::inode_blk_of(parent_ino_num);
        let c_iblk = Self::inode_blk_of(target_ino_num);
        if p_iblk == c_iblk {
            tx_entries.push((p_iblk, self.encode_inode_block_multi(p_iblk, &[&parent, &cleared])));
        } else {
            tx_entries.push((p_iblk, self.encode_inode_block(p_iblk, Some(&parent))));
            tx_entries.push((c_iblk, self.encode_inode_block(c_iblk, Some(&cleared))));
        }
        self.commit_entries(dev, tx_entries, Some(bitmap), vec![parent, cleared])
    }

    pub fn move_to_trash(
        &mut self,
        dev: &mut impl BlockDevice,
        cwd: &str,
        path: &str,
        cred: CallerCred,
    ) -> Result<(), FsError> {
        let canon = normalize_path(cwd, path)?;
        if canon == "/" || canon == "/Trash" || canon.starts_with("/Trash/") {
            return Err(FsError::InvalidPath);
        }
        let target_ino_num = self.resolve_path(dev, "/", &canon, cred)?;
        let mut target = self.inodes[target_ino_num as usize];
        Self::check_perm(&target, cred, 2)?;
        let (_, orig_name) = split_parent(&canon)?;

        let orig_parent_ino = target.parent_ino;
        let mut orig_parent = self.inodes[orig_parent_ino as usize];
        Self::check_perm(&orig_parent, cred, 2)?;
        let mut trash_dir = self.inodes[TRASH_INO as usize];

        let mut trash_name = String::from(orig_name);
        if self.lookup_in_dir(dev, TRASH_INO, &trash_name)?.is_some() {
            let candidate = format!("{}_{}", target_ino_num, orig_name);
            trash_name = if candidate.len() <= MAX_NAME_LEN {
                candidate
            } else {
                format!("ino_{}", target_ino_num)
            };
        }

        let (sblk, sdata) = self.remove_dir_entry_staged(dev, orig_parent_ino, target_ino_num)?;
        let mut bitmap = self.bitmap.clone();
        let kind = InodeKind::from_u8(target.kind).ok_or(FsError::Corrupt)?;
        let (tblk, tdata) = self.add_dir_entry_staged(
            dev,
            &mut bitmap,
            &mut trash_dir,
            target_ino_num,
            kind,
            &trash_name,
        )?;

        let now = crate::hal::ticks();
        target.orig_parent_ino = orig_parent_ino;
        target.set_orig_name(orig_name);
        target.parent_ino = TRASH_INO;
        target.flags |= FLAG_TRASH;
        target.mtime = now;
        orig_parent.mtime = now;
        trash_dir.mtime = now;

        let updated = vec![orig_parent, trash_dir, target];
        let mut tx_entries = vec![(sblk, sdata), (tblk, tdata), (BITMAP_BLK, bitmap.clone())];
        let mut touched_iblks: Vec<u32> = Vec::new();
        for ino in &updated {
            let ib = Self::inode_blk_of(ino.ino);
            if !touched_iblks.contains(&ib) {
                touched_iblks.push(ib);
            }
        }
        let refs: Vec<&DiskInode> = updated.iter().collect();
        for ib in touched_iblks {
            tx_entries.push((ib, self.encode_inode_block_multi(ib, &refs)));
        }
        self.commit_entries(dev, tx_entries, Some(bitmap), updated)
    }

    pub fn restore_from_trash(
        &mut self,
        dev: &mut impl BlockDevice,
        name_or_path: &str,
        cred: CallerCred,
    ) -> Result<String, FsError> {
        let lookup_name = name_or_path.strip_prefix("/Trash/").unwrap_or(name_or_path);
        let blks = self.read_dir_slots(dev, TRASH_INO)?;
        let mut found_ino: Option<u32> = None;
        for (_, data) in blks {
            for i in 0..SLOTS_PER_DIR_BLK {
                let slot = DirSlot::decode(&data[i * 128..(i + 1) * 128]).ok_or(FsError::Corrupt)?;
                if slot.child_ino == 0 {
                    continue;
                }
                let d = &self.inodes[slot.child_ino as usize];
                if slot.name_str() == Some(lookup_name) || d.get_orig_name() == lookup_name {
                    found_ino = Some(slot.child_ino);
                    break;
                }
            }
            if found_ino.is_some() {
                break;
            }
        }
        let target_ino_num = found_ino.ok_or(FsError::NotFound)?;
        let mut target = self.inodes[target_ino_num as usize];
        Self::check_perm(&target, cred, 2)?;

        let orig_name = target.get_orig_name();
        if orig_name.is_empty() {
            return Err(FsError::Corrupt);
        }
        let dst_parent_ino = if (target.orig_parent_ino as usize) < MAX_INODES
            && self.inodes[target.orig_parent_ino as usize].kind == InodeKind::Dir as u8
            && (self.inodes[target.orig_parent_ino as usize].flags & FLAG_TRASH) == 0
        {
            target.orig_parent_ino
        } else {
            ROOT_INO
        };
        if self.lookup_in_dir(dev, dst_parent_ino, &orig_name)?.is_some() {
            return Err(FsError::AlreadyExists);
        }

        let mut dst_parent = self.inodes[dst_parent_ino as usize];
        Self::check_perm(&dst_parent, cred, 2)?;
        let mut trash_dir = self.inodes[TRASH_INO as usize];

        let (tblk, tdata) = self.remove_dir_entry_staged(dev, TRASH_INO, target_ino_num)?;
        let mut bitmap = self.bitmap.clone();
        let kind = InodeKind::from_u8(target.kind).ok_or(FsError::Corrupt)?;
        let (dblk, ddata) = self.add_dir_entry_staged(
            dev,
            &mut bitmap,
            &mut dst_parent,
            target_ino_num,
            kind,
            &orig_name,
        )?;

        let now = crate::hal::ticks();
        target.parent_ino = dst_parent_ino;
        target.flags &= !FLAG_TRASH;
        target.mtime = now;
        dst_parent.mtime = now;
        trash_dir.mtime = now;

        let restored_path = self.reconstruct_path(dst_parent_ino, &orig_name);
        let updated = vec![trash_dir, dst_parent, target];
        let mut tx_entries = vec![(tblk, tdata), (dblk, ddata), (BITMAP_BLK, bitmap.clone())];
        let mut touched_iblks: Vec<u32> = Vec::new();
        for ino in &updated {
            let ib = Self::inode_blk_of(ino.ino);
            if !touched_iblks.contains(&ib) {
                touched_iblks.push(ib);
            }
        }
        let refs: Vec<&DiskInode> = updated.iter().collect();
        for ib in touched_iblks {
            tx_entries.push((ib, self.encode_inode_block_multi(ib, &refs)));
        }
        self.commit_entries(dev, tx_entries, Some(bitmap), updated)?;
        Ok(restored_path)
    }

    fn reconstruct_path(&self, dir_ino: u32, leaf: &str) -> String {
        if dir_ino == ROOT_INO {
            return format!("/{}", leaf);
        }
        let mut parts: Vec<String> = Vec::new();
        let mut cur = dir_ino;
        let mut depth = 0;
        while cur != ROOT_INO && depth < 32 {
            let parent = self.inodes[cur as usize].parent_ino;
            let name = self.inodes[cur as usize].get_orig_name();
            if name.is_empty() {
                break;
            }
            parts.push(name);
            if parent == cur {
                break;
            }
            cur = parent;
            depth += 1;
        }
        let mut out = String::new();
        for p in parts.iter().rev() {
            out.push('/');
            out.push_str(p);
        }
        out.push('/');
        out.push_str(leaf);
        out
    }

    fn file_contains_streaming(
        &self,
        dev: &mut impl BlockDevice,
        ino: &DiskInode,
        needle: &[u8],
    ) -> Result<bool, FsError> {
        if needle.is_empty() {
            return Ok(true);
        }
        if ino.size < needle.len() as u64 {
            return Ok(false);
        }
        let exts = self.collect_extents(dev, ino)?;
        let overlap = needle.len() - 1;
        let mut window: Vec<u8> = Vec::with_capacity(BLOCK_SIZE + overlap);
        let mut scratch = vec![0u8; BLOCK_SIZE];
        let mut pos = 0u64;
        let mut l_blk = 0u32;
        while pos < ino.size {
            let phys = Self::nth_phys_blk(&exts, l_blk).ok_or(FsError::Corrupt)?;
            self.read_block(dev, phys, &mut scratch)?;
            let take = ((ino.size - pos) as usize).min(BLOCK_SIZE);
            window.extend_from_slice(&scratch[..take]);
            if window.windows(needle.len()).any(|w| w == needle) {
                return Ok(true);
            }
            if window.len() > overlap {
                let keep_from = window.len() - overlap;
                window.copy_within(keep_from.., 0);
                window.truncate(overlap);
            }
            pos += take as u64;
            l_blk += 1;
        }
        Ok(false)
    }

    pub fn find(
        &self,
        dev: &mut impl BlockDevice,
        cwd: &str,
        root_path: &str,
        pattern: &str,
        search_content: bool,
        cred: CallerCred,
    ) -> Result<Vec<String>, FsError> {
        let canon = normalize_path(cwd, root_path)?;
        let start_ino = self.resolve_path(dev, "/", &canon, cred)?;
        let mut results = Vec::new();
        let mut stack: Vec<(u32, String, usize)> = vec![(start_ino, canon, 0)];
        while let Some((ino_num, path, depth)) = stack.pop() {
            if depth > 32 {
                continue;
            }
            let d = &self.inodes[ino_num as usize];
            if (d.flags & FLAG_TRASH) != 0 && path.starts_with("/Trash") {
                continue;
            }
            if d.kind == InodeKind::Dir as u8 {
                if Self::check_perm(d, cred, 4).is_err() {
                    continue;
                }
                let blks = self.read_dir_slots(dev, ino_num)?;
                for (_, data) in blks {
                    for i in 0..SLOTS_PER_DIR_BLK {
                        let slot = DirSlot::decode(&data[i * 128..(i + 1) * 128]).ok_or(FsError::Corrupt)?;
                        if slot.child_ino == 0 {
                            continue;
                        }
                        let name = slot.name_str().ok_or(FsError::Corrupt)?;
                        if ino_num == ROOT_INO && name == "Trash" {
                            continue;
                        }
                        let child_path = if path == "/" {
                            format!("/{}", name)
                        } else {
                            format!("{}/{}", path, name)
                        };
                        let child = &self.inodes[slot.child_ino as usize];
                        if child.kind == InodeKind::Dir as u8 {
                            if pattern.is_empty() || child_path.contains(pattern) {
                                results.push(child_path.clone());
                            }
                            stack.push((slot.child_ino, child_path, depth + 1));
                        } else if child.kind == InodeKind::File as u8 {
                            let name_hit = pattern.is_empty() || child_path.contains(pattern);
                            let content_hit = search_content
                                && Self::check_perm(child, cred, 4).is_ok()
                                && self.file_contains_streaming(dev, child, pattern.as_bytes())?;
                            if name_hit || content_hit {
                                results.push(child_path);
                            }
                        }
                    }
                }
            } else if d.kind == InodeKind::File as u8 {
                let name_hit = pattern.is_empty() || path.contains(pattern);
                let content_hit = search_content
                    && Self::check_perm(d, cred, 4).is_ok()
                    && self.file_contains_streaming(dev, d, pattern.as_bytes())?;
                if name_hit || content_hit {
                    results.push(path);
                }
            }
        }
        Ok(results)
    }

    // ------------------------------------------------------------------------
    // Standard POSIX.1-1988 USTAR TAR + GZIP/DEFLATE Archive Create & Extract
    // ------------------------------------------------------------------------

    fn write_ustar_header(
        out: &mut Vec<u8>,
        rel_path: &str,
        kind: InodeKind,
        mode: u16,
        uid: u16,
        gid: u16,
        size: u64,
        mtime: u64,
    ) -> Result<(), FsError> {
        let mut hdr = [0u8; 512];
        let mut name_part = rel_path;
        let mut prefix_part = "";
        if rel_path.len() > 100 {
            if let Some(split) = rel_path.rfind('/') {
                if split <= 155 && rel_path.len() - split - 1 <= 100 {
                    prefix_part = &rel_path[..split];
                    name_part = &rel_path[split + 1..];
                } else {
                    return Err(FsError::NameTooLong);
                }
            } else {
                return Err(FsError::NameTooLong);
            }
        }
        hdr[0..name_part.len()].copy_from_slice(name_part.as_bytes());
        hdr[100..108].copy_from_slice(format!("{:07o}\0", mode & 0o7777).as_bytes());
        hdr[108..116].copy_from_slice(format!("{:07o}\0", uid).as_bytes());
        hdr[116..124].copy_from_slice(format!("{:07o}\0", gid).as_bytes());
        hdr[124..136].copy_from_slice(format!("{:011o}\0", size).as_bytes());
        hdr[136..148].copy_from_slice(format!("{:011o}\0", mtime & 0o777_7777_7777).as_bytes());
        hdr[148..156].copy_from_slice(b"        ");
        hdr[156] = if kind == InodeKind::Dir { b'5' } else { b'0' };
        hdr[257..263].copy_from_slice(b"ustar\0");
        hdr[263..265].copy_from_slice(b"00");
        if !prefix_part.is_empty() {
            hdr[345..345 + prefix_part.len()].copy_from_slice(prefix_part.as_bytes());
        }
        let sum: u32 = hdr.iter().map(|&b| b as u32).sum();
        hdr[148..156].copy_from_slice(format!("{:06o}\0 ", sum).as_bytes());
        out.extend_from_slice(&hdr);
        Ok(())
    }

    pub fn tar_create(
        &self,
        dev: &mut impl BlockDevice,
        cwd: &str,
        src_path: &str,
        gzip: bool,
        cred: CallerCred,
    ) -> Result<Vec<u8>, FsError> {
        let canon = normalize_path(cwd, src_path)?;
        let root_ino = self.resolve_path(dev, "/", &canon, cred)?;
        let mut tar = Vec::new();
        let mut stack: Vec<(u32, String, String)> = vec![(root_ino, canon.clone(), String::new())];
        while let Some((ino_num, full_path, rel)) = stack.pop() {
            let d = &self.inodes[ino_num as usize];
            if d.kind == InodeKind::Dir as u8 {
                if !rel.is_empty() {
                    let dir_rel = if rel.ends_with('/') {
                        rel.clone()
                    } else {
                        format!("{}/", rel)
                    };
                    Self::write_ustar_header(
                        &mut tar,
                        &dir_rel,
                        InodeKind::Dir,
                        d.mode,
                        d.uid,
                        d.gid,
                        0,
                        d.mtime,
                    )?;
                }
                let blks = self.read_dir_slots(dev, ino_num)?;
                let mut children = Vec::new();
                for (_, data) in blks {
                    for i in 0..SLOTS_PER_DIR_BLK {
                        let slot = DirSlot::decode(&data[i * 128..(i + 1) * 128]).ok_or(FsError::Corrupt)?;
                        if slot.child_ino == 0 {
                            continue;
                        }
                        let name = slot.name_str().ok_or(FsError::Corrupt)?;
                        if ino_num == ROOT_INO && name == "Trash" {
                            continue;
                        }
                        let c_full = if full_path == "/" {
                            format!("/{}", name)
                        } else {
                            format!("{}/{}", full_path, name)
                        };
                        let c_rel = if rel.is_empty() {
                            String::from(name)
                        } else {
                            format!("{}/{}", rel, name)
                        };
                        children.push((slot.child_ino, c_full, c_rel));
                    }
                }
                for c in children.into_iter().rev() {
                    stack.push(c);
                }
            } else if d.kind == InodeKind::File as u8 {
                let leaf_rel = if rel.is_empty() {
                    full_path.rsplit('/').next().unwrap_or("file").to_string()
                } else {
                    rel
                };
                let data = self.read_file(dev, "/", &full_path, cred)?;
                Self::write_ustar_header(
                    &mut tar,
                    &leaf_rel,
                    InodeKind::File,
                    d.mode,
                    d.uid,
                    d.gid,
                    data.len() as u64,
                    d.mtime,
                )?;
                tar.extend_from_slice(&data);
                let rem = data.len() % 512;
                if rem != 0 {
                    tar.resize(tar.len() + (512 - rem), 0);
                }
            }
        }
        // 2 zero 512-byte EOF blocks
        tar.resize(tar.len() + 1024, 0);
        if gzip {
            Ok(crate::codec::gzip_compress(&tar))
        } else {
            Ok(tar)
        }
    }

    fn parse_octal(field: &[u8]) -> Option<u64> {
        let s = core::str::from_utf8(field).ok()?;
        let trimmed = s.trim_matches(|c: char| c == '\0' || c == ' ');
        if trimmed.is_empty() {
            return Some(0);
        }
        u64::from_str_radix(trimmed, 8).ok()
    }

    pub fn tar_extract(
        &mut self,
        dev: &mut impl BlockDevice,
        cwd: &str,
        archive: &[u8],
        dst_dir: &str,
        gzip: bool,
        cred: CallerCred,
    ) -> Result<usize, FsError> {
        let raw_owned;
        let tar = if gzip {
            raw_owned = crate::codec::gzip_decompress(archive).ok_or(FsError::InvalidArchive)?;
            raw_owned.as_slice()
        } else {
            archive
        };
        if tar.len() % 512 != 0 {
            return Err(FsError::InvalidArchive);
        }
        let base_dir = normalize_path(cwd, dst_dir)?;
        self.mkdir_p(dev, "/", &base_dir, 0o755, cred)?;

        let mut pos = 0usize;
        let mut extracted = 0usize;
        while pos + 512 <= tar.len() {
            let hdr = &tar[pos..pos + 512];
            pos += 512;
            if hdr.iter().all(|&b| b == 0) {
                break;
            }
            if &hdr[257..263] != b"ustar\0" && &hdr[257..263] != b"ustar " {
                return Err(FsError::InvalidArchive);
            }
            let expected_sum = Self::parse_octal(&hdr[148..156]).ok_or(FsError::InvalidArchive)?;
            let mut sum = 0u64;
            for (idx, &b) in hdr.iter().enumerate() {
                sum += if (148..156).contains(&idx) {
                    b' ' as u64
                } else {
                    b as u64
                };
            }
            if sum != expected_sum {
                return Err(FsError::InvalidArchive);
            }
            let name_end = hdr[0..100].iter().position(|&b| b == 0).unwrap_or(100);
            let name_s = core::str::from_utf8(&hdr[0..name_end]).map_err(|_| FsError::InvalidArchive)?;
            let pref_end = hdr[345..500].iter().position(|&b| b == 0).unwrap_or(155);
            let pref_s = core::str::from_utf8(&hdr[345..345 + pref_end]).map_err(|_| FsError::InvalidArchive)?;
            let rel = if pref_s.is_empty() {
                String::from(name_s)
            } else {
                format!("{}/{}", pref_s, name_s)
            };
            let rel_clean = rel.trim_end_matches('/');
            if rel.starts_with('/')
                || rel_clean.is_empty()
                || rel_clean.split('/').any(|seg| seg.is_empty() || seg == "." || seg == "..")
            {
                return Err(FsError::InvalidPath);
            }
            let mode = Self::parse_octal(&hdr[100..108]).ok_or(FsError::InvalidArchive)? as u16;
            let size = Self::parse_octal(&hdr[124..136]).ok_or(FsError::InvalidArchive)? as usize;
            let typeflag = hdr[156];
            let target = if base_dir == "/" {
                format!("/{}", rel_clean)
            } else {
                format!("{}/{}", base_dir, rel_clean)
            };

            if typeflag == b'5' || rel.ends_with('/') {
                self.mkdir_p(dev, "/", &target, mode & 0o7777, cred)?;
                extracted += 1;
            } else if typeflag == b'0' || typeflag == 0 {
                let padded = size.div_ceil(512) * 512;
                if pos + padded > tar.len() {
                    return Err(FsError::InvalidArchive);
                }
                if let Ok((p, _)) = split_parent(&target) {
                    self.mkdir_p(dev, "/", p, 0o755, cred)?;
                }
                self.write_file(dev, "/", &target, &tar[pos..pos + size], cred)?;
                let _ = self.chmod(dev, "/", &target, mode & 0o7777, cred);
                pos += padded;
                extracted += 1;
            } else {
                let padded = size.div_ceil(512) * 512;
                if pos + padded > tar.len() {
                    return Err(FsError::InvalidArchive);
                }
                pos += padded;
            }
        }
        Ok(extracted)
    }

    pub fn tar_create_to_file(
        &mut self,
        dev: &mut impl BlockDevice,
        cwd: &str,
        src_path: &str,
        out_archive_path: &str,
        gzip: bool,
        cred: CallerCred,
    ) -> Result<usize, FsError> {
        let bytes = self.tar_create(dev, cwd, src_path, gzip, cred)?;
        let len = bytes.len();
        self.write_file(dev, cwd, out_archive_path, &bytes, cred)?;
        Ok(len)
    }

    pub fn tar_extract_from_file(
        &mut self,
        dev: &mut impl BlockDevice,
        cwd: &str,
        archive_path: &str,
        dst_dir: &str,
        gzip: bool,
        cred: CallerCred,
    ) -> Result<usize, FsError> {
        let bytes = self.read_file(dev, cwd, archive_path, cred)?;
        self.tar_extract(dev, cwd, &bytes, dst_dir, gzip, cred)
    }
}

#[cfg(user_probe)]
pub struct MemBlockDevice {
    pub data: Vec<u8>,
}

#[cfg(user_probe)]
impl MemBlockDevice {
    pub fn new(sectors: u64) -> Self {
        let mut data = vec![0u8; (sectors as usize) * SECTOR_SIZE];
        data[..18].copy_from_slice(b"LUMA-VM-VOLUME-01\0");
        Self { data }
    }
}

#[cfg(user_probe)]
impl BlockDevice for MemBlockDevice {
    fn capacity_sectors(&self) -> u64 {
        (self.data.len() / SECTOR_SIZE) as u64
    }
    fn read_sectors(&mut self, lba: u64, buf: &mut [u8]) -> bool {
        let off = (lba as usize) * SECTOR_SIZE;
        if buf.len() % SECTOR_SIZE != 0 || off + buf.len() > self.data.len() {
            return false;
        }
        buf.copy_from_slice(&self.data[off..off + buf.len()]);
        true
    }
    fn write_sectors(&mut self, lba: u64, buf: &mut [u8]) -> bool {
        let off = (lba as usize) * SECTOR_SIZE;
        if lba < 8 || buf.len() % SECTOR_SIZE != 0 || off + buf.len() > self.data.len() {
            return false;
        }
        self.data[off..off + buf.len()].copy_from_slice(buf);
        true
    }
    fn flush(&mut self) -> bool {
        true
    }
}

#[cfg(user_probe)]
pub fn command_tests() {
    let mut v = Volume::empty();
    let i = v.add("a", "one two").unwrap();
    v.files[i].locked = true;
    assert_eq!(v.file_command("mv", "a b"), "Read only");
    assert_eq!(v.file_command("cp", "a b"), "Copied");
    assert_eq!(v.file_command("mv", "b a"), "Invalid or existing destination");
    assert_eq!(v.file_command("mv", "b ../a"), "Invalid or existing destination");
    assert_eq!(v.file_command("mv", "b notes/c"), "Moved");
    assert_eq!(v.file_command("trash", "notes/c"), "Moved to Trash");
    assert_eq!(v.file_command("cp", "notes/c d"), "File unavailable");
    assert_eq!(v.file_command("restore", "notes/c"), "Restored");
    assert_eq!(v.files[v.find("notes/c").unwrap()].data.str(), "one two");
    crate::hal::log("FILE_COMMANDS_OK\n");
}
