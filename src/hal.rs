use core::{
    arch::{asm, global_asm},
    mem::transmute,
    sync::atomic::{AtomicU64, Ordering},
};
pub unsafe fn out(p: u16, v: u8) {
    asm!("out dx,al",in("dx")p,in("al")v)
}
pub unsafe fn read(p: u16) -> u8 {
    let v;
    asm!("in al,dx",in("dx")p,out("al")v);
    v
}
pub fn log(s: &str) {
    for b in s.bytes() {
        unsafe { out(0xe9, b) }
    }
}
fn log_usize(mut n: usize) {
    let mut buf = [0u8; 20];
    let mut i = 0;
    if n == 0 {
        unsafe { out(0xe9, b'0') };
        return;
    }
    while n > 0 {
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
        i += 1;
    }
    while i > 0 {
        i -= 1;
        unsafe { out(0xe9, buf[i]) };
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
        if area <= 1920 * 1080 {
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
    let forced: Option<(usize, usize)> = option_env!("LUMA_MODE").and_then(|s| {
        let (a, b) = s.split_once('x')?;
        Some((a.parse().ok()?, b.parse().ok()?))
    });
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
        pool: Pool { base: 0, pages: 0 },
        modes,
        mode_count,
    };
    let (mut key, mut step, mut ver) = (0, 0, 0);
    let map = (&raw mut MAP).cast::<u64>();
    for _ in 0..3 {
        let mut size = 131072;
        assert_eq!(get(&mut size, map, &mut key, &mut step, &mut ver), 0);
        if exit(handle, key) == 0 {
            asm!("cli");
            for i in (0..size / 8).step_by(step / 8) {
                if *map.add(i) as u32 == 7 {
                    let pages = *map.add(i + 3) as usize;
                    let base = *map.add(i + 1) as usize;
                    s.ram += pages;
                    let end = (base + pages * 4096).min(0xa0000);
                    if base < end && end >= 0x9000 && crate::smp::supported() {
                        s.trampoline = end - 4096
                    }
                    if base >= 0x100000 && base + pages * 4096 <= 1 << 32 && pages > s.pool.pages {
                        s.pool = Pool { base, pages }
                    }
                }
            }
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

// Monotonic allocator over the largest suitable EFI conventional region.
pub struct Pool {
    base: usize,
    pages: usize,
}
impl Pool {
    pub unsafe fn reserved(base: usize, pages: usize) -> Self {
        Self { base, pages }
    }

    pub fn alloc(&mut self, n: usize) -> Option<usize> {
        if n == 0 || n > self.pages {
            return None;
        }
        let p = self.base;
        self.base += 4096 * n;
        self.pages -= n;
        unsafe { core::ptr::write_bytes(p as *mut u8, 0, 4096 * n) }
        Some(p)
    }
}
