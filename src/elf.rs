//! Strict static ELF64 (x86-64) executable validator, segment parser, and
//! ring-3 loader with private page-table cloning, kernel-overlap rejection,
//! SysV initial stack setup, and full VMM frame reclamation.
#![allow(dead_code)]
extern crate alloc;

use alloc::{sync::Arc, vec::Vec};
use core::{
    arch::asm,
    cell::UnsafeCell,
    ops::{Deref, DerefMut},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};

pub struct SpinMutex<T> {
    locked: AtomicBool,
    data: UnsafeCell<T>,
}

unsafe impl<T: Send> Sync for SpinMutex<T> {}
unsafe impl<T: Send> Send for SpinMutex<T> {}

pub struct SpinGuard<'a, T> {
    lock: &'a SpinMutex<T>,
}

impl<T> SpinMutex<T> {
    pub const fn new(val: T) -> Self {
        Self {
            locked: AtomicBool::new(false),
            data: UnsafeCell::new(val),
        }
    }

    pub fn lock(&self) -> SpinGuard<'_, T> {
        while self
            .locked
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            core::hint::spin_loop();
        }
        SpinGuard { lock: self }
    }
}

impl<T> Deref for SpinGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        unsafe { &*self.lock.data.get() }
    }
}

impl<T> DerefMut for SpinGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        unsafe { &mut *self.lock.data.get() }
    }
}

impl<T> Drop for SpinGuard<'_, T> {
    fn drop(&mut self) {
        self.lock.locked.store(false, Ordering::Release);
    }
}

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
pub const USER_STACK_BASE: usize = 0x7fff_ff00_0000;
pub const USER_STACK_PAGES: usize = 8;
pub const USER_STACK_TOP: usize = USER_STACK_BASE + USER_STACK_PAGES * 4096;
pub const MMAP_ARENA_BASE: usize = 0x6000_0000;
pub const MMAP_ARENA_LIMIT: usize = 0x7000_0000;
const PAGE_SIZE: usize = 4096;
const NX: u64 = 1 << 63;

pub const AT_NULL: u64 = 0;
pub const AT_PHDR: u64 = 3;
pub const AT_PHENT: u64 = 4;
pub const AT_PHNUM: u64 = 5;
pub const AT_PAGESZ: u64 = 6;
pub const AT_ENTRY: u64 = 9;
pub const AT_UID: u64 = 11;
pub const AT_EUID: u64 = 12;
pub const AT_GID: u64 = 13;
pub const AT_EGID: u64 = 14;
pub const AT_RANDOM: u64 = 25;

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
    pub phdr_vaddr: u64,
    pub phentsize: u16,
    pub phnum: u16,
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
    let ph_bytes = (phnum * phentsize) as u64;
    let mut phdr_vaddr = 0u64;
    for seg in &segments[..count] {
        if (phoff as u64) >= seg.offset
            && (phoff as u64).saturating_add(ph_bytes) <= seg.offset.saturating_add(seg.filesz)
        {
            phdr_vaddr = seg.vaddr + (phoff as u64 - seg.offset);
            break;
        }
    }
    Ok(ElfImage {
        entry,
        phdr_vaddr,
        phentsize: phentsize as u16,
        phnum: phnum as u16,
        count,
        segments,
    })
}

const MAX_KERNEL_RANGES: usize = 24;
static mut KERNEL_RANGES: [(usize, usize); MAX_KERNEL_RANGES] = [(0, 0); MAX_KERNEL_RANGES];
static KERNEL_RANGE_COUNT: AtomicUsize = AtomicUsize::new(0);
static KERNEL_CR3: AtomicUsize = AtomicUsize::new(0);

pub unsafe fn register_kernel_range(start: usize, bytes: usize) {
    if bytes == 0 {
        return;
    }
    let end = start.saturating_add(bytes);
    let idx = KERNEL_RANGE_COUNT.load(Ordering::Acquire);
    if idx < MAX_KERNEL_RANGES {
        (&mut *(&raw mut KERNEL_RANGES))[idx] = (start & !4095, (end + 4095) & !4095);
        KERNEL_RANGE_COUNT.store(idx + 1, Ordering::Release);
    }
}

