use core::{
    arch::{asm, global_asm},
    mem::transmute,
    sync::atomic::{AtomicU8, AtomicU64, Ordering},
};
pub unsafe fn out(p: u16, v: u8) {
    asm!("out dx,al",in("dx")p,in("al")v)
}
pub unsafe fn read(p: u16) -> u8 {
    let v;
    asm!("in al,dx",in("dx")p,out("al")v);
    v
}
const COM1: u16 = 0x3f8;
const UART_NEW: u8 = 0;
const UART_DISABLED: u8 = 1;
const UART_READY: u8 = 2;
static UART: AtomicU8 = AtomicU8::new(UART_NEW);

// Probe once on the first trace byte, before AP startup. Keep E9 usable even
// when a VM omits its UART or its file-backed serial port stops responding.
fn trace_byte(b: u8) {
    unsafe {
        out(0xe9, b);
        let mut state = UART.load(Ordering::Acquire);
        if state == UART_NEW {
            if UART.compare_exchange(UART_NEW, UART_DISABLED, Ordering::AcqRel, Ordering::Acquire).is_err() {
                return;
            }
            if read(COM1 + 5) == 0xff {
                return;
            }
            out(COM1 + 3, 0x03); // DLAB clear before disabling interrupts
            out(COM1 + 1, 0x00);
            out(COM1 + 3, 0x80);
            out(COM1, 1); // divisor 1, 115200 baud
            out(COM1 + 1, 0);
            out(COM1 + 3, 0x03); // 8 data bits, no parity, one stop bit
            out(COM1 + 2, 0x07); // enable and clear FIFOs
            out(COM1 + 4, 0x03); // DTR and RTS
            state = UART_READY;
            UART.store(state, Ordering::Release);
        }
        if state == UART_READY {
            for _ in 0..512 {
                let status = read(COM1 + 5);
                if status == 0xff {
                    break;
                }
                if status & 0x20 != 0 {
                    out(COM1, b);
                    return;
                }
                core::hint::spin_loop();
            }
            // A stalled diagnostic port must never block the desktop.
            UART.store(UART_DISABLED, Ordering::Release);
        }
    }
}

pub fn log(s: &str) {
    for b in s.bytes() {
        trace_byte(b)
    }
}
pub(crate) fn log_usize(mut n: usize) {
    let mut buf = [0u8; 20];
    let mut i = 0;
    if n == 0 {
        trace_byte(b'0');
        return;
    }
    while n > 0 {
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
        i += 1;
    }
    while i > 0 {
        i -= 1;
        trace_byte(buf[i]);
    }
}
#[repr(C)]
struct Mode {
    max: u32,
    id: u32,
    info: *const u32,
    size: usize,
    base: usize,
    len: usize,
}
#[repr(C)]
struct Gop {
    query: unsafe extern "efiapi" fn(*mut Gop, u32, &mut usize, &mut *mut u32) -> usize,
    set: unsafe extern "efiapi" fn(*mut Gop, u32) -> usize,
    blt: usize,
    mode: *mut Mode,
}
pub const MAX_MODES: usize = 16;

const BLOCK_IO_GUID: [u32; 4] = [0x964e_5b21, 0x11d2_6459, 0x398e_a000, 0x3b72_69c9];
// Wait: bytes of 964e5b21-6459-11d2-8e39-00a0c969723b:
// d1=0x964e5b21, d2=0x6459, d3=0x11d2, d4=[0x8e,0x39,0x00,0xa0,0xc9,0x69,0x72,0x3b]
const BLOCK_IO_GUID_OK: [u32; 4] = [0x964e_5b21, 0x11d2_6459, 0xa000_398e, 0x3b72_69c9];
#[repr(C)]
struct BlockIoMedia {
    media_id: u32,
    removable: u8,
    present: u8,
    logical_part: u8,
    read_only: u8,
    write_caching: u8,
    _pad: [u8; 3],
    block_size: u32,
}
#[repr(C)]
struct BlockIo {
    revision: u64,
    media: *const BlockIoMedia,
    reset: usize,
    read_blocks: unsafe extern "efiapi" fn(*mut BlockIo, u32, u64, usize, *mut u8) -> usize,
}

