//! Supervisor-only address space. Split large pages only for guard pages
//! and the loaded PE image. Trust the build-generated section table.
use crate::hal::{log, Pool};
use core::arch::{asm, x86_64::__cpuid};
const NX: u64 = 1 << 63;
unsafe fn page(t: &mut [u64], pool: &mut Pool, addr: usize, flags: u64) {
    let entry = &mut t[1024 + (addr >> 21)];
    if *entry & 128 != 0 {
        let pt = pool.alloc(1).unwrap();
        let start = addr & !0x1fffff;
        for n in 0..512 {
            (pt as *mut u64)
                .add(n)
                .write((start + n * 4096) as u64 | 3 | NX)
        }
        *entry = pt as u64 | 3;
    }
    let pt = (*entry & !4095) as *mut u64;
    pt.add((addr >> 12) & 511).write(addr as u64 | flags)
}
pub unsafe fn protect(t: &mut [u64], pool: &mut Pool, guard: usize, trampoline: usize) {
    assert!(__cpuid(0x80000001).edx & (1 << 20) != 0);
    let mut lo: u32;
    let hi: u32;
    asm!("rdmsr",in("ecx")0xc0000080u32,out("eax")lo,out("edx")hi);
    lo |= 1 << 11;
    asm!("wrmsr",in("ecx")0xc0000080u32,in("eax")lo,in("edx")hi);
    let mut cr0: usize;
    asm!("mov {}, cr0",out(reg)cr0);
    asm!("mov cr0, {}",in(reg)cr0 | (1<<16));
    for e in &mut t[1024..] {
        *e |= NX
    }
    page(t, pool, 0, 0);
    if trampoline != 0 {
        page(t, pool, trampoline, 1)
    }
    page(t, pool, guard, 0);
    page(t, pool, guard + 17 * 4096, 0);
    let image: usize;
    asm!("lea {}, [rip + __ImageBase]",out(reg)image);
    let word = |p: usize| (p as *const u16).read_unaligned() as usize;
    let long = |p: usize| (p as *const u32).read_unaligned() as usize;
    assert!(word(image) == 0x5a4d);
    let pe = image + long(image + 60);
    assert!(long(pe) == 0x4550);
    page(t, pool, image, 1 | NX);
    for i in 0..word(pe + 6) {
        let s = pe + 24 + word(pe + 20) + i * 40;
        let start = image + long(s + 12);
        let flags = long(s + 36);
        let access = match flags >> 29 & 5 {
            1 => 1,
            4 => 3 | NX,
            0 => 1 | NX,
            _ => panic!(),
        };
        for addr in (start..start + long(s + 8)).step_by(4096) {
            page(t, pool, addr, access)
        }
    }
    log("WX\n")
}