pub unsafe fn capture_kernel_cr3() {
    let cr3: usize;
    asm!("mov {}, cr3", out(reg) cr3);
    KERNEL_CR3.store(cr3 & !4095, Ordering::Release);
}

#[inline]
fn kernel_cr3() -> usize {
    let k = KERNEL_CR3.load(Ordering::Acquire);
    if k != 0 {
        k
    } else {
        let cr3: usize;
        unsafe { asm!("mov {}, cr3", out(reg) cr3) };
        let root = cr3 & !4095;
        KERNEL_CR3.store(root, Ordering::Release);
        root
    }
}

unsafe fn kernel_image_bounds() -> (usize, usize) {
    let image: usize;
    asm!("lea {}, [rip + __ImageBase]", out(reg) image);
    let word = |p: usize| (p as *const u16).read_unaligned() as usize;
    let long = |p: usize| (p as *const u32).read_unaligned() as usize;
    if word(image) != 0x5a4d {
        return (image, image + 4096);
    }
    let pe = image + long(image + 60);
    if long(pe) != 0x4550 {
        return (image, image + 4096);
    }
    let size_of_image = long(pe + 24 + 56);
    let mut end = image.saturating_add(size_of_image);
    for i in 0..word(pe + 6) {
        let s = pe + 24 + word(pe + 20) + i * 40;
        let s_end = image.saturating_add(long(s + 12)).saturating_add(long(s + 8));
        if s_end > end {
            end = s_end;
        }
    }
    (image & !4095, (end + 4095) & !4095)
}

#[repr(C, packed)]
struct DescPtr {
    limit: u16,
    base: u64,
}

unsafe fn overlaps_range(va_start: usize, va_end: usize, r_start: usize, r_end: usize) -> bool {
    r_end > r_start && va_start < r_end && r_start < va_end
}