fn disp_crc(data: &[u8]) -> u32 {
    let mut c = !0u32;
    for b in data {
        c ^= *b as u32;
        for _ in 0..8 {
            c = (c >> 1) ^ (0xedb88320 & 0u32.wrapping_sub(c & 1));
        }
    }
    !c
}

unsafe fn read_disk_display_pref(bs: *const usize) -> Option<(usize, usize)> {
    let _ = BLOCK_IO_GUID;
    let locate_buf: extern "efiapi" fn(usize, *const u32, usize, *mut usize, *mut *mut usize) -> usize =
        transmute(*bs.add(3 + 36));
    let handle_proto: extern "efiapi" fn(usize, *const u32, *mut *mut BlockIo) -> usize =
        transmute(*bs.add(3 + 16));
    let free: extern "efiapi" fn(*mut usize) -> usize = transmute(*bs.add(10));
    let mut count: usize = 0;
    let mut handles: *mut usize = core::ptr::null_mut();
    // ByProtocol = 2
    if locate_buf(2, BLOCK_IO_GUID_OK.as_ptr(), 0, &mut count, &mut handles) != 0
        || handles.is_null()
    {
        return None;
    }
    let mut found = None;
    let mut sec = [0u8; 512];
    for i in 0..count {
        let mut bio: *mut BlockIo = core::ptr::null_mut();
        if handle_proto(*handles.add(i), BLOCK_IO_GUID_OK.as_ptr(), &mut bio) != 0
            || bio.is_null()
        {
            continue;
        }
        let media = &*(*bio).media;
        if media.present == 0 || media.logical_part != 0 || media.block_size != 512 {
            continue;
        }
        if ((*bio).read_blocks)(bio, media.media_id, 0, 512, sec.as_mut_ptr()) != 0 {
            continue;
        }
        if &sec[..18] != b"LUMA-VM-VOLUME-01\0" {
            continue;
        }
        if ((*bio).read_blocks)(bio, media.media_id, 104, 512, sec.as_mut_ptr()) != 0 {
            continue;
        }
        if &sec[..8] == b"LUMA-DSP" {
            let expected = u32::from_le_bytes([sec[12], sec[13], sec[14], sec[15]]);
            if disp_crc(&sec[..12]) == expected {
                let w = u16::from_le_bytes([sec[8], sec[9]]) as usize;
                let h = u16::from_le_bytes([sec[10], sec[11]]) as usize;
                if w >= 640 && h >= 480 {
                    log("DISK_PREF ");
                    log_usize(w);
                    log("x");
                    log_usize(h);
                    log("\n");
                    found = Some((w, h));
                    break;
                }
            }
        }
    }
    free(handles);
    found
}

