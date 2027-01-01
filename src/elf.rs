//! Strict static ELF64 (x86-64) executable validator and segment parser.
//! Enforces bounds checking, page alignment, non-overlapping load ranges,
//! executable entry-point containment, and W^X (no writable + executable segments).
#![allow(dead_code)]

pub const ELF_MAGIC: [u8; 4] = [0x7f, b'E', b'L', b'F'];
pub const ELFCLASS64: u8 = 2;
pub const ELFDATA2LSB: u8 = 1;
pub const EV_CURRENT: u8 = 1;
pub const ET_EXEC: u16 = 2;
pub const EM_X86_64: u16 = 62;
pub const PT_LOAD: u32 = 1;
pub const PF_X: u32 = 1;
pub const PF_W: u32 = 2;
pub const PF_R: u32 = 4;

pub const MAX_SEGMENTS: usize = 8;
pub const USER_MIN_VA: u64 = 0x0000_0000_0040_0000;
pub const USER_MAX_VA: u64 = 0x0000_7fff_ffff_f000;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    pub vaddr: u64,
    pub memsz: u64,
    pub offset: u64,
    pub filesz: u64,
    pub flags: u32,
}

impl Segment {
    pub const fn empty() -> Self {
        Self {
            vaddr: 0,
            memsz: 0,
            offset: 0,
            filesz: 0,
            flags: 0,
        }
    }
    pub fn writable(&self) -> bool {
        self.flags & PF_W != 0
    }
    pub fn executable(&self) -> bool {
        self.flags & PF_X != 0
    }
}

#[derive(PartialEq, Eq)]
pub struct ElfImage {
    pub entry: u64,
    pub count: usize,
    pub segments: [Segment; MAX_SEGMENTS],
}

#[inline]
fn u16_le(b: &[u8], off: usize) -> Result<u16, &'static str> {
    let s = b.get(off..off + 2).ok_or("bounds")?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}

#[inline]
fn u32_le(b: &[u8], off: usize) -> Result<u32, &'static str> {
    let s = b.get(off..off + 4).ok_or("bounds")?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

#[inline]
fn u64_le(b: &[u8], off: usize) -> Result<u64, &'static str> {
    let s = b.get(off..off + 8).ok_or("bounds")?;
    Ok(u64::from_le_bytes([
        s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7],
    ]))
}

pub fn parse(data: &[u8]) -> Result<ElfImage, &'static str> {
    if data.len() < 64 {
        return Err("bounds");
    }
    if data[0..4] != ELF_MAGIC {
        return Err("bad magic");
    }
    if data[4] != ELFCLASS64 {
        return Err("not elf64");
    }
    if data[5] != ELFDATA2LSB {
        return Err("not little endian");
    }
    if data[6] != EV_CURRENT {
        return Err("bad version");
    }
    if u16_le(data, 16)? != ET_EXEC {
        return Err("not static exec");
    }
    if u16_le(data, 18)? != EM_X86_64 {
        return Err("not x86_64");
    }
    let entry = u64_le(data, 24)?;
    let phoff = u64_le(data, 32)? as usize;
    let phentsize = u16_le(data, 54)? as usize;
    let phnum = u16_le(data, 56)? as usize;
    if phentsize < 56 || phnum == 0 {
        return Err("bad phdr");
    }
    let table_end = phnum
        .checked_mul(phentsize)
        .and_then(|sz| phoff.checked_add(sz))
        .ok_or("bounds")?;
    if table_end > data.len() {
        return Err("bounds");
    }

    let mut segments = [Segment::empty(); MAX_SEGMENTS];
    let mut count = 0usize;
    let mut entry_exec = false;

    for i in 0..phnum {
        let base = phoff + i * phentsize;
        let p_type = u32_le(data, base)?;
        if p_type != PT_LOAD {
            continue;
        }
        if count >= MAX_SEGMENTS {
            return Err("too many segments");
        }
        let flags = u32_le(data, base + 4)?;
        let offset = u64_le(data, base + 8)?;
        let vaddr = u64_le(data, base + 16)?;
        let filesz = u64_le(data, base + 32)?;
        let memsz = u64_le(data, base + 40)?;
        if flags & (PF_W | PF_X) == (PF_W | PF_X) {
            return Err("wx violation");
        }
        if filesz > memsz || memsz == 0 {
            return Err("bad memsz");
        }
        if (offset & 4095) != (vaddr & 4095) {
            return Err("unaligned segment");
        }
        let file_end = offset.checked_add(filesz).ok_or("bounds")?;
        if file_end > data.len() as u64 {
            return Err("bounds");
        }
        let mem_end = vaddr.checked_add(memsz).ok_or("bad vaddr")?;
        if vaddr < USER_MIN_VA || mem_end > USER_MAX_VA {
            return Err("bad vaddr");
        }
        // Reject overlapping PT_LOAD segments (page granularity).
        let s0 = vaddr & !4095;
        let s1 = (mem_end + 4095) & !4095;
        for prev in &segments[..count] {
            let p0 = prev.vaddr & !4095;
            let p1 = (prev.vaddr + prev.memsz + 4095) & !4095;
            if s0 < p1 && p0 < s1 {
                return Err("overlap");
            }
        }
        if (flags & PF_X) != 0 && entry >= vaddr && entry < mem_end {
            entry_exec = true;
        }
        segments[count] = Segment {
            vaddr,
            memsz,
            offset,
            filesz,
            flags,
        };
        count += 1;
    }

    if count == 0 || !entry_exec {
        return Err("bad entry");
    }
    Ok(ElfImage {
        entry,
        count,
        segments,
    })
}