pub unsafe fn is_kernel_overlap(page_va: usize) -> bool {
    let va_start = page_va & !4095;
    let va_end = va_start.saturating_add(PAGE_SIZE);
    if va_start < 0x10_0000 {
        return true;
    }
    let (img_s, img_e) = kernel_image_bounds();
    if overlaps_range(va_start, va_end, img_s, img_e) {
        return true;
    }
    let (vmm_s, vmm_e) = crate::vmm::range();
    if overlaps_range(va_start, va_end, vmm_s, vmm_e) {
        return true;
    }
    for (rs, re) in crate::segments::ranges() {
        if overlaps_range(va_start, va_end, rs, re) {
            return true;
        }
    }
    let n_reg = KERNEL_RANGE_COUNT.load(Ordering::Acquire);
    for &(rs, re) in &(&*(&raw const KERNEL_RANGES))[..n_reg] {
        if overlaps_range(va_start, va_end, rs, re) {
            return true;
        }
    }
    let mut idtr = DescPtr { limit: 0, base: 0 };
    asm!("sidt [{}]", in(reg) &mut idtr);
    if overlaps_range(
        va_start,
        va_end,
        (idtr.base as usize) & !4095,
        ((idtr.base as usize) + idtr.limit as usize + 4096) & !4095,
    ) {
        return true;
    }
    let mut gdtr = DescPtr { limit: 0, base: 0 };
    asm!("sgdt [{}]", in(reg) &mut gdtr);
    if overlaps_range(
        va_start,
        va_end,
        (gdtr.base as usize) & !4095,
        ((gdtr.base as usize) + gdtr.limit as usize + 4096) & !4095,
    ) {
        return true;
    }
    let kroot = kernel_cr3();
    if overlaps_range(va_start, va_end, kroot, kroot + 3 * PAGE_SIZE) {
        return true;
    }
    // Check kernel split PT pages and non-default kernel PTE mappings in TABLES.
    let k_pml4 = kroot as *const u64;
    let pml4_e = k_pml4.read();
    if pml4_e & 1 != 0 {
        let k_pdpt = (pml4_e & 0x000f_ffff_ffff_f000) as *const u64;
        for i in 0..4usize {
            let pdpt_e = k_pdpt.add(i).read();
            if pdpt_e & 1 == 0 || pdpt_e & 128 != 0 {
                continue;
            }
            let k_pd = (pdpt_e & 0x000f_ffff_ffff_f000) as *const u64;
            for j in 0..512usize {
                let pd_e = k_pd.add(j).read();
                if pd_e & 1 != 0 && pd_e & 128 == 0 {
                    let pt_phys = (pd_e & 0x000f_ffff_ffff_f000) as usize;
                    if overlaps_range(va_start, va_end, pt_phys, pt_phys + PAGE_SIZE) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

pub struct ProcessVm {
    pub root_pml4: usize,
    pub brk_base: usize,
    pub brk_cur: usize,
    pub brk_limit: usize,
    pub mmap_base: usize,
    pub mmap_cursor: usize,
    pub mmap_limit: usize,
    pt_frames: Vec<usize>,
    data_frames: Vec<usize>,
}

pub struct ElfProcess {
    pub root_pml4: usize,
    pub entry: u64,
    pub initial_rsp: u64,
    pub vm: Arc<SpinMutex<ProcessVm>>,
}

impl Drop for ProcessVm {
    fn drop(&mut self) {
        unsafe {
            let cur_cr3: usize;
            asm!("mov {}, cr3", out(reg) cur_cr3);
            if (cur_cr3 & !4095) == self.root_pml4 {
                asm!("mov cr3, {}", in(reg) kernel_cr3());
            }
            if crate::smp::online() {
                crate::smp::tlb_shootdown(self.root_pml4, 0, 0);
            }
        }
        for &f in &self.data_frames {
            let _ = crate::vmm::free_frame(f);
        }
        for &f in &self.pt_frames {
            let _ = crate::vmm::free_frame(f);
        }
        self.data_frames.clear();
        self.pt_frames.clear();
    }
}

/// Resolve virtual address `va` in user `cr3` to its physical address (offset preserved).
pub unsafe fn virt_to_phys(cr3: usize, va: usize) -> Option<usize> {
    if (va as u64) < USER_MIN_VA || (va as u64) > USER_MAX_VA {
        return None;
    }
    let root = (cr3 & !4095) as *const u64;
    if root.is_null() {
        return None;
    }
    let pml4_e = root.add((va >> 39) & 511).read();
    if pml4_e & 5 != 5 {
        return None;
    }
    let pdpt = (pml4_e & 0x000f_ffff_ffff_f000) as *const u64;
    let pdpt_e = pdpt.add((va >> 30) & 511).read();
    if pdpt_e & 5 != 5 || pdpt_e & 128 != 0 {
        return None;
    }
    let pd = (pdpt_e & 0x000f_ffff_ffff_f000) as *const u64;
    let pd_e = pd.add((va >> 21) & 511).read();
    if pd_e & 5 != 5 || pd_e & 128 != 0 {
        return None;
    }
    let pt = (pd_e & 0x000f_ffff_ffff_f000) as *const u64;
    let pt_e = pt.add((va >> 12) & 511).read();
    if pt_e & 5 != 5 {
        return None;
    }
    Some(((pt_e & 0x000f_ffff_ffff_f000) as usize) + (va & 4095))
}

impl ProcessVm {
    fn alloc_pt_frame(&mut self) -> Result<usize, &'static str> {
        let f = crate::vmm::alloc_frame().ok_or("oom")?;
        self.pt_frames.push(f);
        Ok(f)
    }

    pub unsafe fn map_user_page(
        &mut self,
        va: usize,
        phys: usize,
        writable: bool,
        executable: bool,
    ) -> Result<(), &'static str> {
        if writable && executable {
            return Err("wx violation");
        }
        if va % PAGE_SIZE != 0 || (va as u64) < USER_MIN_VA || (va as u64) > USER_MAX_VA {
            return Err("bad vaddr");
        }
        if va < 0x2000_0000 && is_kernel_overlap(va) {
            return Err("kernel overlap");
        }

        let pml4_idx = (va >> 39) & 511;
        let pdpt_idx = (va >> 30) & 511;
        let pd_idx = (va >> 21) & 511;
        let pt_idx = (va >> 12) & 511;

        let pml4 = self.root_pml4 as *mut u64;
        let pdpt_frame = if pml4.add(pml4_idx).read() == 0 {
            let frame = self.alloc_pt_frame()?;
            if pml4_idx == 0 {
                let k_pml4 = kernel_cr3() as *const u64;
                let k_pdpt = (k_pml4.read() & 0x000f_ffff_ffff_f000) as *const u64;
                let dst = frame as *mut u64;
                for i in 0..4 {
                    // Clone kernel PDPT entries with U/S = 0 until cloned per-PD below.
                    dst.add(i).write(k_pdpt.add(i).read() & !4);
                }
            }
            pml4.add(pml4_idx).write(frame as u64 | 7);
            frame
        } else {
            (pml4.add(pml4_idx).read() & 0x000f_ffff_ffff_f000) as usize
        };

        let pdpt = pdpt_frame as *mut u64;
        let pdpt_e = pdpt.add(pdpt_idx).read();
        if pdpt_e & 128 != 0 {
            return Err("1g page");
        }
        let pd_frame = if pdpt_e == 0 {
            let frame = self.alloc_pt_frame()?;
            pdpt.add(pdpt_idx).write(frame as u64 | 7);
            frame
        } else if pml4_idx == 0 && pdpt_idx < 4 && (pdpt_e & 4) == 0 {
            // Never mutate shared kernel TABLES PD: clone to private frame first.
            let frame = self.alloc_pt_frame()?;
            let src = (pdpt_e & 0x000f_ffff_ffff_f000) as *const u64;
            core::ptr::copy_nonoverlapping(src, frame as *mut u64, 512);
            pdpt.add(pdpt_idx).write(frame as u64 | 7);
            frame
        } else {
            (pdpt_e & 0x000f_ffff_ffff_f000) as usize
        };

        let pd = pd_frame as *mut u64;
        let pd_e = pd.add(pd_idx).read();
        let pt_frame = if pd_e == 0 {
            let frame = self.alloc_pt_frame()?;
            pd.add(pd_idx).write(frame as u64 | 7);
            frame
        } else if pd_e & 128 != 0 {
            // Split 2 MiB kernel page into a private 4 KiB PT (supervisor-only entries),
            // preserving the original PDE NX bit so executable kernel text stays RX.
            let frame = self.alloc_pt_frame()?;
            let base_2m = va & !0x1f_ffff;
            let nx_bit = pd_e & NX;
            let dst = frame as *mut u64;
            for n in 0..512usize {
                dst.add(n).write((base_2m + n * PAGE_SIZE) as u64 | 3 | nx_bit);
            }
            pd.add(pd_idx).write(frame as u64 | 7);
            frame
        } else if (pd_e & 4) == 0 {
            // Clone shared kernel split PT so kernel TABLES PTs remain untouched.
            let frame = self.alloc_pt_frame()?;
            let src = (pd_e & 0x000f_ffff_ffff_f000) as *const u64;
            core::ptr::copy_nonoverlapping(src, frame as *mut u64, 512);
            pd.add(pd_idx).write(frame as u64 | 7);
            frame
        } else {
            (pd_e & 0x000f_ffff_ffff_f000) as usize
        };

        let pt = pt_frame as *mut u64;
        if (pt.add(pt_idx).read() & 4) != 0 {
            return Err("already mapped");
        }
        let mut pte = (phys as u64) | 5;
        if writable {
            pte |= 2;
        }
        if !executable {
            pte |= NX;
        }
        pt.add(pt_idx).write(pte);
        Ok(())
    }

    pub unsafe fn alloc_and_map_page(
        &mut self,
        va: usize,
        writable: bool,
        executable: bool,
    ) -> Result<usize, &'static str> {
        let phys = crate::vmm::alloc_frame().ok_or("oom")?;
        self.data_frames.push(phys);
        if let Err(e) = self.map_user_page(va, phys, writable, executable) {
            self.data_frames.pop();
            let _ = crate::vmm::free_frame(phys);
            return Err(e);
        }
        Ok(phys)
    }

    unsafe fn walk_user_pte(&self, va: usize) -> Option<*mut u64> {
        if va % PAGE_SIZE != 0 || (va as u64) < USER_MIN_VA || (va as u64) > USER_MAX_VA {
            return None;
        }
        let pml4 = self.root_pml4 as *const u64;
        let pml4_e = pml4.add((va >> 39) & 511).read();
        if pml4_e & 5 != 5 {
            return None;
        }
        let pdpt = (pml4_e & 0x000f_ffff_ffff_f000) as *const u64;
        let pdpt_e = pdpt.add((va >> 30) & 511).read();
        if pdpt_e & 5 != 5 || pdpt_e & 128 != 0 {
            return None;
        }
        let pd = (pdpt_e & 0x000f_ffff_ffff_f000) as *const u64;
        let pd_e = pd.add((va >> 21) & 511).read();
        if pd_e & 5 != 5 || pd_e & 128 != 0 {
            return None;
        }
        let pt = (pd_e & 0x000f_ffff_ffff_f000) as *mut u64;
        let pte_ptr = pt.add((va >> 12) & 511);
        if pte_ptr.read() & 5 != 5 {
            return None;
        }
        Some(pte_ptr)
    }

    pub unsafe fn is_user_mapped(&self, va: usize) -> bool {
        self.walk_user_pte(va).is_some()
    }

    pub unsafe fn protect_user_page(
        &self,
        va: usize,
        writable: bool,
        executable: bool,
    ) -> Result<(), &'static str> {
        if writable && executable {
            return Err("wx violation");
        }
        let pte_ptr = self.walk_user_pte(va).ok_or("not mapped")?;
        let phys = pte_ptr.read() & 0x000f_ffff_ffff_f000;
        let mut pte = phys | 5;
        if writable {
            pte |= 2;
        }
        if !executable {
            pte |= NX;
        }
        pte_ptr.write(pte);
        asm!("invlpg [{}]", in(reg) va);
        Ok(())
    }

    unsafe fn unmap_user_page_deferred(&mut self, va: usize) -> Option<usize> {
        let pte_ptr = self.walk_user_pte(va)?;
        let phys = (pte_ptr.read() & 0x000f_ffff_ffff_f000) as usize;
        pte_ptr.write(0);
        asm!("invlpg [{}]", in(reg) va);
        if let Some(pos) = self.data_frames.iter().position(|&f| f == phys) {
            self.data_frames.swap_remove(pos);
        }
        Some(phys)
    }

    pub unsafe fn unmap_user_page(&mut self, va: usize) -> Option<usize> {
        let phys = self.unmap_user_page_deferred(va)?;
        let _ = crate::vmm::free_frame(phys);
        Some(phys)
    }

    fn find_mmap_gap(&self, pages: usize) -> Option<usize> {
        let total = pages.checked_mul(PAGE_SIZE)?;
        let mut cand = self.mmap_cursor;
        if cand.checked_add(total).is_some_and(|e| e <= self.mmap_limit) {
            let mut ok = true;
            for p in 0..pages {
                if unsafe { self.is_user_mapped(cand + p * PAGE_SIZE) } {
                    ok = false;
                    break;
                }
            }
            if ok {
                return Some(cand);
            }
        }
        cand = self.mmap_base;
        while cand.checked_add(total).is_some_and(|e| e <= self.mmap_limit) {
            let mut conflict = None;
            for p in 0..pages {
                if unsafe { self.is_user_mapped(cand + p * PAGE_SIZE) } {
                    conflict = Some(p);
                    break;
                }
            }
            match conflict {
                None => return Some(cand),
                Some(p) => cand += (p + 1) * PAGE_SIZE,
            }
        }
        None
    }
}

pub unsafe fn vm_brk(vm: &Arc<SpinMutex<ProcessVm>>, addr: usize) -> usize {
    let mut deferred_free = Vec::new();
    let (cr3, shoot_start, shoot_end, ret) = {
        let mut g = vm.lock();
        if addr == 0 || addr < g.brk_base || addr > g.brk_limit {
            return g.brk_cur;
        }
        let old_end = (g.brk_cur + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
        let new_end = (addr + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
        if new_end > old_end {
            let mut mapped = old_end;
            while mapped < new_end {
                if g.alloc_and_map_page(mapped, true, false).is_err() {
                    while mapped > old_end {
                        mapped -= PAGE_SIZE;
                        g.unmap_user_page(mapped);
                    }
                    return g.brk_cur;
                }
                asm!("invlpg [{}]", in(reg) mapped);
                mapped += PAGE_SIZE;
            }
            g.brk_cur = addr;
            (g.root_pml4, 0, 0, g.brk_cur)
        } else if new_end < old_end {
            let mut va = new_end;
            while va < old_end {
                if let Some(phys) = g.unmap_user_page_deferred(va) {
                    deferred_free.push(phys);
                }
                va += PAGE_SIZE;
            }
            g.brk_cur = addr;
            (g.root_pml4, new_end, old_end, g.brk_cur)
        } else {
            g.brk_cur = addr;
            (g.root_pml4, 0, 0, g.brk_cur)
        }
    };
    if !deferred_free.is_empty() {
        if Arc::strong_count(vm) > 1 || crate::smp::online() {
            crate::smp::tlb_shootdown(cr3, shoot_start, shoot_end);
        }
        for phys in deferred_free {
            let _ = crate::vmm::free_frame(phys);
        }
    }
    ret
}

pub unsafe fn vm_mmap_anon(
    vm: &Arc<SpinMutex<ProcessVm>>,
    addr_hint: usize,
    len: usize,
    prot: usize,
    fixed: bool,
) -> Result<usize, isize> {
    const EINVAL: isize = -22;
    const ENOMEM: isize = -12;
    if len == 0 || prot & 1 == 0 || (prot & 6) == 6 || (prot & !7) != 0 {
        return Err(EINVAL);
    }
    let pages = len.div_ceil(PAGE_SIZE);
    let total_bytes = pages.checked_mul(PAGE_SIZE).ok_or(ENOMEM)?;
    let mut g = vm.lock();
    let base = if fixed {
        if addr_hint % PAGE_SIZE != 0
            || addr_hint < g.mmap_base
            || addr_hint.checked_add(total_bytes).is_none_or(|e| e > g.mmap_limit)
        {
            return Err(EINVAL);
        }
        for p in 0..pages {
            if g.is_user_mapped(addr_hint + p * PAGE_SIZE) {
                return Err(ENOMEM);
            }
        }
        addr_hint
    } else {
        g.find_mmap_gap(pages).ok_or(ENOMEM)?
    };

    let writable = (prot & 2) != 0;
    let executable = (prot & 4) != 0;
    let mut mapped = 0usize;
    while mapped < pages {
        let va = base + mapped * PAGE_SIZE;
        if g.alloc_and_map_page(va, writable, executable).is_err() {
            while mapped > 0 {
                mapped -= 1;
                g.unmap_user_page(base + mapped * PAGE_SIZE);
            }
            return Err(ENOMEM);
        }
        asm!("invlpg [{}]", in(reg) va);
        mapped += 1;
    }
    if !fixed && base + total_bytes > g.mmap_cursor {
        g.mmap_cursor = base + total_bytes;
    }
    Ok(base)
}

pub unsafe fn vm_mprotect(
    vm: &Arc<SpinMutex<ProcessVm>>,
    addr: usize,
    len: usize,
    prot: usize,
) -> isize {
    const EINVAL: isize = -22;
    const ENOMEM: isize = -12;
    if addr % PAGE_SIZE != 0 || len == 0 || prot & 1 == 0 || (prot & 6) == 6 || (prot & !7) != 0 {
        return EINVAL;
    }
    let aligned = match len.checked_add(PAGE_SIZE - 1) {
        Some(v) => v & !(PAGE_SIZE - 1),
        None => return ENOMEM,
    };
    let end = match addr.checked_add(aligned) {
        Some(v) if (addr as u64) >= USER_MIN_VA && v <= (USER_MAX_VA as usize + PAGE_SIZE) => v,
        _ => return ENOMEM,
    };
    let cr3 = {
        let g = vm.lock();
        for va in (addr..end).step_by(PAGE_SIZE) {
            if !g.is_user_mapped(va) {
                return ENOMEM;
            }
        }
        let writable = (prot & 2) != 0;
        let executable = (prot & 4) != 0;
        for va in (addr..end).step_by(PAGE_SIZE) {
            if g.protect_user_page(va, writable, executable).is_err() {
                return EINVAL;
            }
        }
        g.root_pml4
    };
    if Arc::strong_count(vm) > 1 || crate::smp::online() {
        crate::smp::tlb_shootdown(cr3, addr, end);
    }
    0
}

pub unsafe fn vm_munmap(vm: &Arc<SpinMutex<ProcessVm>>, addr: usize, len: usize) -> isize {
    const EINVAL: isize = -22;
    if addr % PAGE_SIZE != 0 || len == 0 {
        return EINVAL;
    }
    let aligned = match len.checked_add(PAGE_SIZE - 1) {
        Some(v) => v & !(PAGE_SIZE - 1),
        None => return EINVAL,
    };
    let mut deferred_free = Vec::new();
    let (cr3, end) = {
        let mut g = vm.lock();
        let end = match addr.checked_add(aligned) {
            Some(v) if addr >= g.mmap_base && v <= g.mmap_limit => v,
            _ => return EINVAL,
        };
        for va in (addr..end).step_by(PAGE_SIZE) {
            if let Some(phys) = g.unmap_user_page_deferred(va) {
                deferred_free.push(phys);
            }
        }
        if end == g.mmap_cursor {
            g.mmap_cursor = addr;
        }
        (g.root_pml4, end)
    };
    if !deferred_free.is_empty() {
        if Arc::strong_count(vm) > 1 || crate::smp::online() {
            crate::smp::tlb_shootdown(cr3, addr, end);
        }
        for phys in deferred_free {
            let _ = crate::vmm::free_frame(phys);
        }
    }
    0
}

unsafe fn write_stack_bytes(stack_phys: &[usize; USER_STACK_PAGES], va: usize, bytes: &[u8]) {
    assert!(va >= USER_STACK_BASE && va + bytes.len() <= USER_STACK_TOP);
    for (i, &b) in bytes.iter().enumerate() {
        let addr = va + i;
        let page_idx = (addr - USER_STACK_BASE) / PAGE_SIZE;
        let off = addr % PAGE_SIZE;
        ((stack_phys[page_idx] + off) as *mut u8).write(b);
    }
}

unsafe fn write_stack_u64(stack_phys: &[usize; USER_STACK_PAGES], va: usize, val: u64) {
    write_stack_bytes(stack_phys, va, &val.to_le_bytes());
}

pub unsafe fn load_elf(
    data: &[u8],
    argv: &[&[u8]],
    envp: &[&[u8]],
) -> Result<ElfProcess, &'static str> {
    let img = parse(data)?;
    let root_pml4 = crate::vmm::alloc_frame().ok_or("oom")?;
    let mut pt_frames = Vec::with_capacity(16);
    pt_frames.push(root_pml4);

    let mut vm = ProcessVm {
        root_pml4,
        brk_base: 0,
        brk_cur: 0,
        brk_limit: 0,
        mmap_base: MMAP_ARENA_BASE,
        mmap_cursor: MMAP_ARENA_BASE,
        mmap_limit: MMAP_ARENA_LIMIT,
        pt_frames,
        data_frames: Vec::with_capacity(32),
    };

    // Pre-populate PML4[0] with cloned kernel PDPT[0..4] (U/S=0) so kernel
    // structures remain mapped while CR3 points to this process.
    let pdpt0 = vm.alloc_pt_frame()?;
    let k_pml4 = kernel_cr3() as *const u64;
    let k_pdpt = (k_pml4.read() & 0x000f_ffff_ffff_f000) as *const u64;
    let dst_pdpt0 = pdpt0 as *mut u64;
    for i in 0..4 {
        dst_pdpt0.add(i).write(k_pdpt.add(i).read() & !4);
    }
    (vm.root_pml4 as *mut u64).write(pdpt0 as u64 | 7);

    let mut max_end = 0usize;
    for seg in &img.segments[..img.count] {
        let seg_start = seg.vaddr as usize;
        let seg_end = (seg.vaddr + seg.memsz) as usize;
        let page_start = seg_start & !(PAGE_SIZE - 1);
        let page_end = (seg_end + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
        if page_end > max_end {
            max_end = page_end;
        }
        let writable = seg.writable();
        let executable = seg.executable();
        let mut page_va = page_start;
        while page_va < page_end {
            let phys = vm.alloc_and_map_page(page_va, writable, executable)?;
            let copy_start = page_va.max(seg_start);
            let copy_end = (page_va + PAGE_SIZE).min(seg_start + seg.filesz as usize);
            if copy_start < copy_end {
                let file_off = (seg.offset as usize) + (copy_start - seg_start);
                let dst_off = copy_start - page_va;
                let n = copy_end - copy_start;
                core::ptr::copy_nonoverlapping(
                    data.as_ptr().add(file_off),
                    (phys + dst_off) as *mut u8,
                    n,
                );
            }
            page_va += PAGE_SIZE;
        }
    }

    vm.brk_base = max_end;
    vm.brk_cur = max_end;
    vm.brk_limit = max_end.saturating_add(16 * 1024 * 1024);

    // Map 32 KiB user stack at 0x7fff_ff00_0000..0x7fff_ff00_8000 (RW, NX).
    let mut stack_phys = [0usize; USER_STACK_PAGES];
    for (i, slot) in stack_phys.iter_mut().enumerate() {
        *slot = vm.alloc_and_map_page(USER_STACK_BASE + i * PAGE_SIZE, true, false)?;
    }

    // Populate SysV x86-64 initial stack: strings + AT_RANDOM + auxv + envp + argv + argc.
    let mut sp = USER_STACK_TOP;
    let mut rand_bytes = [0u8; 16];
    crate::crypto::fill_random(&mut rand_bytes);
    sp -= 16;
    let rand_va = sp as u64;
    write_stack_bytes(&stack_phys, sp, &rand_bytes);

    let mut env_vas = Vec::with_capacity(envp.len());
    for &e in envp {
        let len = e.len() + 1;
        if sp - len < USER_STACK_BASE + 512 {
            return Err("stack overflow");
        }
        sp -= len;
        write_stack_bytes(&stack_phys, sp, e);
        write_stack_bytes(&stack_phys, sp + e.len(), &[0]);
        env_vas.push(sp as u64);
    }

    let mut arg_vas = Vec::with_capacity(argv.len());
    for &a in argv {
        let len = a.len() + 1;
        if sp - len < USER_STACK_BASE + 512 {
            return Err("stack overflow");
        }
        sp -= len;
        write_stack_bytes(&stack_phys, sp, a);
        write_stack_bytes(&stack_phys, sp + a.len(), &[0]);
        arg_vas.push(sp as u64);
    }

    sp &= !15;
    let auxv: [(u64, u64); 11] = [
        (AT_PHDR, img.phdr_vaddr),
        (AT_PHENT, img.phentsize as u64),
        (AT_PHNUM, img.phnum as u64),
        (AT_PAGESZ, PAGE_SIZE as u64),
        (AT_ENTRY, img.entry),
        (AT_UID, 0),
        (AT_EUID, 0),
        (AT_GID, 0),
        (AT_EGID, 0),
        (AT_RANDOM, rand_va),
        (AT_NULL, 0),
    ];
    let total_qwords = 1 + (argv.len() + 1) + (envp.len() + 1) + auxv.len() * 2;
    if total_qwords % 2 == 1 {
        sp -= 8;
    }
    sp -= total_qwords * 8;
    if sp < USER_STACK_BASE {
        return Err("stack overflow");
    }
    let initial_rsp = sp as u64;

    let mut cur = sp;
    write_stack_u64(&stack_phys, cur, argv.len() as u64);
    cur += 8;
    for &va in &arg_vas {
        write_stack_u64(&stack_phys, cur, va);
        cur += 8;
    }
    write_stack_u64(&stack_phys, cur, 0);
    cur += 8;
    for &va in &env_vas {
        write_stack_u64(&stack_phys, cur, va);
        cur += 8;
    }
    write_stack_u64(&stack_phys, cur, 0);
    cur += 8;
    for &(k, v) in &auxv {
        write_stack_u64(&stack_phys, cur, k);
        write_stack_u64(&stack_phys, cur + 8, v);
        cur += 16;
    }
    debug_assert_eq!(initial_rsp % 16, 0);

    Ok(ElfProcess {
        root_pml4,
        entry: img.entry,
        initial_rsp,
        vm: Arc::new(SpinMutex::new(vm)),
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

    // Verify load_elf rejects overlap with kernel image / VMM and leaks 0 frames.
    let vmm_before = crate::vmm::stats();
    let (img_base, _) = kernel_image_bounds();
    let mut overlap_elf = good;
    let bad_va = (img_base as u64).max(USER_MIN_VA);
    overlap_elf[24..32].copy_from_slice(&bad_va.to_le_bytes());
    overlap_elf[80..88].copy_from_slice(&bad_va.to_le_bytes());
    assert!(load_elf(&overlap_elf, &[b"test"], &[]).err() == Some("kernel overlap"));
    assert_eq!(crate::vmm::stats(), vmm_before);

    log("ELF_OK\n");
}