pub struct Screen {
    pub fb: &'static mut [u32],
    pub stride: usize,
    pub width: usize,
    pub height: usize,
    pub rgb: bool,
    pub ram: usize,
    pub trampoline: usize,
    pub pool: Pool,
    pub modes: [(u16, u16); MAX_MODES],
    pub mode_count: usize,
}
static mut MAP: [u64; 16384] = [0; 16384];
pub unsafe fn boot(handle: usize, system: *const usize) -> Screen {
    let bs = *system.add(12) as *const usize;
    let disk_pref = read_disk_display_pref(bs);
    let locate: extern "efiapi" fn(*const u32, usize, *mut *mut Gop) -> usize =
        transmute(*bs.add(3 + 37));
    let get: extern "efiapi" fn(&mut usize, *mut u64, &mut usize, &mut usize, &mut u32) -> usize =
        transmute(*bs.add(3 + 4));
    let exit: extern "efiapi" fn(usize, usize) -> usize = transmute(*bs.add(3 + 26));
    let free: extern "efiapi" fn(*mut u32) -> usize = transmute(*bs.add(10));
    let mut g = core::ptr::null_mut();
    assert_eq!(
        locate(
            [0x9042a9de, 0x4a3823dc, 0xde7afb96, 0x6a5180d0].as_ptr(),
            0,
            &mut g
        ),
        0
    );
    let mode = || &*(*g).mode;
    let info = |i: usize| *mode().info.add(i) as usize;
    const PREFERRED: &[(usize, usize)] = &[
        (1920, 1080),
        (1600, 900),
        (1366, 768),
        (1280, 800),
        (1280, 720),
    ];
    const LARGE: &[(usize, usize)] = &[(2560, 1440), (3840, 2160)];
    let rank = |mw: usize, mh: usize| -> (u8, usize) {
        let area = mw.saturating_mul(mh);
        if let Some(pos) = PREFERRED.iter().position(|&(pw, ph)| mw == pw && mh == ph) {
            return (0, pos);
        }
        if area <= 1920 * 1080 && mw % 8 == 0 {
            if mw * 10 >= mh * 14 {
                return (1, usize::MAX - area);
            }
            return (2, usize::MAX - area);
        }
        if let Some(pos) = LARGE.iter().position(|&(pw, ph)| mw == pw && mh == ph) {
            return (3, pos);
        }
        (4, usize::MAX - area)
    };
    let is_qemu_tcg = {
        let hv = core::arch::x86_64::__cpuid(0x40000000);
        hv.ebx == u32::from_le_bytes(*b"TCGT")
            && hv.ecx == u32::from_le_bytes(*b"CGTC")
            && hv.edx == u32::from_le_bytes(*b"GTCG")
    };
    let qemu_std_vga_skew = |mw: usize, mh: usize, stride: usize| {
        is_qemu_tcg && mw == 1366 && mh == 768 && stride == mw
    };
    let forced: Option<(usize, usize)> = disk_pref.or_else(|| {
        option_env!("LUMA_MODE").and_then(|s| {
            let (a, b) = s.split_once('x')?;
            Some((a.parse().ok()?, b.parse().ok()?))
        })
    });
    let mut matched_forced = forced.is_none();
    let mut best: Option<((u8, usize), u32)> = None;
    let mut modes = [(0u16, 0u16); MAX_MODES];
    let mut mode_count = 0usize;
    for i in 0..mode().max {
        let mut p = core::ptr::null_mut();
        let mut len = 0;
        if ((*g).query)(g, i, &mut len, &mut p) == 0 {
            let mw = *p.add(1) as usize;
            let mh = *p.add(2) as usize;
            let fmt = *p.add(3) as usize;
            let stride = *p.add(8) as usize;
            free(p);
            if qemu_std_vga_skew(mw, mh, stride) {
                continue;
            }
            if fmt < 2
                && mw >= 640
                && mh >= 480
                && stride >= mw
                && (mw as u64) * (mh as u64) <= 3840 * 2160
            {
                let pair = (mw as u16, mh as u16);
                if mode_count < MAX_MODES && !modes[..mode_count].contains(&pair) {
                    modes[mode_count] = pair;
                    mode_count += 1;
                }
                let score = if forced == Some((mw, mh)) {
                    matched_forced = true;
                    (0, 0)
                } else if forced.is_some() {
                    let (r, v) = rank(mw, mh);
                    (r + 1, v)
                } else {
                    rank(mw, mh)
                };
                if best.map_or(true, |(bscore, _)| score < bscore) {
                    best = Some((score, i));
                }
            }
        }
    }
    if !matched_forced {
        log("GOP_FALLBACK\n");
    }
    if let Some((_, best_id)) = best {
        if best_id != mode().id {
            if ((*g).set)(g, best_id) != 0 {
                log("GOP_SET_FALLBACK\n");
            }
        }
    }
    let width = info(1);
    let height = info(2);
    let stride = info(8);
    assert!(
        width >= 640
            && height >= 480
            && stride >= width
            && info(3) < 2
            && mode().base + mode().len <= 1 << 32
    );
    log("GOP ");
    log_usize(width);
    log("x");
    log_usize(height);
    log(" stride=");
    log_usize(stride);
    log(" fmt=");
    log_usize(info(3));
    log(" modes=");
    log_usize(mode_count);
    log("\n");
    log("MODES:");
    for &(mw, mh) in &modes[..mode_count] {
        log(" ");
        log_usize(mw as usize);
        log("x");
        log_usize(mh as usize);
    }
    log("\n");
    let mut s = Screen {
        fb: core::slice::from_raw_parts_mut(mode().base as *mut u32, mode().len / 4),
        stride,
        width,
        height,
        rgb: info(3) == 0,
        ram: 0,
        trampoline: 0,
        pool: Pool::empty(),
        modes,
        mode_count,
    };
    let (mut key, mut step, mut ver) = (0, 0, 0);
    let map = (&raw mut MAP).cast::<u64>();
    for _ in 0..3 {
        let mut size = 131072;
        assert_eq!(get(&mut size, map, &mut key, &mut step, &mut ver), 0);
        // Descriptor offsets below are in 64-bit words. UEFI permits extra
        // trailing fields, but a truncated or misaligned record is unsafe.
        assert!(size <= 131072 && step >= 40 && step % 8 == 0 && size % step == 0);
        if exit(handle, key) == 0 {
            asm!("cli");
            for i in (0..size / 8).step_by(step / 8) {
                if *map.add(i) as u32 == 7 {
                    let pages = *map.add(i + 3) as usize;
                    let base = *map.add(i + 1) as usize;
                    let Some(limit) = region_end(base, pages) else { continue };
                    s.ram = s.ram.checked_add(pages).unwrap();
                    let end = limit.min(0xa0000);
                    if base < end && end >= 0x9000 && crate::smp::supported() {
                        s.trampoline = end - 4096
                    }
                    s.pool.include(base, limit);
                }
            }
            #[cfg(user_probe)]
            pool_checks();
            log("POOL_REGIONS ");
            log_usize(s.pool.len);
            log("\n");
            return s;
        }
    }
    panic!()
}
#[repr(align(4096))]
struct Aligned([u64; 3072]);
static mut TABLES: Aligned = Aligned([0; 3072]);
static mut IDT: [u128; 256] = [0; 256];
#[no_mangle]
pub static TICKS: AtomicU64 = AtomicU64::new(0);
pub fn ticks() -> u64 {
    TICKS.load(Ordering::Relaxed)
}
global_asm!(
    ".global fault",
    "fault:",
    "mov al,33",
    "out 233,al",
    "cli",
    "2: hlt",
    "jmp 2b"
);
extern "C" {
    fn tick();
    fn yield_worker();
    fn fault();
}
pub unsafe fn init(pool: &mut Pool, guard: usize, trampoline: usize) {
    let t = &mut *(&raw mut TABLES);
    let base = t.0.as_ptr() as u64;
    t.0[0] = base + 4096 + 3;
    for i in 0..4 {
        t.0[512 + i] = base + 8192 + i as u64 * 4096 + 3
    }
    for i in 0..2048 {
        t.0[1024 + i] = ((i as u64) << 21) | 0x83
    }
    if trampoline != 0 {
        crate::smp::prepare(trampoline, base as usize, pool)
    }
    crate::vm::protect(&mut t.0, pool, guard, trampoline);
    asm!("mov cr3, {}",in(reg)base);
    crate::segments::install(0, pool.alloc(4).unwrap(), pool.alloc(8).unwrap() + 32768);
    let cs: u16;
    asm!("mov {0:x},cs",out(reg)cs);
    for i in 0..256 {
        let a = if i == 128 {
            crate::process::user_exit as *const ()
        } else if i == 6 || i == 0 {
            crate::process::invalid_instruction as *const ()
        } else if i == 13 {
            crate::process::protection_fault as *const ()
        } else if i == 14 {
            crate::segments::page_fault as *const ()
        } else if i == 32 {
            tick as *const ()
        } else if i == 129 {
            yield_worker as *const ()
        } else {
            fault as *const ()
        } as u128;
        IDT[i] = (a & 65535)
            | ((cs as u128) << 16)
            | ((if i < 32 {
                0x8e01u128
            } else if i == 128 {
                0xee00
            } else {
                0x8e00
            }) << 32)
            | ((a & !65535) << 32);
    }
    let desc = [4095u64 | ((&raw const IDT as u64) << 16), 0];
    asm!("lidt [{}]",in(reg)&desc);
    for (p, v) in [
        (32, 17),
        (160, 17),
        (33, 32),
        (161, 40),
        (33, 4),
        (161, 2),
        (33, 1),
        (161, 1),
        (33, 254),
        (161, 255),
        (67, 54),
        (64, 156),
        (64, 46),
    ] {
        out(p, v)
    }
}
pub fn idle() {
    unsafe { asm!("sti; hlt") }
}