#[cfg(user_probe)]
pub unsafe fn tests() {
    use crate::hal::log;
    let make = |e_type: u16, e_machine: u16, flags: u32, entry: u64, filesz: u64, memsz: u64| {
        let mut buf = [0u8; 4096 + 128];
        buf[0..4].copy_from_slice(&ELF_MAGIC);
        buf[4] = ELFCLASS64;
        buf[5] = ELFDATA2LSB;
        buf[6] = EV_CURRENT;
        buf[16..18].copy_from_slice(&e_type.to_le_bytes());
        buf[18..20].copy_from_slice(&e_machine.to_le_bytes());
        buf[24..32].copy_from_slice(&entry.to_le_bytes());
        buf[32..40].copy_from_slice(&64u64.to_le_bytes()); // phoff
        buf[54..56].copy_from_slice(&56u16.to_le_bytes()); // phentsize
        buf[56..58].copy_from_slice(&1u16.to_le_bytes()); // phnum
        // PT_LOAD at offset 4096 -> vaddr 0x401000
        buf[64..68].copy_from_slice(&PT_LOAD.to_le_bytes());
        buf[68..72].copy_from_slice(&flags.to_le_bytes());
        buf[72..80].copy_from_slice(&4096u64.to_le_bytes());
        buf[80..88].copy_from_slice(&0x401000u64.to_le_bytes());
        buf[96..104].copy_from_slice(&filesz.to_le_bytes());
        buf[104..112].copy_from_slice(&memsz.to_le_bytes());
        buf[4096] = 0xc3; // ret
        buf
    };

    let good = make(ET_EXEC, EM_X86_64, PF_R | PF_X, 0x401000, 16, 16);
    let img = parse(&good).expect("valid static elf64");
    assert!(img.entry == 0x401000 && img.count == 1 && img.segments[0].executable());

    let mut bad_magic = good;
    bad_magic[0] = b'X';
    assert!(parse(&bad_magic) == Err("bad magic"));

    let mut bad_class = good;
    bad_class[4] = 1;
    assert!(parse(&bad_class) == Err("not elf64"));

    assert!(parse(&make(3, EM_X86_64, PF_R | PF_X, 0x401000, 16, 16)) == Err("not static exec"));
    assert!(parse(&make(ET_EXEC, 3, PF_R | PF_X, 0x401000, 16, 16)) == Err("not x86_64"));
    assert!(parse(&make(ET_EXEC, EM_X86_64, PF_R | PF_W | PF_X, 0x401000, 16, 16)) == Err("wx violation"));
    assert!(parse(&make(ET_EXEC, EM_X86_64, PF_R | PF_X, 0x402000, 16, 16)) == Err("bad entry"));
    assert!(parse(&make(ET_EXEC, EM_X86_64, PF_R | PF_X, 0x401000, 32, 16)) == Err("bad memsz"));
    assert!(parse(&good[..128]) == Err("bounds"));

    log("ELF_OK\n");
}
