//! Two alternating generations (Zone A: LUMA-FS1, LBAs 8..=104) +
//! Journaled extent-based hierarchical filesystem (Zone B: LUMAV2, LBAs 128+).
//! A failed mount or write disables all subsequent writes.
#![allow(dead_code)]
extern crate alloc;
use alloc::boxed::Box;
#[cfg(user_probe)]
use alloc::{string::String, vec, vec::Vec};

use crate::{
    block::Disk,
    fs::{FsError, FsV2, RecoveryInfo, Volume},
    hal::{log, Pool},
};

const SIZE: usize = 23040;
const MAGIC: &[u8; 8] = b"LUMA-FS1";
const FORMAT: u8 = 1;
const STRIDE: usize = 2080;

fn crc(data: &[u8]) -> u32 {
    crate::codec::crc32(data)
}

fn encode(v: &Volume, d: &mut [u8]) {
    d.fill(0);
    for (i, bin) in crate::process::BINARIES.iter().enumerate() {
        if v.installed[i] {
            let start = 16896 + 3072 * i;
            assert!(bin.len() <= 3072);
            d[start..start + bin.len()].copy_from_slice(bin);
        }
    }
    d[16654] = v.large as u8;
    d[16655] = v.reduced as u8;
    d[16656] = v.ui_scale;
    d[16657..16659].copy_from_slice(&v.pref_w.to_le_bytes());
    d[16659..16661].copy_from_slice(&v.pref_h.to_le_bytes());
    d[16640] = v.theme as u8;
    d[16641] = (!v.online) as u8;
    for i in 0..11 {
        d[16642 + i] = (!v.enabled[i]) as u8
    }
    for (f, slot) in v.files.iter().zip(d.chunks_exact_mut(STRIDE)) {
        if f.name.len == 0 {
            continue;
        }
        slot[0] = f.name.len as u8;
        slot[1] = f.trash as u8 | (f.locked as u8) << 1;
        slot[2..4].copy_from_slice(&(f.data.len as u16).to_le_bytes());
        slot[4..4 + f.name.len].copy_from_slice(f.name.str().as_bytes());
        if f.compressed {
            slot[1] |= 4;
            let out = crate::codec::pack(
                f.data.str().as_bytes(),
                (&mut slot[32..]).try_into().unwrap(),
            );
            slot[28..30].copy_from_slice(&(out as u16).to_le_bytes());
        } else {
            slot[32..32 + f.data.len].copy_from_slice(f.data.str().as_bytes())
        }
    }
}

fn decode(d: &[u8]) -> Option<Volume> {
    let mut v = Volume::empty();
    for (i, bin) in crate::process::BINARIES.iter().enumerate() {
        let start = 16896 + 3072 * i;
        // Only exact copies from this release may be linked into the registry.
        v.installed[i] = &d[start..start + bin.len()] == *bin;
    }
    v.large = d[16654] != 0;
    v.reduced = d[16655] != 0;
    v.ui_scale = d[16656];
    if v.ui_scale > 4 {
        return None;
    }
    v.pref_w = u16::from_le_bytes([d[16657], d[16658]]);
    v.pref_h = u16::from_le_bytes([d[16659], d[16660]]);
    v.theme = d[16640] as usize;
    if v.theme > 2 {
        return None;
    }
    v.online = d[16641] == 0;
    for i in 0..10 {
        v.enabled[i] = matches!(i, 5 | 7) || d[16642 + i] == 0
    }
    for (i, slot) in d.chunks_exact(STRIDE).take(8).enumerate() {
        let n = slot[0] as usize;
        if n == 0 {
            continue;
        }
        let m = u16::from_le_bytes([slot[2], slot[3]]) as usize;
        if n > 24 || m > 2048 || slot[1] > 7 {
            return None;
        }
        let name = core::str::from_utf8(&slot[4..4 + n]).ok()?;
        let mut tmp = [0u8; 2048];
        let compressed = slot[1] & 4 != 0;
        let data = if compressed {
            let n = u16::from_le_bytes([slot[28], slot[29]]) as usize;
            if crate::codec::expand(slot.get(32..32 + n)?, &mut tmp)? != m {
                return None;
            }
            core::str::from_utf8(&tmp[..m]).ok()?
        } else {
            core::str::from_utf8(&slot[32..32 + m]).ok()?
        };
        if !v.valid(name) {
            return None;
        }
        let f = &mut v.files[i];
        f.compressed = compressed;
        f.name.set(name);
        f.data.set(data);
        if f.data.len != m || f.name.len != n {
            return None;
        }
        f.trash = slot[1] & 1 != 0;
        f.locked = slot[1] & 2 != 0;
    }
    Some(v)
}