const PAGE: usize = 4096;
const LOW_LIMIT: usize = 0x10_0000;
const MAP_LIMIT: usize = 1 << 32;
const MAX_REGIONS: usize = 32;

fn region_end(base: usize, pages: usize) -> Option<usize> {
    if pages == 0 || base % PAGE != 0 {
        return None;
    }
    base.checked_add(pages.checked_mul(PAGE)?)
}

// Boot-only page allocator. Regions are disjoint, half-open and page aligned.
// Prefer small runs for page tables so the canvas can still be contiguous.
#[derive(Clone, Copy)]
struct Region {
    start: usize,
    end: usize,
}
impl Region {
    fn bytes(self) -> usize {
        self.end - self.start
    }
}
pub struct Pool {
    regions: [Region; MAX_REGIONS],
    len: usize,
}
// efi_main transfers the complete Screen, including its pool, in one page.
const _: () = assert!(core::mem::size_of::<Screen>() <= PAGE);

impl Pool {
    fn empty() -> Self {
        Self {
            regions: [Region { start: 0, end: 0 }; MAX_REGIONS],
            len: 0,
        }
    }

    // Only called while importing the firmware map, before any allocations.
    fn include(&mut self, base: usize, limit: usize) {
        let mut start = base.max(LOW_LIMIT);
        let mut end = limit.min(MAP_LIMIT);
        if start >= end {
            return;
        }
        let mut i = 0;
        while i < self.len {
            let r = self.regions[i];
            if end < r.start || start > r.end {
                i += 1;
                continue;
            }
            // Coalesce adjacent descriptors, including out-of-order bridges.
            start = start.min(r.start);
            end = end.max(r.end);
            self.len -= 1;
            self.regions[i] = self.regions[self.len];
        }
        let region = Region { start, end };
        if self.len < MAX_REGIONS {
            self.regions[self.len] = region;
            self.len += 1;
        } else {
            // Keep the largest runs if the map is unusually fragmented.
            let least = self.regions.iter_mut().min_by_key(|r| r.bytes()).unwrap();
            if region.bytes() > least.bytes() {
                *least = region;
            }
            log("POOL_TRUNCATED\n");
        }
    }

