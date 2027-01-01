//! Two alternating generations. Write and flush the body before publishing
//! its commit sector. A failed mount or write disables all subsequent writes.
use crate::{
    block::Disk,
    fs::Volume,
    hal::{log, Pool},
};
const SIZE: usize = 23040;
const MAGIC: &[u8; 8] = b"LUMA-FS1";
const FORMAT: u8 = 1;
const STRIDE: usize = 2080;
fn crc(data: &[u8]) -> u32 {
    let mut c = !0u32;
    for b in data {
        c ^= *b as u32;
        for _ in 0..8 {
            c = (c >> 1) ^ (0xedb88320 & 0u32.wrapping_sub(c & 1))
        }
    }
    !c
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
}
impl Storage {
    pub unsafe fn new(pool: &mut Pool) -> Self {
        let body = core::slice::from_raw_parts_mut(pool.alloc(6).unwrap() as *mut u8, SIZE);
        Self {
            disk: Disk::attach(pool),
            generation: 0,
            body,
            failed: false,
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
        encode(v, self.body)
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
