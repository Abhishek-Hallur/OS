//! Spinlock-guarded kernel heap (`#[global_allocator]`) backed by `linked_list_allocator`.
use crate::hal::{log, Pool};
use core::alloc::{GlobalAlloc, Layout};
use core::ptr::null_mut;
use core::sync::atomic::{AtomicBool, Ordering::*};
use linked_list_allocator::Heap;

const PAGE_SIZE: usize = 4096;
const SMALL_HEAP_PAGES: usize = 1024; // 4 MiB on < 128 MiB RAM
const LARGE_HEAP_PAGES: usize = 2048; // 8 MiB on >= 128 MiB RAM

static LOCK: AtomicBool = AtomicBool::new(false);
static mut HEAP: Heap = Heap::empty();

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

pub struct KernelAllocator;

#[global_allocator]
static GLOBAL_ALLOCATOR: KernelAllocator = KernelAllocator;

unsafe impl GlobalAlloc for KernelAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = {
            let _guard = LockGuard::acquire();
            let heap = &mut *(&raw mut HEAP);
            heap.allocate_first_fit(layout)
                .map_or(null_mut(), |nn| nn.as_ptr())
        };
        if ptr.is_null() {
            log("ALLOC_OOM\n");
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if ptr.is_null() {
            return;
        }
        let _guard = LockGuard::acquire();
        let heap = &mut *(&raw mut HEAP);
        heap.deallocate(core::ptr::NonNull::new_unchecked(ptr), layout);
    }
}

/// Initialize the kernel heap from `pool` right after `vmm::init`.
pub unsafe fn init(pool: &mut Pool, ram_pages: usize) {
    let pages = if ram_pages < 32768 {
        SMALL_HEAP_PAGES
    } else {
        LARGE_HEAP_PAGES
    };
    let base = pool.alloc(pages).expect("kernel heap pool exhausted");
    let _guard = LockGuard::acquire();
    let heap = &mut *(&raw mut HEAP);
    heap.init(base as *mut u8, pages * PAGE_SIZE);
}