    /// The caller owns these already reserved pages for the pool's lifetime.
    pub unsafe fn reserved(base: usize, pages: usize) -> Self {
        let end = region_end(base, pages).unwrap();
        assert!(base >= LOW_LIMIT && end <= MAP_LIMIT);
        let mut pool = Self::empty();
        pool.include(base, end);
        pool
    }

    fn take(&mut self, n: usize) -> Option<usize> {
        if n == 0 {
            return None;
        }
        let bytes = n.checked_mul(PAGE)?;
        let r = self.regions[..self.len]
            .iter_mut()
            .filter(|r| r.bytes() >= bytes)
            .min_by_key(|r| r.bytes())?;
        let p = r.start;
        r.start += bytes;
        Some(p)
    }

    pub fn alloc(&mut self, n: usize) -> Option<usize> {
        let p = self.take(n)?;
        unsafe { core::ptr::write_bytes(p as *mut u8, 0, PAGE * n) }
        Some(p)
    }
}

#[cfg(user_probe)]
fn pool_checks() {
    // Exercise bookkeeping only. Never dereference synthetic page addresses.
    let mut pool = Pool::empty();
    let a = LOW_LIMIT;
    pool.include(a - PAGE, a + PAGE);
    pool.include(a + 3 * PAGE, a + 8 * PAGE);
    pool.include(a + PAGE, a + 3 * PAGE);
    pool.include(a + PAGE, a + 2 * PAGE);
    pool.include(MAP_LIMIT - PAGE, MAP_LIMIT + PAGE);
    assert_eq!(pool.len, 2);
    assert_eq!(pool.take(0), None);
    assert_eq!(pool.take(usize::MAX), None);
    assert_eq!(pool.take(9), None);
    assert_eq!(pool.take(1), Some(MAP_LIMIT - PAGE));
    assert_eq!(pool.take(8), Some(a));
    assert_eq!(pool.take(1), None);
    assert!(region_end(a + 1, 1).is_none());
    assert!(region_end(usize::MAX - PAGE + 1, 1).is_none());
    log("POOL_OK\n");
}