pub struct Storage {
    disk: Option<Disk>,
    generation: u64,
    body: &'static mut [u8],
    failed: bool,
    v2: Option<Box<FsV2>>,
}

impl Storage {
    pub unsafe fn new(pool: &mut Pool) -> Self {
        let body = core::slice::from_raw_parts_mut(pool.alloc(6).unwrap() as *mut u8, SIZE);
        #[allow(unused_mut)]
        let mut disk = Disk::attach(pool);
        #[cfg(user_probe)]
        if let Some(ref mut d) = disk {
            run_v2_probe(d);
        }
        Self {
            disk,
            generation: 0,
            body,
            failed: false,
            v2: None,
        }
    }

    pub fn status(&self) -> &'static str {
        if self.failed {
            "Save disabled"
        } else if self.disk.is_some() {
            "Local disk"
        } else {
            "RAM only"
        }
    }

    pub fn has_v2(&self) -> bool {
        self.v2.is_some()
    }

    pub fn v2(&self) -> Option<&FsV2> {
        self.v2.as_deref()
    }

    pub fn v2_mut(&mut self) -> Option<(&mut FsV2, &mut Disk)> {
        if self.failed {
            return None;
        }
        match (self.v2.as_deref_mut(), self.disk.as_mut()) {
            (Some(fs), Some(d)) => Some((fs, d)),
            _ => None,
        }
    }

    pub fn format_v2(&mut self) -> Result<(), FsError> {
        if self.failed {
            return Err(FsError::ReadOnly);
        }
        let disk = self.disk.as_mut().ok_or(FsError::IoError)?;
        let fs = FsV2::format(disk)?;
        self.v2 = Some(Box::new(fs));
        Ok(())
    }

    pub fn recover_v2(&mut self) -> Result<RecoveryInfo, FsError> {
        if self.failed {
            return Err(FsError::ReadOnly);
        }
        let disk = self.disk.as_mut().ok_or(FsError::IoError)?;
        let info = FsV2::recover(disk)?;
        let fs = FsV2::mount_readonly(disk)?;
        self.v2 = Some(Box::new(fs));
        Ok(info)
    }

    pub fn save_display(&mut self, w: u16, h: u16) -> bool {
        // The display sector shares the volume's write protection.
        if self.failed {
            log("DISK_PREF_FAIL\n");
            return false;
        }
        let Some(disk) = self.disk.as_mut() else {
            log("DISK_PREF_FAIL\n");
            return false;
        };
        let mut sec = [0u8; 512];
        sec[..8].copy_from_slice(b"LUMA-DSP");
        sec[8..10].copy_from_slice(&w.to_le_bytes());
        sec[10..12].copy_from_slice(&h.to_le_bytes());
        let sum = crc(&sec[..12]);
        sec[12..16].copy_from_slice(&sum.to_le_bytes());
        if disk.transfer(104, &mut sec, true) {
            log("DISK_PREF_SAVED\n");
            true
        } else {
            self.failed = true;
            log("DISK_PREF_FAIL\n");
            false
        }
    }

    pub fn mount(&mut self, v: &mut Volume) {
        let Some(disk) = self.disk.as_mut() else {
            return;
        };
        let mut bad = false;
        for slot in 0..2 {
            let mut h = [0u8; 512];
            let lba = 8 + slot * 48;
            if !disk.transfer(lba, &mut h, false) {
                self.failed = true;
                break;
            }
            if h.iter().all(|b| *b == 0) {
                continue;
            }
            // Byte 24 is outside the original header CRC. Never treat a
            // newer format as a damaged slot that the next save can reuse.
            // Continue scanning for a known snapshot to expose in memory.
            if h.starts_with(b"LUMA-FS") && (&h[..8] != MAGIC || h[24] > FORMAT) {
                self.failed = true;
                log("UNSUPPORTED_VOLUME\n");
                continue;
            }
            let seq = u64::from_le_bytes(h[8..16].try_into().unwrap());
            if &h[..8] != MAGIC
                || h[20..24] != crc(&h[..20]).to_le_bytes()
                || seq % 2 != slot
                || seq == 0
            {
                bad = true;
                continue;
            }
            if !disk.transfer(lba + 1, self.body, false) {
                self.failed = true;
                break;
            }
            let legacy = h[24] == 0;
            let body_size = if legacy { 17408 } else { SIZE };
            if h[16..20] != crc(&self.body[..body_size]).to_le_bytes() {
                bad = true;
                continue;
            }
            let Some(mut vol) = decode(self.body) else {
                bad = true;
                continue;
            };
            if legacy {
                vol.installed = [true; 2]
            }
            if seq > self.generation {
                *v = vol;
                self.generation = seq
            }
        }
        if bad && self.generation == 0 {
            self.failed = true
        }
        if self.failed {
            log("VOLUME_ERROR\n")
        } else if bad {
            log("RECOVERED\n")
        } else if self.generation > 0 {
            log("RESTORED\n")
        } else {
            log("EMPTY_VOLUME\n")
        }
        encode(v, self.body);

        // Strictly read-only Zone B probe: never auto-format or write during mount().
        if !self.failed && FsV2::probe_superblock(disk).is_some() {
            if let Ok(fs2) = FsV2::mount_readonly(disk) {
                self.v2 = Some(Box::new(fs2));
            }
        }
    }

    pub fn sync(&mut self, v: &Volume) -> bool {
        if self.failed || self.disk.is_none() {
            return true;
        }
        // Byte comparison avoids treating a checksum collision as an unchanged file.
        let mut scratch = [0u8; SIZE];
        encode(v, &mut scratch);
        if self.body == scratch {
            return true;
        }
        let Some(seq) = self.generation.checked_add(1) else {
            self.failed = true;
            return false;
        };
        let lba = 8 + (seq % 2) * 48;
        let mut h = [0u8; 512];
        h[24] = FORMAT;
        h[..8].copy_from_slice(MAGIC);
        h[8..16].copy_from_slice(&seq.to_le_bytes());
        h[16..20].copy_from_slice(&crc(&scratch).to_le_bytes());
        let sum = crc(&h[..20]);
        h[20..24].copy_from_slice(&sum.to_le_bytes());
        let disk = self.disk.as_mut().unwrap();
        if disk.transfer(lba + 1, &mut scratch, true) && disk.transfer(lba, &mut h, true) {
            self.body.copy_from_slice(&scratch);
            self.generation = seq;
            log("COMMIT\n");
            true
        } else {
            self.failed = true;
            log("SAVE_ERROR\n");
            false
        }
    }
}

