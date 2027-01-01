//! Bounded, zero-heap physical 4 KiB frame allocator with bitmap tracking,
//! reclamation, zero-on-alloc, and wipe-on-free to prevent cross-task leaks.
#![allow(dead_code)]

use crate::hal::{log, Pool};
use core::sync::atomic::{AtomicBool, Ordering::*};

pub const PAGE_SIZE: usize = 4096;
pub const MAX_FRAMES: usize = 1024; // 4 MiB managed pool
const BITMAP_WORDS: usize = MAX_FRAMES / 64;

static LOCK: AtomicBool = AtomicBool::new(false);

struct LockGuard;

impl LockGuard {
    #[inline]
    fn acquire() -> Self {
        while LOCK
            .compare_exchange_weak(false, true, Acquire, Relaxed)
            .is_err()
        {
            core::hint::spin_loop();
        }
        Self
    }
}

impl Drop for LockGuard {
    #[inline]
    fn drop(&mut self) {
        LOCK.store(false, Release);
    }
}

struct State {
    base: usize,
    initialized: bool,
    // Bit 1 = allocated, bit 0 = free.
    bitmap: [u64; BITMAP_WORDS],
}

impl State {
    const fn new() -> Self {
        Self {
            base: 0,
            initialized: false,
            bitmap: [0; BITMAP_WORDS],
        }
    }

    #[inline]
    fn is_used(&self, idx: usize) -> bool {
        (self.bitmap[idx / 64] & (1u64 << (idx % 64))) != 0
    }

    #[inline]
    fn set_used(&mut self, idx: usize) {
        self.bitmap[idx / 64] |= 1u64 << (idx % 64);
    }

    #[inline]
    fn set_free(&mut self, idx: usize) {
        self.bitmap[idx / 64] &= !(1u64 << (idx % 64));
    }

    fn used_count(&self) -> usize {
        let mut used = 0usize;
        for w in self.bitmap {
            used += w.count_ones() as usize;
        }
        used
    }
}

static mut STATE: State = State::new();

#[inline]
unsafe fn state_mut() -> &'static mut State {
    &mut *(&raw mut STATE)
}

/// Carve `MAX_FRAMES` contiguous 4 KiB pages from `pool` and initialize the
/// frame bitmap to all-free.
pub unsafe fn init(pool: &mut Pool) {
    let base = pool.alloc(MAX_FRAMES).expect("vmm pool exhausted");
    {
        let _guard = LockGuard::acquire();
        let st = state_mut();
        st.base = base;
        st.bitmap = [0; BITMAP_WORDS];
        st.initialized = true;
    }
    log("VMM_INIT\n");
}

/// Allocate a single zeroed 4 KiB physical frame.
pub fn alloc_frame() -> Option<usize> {
    let addr = {
        let _guard = LockGuard::acquire();
        let st = unsafe { state_mut() };
        if !st.initialized {
            return None;
        }
        let mut found = None;
        for (wi, word) in st.bitmap.iter_mut().enumerate() {
            if *word != u64::MAX {
                let bit = (!*word).trailing_zeros() as usize;
                let idx = wi * 64 + bit;
                if idx < MAX_FRAMES {
                    *word |= 1u64 << bit;
                    found = Some(st.base + idx * PAGE_SIZE);
                    break;
                }
            }
        }
        found?
    };
    unsafe { core::ptr::write_bytes(addr as *mut u8, 0, PAGE_SIZE) };
    Some(addr)
}

/// Allocate `n` contiguous zeroed 4 KiB physical frames.
pub fn alloc_contiguous(n: usize) -> Option<usize> {
    if n == 0 || n > MAX_FRAMES {
        return None;
    }
    let addr = {
        let _guard = LockGuard::acquire();
        let st = unsafe { state_mut() };
        if !st.initialized {
            return None;
        }
        let mut run = 0usize;
        let mut start = 0usize;
        let mut found = None;
        for idx in 0..MAX_FRAMES {
            if !st.is_used(idx) {
                if run == 0 {
                    start = idx;
                }
                run += 1;
                if run == n {
                    for k in start..start + n {
                        st.set_used(k);
                    }
                    found = Some(st.base + start * PAGE_SIZE);
                    break;
                }
            } else {
                run = 0;
            }
        }
        found?
    };
    unsafe { core::ptr::write_bytes(addr as *mut u8, 0, n * PAGE_SIZE) };
    Some(addr)
}

