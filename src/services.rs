//! Luma ABI v1. Only the boot CPU runs a userspace invocation.
//! The kernel never dereferences an address supplied by the caller.
use crate::hal::ticks;
use core::arch::asm;
pub const PAGES: usize = 16;
const START: usize = 0x1_0012_0000;
const NX: u64 = 1 << 63;
struct Context {
    pt: usize,
    io: usize,
    heap: usize,
    len: usize,
    owned: u16,
    closed: bool,
}
static mut CURRENT: Option<Context> = None;
pub unsafe fn begin(pt: usize, io: usize, heap: usize, len: usize) {
    CURRENT = Some(Context {
        pt,
        io,
        heap,
        len,
        owned: 0,
        closed: false,
    })
}
pub unsafe fn finish() {
    if let Some(c) = (&raw mut CURRENT).as_mut().unwrap().take() {
        for i in 0..PAGES {
            if c.owned & (1 << i) != 0 {
                ((c.pt as *mut u64).add(288 + i)).write(0);
                core::ptr::write_bytes((c.heap + i * 4096) as *mut u8, 0, 4096);
            }
        }
    }
}
impl Context {
    unsafe fn mapping(&mut self, op: usize, addr: usize, n: usize, mode: usize) -> isize {
        if !(1..=PAGES).contains(&n) || mode > 2 {
            return -22;
        }
        let mask = ((1u32 << n) - 1) as u16;
        let index = if op == 6 {
            let Some(i) = (0..=PAGES - n).find(|i| self.owned & (mask << i) == 0) else {
                return -12;
            };
            self.owned |= mask << i;
            i
        } else {
            if addr < START || addr % 4096 != 0 {
                return -22;
            }
            let i = (addr - START) / 4096;
            if i > PAGES - n || self.owned & (mask << i) != mask << i {
                return -22;
            }
            if op == 8 {
                self.owned &= !(mask << i)
            }
            i
        };
        for i in index..index + n {
            let phys = self.heap + i * 4096;
            let entry = if op == 8 || mode == 0 {
                0
            } else {
                phys as u64 | NX | if mode == 1 { 5 } else { 7 }
            };
            (self.pt as *mut u64).add(288 + i).write_volatile(entry);
            asm!("invlpg [{}]",in(reg)START+i*4096);
            if op == 8 {
                core::ptr::write_bytes(phys as *mut u8, 0, 4096)
            }
        }
        if op == 6 {
            (START + index * 4096) as isize
        } else {
            0
        }
    }
}
#[no_mangle]
unsafe extern "C" fn dispatch_service(op: usize, a: usize, b: usize, d: usize) -> isize {
    let Some(c) = (&mut *(&raw mut CURRENT)).as_mut() else {
        return -1;
    };
    match op {
        2 => 1,
        3 => ticks() as isize,
        4 | 5 if a != 3 || c.closed => -9,
        4 => {
            if d > 4096 {
                return -22;
            }
            let n = c.len.saturating_sub(b).min(d);
            if n != 0 {
                core::ptr::copy_nonoverlapping(
                    (c.io + 4 + b) as *const u8,
                    (c.io + 4096) as *mut u8,
                    n,
                )
            }
            n as isize
        }
        5 => {
            c.closed = true;
            0
        }
        6..=8 => c.mapping(op, a, b, d),
        9 if a == 3 && !c.closed => c.len as isize,
        9 => -9,
        _ => -38,
    }
}