#[cfg(user_probe)]
fn expected_blob_size(disk: &Disk) -> usize {
    if disk.capacity_sectors() >= 4096 {
        262_144
    } else {
        65_536
    }
}

#[cfg(user_probe)]
fn expected_blob_byte(idx: usize) -> u8 {
    ((idx.wrapping_mul(131) ^ (idx >> 8)) & 0xff) as u8
}

#[cfg(user_probe)]
fn verify_persisted_v2_state(fs: &FsV2, disk: &mut Disk) {
    use crate::fs::CallerCred;
    let root = CallerCred::ROOT;
    let readme = fs
        .read_file(disk, "/", "/docs/2027/specs/readme.txt", root)
        .expect("read persisted readme");
    assert!(readme == b"LumaFS v2 persistent hierarchy check\n");

    let blob_size = expected_blob_size(disk);
    let info = fs
        .stat(disk, "/", "/big/blob.bin", root)
        .expect("stat persisted blob");
    assert!(info.size == blob_size as u64);
    let mut chunk = vec![0u8; 16384];
    let mut off = 0usize;
    while off < blob_size {
        let want = (blob_size - off).min(chunk.len());
        let n = fs
            .read_at(disk, "/", "/big/blob.bin", off as u64, &mut chunk[..want], root)
            .expect("read_at persisted blob");
        assert!(n == want);
        for (j, &b) in chunk[..n].iter().enumerate() {
            assert!(b == expected_blob_byte(off + j));
        }
        off += n;
    }
}

