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
pub struct Screen {
    pub fb: &'static mut [u32],
    pub stride: usize,
    pub rgb: bool,
    pub ram: usize,
}
static mut MAP: [u64; 16384] = [0; 16384];
pub unsafe fn boot(handle: usize, system: *const usize) -> Screen {
    let bs = *system.add(12) as *const usize;
    let locate: extern "efiapi" fn(*const u32, usize, *mut *mut Gop) -> usize =
        transmute(*bs.add(3 + 37));
    let get: extern "efiapi" fn(&mut usize, *mut u64, &mut usize, &mut usize, &mut u32) -> usize =
        transmute(*bs.add(3 + 4));
    let exit: extern "efiapi" fn(usize, usize) -> usize = transmute(*bs.add(3 + 26));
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
    for i in 0..mode().max {
        if info(1) == 1024 && info(2) == 768 && info(3) < 2 {
            break;
        }
        let mut p = core::ptr::null_mut();
        let mut len = 0;
        if ((*g).query)(g, i, &mut len, &mut p) == 0 {
            let ok = *p.add(1) == 1024 && *p.add(2) == 768 && *p.add(3) < 2;
            let free: extern "efiapi" fn(*mut u32) -> usize = transmute(*bs.add(10));
            free(p);
            if ok && ((*g).set)(g, i) == 0 {
                break;
            }
        }
    }
    assert!(
        info(1) >= 1024 && info(2) >= 768 && info(3) < 2 && mode().base + mode().len <= 1 << 32
    );
    let mut s = Screen {
        fb: core::slice::from_raw_parts_mut(mode().base as *mut u32, mode().len / 4),
        stride: info(8),
        rgb: info(3) == 0,
        ram: 0,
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
                    s.ram += *map.add(i + 3) as usize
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
static TICKS: AtomicU64 = AtomicU64::new(0);
pub fn ticks() -> u64 {
    TICKS.load(Ordering::Relaxed)
}
global_asm!(
    ".global tick",
    "tick:",
    "push rax",
    "inc qword ptr [rip+TICKS]",
    "mov al,32",
    "out 32,al",
    "pop rax",
    "iretq",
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
    fn fault();
}
pub unsafe fn init() {
    let t = &mut *(&raw mut TABLES);
    let base = t.0.as_ptr() as u64;
    t.0[0] = base + 4096 + 3;
    for i in 0..4 {
        t.0[512 + i] = base + 8192 + i as u64 * 4096 + 3
    }
    for i in 0..2048 {
        t.0[1024 + i] = ((i as u64) << 21) | 0x83
    }
    asm!("mov cr3, {}",in(reg)base);
    let cs: u16;
    asm!("mov {0:x},cs",out(reg)cs);
    for i in 0..256 {
        let a = if i == 32 {
            tick as *const ()
        } else {
            fault as *const ()
        } as u128;
        IDT[i] = (a & 65535) | ((cs as u128) << 16) | (0x8e00 << 32) | ((a & !65535) << 32);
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
    unsafe { asm!("sti; hlt; cli") }
}