/// Free a previously allocated 4 KiB physical frame after wiping it to zero.
/// Rejects unaligned addresses, out-of-range addresses, and double-frees.
pub fn free_frame(addr: usize) -> Result<(), &'static str> {
    if addr % PAGE_SIZE != 0 {
        return Err("unaligned address");
    }
    let _guard = LockGuard::acquire();
    let st = unsafe { state_mut() };
    if !st.initialized {
        return Err("vmm not initialized");
    }
    let end = st
        .base
        .checked_add(MAX_FRAMES * PAGE_SIZE)
        .ok_or("out of range")?;
    if addr < st.base || addr >= end {
        return Err("out of range");
    }
    let idx = (addr - st.base) / PAGE_SIZE;
    if !st.is_used(idx) {
        return Err("double free");
    }
    // Wipe before marking free so no stale bytes leak to a future allocation
    // and concurrent callers cannot race against reclamation.
    unsafe { core::ptr::write_bytes(addr as *mut u8, 0, PAGE_SIZE) };
    st.set_free(idx);
    Ok(())
}

/// Return `(used_frames, free_frames)`.
pub fn stats() -> (usize, usize) {
    let _guard = LockGuard::acquire();
    let st = unsafe { state_mut() };
    if !st.initialized {
        return (0, 0);
    }
    let used = st.used_count();
    (used, MAX_FRAMES - used)
}

#[cfg(user_probe)]
pub unsafe fn tests() {
    // 1. Initial stats must be (0, MAX_FRAMES).
    assert_eq!(stats(), (0, MAX_FRAMES));

    // 2. Single allocation is page-aligned and zeroed; sentinel write works.
    let f1 = alloc_frame().expect("alloc_frame failed");
    assert_eq!(f1 % PAGE_SIZE, 0);
    let p1 = core::slice::from_raw_parts_mut(f1 as *mut u8, PAGE_SIZE);
    for &b in p1.iter() {
        assert_eq!(b, 0);
    }
    p1[0] = 0xAA;
    p1[PAGE_SIZE / 2] = 0x55;
    p1[PAGE_SIZE - 1] = 0xFE;
    assert_eq!(stats(), (1, MAX_FRAMES - 1));

    // 3. Free succeeds; double-free is rejected.
    assert!(free_frame(f1).is_ok());
    assert_eq!(free_frame(f1), Err("double free"));
    assert_eq!(stats(), (0, MAX_FRAMES));

    // 4. Reallocating returns a zeroed page (previous sentinel bytes wiped).
    let f2 = alloc_frame().expect("re-alloc_frame failed");
    let p2 = core::slice::from_raw_parts(f2 as *const u8, PAGE_SIZE);
    for &b in p2.iter() {
        assert_eq!(b, 0);
    }
    assert!(free_frame(f2).is_ok());

    // 5. Unaligned and out-of-range frees are rejected.
    assert!(free_frame(f2 + 1).is_err());
    assert!(free_frame(f2 + 16).is_err());
    assert!(free_frame(0).is_err());
    assert!(free_frame(f2.saturating_sub(PAGE_SIZE)).is_err());
    let base = {
        let _guard = LockGuard::acquire();
        state_mut().base
    };
    assert!(free_frame(base + MAX_FRAMES * PAGE_SIZE).is_err());

    // 6. Contiguous allocation checks.
    assert!(alloc_contiguous(0).is_none());
    assert!(alloc_contiguous(MAX_FRAMES + 1).is_none());
    let c = alloc_contiguous(4).expect("alloc_contiguous(4) failed");
    assert_eq!(c % PAGE_SIZE, 0);
    assert_eq!(stats(), (4, MAX_FRAMES - 4));
    let cp = core::slice::from_raw_parts(c as *const u8, 4 * PAGE_SIZE);
    for &b in cp.iter() {
        assert_eq!(b, 0);
    }
    for i in 0..4 {
        assert!(free_frame(c + i * PAGE_SIZE).is_ok());
    }
    assert_eq!(stats(), (0, MAX_FRAMES));

    // 7. Exhaust all frames, verify None, then free all and verify zero leaks.
    let mut addrs = [0usize; MAX_FRAMES];
    for slot in addrs.iter_mut() {
        *slot = alloc_frame().expect("exhaustion alloc failed");
    }
    assert_eq!(stats(), (MAX_FRAMES, 0));
    assert!(alloc_frame().is_none());
    assert!(alloc_contiguous(1).is_none());
    for &a in addrs.iter() {
        assert!(free_frame(a).is_ok());
    }
    assert_eq!(stats(), (0, MAX_FRAMES));

    log("VMM_OK\n");
}