#[cfg(user_probe)]
fn run_v2_probe(disk: &mut Disk) {
    use crate::fs::{
        normalize_path, BlockDevice, CallerCred, MemBlockDevice, DATA_START_LBA, SB_PRIMARY_LBA,
        SECTOR_SIZE, WAL_BLOCKS, WAL_START_LBA, SECTORS_PER_BLOCK,
    };

    // The generic VM volume marker is also on real development sessions.
    // Only the filesystem test harness opts disposable disks into this probe.
    let mut marker = [0u8; SECTOR_SIZE];
    if !disk.read_sectors(127, &mut marker) || !marker.starts_with(b"LUMA-FSV2-TEST\0") {
        return;
    }
    if FsV2::probe_superblock(disk).is_some() {
        // Reboot or torn-write recovery boot: mount read-only, verify persisted
        // files & large blob, then clean up torn WAL/SB if needed.
        let fs = FsV2::mount_readonly(disk).expect("v2 reboot mount_readonly");
        verify_persisted_v2_state(&fs, disk);
        let _ = FsV2::recover(disk).expect("v2 reboot recover");
        let fs2 = FsV2::mount_readonly(disk).expect("v2 post-recover mount");
        verify_persisted_v2_state(&fs2, disk);
        log("FS_V2_DIRS_OK\n");
        return;
    }

    // Never treat unreadable or damaged headers as a fresh disk.
    for slot_lba in [8u64, 56u64, SB_PRIMARY_LBA, crate::fs::SB_MIRROR_LBA] {
        let mut h = [0u8; 512];
        if !disk.transfer(slot_lba, &mut h, false) || h.iter().any(|&b| b != 0) {
            return;
        }
    }

    // Cold boot on fresh disk: format Zone B and execute full M7 suite.
    let mut fs = FsV2::format(disk).expect("v2 format");
    let root = CallerCred::ROOT;
    let user = CallerCred { uid: 1000, gid: 1000 };

    // 1. Hierarchical directories, canonicalization, permissions, Trash/restore, recursive find.
    assert!(normalize_path("/docs/2027", "../2027/./specs/readme.txt").unwrap() == "/docs/2027/specs/readme.txt");
    let long_path = String::from("/") + &"a".repeat(260);
    assert!(normalize_path("/", &long_path) == Err(FsError::NameTooLong));

    fs.mkdir_p(disk, "/", "/docs/2027/specs", 0o755, root).unwrap();
    fs.mkdir(disk, "/", "/work", 0o755, root).unwrap();
    let mut cwd = String::from("/");
    fs.cd(disk, &mut cwd, "docs/../docs/./2027", root).unwrap();
    assert!(cwd == "/docs/2027");
    fs.write_file(
        disk,
        &cwd,
        "specs/readme.txt",
        b"LumaFS v2 persistent hierarchy check\n",
        root,
    )
    .unwrap();

    fs.cp(
        disk,
        "/",
        "/docs/2027/specs/readme.txt",
        "/work/copy.txt",
        root,
    )
    .unwrap();
    fs.mv(disk, "/", "/work/copy.txt", "/work/moved.txt", root)
        .unwrap();
    assert!(fs.stat(disk, "/", "/work/copy.txt", root) == Err(FsError::NotFound));

    fs.chown(disk, "/", "/work/moved.txt", 1000, 1000, root).unwrap();
    fs.chmod(disk, "/", "/work/moved.txt", 0o444, user).unwrap();
    assert!(fs.write_file(disk, "/", "/work/moved.txt", b"x", user) == Err(FsError::PermissionDenied));
    fs.chmod(disk, "/", "/work/moved.txt", 0o644, user).unwrap();
    fs.set_locked(disk, "/", "/work/moved.txt", true, root).unwrap();
    assert!(fs.write_file(disk, "/", "/work/moved.txt", b"x", root) == Err(FsError::ReadOnly));
    fs.set_locked(disk, "/", "/work/moved.txt", false, root).unwrap();

    fs.move_to_trash(disk, "/", "/work/moved.txt", root).unwrap();
    assert!(fs.stat(disk, "/", "/work/moved.txt", root) == Err(FsError::NotFound));
    let trash_list = fs.readdir(disk, "/", "/Trash", root).unwrap();
    assert!(trash_list.iter().any(|e| e.name == "moved.txt"));
    let restored = fs.restore_from_trash(disk, "moved.txt", root).unwrap();
    assert!(restored == "/work/moved.txt");
    assert!(
        fs.read_file(disk, "/", "/work/moved.txt", root).unwrap()
            == b"LumaFS v2 persistent hierarchy check\n"
    );

    assert!(fs.rmdir(disk, "/", "/work", root) == Err(FsError::NotEmpty));
    fs.unlink(disk, "/", "/work/moved.txt", root).unwrap();
    fs.rmdir(disk, "/", "/work", root).unwrap();

    // Streaming recursive find across >2048 B file
    let mut big_note = vec![b' '; 8192];
    big_note[6000..6009].copy_from_slice(b"NEEDLE_6K");
    fs.write_file(disk, "/", "/docs/2027/specs/note8k.txt", &big_note, root)
        .unwrap();
    let hits = fs.find(disk, "/", "/", "NEEDLE_6K", true, root).unwrap();
    assert!(hits == vec![String::from("/docs/2027/specs/note8k.txt")]);
    fs.unlink(disk, "/", "/docs/2027/specs/note8k.txt", root).unwrap();

    let ro = FsV2::mount_readonly(disk).unwrap();
    assert!(
        ro.read_file(disk, "/", "/docs/2027/specs/readme.txt", root)
            .unwrap()
            == b"LumaFS v2 persistent hierarchy check\n"
    );
    log("FS_V2_DIRS_OK\n");

    // 2. Large file (64 KiB on 1 MiB, 256 KiB on >= 2 MiB) via streaming write_at/read_at.
    fs.mkdir(disk, "/", "/big", 0o755, root).unwrap();
    let blob_size = expected_blob_size(disk);
    let mut chunk = vec![0u8; 16384];
    let mut off = 0usize;
    while off < blob_size {
        let take = (blob_size - off).min(chunk.len());
        for (j, slot) in chunk[..take].iter_mut().enumerate() {
            *slot = expected_blob_byte(off + j);
        }
        fs.write_at(disk, "/", "/big/blob.bin", off as u64, &chunk[..take], root)
            .unwrap();
        off += take;
    }
    let ro2 = FsV2::mount_readonly(disk).unwrap();
    verify_persisted_v2_state(&ro2, disk);
    log("FS_V2_LARGE_OK\n");

    // 3. Standard USTAR .tar + DEFLATE .tar.gz archive create & extract.
    fs.mkdir_p(disk, "/", "/pkg_src/sub", 0o755, root).unwrap();
    fs.write_file(disk, "/", "/pkg_src/sub/hello.txt", b"ustar-hello\n", root)
        .unwrap();
    let mut rep = Vec::with_capacity(4096);
    for i in 0..4096 {
        rep.push(b"LumaArchiveData!"[i % 16]);
    }
    fs.write_file(disk, "/", "/pkg_src/data.bin", &rep, root).unwrap();
    let raw_tar = fs.tar_create(disk, "/", "/pkg_src", false, root).unwrap();
    assert!(raw_tar.len() >= 1536 && &raw_tar[257..263] == b"ustar\0");
    let tgz_len = fs
        .tar_create_to_file(disk, "/", "/pkg_src", "/pkg.tar.gz", true, root)
        .unwrap();
    assert!(tgz_len < raw_tar.len());
    let ext_cnt = fs
        .tar_extract_from_file(disk, "/", "/pkg.tar.gz", "/pkg_out", true, root)
        .unwrap();
    assert!(ext_cnt >= 3);
    assert!(
        fs.read_file(disk, "/", "/pkg_out/sub/hello.txt", root)
            .unwrap()
            == b"ustar-hello\n"
    );
    assert!(fs.read_file(disk, "/", "/pkg_out/data.bin", root).unwrap() == rep);

    // Traversal rejection check
    let mut bad_tar = vec![0u8; 1024];
    bad_tar[0..9].copy_from_slice(b"../escape");
    bad_tar[100..108].copy_from_slice(b"0000644\0");
    bad_tar[108..116].copy_from_slice(b"0000000\0");
    bad_tar[116..124].copy_from_slice(b"0000000\0");
    bad_tar[124..136].copy_from_slice(b"00000000000\0");
    bad_tar[136..148].copy_from_slice(b"00000000000\0");
    bad_tar[148..156].copy_from_slice(b"        ");
    bad_tar[156] = b'0';
    bad_tar[257..263].copy_from_slice(b"ustar\0");
    bad_tar[263..265].copy_from_slice(b"00");
    let bsum: u32 = bad_tar[..512].iter().map(|&b| b as u32).sum();
    let bsum_s = alloc::format!("{:06o}\0 ", bsum);
    bad_tar[148..156].copy_from_slice(bsum_s.as_bytes());
    assert!(fs.tar_extract(disk, "/", &bad_tar, "/pkg_out", false, root) == Err(FsError::InvalidPath));

    // Clean temporary archive test files so disk stays tidy.
    for p in [
        "/pkg_src/sub/hello.txt",
        "/pkg_src/data.bin",
        "/pkg_out/sub/hello.txt",
        "/pkg_out/data.bin",
        "/pkg.tar.gz",
    ] {
        fs.unlink(disk, "/", p, root).unwrap();
    }
    for d in ["/pkg_src/sub", "/pkg_src", "/pkg_out/sub", "/pkg_out"] {
        fs.rmdir(disk, "/", d, root).unwrap();
    }
    log("FS_V2_TAR_OK\n");

    // 4. WAL torn-write & superblock crash recovery checks on scratch MemBlockDevice.
    let mut mem = MemBlockDevice::new(2048);
    let mut mfs = FsV2::format(&mut mem).unwrap();
    mfs.write_file(&mut mem, "/", "/persist.txt", b"committed-before-crash", root)
        .unwrap();
    // A sparse extension after truncation must not reveal the removed bytes.
    mfs.write_file(&mut mem, "/", "/gap", b"abcdef", root).unwrap();
    mfs.truncate(&mut mem, "/", "/gap", 1, root).unwrap();
    mfs.write_at(&mut mem, "/", "/gap", 4, b"x", root).unwrap();
    assert_eq!(mfs.read_file(&mut mem, "/", "/gap", root).unwrap(), b"a\0\0\0x");
    mfs.truncate(&mut mem, "/", "/gap", 4100, root).unwrap();
    let extended = mfs.read_file(&mut mem, "/", "/gap", root).unwrap();
    assert!(extended.len() == 4100 && extended[5..].iter().all(|&b| b == 0));
    assert!(mfs.write_at(&mut mem, "/", "/gap", 1 << 50, b"x", root) == Err(FsError::NoSpace));

    // 4a. Committed WAL replay (valid TX_BEGIN + TX_COMMIT, uncheckpointed home block).
    let target_blk: u32 = 200;
    let mut payload = vec![0xA5u8; 4096];
    let pcrc = crate::codec::crc32(&payload);
    let mut w0 = vec![0u8; 4096];
    w0[0..8].copy_from_slice(b"LUMAWALB");
    w0[8..16].copy_from_slice(&99u64.to_le_bytes());
    w0[16..20].copy_from_slice(&1u32.to_le_bytes());
    w0[20..24].copy_from_slice(&target_blk.to_le_bytes());
    w0[44..48].copy_from_slice(&pcrc.to_le_bytes());
    let w0_crc = crate::codec::crc32(&w0[..68]);
    w0[68..72].copy_from_slice(&w0_crc.to_le_bytes());
    let mut w7 = vec![0u8; 4096];
    w7[0..8].copy_from_slice(b"LUMAWALC");
    w7[8..68].copy_from_slice(&w0[8..68]);
    let w7_crc = crate::codec::crc32(&w7[..4092]);
    w7[4092..4096].copy_from_slice(&w7_crc.to_le_bytes());
    assert!(mem.write_sectors(WAL_START_LBA + SECTORS_PER_BLOCK, &mut payload));
    assert!(mem.write_sectors(WAL_START_LBA, &mut w0));
    assert!(mem.write_sectors(
        WAL_START_LBA + (WAL_BLOCKS as u64 - 1) * SECTORS_PER_BLOCK,
        &mut w7
    ));
    let m_replay = FsV2::mount_readonly(&mut mem).unwrap();
    assert!(m_replay.recovery.wal_replayed);
    let rec_a = FsV2::recover(&mut mem).unwrap();
    assert!(rec_a.wal_replayed);
    let mut home_chk = vec![0u8; 4096];
    assert!(mem.read_sectors(DATA_START_LBA + (target_blk as u64) * SECTORS_PER_BLOCK, &mut home_chk));
    assert!(home_chk.iter().all(|&b| b == 0xA5));

    // 4b. Torn TX_BEGIN discard.
    let mut torn_b = [0u8; SECTOR_SIZE];
    torn_b[..16].copy_from_slice(b"TX_BEGIN_TORN\x00\x01\x00");
    assert!(mem.write_sectors(WAL_START_LBA, &mut torn_b));
    let m_tb = FsV2::mount_readonly(&mut mem).unwrap();
    assert!(m_tb.recovery.wal_discarded);
    assert!(m_tb.read_file(&mut mem, "/", "/persist.txt", root).unwrap() == b"committed-before-crash");
    assert!(FsV2::recover(&mut mem).unwrap().wal_discarded);

    // 4c. Torn TX_COMMIT (bad tail CRC) discard.
    assert!(mem.write_sectors(WAL_START_LBA, &mut w0));
    w7[4095] ^= 1;
    assert!(mem.write_sectors(
        WAL_START_LBA + (WAL_BLOCKS as u64 - 1) * SECTORS_PER_BLOCK,
        &mut w7
    ));
    let m_tc = FsV2::mount_readonly(&mut mem).unwrap();
    assert!(m_tc.recovery.wal_discarded);
    assert!(FsV2::recover(&mut mem).unwrap().wal_discarded);

    // 4d. Torn checkpoint tail discard.
    let mut torn_p = vec![0u8; 4096];
    torn_p[..16].copy_from_slice(b"TX_CHKPT_PARTIAL");
    assert!(mem.write_sectors(
        WAL_START_LBA + (WAL_BLOCKS as u64 - 1) * SECTORS_PER_BLOCK,
        &mut torn_p
    ));
    let m_tp = FsV2::mount_readonly(&mut mem).unwrap();
    assert!(m_tp.recovery.wal_discarded);
    assert!(FsV2::recover(&mut mem).unwrap().wal_discarded);

    // 4e. Torn primary superblock -> mirror fallback & repair.
    let mut bad_sb = [0u8; SECTOR_SIZE];
    bad_sb[..64].fill(0xff);
    assert!(mem.write_sectors(SB_PRIMARY_LBA, &mut bad_sb));
    let m_sb = FsV2::mount_readonly(&mut mem).unwrap();
    assert!(m_sb.recovery.used_mirror_sb);
    assert!(m_sb.read_file(&mut mem, "/", "/persist.txt", root).unwrap() == b"committed-before-crash");
    let rec_sb = FsV2::recover(&mut mem).unwrap();
    assert!(rec_sb.used_mirror_sb && rec_sb.repaired_primary_sb);

    log("FS_V2_TORN_RECOVERED\n");
}

#[cfg(user_probe)]
pub fn tests() {
    let mut buf = [0u8; SIZE];
    assert!(crc(b"123456789") == 0xcbf43926);
    let mut v = Volume::empty();
    assert!(v.add("../foo", "").is_none());
    let name = "notes/test";
    let i = v.add(name, "repeat repeat repeat repeat").unwrap();
    assert!(v.add(name, "").is_none());
    v.files[i].compressed = true;
    v.files[i].locked = true;
    v.theme = 2;
    v.installed[0] = false;
    encode(&v, &mut buf);
    let recovered = decode(&buf).unwrap();
    assert!(
        recovered.files[i].data.str() == v.files[i].data.str()
            && recovered.theme == 2
            && recovered.files[i].locked
            && !recovered.installed[0]
    );
    buf[28] = 255;
    buf[29] = 255;
    assert!(decode(&buf).is_none());
    log("VOLUME_UNIT_OK\n")
}
