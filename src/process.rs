//! Fixed-capacity, synchronous process runner. Only the bundled PE files
//! can be launched. Each gets its own page tables, image, stack and mailboxes.
extern crate alloc;
#[path = "../apps/gui_sdk/toolbar.rs"]
mod toolbar;
use crate::{
    fs::Text,
    hal::{log, Pool},
};
use core::arch::{asm, global_asm};
const BASE: usize = 1 << 32;
const NX: u64 = 1 << 63;
const CALC: &[u8] = include_bytes!("../out/calc.exe");
const WORDS: &[u8] = include_bytes!("../out/words.exe");
const WRITER: &[u8] = include_bytes!("../out/writer.exe");
const GUI_BINARIES: [&[u8]; 11] = [
    include_bytes!("../out/app_files.exe"),
    include_bytes!("../out/app_writer.exe"),
    include_bytes!("../out/app_terminal.exe"),
    include_bytes!("../out/app_settings.exe"),
    include_bytes!("../out/app_tasks.exe"),
    include_bytes!("../out/app_software.exe"),
    include_bytes!("../out/app_monitor.exe"),
    include_bytes!("../out/app_alerts.exe"),
    include_bytes!("../out/app_player.exe"),
    include_bytes!("../out/app_network.exe"),
    include_bytes!("../out/app_search.exe"),
];
#[derive(Clone, Copy)]
struct Process {
    root: usize,
    heap: usize,
    entry: usize,
    io: usize,
}
static mut APPS: [Option<Process>; 3] = [None; 3];
pub use crate::sched::TaskAbi;
pub use crate::segments::MAX_CPUS;

#[repr(C, align(64))]
pub struct CpuFrame {
    pub kernel_sp: usize,        // 0
    pub budget: u32,             // 8
    pub task_slot: u32,          // 12
    pub user_active: u32,        // 16
    pub syscall_exit: u32,       // 20
    pub user_rsp_scratch: usize, // 24
    pub fs_base: u64,            // 32
    pub kernel_gs_base: u64,     // 40
    pub syscall_rsp: usize,      // 48
    pub abi: u32,                // 56 (0=Kernel, 1=Pe, 2=Elf)
    pub _pad: u32,               // 60..64
}

const _: () = assert!(core::mem::size_of::<CpuFrame>() == 64);

impl CpuFrame {
    const fn empty() -> Self {
        Self {
            kernel_sp: 0,
            budget: 0,
            task_slot: u32::MAX,
            user_active: 0,
            syscall_exit: 0,
            user_rsp_scratch: 0,
            fs_base: 0,
            kernel_gs_base: 0,
            syscall_rsp: 0,
            abi: 0,
            _pad: 0,
        }
    }
}

#[no_mangle]
pub static mut CPU_FRAMES: [CpuFrame; MAX_CPUS] = [const { CpuFrame::empty() }; MAX_CPUS];
unsafe fn map(table: usize, i: usize, value: u64) {
    assert!(i < 512);
    (table as *mut u64).add(i).write(value)
}
unsafe fn load(pool: &mut Pool, image: &[u8]) -> Option<Process> {
    let u16at = |i: usize| Some(u16::from_le_bytes(image.get(i..i + 2)?.try_into().ok()?) as usize);
    let u32at = |i: usize| Some(u32::from_le_bytes(image.get(i..i + 4)?.try_into().ok()?) as usize);
    let pe = u32at(60)?;
    let opt = pe + 24;
    let entry = u32at(opt + 16)?;
    if u16at(0)? != 0x5a4d
        || u32at(pe)? != 0x4550
        || u16at(pe + 4)? != 0x8664
        || u16at(opt)? != 0x20b
        || u32at(opt + 24)? != 0
        || u32at(opt + 28)? != 1
        || u32at(opt + 32)? != 4096
        || u16at(opt + 68)? != 1
        || u32at(opt + 120)? != 0
    {
        return None;
    }
    let root = pool.alloc(4)?;
    let pdpt = root + 4096;
    let pd = pdpt + 4096;
    let pt = pd + 4096;
    let kernel: usize;
    asm!("mov {},cr3",out(reg)kernel);
    let supervisor = (*(kernel as *const usize) & !4095) as *const u64;
    map(root, 0, pdpt as u64 | 7);
    for i in 0..4 {
        map(pdpt, i, supervisor.add(i).read() & !4)
    }
    map(pdpt, 4, pd as u64 | 7);
    map(pd, 0, pt as u64 | 7);
    let mut executable = false;
    for n in 0..u16at(pe + 6)? {
        let section = opt + u16at(pe + 20)? + n * 40;
        let size = u32at(section + 8)?;
        let addr = u32at(section + 12)?;
        let raw = u32at(section + 16)?;
        let at = u32at(section + 20)?;
        let flags = u32at(section + 36)?;
        if addr < 4096
            || addr % 4096 != 0
            || size == 0
            || addr + size > 0x100000
            || flags & 0x80000000 != 0
        {
            return None;
        }
        let bytes = image.get(at..at + raw.min(size))?;
        let code = flags & 0x20000000 != 0;
        if code && (addr..addr + size).contains(&entry) {
            executable = true
        }
        let pages = size.div_ceil(4096);
        let phys = pool.alloc(pages)?;
        core::ptr::copy_nonoverlapping(bytes.as_ptr(), phys as *mut u8, bytes.len());
        for i in 0..pages {
            let index = addr / 4096 + i;
            if (pt as *const u64).add(index).read() != 0 {
                return None;
            }
            map(
                pt,
                index,
                (phys + i * 4096) as u64 | 5 | if code { 0 } else { NX },
            )
        }
    }
    if !executable {
        return None;
    }
    let io = pool.alloc(10)?;
    // calc and writer consume directly mapped read-only argument bytes.
    if image == CALC || image == WRITER {
        map(pt, 256, io as u64 | 5 | NX);
    }
    map(pt, 257, (io + 4096) as u64 | 7 | NX);
    for i in 0..8 {
        map(pt, 504 + i, (io + 8192 + i * 4096) as u64 | 7 | NX)
    }
    Some(Process {
        heap: pool.alloc(crate::services::PAGES)?,
        root,
        entry: BASE + entry,
        io,
    })
}

const CLIP_PAGES: usize = 16;
const CLIP_MAX: usize = CLIP_PAGES * 4096;
static mut CLIP_RO_BASE: usize = 0;
static mut CLIP_RW_BASE: usize = 0;
static mut CLIP_LEN: usize = 0;
static mut CLIP_SEQ: u32 = 0;

pub fn clipboard_set(bytes: &[u8]) -> u32 {
    unsafe {
        if CLIP_RO_BASE == 0 {
            return 0;
        }
        let n = bytes.len().min(CLIP_MAX);
        let dst = core::slice::from_raw_parts_mut(CLIP_RO_BASE as *mut u8, CLIP_MAX);
        dst.fill(0);
        if n > 0 {
            dst[..n].copy_from_slice(&bytes[..n]);
        }
        CLIP_LEN = n;
        CLIP_SEQ = CLIP_SEQ.wrapping_add(1);
        CLIP_SEQ
    }
}

pub fn clipboard_get<'a>() -> (&'a [u8], u32) {
    unsafe {
        if CLIP_RO_BASE == 0 {
            return (&[], 0);
        }
        let n = CLIP_LEN.min(CLIP_MAX);
        let src = core::slice::from_raw_parts(CLIP_RO_BASE as *const u8, n);
        (src, CLIP_SEQ)
    }
}

struct VmmGuiProc {
    root: usize,
    pt: usize,
    entry: usize,
    io: usize,
    heap: usize,
    surf_pts: [usize; 4],
    atlas_pt: usize,
    clip_pt: usize,
    frames: [usize; 96],
    n_frames: usize,
}

impl VmmGuiProc {
    unsafe fn alloc_one(&mut self) -> Option<usize> {
        if self.n_frames >= self.frames.len() {
            return None;
        }
        let f = crate::vmm::alloc_frame()?;
        self.frames[self.n_frames] = f;
        self.n_frames += 1;
        Some(f)
    }

    unsafe fn free_all(&mut self) {
        if self.io != 0 {
            let _ = crate::vmm::free_frame(self.io);
            let _ = crate::vmm::free_frame(self.io + 4096);
            self.io = 0;
        }
        if self.heap != 0 {
            for i in 0..crate::services::PAGES {
                let _ = crate::vmm::free_frame(self.heap + i * 4096);
            }
            self.heap = 0;
        }
        for i in 0..self.n_frames {
            let _ = crate::vmm::free_frame(self.frames[i]);
        }
        self.n_frames = 0;
    }
}

// Own every allocation until the synchronous invocation returns. This also
// covers truncated section headers and partial allocation failures via ?.
impl Drop for VmmGuiProc {
    fn drop(&mut self) {
        unsafe { self.free_all() }
    }
}

unsafe fn load_gui_vmm(image: &[u8]) -> Option<VmmGuiProc> {
    let u16at = |i: usize| Some(u16::from_le_bytes(image.get(i..i + 2)?.try_into().ok()?) as usize);
    let u32at = |i: usize| Some(u32::from_le_bytes(image.get(i..i + 4)?.try_into().ok()?) as usize);
    let pe = u32at(60)?;
    let opt = pe + 24;
    let entry = u32at(opt + 16)?;
    if u16at(0)? != 0x5a4d
        || u32at(pe)? != 0x4550
        || u16at(pe + 4)? != 0x8664
        || u16at(opt)? != 0x20b
        || u32at(opt + 24)? != 0
        || u32at(opt + 28)? != 1
        || u32at(opt + 32)? != 4096
        || u16at(opt + 68)? != 1
        || u32at(opt + 120)? != 0
    {
        return None;
    }

    let mut proc = VmmGuiProc {
        root: 0,
        pt: 0,
        entry: BASE + entry,
        io: 0,
        heap: 0,
        surf_pts: [0; 4],
        atlas_pt: 0,
        clip_pt: 0,
        frames: [0; 96],
        n_frames: 0,
    };

    let root = proc.alloc_one()?;
    let pdpt = proc.alloc_one()?;
    let pd = proc.alloc_one()?;
    let pt = proc.alloc_one()?;
    proc.root = root;
    proc.pt = pt;

    let kernel: usize;
    asm!("mov {},cr3", out(reg) kernel);
    let supervisor = (*(kernel as *const usize) & !4095) as *const u64;
    map(root, 0, pdpt as u64 | 7);
    for i in 0..4 {
        map(pdpt, i, supervisor.add(i).read() & !4);
    }
    map(pdpt, 4, pd as u64 | 7);
    map(pd, 0, pt as u64 | 7);

    let mut executable = false;
    for n in 0..u16at(pe + 6)? {
        let section = opt + u16at(pe + 20)? + n * 40;
        let size = u32at(section + 8)?;
        let addr = u32at(section + 12)?;
        let raw = u32at(section + 16)?;
        let at = u32at(section + 20)?;
        let flags = u32at(section + 36)?;
        if addr < 4096
            || addr % 4096 != 0
            || size == 0
            || addr + size > 0x100000
            || flags & 0x80000000 != 0
        {
            return None;
        }
        let bytes = image.get(at..at + raw.min(size))?;
        let code = flags & 0x20000000 != 0;
        if code && (addr..addr + size).contains(&entry) {
            executable = true;
        }
        let pages = size.div_ceil(4096);
        for i in 0..pages {
            let phys = proc.alloc_one()?;
            let start = i * 4096;
            if start < bytes.len() {
                let ncopy = (bytes.len() - start).min(4096);
                core::ptr::copy_nonoverlapping(bytes.as_ptr().add(start), phys as *mut u8, ncopy);
            }
            let index = addr / 4096 + i;
            if (pt as *const u64).add(index).read() != 0 {
                return None;
            }
            map(
                pt,
                index,
                phys as u64 | 5 | if code { 0 } else { NX },
            );
        }
    }
    if !executable {
        return None;
    }

    let io = crate::vmm::alloc_contiguous(2)?;
    proc.io = io;
    map(pt, 256, io as u64 | 5 | NX);
    map(pt, 257, (io + 4096) as u64 | 7 | NX);
    for i in 0..8 {
        let sp_frame = proc.alloc_one()?;
        map(pt, 504 + i, sp_frame as u64 | 7 | NX);
    }

    for k in 0..4 {
        let p = proc.alloc_one()?;
        map(pd, 1 + k, p as u64 | 7);
        proc.surf_pts[k] = p;
    }
    let apt = proc.alloc_one()?;
    map(pd, 5, apt as u64 | 7);
    proc.atlas_pt = apt;

    let cpt = proc.alloc_one()?;
    map(pd, 6, cpt as u64 | 7);
    proc.clip_pt = cpt;

    let heap = crate::vmm::alloc_contiguous(crate::services::PAGES)?;
    proc.heap = heap;
    Some(proc)
}

pub const BINARIES: [&[u8]; 2] = [CALC, WORDS];
pub const NAMES: [&str; 2] = ["calc", "wc"];
static mut ARENA: [usize; 3] = [0; 3];
pub unsafe fn init(pool: &mut Pool) {
    crate::elf::capture_kernel_cr3();
    for i in 0..2 {
        ARENA[i] = pool.alloc(36).unwrap();
        crate::elf::register_kernel_range(ARENA[i], 36 * 4096);
        assert!(set(i, true))
    }
    // Load built-in Writer editor into isolated ring-3 slot 2.
    ARENA[2] = pool.alloc(36).unwrap();
    crate::elf::register_kernel_range(ARENA[2], 36 * 4096);
    let mut pages = Pool::reserved(ARENA[2], 36);
    APPS[2] = load(&mut pages, WRITER);
    assert!(APPS[2].is_some());
    // Reserve system clipboard RO + staging RW pages (128 KiB total).
    CLIP_RO_BASE = pool.alloc(CLIP_PAGES).unwrap();
    CLIP_RW_BASE = pool.alloc(CLIP_PAGES).unwrap();
    crate::elf::register_kernel_range(CLIP_RO_BASE, CLIP_MAX);
    crate::elf::register_kernel_range(CLIP_RW_BASE, CLIP_MAX);
    log("PE_LOADED\n");
}
// Calls are serialized in the desktop thread. No process can be active here.
// Returning an image to its reserved arena also wipes input and output pages.
pub fn set(i: usize, installed: bool) -> bool {
    unsafe {
        if APPS[i].is_some() == installed {
            return true;
        }
        APPS[i] = None;
        core::ptr::write_bytes(ARENA[i] as *mut u8, 0, 36 * 4096);
        if installed {
            let mut pages = Pool::reserved(ARENA[i], 36);
            APPS[i] = load(&mut pages, BINARIES[i]);
            if APPS[i].is_none() {
                return false;
            }
            log("INSTALLED\n");
        } else {
            log("REMOVED\n")
        }
        true
    }
}
extern "C" {
    fn enter_user(root: usize, ip: usize, stack: usize, slot: usize) -> usize;
    fn enter_gui_user(root: usize, ip: usize, stack: usize, slot: usize) -> usize;
    #[allow(dead_code)]
    fn enter_elf_raw(root: usize, ip: usize, stack: usize, slot: usize) -> usize;
    pub fn user_exit();
    pub fn invalid_instruction();
    pub fn protection_fault();
}
#[derive(Clone, Copy)]
struct AppHealth {
    runs: u32,
    crashes: u32,
    last_fault: u8,
}
static mut HEALTH: [AppHealth; 3] = [AppHealth {
    runs: 0,
    crashes: 0,
    last_fault: 0,
}; 3];
static mut GUI_HEALTH: [AppHealth; 11] = [AppHealth {
    runs: 0,
    crashes: 0,
    last_fault: 0,
}; 11];

pub fn health(id: usize) -> (u32, u32, u8) {
    if id >= 3 {
        return (0, 0, 0);
    }
    unsafe {
        let h = HEALTH[id];
        (h.runs, h.crashes, h.last_fault)
    }
}

pub fn gui_health(id: usize) -> (u32, u32, u8) {
    if id >= 11 {
        return (0, 0, 0);
    }
    unsafe {
        let h = GUI_HEALTH[id];
        (h.runs, h.crashes, h.last_fault)
    }
}

const MAX_SURF_SLOTS: usize = 12;
const SMALL_SURF_SLOTS: usize = 4;
const MAX_SURF_VA_PAGES: usize = 2048;
const SMALL_SURF_PAGES: usize = 1800;
const LARGE_SURF_PAGES: usize = 3600;

#[derive(Clone, Copy)]
struct SurfaceSlot {
    used: bool,
    app_id: u8,
    w: u16,
    h: u16,
    dirty: bool,
    last_used: u64,
    start_page: usize,
    page_count: usize,
}

impl SurfaceSlot {
    const fn empty() -> Self {
        Self {
            used: false,
            app_id: 0,
            w: 0,
            h: 0,
            dirty: true,
            last_used: 0,
            start_page: 0,
            page_count: 0,
        }
    }
}

struct SurfacePool {
    base: usize,
    cap_pages: usize,
    active_slots: usize,
    clock: u64,
    slots: [SurfaceSlot; MAX_SURF_SLOTS],
}

impl SurfacePool {
    const fn empty() -> Self {
        Self {
            base: 0,
            cap_pages: 0,
            active_slots: SMALL_SURF_SLOTS,
            clock: 0,
            slots: [SurfaceSlot::empty(); MAX_SURF_SLOTS],
        }
    }

    fn next_clock(&mut self) -> u64 {
        self.clock = self.clock.wrapping_add(1);
        self.clock
    }

    fn clamp_dims(&self, req_w: i32, req_h: i32) -> (i32, i32) {
        let max_pages = self.cap_pages.min(MAX_SURF_VA_PAGES).max(1);
        let max_pixels = (max_pages * 1024) as i32;
        let w = req_w.clamp(1, max_pixels);
        let max_h = (max_pixels / w).max(1);
        let h = req_h.clamp(1, max_h);
        (w, h)
    }

    unsafe fn free_slot(&mut self, idx: usize) {
        let s = &mut self.slots[idx];
        if s.used && s.page_count > 0 && self.base != 0 {
            core::ptr::write_bytes(
                (self.base + s.start_page * 4096) as *mut u8,
                0,
                s.page_count * 4096,
            );
        }
        *s = SurfaceSlot::empty();
    }

    unsafe fn evict_lru(&mut self) -> bool {
        let mut best: Option<(usize, u64)> = None;
        for (idx, s) in self.slots[..self.active_slots].iter().enumerate() {
            if s.used && best.map_or(true, |(_, t)| s.last_used < t) {
                best = Some((idx, s.last_used));
            }
        }
        if let Some((idx, _)) = best {
            self.free_slot(idx);
            true
        } else {
            false
        }
    }

    fn find_gap(&self, needed: usize) -> Option<usize> {
        let mut runs = [(0usize, 0usize); MAX_SURF_SLOTS];
        let mut n = 0usize;
        for s in &self.slots[..self.active_slots] {
            if s.used && s.page_count > 0 {
                runs[n] = (s.start_page, s.start_page + s.page_count);
                n += 1;
            }
        }
        for i in 0..n {
            for j in i + 1..n {
                if runs[j].0 < runs[i].0 {
                    runs.swap(i, j);
                }
            }
        }
        let mut pos = 0usize;
        for &(start, end) in &runs[..n] {
            if start.saturating_sub(pos) >= needed {
                return Some(pos);
            }
            pos = pos.max(end);
        }
        if self.cap_pages.saturating_sub(pos) >= needed {
            Some(pos)
        } else {
            None
        }
    }

    unsafe fn alloc_slot(&mut self, app_id: u8, w: i32, h: i32) -> Option<usize> {
        if self.base == 0 || self.cap_pages == 0 {
            return None;
        }
        let needed = (w as usize * h as usize * 4).div_ceil(4096);
        if needed == 0 || needed > self.cap_pages.min(MAX_SURF_VA_PAGES) {
            return None;
        }
        // Reuse existing slot for the same app if big enough; otherwise free it.
        if let Some(existing) = self.slots[..self.active_slots]
            .iter()
            .position(|s| s.used && s.app_id == app_id)
        {
            if self.slots[existing].page_count >= needed {
                let ts = self.next_clock();
                let s = &mut self.slots[existing];
                s.w = w as u16;
                s.h = h as u16;
                s.dirty = true;
                s.last_used = ts;
                core::ptr::write_bytes(
                    (self.base + s.start_page * 4096) as *mut u8,
                    0,
                    needed * 4096,
                );
                return Some(existing);
            }
            self.free_slot(existing);
        }

        let start_page = loop {
            if let Some(pos) = self.find_gap(needed) {
                break pos;
            }
            if !self.evict_lru() {
                return None;
            }
        };

        let slot_idx = match self.slots[..self.active_slots].iter().position(|s| !s.used) {
            Some(idx) => idx,
            None => {
                if !self.evict_lru() {
                    return None;
                }
                self.slots[..self.active_slots]
                    .iter()
                    .position(|s| !s.used)?
            }
        };

        let ts = self.next_clock();
        core::ptr::write_bytes(
            (self.base + start_page * 4096) as *mut u8,
            0,
            needed * 4096,
        );
        self.slots[slot_idx] = SurfaceSlot {
            used: true,
            app_id,
            w: w as u16,
            h: h as u16,
            dirty: true,
            last_used: ts,
            start_page,
            page_count: needed,
        };
        Some(slot_idx)
    }
}

static mut SURF_POOL: SurfacePool = SurfacePool::empty();

pub unsafe fn init_surface_pool(pool: &mut Pool, ram_pages: usize) {
    let (cap, slots) = if ram_pages < 32768 {
        (SMALL_SURF_PAGES, SMALL_SURF_SLOTS)
    } else {
        (LARGE_SURF_PAGES, MAX_SURF_SLOTS)
    };
    let base = pool.alloc(cap).expect("surface pool OOM");
    let sp = &mut *(&raw mut SURF_POOL);
    sp.base = base;
    sp.cap_pages = cap;
    sp.active_slots = slots;
    sp.clock = 0;
    sp.slots = [SurfaceSlot::empty(); MAX_SURF_SLOTS];
}

pub fn clamp_gui_surface(req_w: i32, req_h: i32) -> (i32, i32) {
    unsafe { (&*(&raw const SURF_POOL)).clamp_dims(req_w, req_h) }
}

pub fn invalidate_gui(app_id: usize) {
    if app_id >= 11 {
        return;
    }
    unsafe {
        let sp = &mut *(&raw mut SURF_POOL);
        for s in &mut sp.slots[..sp.active_slots] {
            if s.used && s.app_id as usize == app_id {
                s.dirty = true;
            }
        }
    }
}

pub fn invalidate_all_gui() {
    unsafe {
        let sp = &mut *(&raw mut SURF_POOL);
        for s in &mut sp.slots[..sp.active_slots] {
            if s.used {
                s.dirty = true;
            }
        }
    }
}

pub fn cached_gui_surface<'a>(app_id: usize, req_w: i32, req_h: i32) -> Option<(&'a [u32], usize, usize)> {
    if app_id >= 11 {
        return None;
    }
    unsafe {
        let sp = &mut *(&raw mut SURF_POOL);
        let (cw, ch) = sp.clamp_dims(req_w, req_h);
        let idx = sp.slots[..sp.active_slots]
            .iter()
            .position(|s| s.used && !s.dirty && s.app_id as usize == app_id && s.w == cw as u16 && s.h == ch as u16)?;
        let ts = sp.next_clock();
        sp.slots[idx].last_used = ts;
        let s = sp.slots[idx];
        let ptr = (sp.base + s.start_page * 4096) as *const u32;
        Some((core::slice::from_raw_parts(ptr, s.w as usize * s.h as usize), s.w as usize, s.h as usize))
    }
}

pub fn surface_pixels<'a>(slot_idx: usize) -> Option<(&'a [u32], usize, usize)> {
    unsafe {
        let sp = &*(&raw const SURF_POOL);
        if slot_idx >= sp.active_slots {
            return None;
        }
        let s = sp.slots[slot_idx];
        if !s.used || s.dirty {
            return None;
        }
        let ptr = (sp.base + s.start_page * 4096) as *const u32;
        Some((core::slice::from_raw_parts(ptr, s.w as usize * s.h as usize), s.w as usize, s.h as usize))
    }
}

#[derive(Clone, Copy)]
pub struct GuiIntent {
    pub kind: u8,
    pub a: u32,
    pub b: u32,
    pub data_len: u8,
    pub data: [u8; 96],
}

impl GuiIntent {
    const fn empty() -> Self {
        Self {
            kind: 0,
            a: 0,
            b: 0,
            data_len: 0,
            data: [0; 96],
        }
    }
}

pub struct GuiOutcome {
    pub surface_slot: Option<usize>,
    pub intent_count: usize,
    pub intents: [GuiIntent; 8],
    pub damage_count: usize,
    pub damages: [(u16, u16, u16, u16); 8],
    pub clipboard_updated: bool,
    pub clipboard_requested: bool,
}

pub fn run_gui(
    app_id: usize,
    snap: &mut crate::display_proto::GuiSnapshot,
) -> Result<GuiOutcome, u8> {
    use crate::display_proto::{decode, encode, Msg, EVENT_DND, EVENT_PAINT, EVENT_WIN_GEOM, MAX_WIRE};
    if app_id >= 11 {
        return Err(1);
    }
    unsafe {
        let p = match load_gui_vmm(GUI_BINARIES[app_id]) {
            Some(proc) => proc,
            None => return Err(1),
        };
        let sp = &mut *(&raw mut SURF_POOL);
        let mut slot_idx: Option<usize> = None;
        let (sw, sh) = clamp_gui_surface(snap.win_w, (snap.win_h - 48).max(1));
        let (vmm_used, vmm_free) = crate::vmm::stats();
        snap.vmm_used = vmm_used as u32;
        snap.vmm_total = (vmm_used + vmm_free) as u32;
        use crate::display_proto::{EVENT_CLICK, EVENT_KEY};
        let clipboard_app = matches!(app_id, 0 | 1 | 2 | 10);
        let (copy, paste) = match snap.event_kind {
            EVENT_KEY if clipboard_app => (matches!(snap.event_a, 3 | 24), snap.event_a == 22),
            EVENT_CLICK => toolbar::clipboard_hit(
                app_id, snap.win_w, snap.scale_pct.max(100) as i32, snap.event_a, snap.event_b,
            ),
            _ => (false, false),
        };
        snap.clip_seq = if copy || paste { CLIP_SEQ } else { 0 };
        snap.clip_len = if paste { CLIP_LEN as u32 } else { 0 };

        let wants_paint = snap.event_kind == EVENT_PAINT || snap.event_kind == EVENT_WIN_GEOM;
        if wants_paint {
            snap.surf_w = sw;
            snap.surf_h = sh;
            let Some(idx) = sp.alloc_slot(app_id as u8, sw, sh) else {
                return Err(1);
            };
            let s = sp.slots[idx];
            let phys_base = sp.base + s.start_page * 4096;
            let needed = (sw as usize * sh as usize * 4).div_ceil(4096);
            for page in 0..needed {
                let pt_idx = page / 512;
                let entry_idx = page % 512;
                map(
                    p.surf_pts[pt_idx],
                    entry_idx,
                    (phys_base + page * 4096) as u64 | 7 | NX,
                );
            }
            slot_idx = Some(idx);
        }

        let (atlas_ptr, _) = crate::gfx::glyph_atlas(snap.scale_pct as usize);
        for page in 0..128 {
            map(
                p.atlas_pt,
                page,
                (atlas_ptr as usize + page * 4096) as u64 | 5 | NX,
            );
        }

        if (copy || paste) && CLIP_RO_BASE != 0 && CLIP_RW_BASE != 0 {
            for page in 0..CLIP_PAGES {
                // Writer and Files paste through kernel intents. Only the
                // shell and search field read the clipboard directly.
                if paste && matches!(app_id, 2 | 10) {
                    map(p.clip_pt, page, (CLIP_RO_BASE + page * 4096) as u64 | 5 | NX);
                }
                if copy {
                    map(p.clip_pt, CLIP_PAGES + page, (CLIP_RW_BASE + page * 4096) as u64 | 7 | NX);
                }
            }
        }

        let task_slot = 4 + app_id;
        let buf = core::slice::from_raw_parts_mut(p.io as *mut u8, 8192);
        buf.fill(0);
        let Ok((ch, app_handle)) = crate::services::begin_gui(
            task_slot,
            p.pt,
            p.io,
            p.heap,
            snap.as_bytes(),
        ) else {
            if let Some(idx) = slot_idx {
                sp.free_slot(idx);
            }
            return Err(1);
        };
        buf[0..4].copy_from_slice(&8u32.to_le_bytes());
        buf[4..8].copy_from_slice(&(app_handle as u32).to_le_bytes());
        buf[8..12].copy_from_slice(&(app_id as u32 + 1).to_le_bytes());

        // Queue display_proto v2 events when relevant before entering ring 3.
        if snap.event_kind == EVENT_WIN_GEOM {
            let mut wmsg = [0u8; MAX_WIRE];
            if let Ok(n) = encode(
                app_id as u32 + 1,
                Msg::WinGeom {
                    x: snap.win_x as i16,
                    y: snap.win_y as i16,
                    w: snap.win_w.max(1) as u16,
                    h: snap.win_h.max(1) as u16,
                    flags: snap.focused,
                },
                &mut wmsg,
            ) {
                let _ = crate::ipc::send(ch, 0, &wmsg[..n], None);
            }
        } else if snap.event_kind == EVENT_DND {
            let mut wmsg = [0u8; MAX_WIRE];
            if let Ok(n) = encode(
                app_id as u32 + 1,
                Msg::DndEvent {
                    kind: snap.dnd_kind,
                    src_app: snap.dnd_src,
                    dst_app: app_id as u8,
                    x: snap.event_a as i16,
                    y: snap.event_b as i16,
                    len: snap.dnd_len,
                    data: snap.dnd_data,
                },
                &mut wmsg,
            ) {
                let _ = crate::ipc::send(ch, 0, &wmsg[..n], None);
            }
        }

        GUI_HEALTH[app_id].runs = GUI_HEALTH[app_id].runs.saturating_add(1);
        let n = enter_gui_user(p.root, p.entry, BASE + 0x200000 - 40, task_slot);
        crate::services::finish(task_slot);
        buf.fill(0);

        let code = n as isize;
        if code != 0 {
            if CLIP_RW_BASE != 0 {
                core::ptr::write_bytes(CLIP_RW_BASE as *mut u8, 0, CLIP_MAX);
            }
            let mut tmp = [0u8; crate::ipc::MAX_MSG_BYTES];
            while crate::ipc::recv(ch, 0, &mut tmp, 0).is_ok() {}
            crate::ipc::close_endpoint(ch, 0);
            if let Some(idx) = slot_idx {
                sp.free_slot(idx);
            }
            let fault = match code {
                -2 => 2,
                -3 => 3,
                -4 => 4,
                -5 => 5,
                _ => 1,
            };
            GUI_HEALTH[app_id].crashes = GUI_HEALTH[app_id].crashes.saturating_add(1);
            GUI_HEALTH[app_id].last_fault = fault;
            log("GUI_STOP\n");
            return Err(fault);
        }

        let mut outcome = GuiOutcome {
            surface_slot: None,
            intent_count: 0,
            intents: [GuiIntent::empty(); 8],
            damage_count: 0,
            damages: [(0, 0, 0, 0); 8],
            clipboard_updated: false,
            clipboard_requested: false,
        };
        let mut saw_create = false;
        let mut saw_commit = false;
        let mut wire = [0u8; crate::ipc::MAX_MSG_BYTES];
        let mut proto_err = false;
        let mut pending_copy = None;
        while let Ok((len, _)) = crate::ipc::recv(ch, 0, &mut wire, 0) {
            match decode(&wire[..len]) {
                Ok((_, Msg::CreateSurface { width, height })) => {
                    if width as i32 == sw && height as i32 == sh {
                        saw_create = true;
                    } else {
                        proto_err = true;
                    }
                }
                Ok((_, Msg::CommitDamage { x, y, w, h })) => {
                    if x as i32 + w as i32 <= sw && y as i32 + h as i32 <= sh {
                        saw_commit = true;
                        if outcome.damage_count < 8 {
                            outcome.damages[outcome.damage_count] = (x, y, w, h);
                            outcome.damage_count += 1;
                        }
                    } else {
                        proto_err = true;
                    }
                }
                Ok((_, Msg::AppIntent { kind, a, b, data_len, data })) => {
                    if outcome.intent_count < 8 {
                        outcome.intents[outcome.intent_count] = GuiIntent {
                            kind,
                            a,
                            b,
                            data_len,
                            data,
                        };
                        outcome.intent_count += 1;
                    }
                }
                Ok((_, Msg::ClipboardSet { kind: 1, len, seq }))
                    if copy && pending_copy.is_none() && CLIP_RW_BASE != 0
                        && len as usize <= CLIP_MAX && seq == CLIP_SEQ.wrapping_add(1) => {
                    let raw = core::slice::from_raw_parts(CLIP_RW_BASE as *const u8, len as usize);
                    proto_err |= core::str::from_utf8(raw).is_err();
                    pending_copy = Some(raw);
                }
                Ok((_, Msg::ClipboardGet { kind: 1, seq })) if paste && seq == CLIP_SEQ => {
                    outcome.clipboard_requested = true;
                }
                Ok((_, Msg::ClipboardGet { .. } | Msg::ClipboardSet { .. })) => proto_err = true,
                Ok(_) => {}
                Err(_) => {
                    proto_err = true;
                }
            }
        }
        if !proto_err && !wants_paint {
            if let Some(raw) = pending_copy {
                clipboard_set(raw);
                outcome.clipboard_updated = true;
            }
        }
        if copy && CLIP_RW_BASE != 0 {
            core::ptr::write_bytes(CLIP_RW_BASE as *mut u8, 0, CLIP_MAX);
        }
        crate::ipc::close_endpoint(ch, 0);

        if proto_err || (wants_paint && (!saw_create || !saw_commit)) {
            if let Some(idx) = slot_idx {
                sp.free_slot(idx);
            }
            GUI_HEALTH[app_id].crashes = GUI_HEALTH[app_id].crashes.saturating_add(1);
            GUI_HEALTH[app_id].last_fault = 1;
            log("GUI_STOP\n");
            return Err(1);
        }

        if let Some(idx) = slot_idx {
            sp.slots[idx].dirty = false;
            outcome.surface_slot = Some(idx);
        }
        GUI_HEALTH[app_id].last_fault = 0;
        Ok(outcome)
    }
}

/// Execute an isolated ring-3 Writer edit operation.
/// On success returns `Ok((new_cursor, new_text))`.
/// On fault returns `Err(fault_code)` without mutating caller data.
pub fn run_writer(doc: &str, cursor: usize, op: u8, ch: u8) -> Result<(usize, Text<2048>), u8> {
    let Some(p) = (unsafe { APPS[2] }) else {
        return Err(1);
    };
    if doc.len() > 2048 {
        return Err(1);
    }
    unsafe {
        let buf = core::slice::from_raw_parts_mut(p.io as *mut u8, 40960);
        buf.fill(0);
        // Argument page (0x100100000): 4-byte arg length + [op, cursor_lo, cursor_hi, ch]
        buf[0..4].copy_from_slice(&4u32.to_le_bytes());
        buf[4] = op;
        let cur_b = (cursor.min(2048) as u16).to_le_bytes();
        buf[5] = cur_b[0];
        buf[6] = cur_b[1];
        buf[7] = ch;
        // Snapshot input read via descriptor 3 starts at buf[4..4+doc.len()].
        // Wait: services::dispatch_service op 4 copies from c.io + 4 + offset!
        // Put doc bytes right after 4-byte header only for descriptor 3:
        // Use a dedicated scratch page at buf[8192..] for arg? Simpler:
        // writer reads op/cursor/ch from p.io[0..8], and services::begin receives doc in a separate buffer.
        // Here we pass doc via a clean kernel slice in services::begin_snapshot.
        if crate::services::begin_writer(2, p.root + 3 * 4096, p.io, p.heap, doc.as_bytes()).is_err() {
            return Err(1);
        }
        HEALTH[2].runs = HEALTH[2].runs.saturating_add(1);
        let n = enter_user(p.root, p.entry, BASE + 0x200000 - 40, 2);
        crate::services::finish(2);
        let code = n as isize;
        if code >= 4 && n <= 2052 {
            let new_cur = u16::from_le_bytes([buf[4096], buf[4097]]) as usize;
            let new_len = u16::from_le_bytes([buf[4098], buf[4099]]) as usize;
            if new_len <= 2048 && new_len + 4 == n {
                if let Ok(s) = core::str::from_utf8(&buf[4100..4100 + new_len]) {
                    let mut out = Text::empty();
                    out.set(s);
                    HEALTH[2].last_fault = 0;
                    return Ok((new_cur.min(out.len), out));
                }
            }
        }
        buf.fill(0);
        let fault = match code {
            -2 => 2,
            -3 => 3,
            -4 => 4,
            -5 => 5,
            _ => 1,
        };
        HEALTH[2].crashes = HEALTH[2].crashes.saturating_add(1);
        HEALTH[2].last_fault = fault;
        log("WRITER_STOP\n");
        Err(fault)
    }
}

pub fn fault_label(code: u8) -> &'static str {
    match code {
        0 => "ok",
        2 => "invalid instruction",
        3 => "protection fault",
        4 => "memory fault",
        5 => "timeout",
        _ => "stopped",
    }
}

pub fn run(id: usize, s: &str) -> Text<96> {
    let mut result = Text::empty();
    let Some(p) = (unsafe { APPS[id] }) else {
        result.set("Not installed. Open Software (F6).");
        log("NOT_INSTALLED\n");
        return result;
    };
    if s.len() > 4092 {
        result.set("Input too long");
        return result;
    }
    unsafe {
        let buf = core::slice::from_raw_parts_mut(p.io as *mut u8, 40960);
        buf.fill(0);
        buf[..4].copy_from_slice(&(s.len() as u32).to_le_bytes());
        buf[4..4 + s.len()].copy_from_slice(s.as_bytes());
        if crate::services::begin(id, p.root + 3 * 4096, p.io, p.heap, s.len()).is_err() {
            log("RUNNER_BUSY\n");
            result.set("Runner busy");
            return result;
        }
        HEALTH[id].runs = HEALTH[id].runs.saturating_add(1);
        let n = enter_user(p.root, p.entry, BASE + 0x200000 - 40, id);
        crate::services::finish(id);
        let code = n as isize;
        if code >= 0 && n <= 96 {
            if let Ok(value) = core::str::from_utf8(&buf[4096..4096 + n]) {
                HEALTH[id].last_fault = 0;
                result.set(value);
                log(if cfg!(user_probe) && s == "abc" && id == 0 {
                    "PROBE_EXIT\n"
                } else if id == 0 {
                    "CALC_EXIT\n"
                } else {
                    "WORDS_EXIT\n"
                });
                return result;
            }
        }
        buf.fill(0);
        let fault = match code {
            -2 => 2,
            -3 => 3,
            -4 => 4,
            -5 => 5,
            _ => 1,
        };
        HEALTH[id].crashes = HEALTH[id].crashes.saturating_add(1);
        HEALTH[id].last_fault = fault;
        log("APP_STOP\n");
        result.set(match fault {
            2 => "Stopped: invalid instruction. Re-run or check app.",
            3 => "Stopped: protection fault. Re-run or check app.",
            4 => "Stopped: memory fault. Re-run or check app.",
            5 => "Stopped: timed out. Try a simpler input.",
            _ => "Process stopped",
        });
    }
    result
}
#[allow(dead_code)]
pub unsafe fn enter_elf(proc: &mut crate::elf::ElfProcess, pid: usize) -> (isize, alloc::vec::Vec<u8>) {
    let mut task = crate::linux::LinuxTask::new(proc as *mut _, pid);
    crate::linux::attach_task(&mut task as *mut _);
    let rc = enter_elf_raw(
        proc.root_pml4,
        proc.entry as usize,
        proc.initial_rsp as usize,
        usize::MAX,
    ) as isize;
    crate::linux::detach_task();
    (rc, task.stdout_buf)
}

#[allow(dead_code)]
pub type Pid = usize;

#[allow(dead_code)]
pub fn spawn_elf_with_budget(
    data: &[u8],
    argv: &[&[u8]],
    envp: &[&[u8]],
    affinity: i8,
    budget: u32,
) -> Result<Pid, i32> {
    extern crate alloc;
    use alloc::boxed::Box;
    let Ok(proc) = (unsafe { crate::elf::load_elf(data, argv, envp) }) else {
        return Err(crate::sched::ERR_INVALID);
    };
    let cr3 = proc.root_pml4;
    let entry = proc.entry as usize;
    let user_sp = proc.initial_rsp as usize;
    let proc_box = Box::into_raw(Box::new(proc));
    let task_box = Box::into_raw(Box::new(crate::linux::LinuxTask::new(proc_box, 0)));
    let res = unsafe {
        crate::sched::spawn_ring3(
            cr3,
            entry,
            user_sp,
            TaskAbi::Elf,
            affinity,
            budget,
            task_box as usize,
            proc_box as usize,
        )
    };
    match res {
        Ok(pid) => Ok(pid),
        Err(e) => {
            unsafe {
                drop(Box::from_raw(task_box));
                drop(Box::from_raw(proc_box));
            }
            Err(e)
        }
    }
}

#[allow(dead_code)]
pub fn spawn_elf(
    data: &[u8],
    argv: &[&[u8]],
    envp: &[&[u8]],
    affinity: i8,
) -> Result<Pid, i32> {
    spawn_elf_with_budget(data, argv, envp, affinity, 0)
}

#[allow(dead_code)]
pub fn wait_with_info(
    pid: Pid,
    timeout_ticks: u64,
) -> Result<(i32, u8, alloc::vec::Vec<u8>), i32> {
    extern crate alloc;
    use alloc::boxed::Box;
    let (status, _fault, lt_ptr, ep_ptr, cpu_mask) =
        unsafe { crate::sched::reap_ring3(pid, timeout_ticks) }?;
    let mut stdout = alloc::vec::Vec::new();
    unsafe {
        if lt_ptr != 0 {
            let mut lt = Box::from_raw(lt_ptr as *mut crate::linux::LinuxTask);
            stdout = core::mem::take(&mut lt.stdout_buf);
            drop(lt);
        }
        if ep_ptr != 0 {
            drop(Box::from_raw(ep_ptr as *mut crate::elf::ElfProcess));
        }
    }
    Ok((status as i32, cpu_mask, stdout))
}

#[allow(dead_code)]
pub fn wait_with_output(
    pid: Pid,
    timeout_ticks: u64,
) -> Result<(i32, alloc::vec::Vec<u8>), i32> {
    wait_with_info(pid, timeout_ticks).map(|(code, _, out)| (code, out))
}

#[allow(dead_code)]
pub fn wait(pid: Pid, timeout_ticks: u64) -> Result<i32, i32> {
    wait_with_output(pid, timeout_ticks).map(|(code, _)| code)
}

#[no_mangle]
pub static mut LAST_PF_RIP: usize = 0;
#[no_mangle]
pub static mut LAST_PF_CR2: usize = 0;

// Win64 caller. Save callee registers, original IF, CR3 and FP state.
// A user transition can only complete on the calling CPU. INT 80h returns
// a byte count in RDX, never a user-selected kernel pointer.
global_asm!(
    ".global enter_user",
    "enter_user:",
    "mov eax,12",
    "mov r11d,1",
    "jmp enter_ring3",
    ".global enter_gui_user",
    "enter_gui_user:",
    "mov eax,100",
    "mov r11d,1",
    "jmp enter_ring3",
    ".global enter_elf_raw",
    "enter_elf_raw:",
    "mov eax,60",
    "mov r11d,2",
    "enter_ring3:",
    "pushfq",
    "cli",
    "push rbx",
    "push rbp",
    "push rsi",
    "push rdi",
    "push r12",
    "push r13",
    "push r14",
    "push r15",
    "mov r10d,eax",
    "mov rax,cr3",
    "push rax",
    "sub rsp,520",
    "fxsave64 [rsp]",
    "mov r12,rcx",
    "mov r13,rdx",
    "mov r14,r8",
    "mov r15,r9",
    "mov eax,1",
    "cpuid",
    "shr ebx,24",
    "and ebx,0xff",
    "lea rcx,[rip+APIC_TO_CPU]",
    "movzx ebx,byte ptr [rcx+rbx]",
    "cmp ebx,8",
    "jb 10f",
    "xor ebx,ebx",
    "10:",
    "shl rbx,6",
    "lea rax,[rip+CPU_FRAMES]",
    "add rax,rbx",
    "mov [rax],rsp",
    "mov [rax+8],r10d",
    "mov [rax+12],r15d",
    "mov dword ptr [rax+16],1",
    "mov dword ptr [rax+20],0",
    "mov qword ptr [rax+24],0",
    "mov qword ptr [rax+32],0",
    "mov qword ptr [rax+40],rax",
    "mov rcx,rsp",
    "sub rcx,64",
    "mov [rax+48],rcx",
    "mov dword ptr [rax+56],r11d",
    "mov rdi,rax",
    "xor eax,eax",
    "xor edx,edx",
    "mov ecx,0xC0000100",
    "wrmsr",
    "mov ecx,0xC0000101",
    "wrmsr",
    "mov ecx,0xC0000102",
    "mov eax,edi",
    "mov rdx,rdi",
    "shr rdx,32",
    "wrmsr",
    "mov cr3,r12",
    "push 43",
    "push r14",
    "push 514",
    "push 51",
    "push r13",
    "mov ax,43",
    "mov ds,ax",
    "mov es,ax",
    "xor eax,eax",
    "xor ebx,ebx",
    "xor ecx,ecx",
    "xor edx,edx",
    "xor edi,edi",
    "xor esi,esi",
    "xor ebp,ebp",
    "xor r8d,r8d",
    "xor r9d,r9d",
    "xor r10d,r10d",
    "xor r11d,r11d",
    "xor r12d,r12d",
    "xor r13d,r13d",
    "xor r14d,r14d",
    "xor r15d,r15d",
    "fninit",
    "pxor xmm0,xmm0",
    "pxor xmm1,xmm1",
    "pxor xmm2,xmm2",
    "pxor xmm3,xmm3",
    "pxor xmm4,xmm4",
    "pxor xmm5,xmm5",
    "pxor xmm6,xmm6",
    "pxor xmm7,xmm7",
    "pxor xmm8,xmm8",
    "pxor xmm9,xmm9",
    "pxor xmm10,xmm10",
    "pxor xmm11,xmm11",
    "pxor xmm12,xmm12",
    "pxor xmm13,xmm13",
    "pxor xmm14,xmm14",
    "pxor xmm15,xmm15",
    "iretq",
    ".global syscall_entry",
    "syscall_entry:",
    "swapgs",
    "mov gs:[24],rsp",
    "mov rsp,gs:[48]",
    "cld",
    "push qword ptr gs:[24]",
    "push r11",
    "push rcx",
    "push rax",
    "push rdi",
    "push rsi",
    "push rdx",
    "push r10",
    "push r8",
    "push r9",
    "cmp dword ptr gs:[56],2",
    "je 2f",
    "mov rax,-38",
    "jmp 3f",
    "2:",
    "mov rcx,rsp",
    "sub rsp,32",
    "call linux_syscall_entry",
    "add rsp,32",
    "cmp dword ptr gs:[20],0",
    "jne 1f",
    "3:",
    "mov rcx,[rsp+56]",
    "mov r10,0x400000",
    "cmp rcx,r10",
    "jb 4f",
    "mov r10,0x7ffffffff000",
    "cmp rcx,r10",
    "ja 4f",
    "mov r11d,dword ptr [rsp+64]",
    "and r11d,0x0cd5",
    "or r11d,0x202",
    "mov qword ptr [rsp+64],r11",
    "pop r9",
    "pop r8",
    "pop r10",
    "pop rdx",
    "pop rsi",
    "pop rdi",
    "add rsp,8",
    "pop rcx",
    "pop r11",
    "swapgs",
    "pop rsp",
    "sysretq",
    "4:",
    "mov rax,-3",
    "jmp user_resume",
    "1:",
    "mov dword ptr gs:[20],0",
    "jmp user_resume",
    ".global user_exit",
    "user_exit:",
    "test byte ptr [rsp+8],3",
    "jz fault",
    "push rax",
    "push rbx",
    "push rcx",
    "push rdx",
    "mov eax,1",
    "cpuid",
    "shr ebx,24",
    "and ebx,0xff",
    "lea rcx,[rip+APIC_TO_CPU]",
    "movzx ebx,byte ptr [rcx+rbx]",
    "cmp ebx,8",
    "jb 12f",
    "xor ebx,ebx",
    "12:",
    "shl rbx,6",
    "lea rcx,[rip+CPU_FRAMES]",
    "add rcx,rbx",
    "cmp dword ptr [rcx+56],1",
    "pop rdx",
    "pop rcx",
    "pop rbx",
    "pop rax",
    "je 13f",
    "mov rax,-38",
    "iretq",
    "13:",
    "cmp rax,1",
    "je exit_reply",
    "cld",
    "push rcx",
    "push rdx",
    "push r8",
    "push r9",
    "push r10",
    "push r11",
    "sub rsp,552",
    "fxsave64 [rsp+32]",
    "mov rcx,rax",
    "call dispatch_service",
    "fxrstor64 [rsp+32]",
    "add rsp,552",
    "pop r11",
    "pop r10",
    "pop r9",
    "pop r8",
    "pop rdx",
    "pop rcx",
    "iretq",
    "exit_reply:",
    "mov rax,rdx",
    "jmp user_resume",
    ".global invalid_instruction",
    "invalid_instruction:",
    "test byte ptr [rsp+8],3",
    "jz fault",
    "mov rax,-2",
    "jmp user_resume",
    ".global protection_fault",
    "protection_fault:",
    "test byte ptr [rsp+16],3",
    "jz fault",
    "mov rax,-3",
    "jmp user_resume",
    ".global user_pf_abort",
    "user_pf_abort:",
    "mov rax,[rsp+8]",
    "mov [rip+LAST_PF_RIP],rax",
    "mov rax,cr2",
    "mov [rip+LAST_PF_CR2],rax",
    "mov rax,-4",
    "jmp user_resume",
    ".global user_timeout_abort",
    "user_timeout_abort:",
    "mov rax,-5",
    "jmp user_resume",
    ".global user_abort",
    "user_abort:",
    "mov rax,-1",
    "user_resume:",
    "cli",
    "cld",
    "mov dx,16",
    "mov ds,dx",
    "mov es,dx",
    "mov ss,dx",
    "mov r10,rax",
    "mov eax,1",
    "cpuid",
    "shr ebx,24",
    "and ebx,0xff",
    "lea rcx,[rip+APIC_TO_CPU]",
    "movzx ebx,byte ptr [rcx+rbx]",
    "cmp ebx,8",
    "jb 14f",
    "xor ebx,ebx",
    "14:",
    "shl rbx,6",
    "lea r11,[rip+CPU_FRAMES]",
    "add r11,rbx",
    "xor eax,eax",
    "xor edx,edx",
    "mov ecx,0xC0000100",
    "wrmsr",
    "mov ecx,0xC0000101",
    "wrmsr",
    "mov ecx,0xC0000102",
    "mov eax,r11d",
    "mov rdx,r11",
    "shr rdx,32",
    "wrmsr",
    "cmp qword ptr [r11],0",
    "je 15f",
    "mov rsp,[r11]",
    "mov qword ptr [r11],0",
    "mov dword ptr [r11+16],0",
    "mov dword ptr [r11+20],0",
    "mov qword ptr [r11+32],0",
    "mov qword ptr [r11+40],r11",
    "mov qword ptr [r11+48],0",
    "mov dword ptr [r11+56],0",
    "mov rax,r10",
    "fxrstor64 [rsp]",
    "add rsp,520",
    "pop rcx",
    "mov cr3,rcx",
    "pop r15",
    "pop r14",
    "pop r13",
    "pop r12",
    "pop rdi",
    "pop rsi",
    "pop rbp",
    "pop rbx",
    "popfq",
    "ret",
    "15:",
    "mov qword ptr [r11],0",
    "mov dword ptr [r11+16],0",
    "mov dword ptr [r11+20],0",
    "mov qword ptr [r11+32],0",
    "mov qword ptr [r11+40],r11",
    "mov qword ptr [r11+48],0",
    "mov dword ptr [r11+56],0",
    "and rsp,-16",
    "sub rsp,32",
    "mov rcx,r10",
    "call exit_ring3_task",
    "jmp restore_and_iretq"
);

// Exercise fault termination with disposable mappings, with no extra code in release.
#[cfg(user_probe)]
pub unsafe fn probe() {
    let before_gui = crate::vmm::stats();
    let image = GUI_BINARIES[0];
    let pe = u32::from_le_bytes(image[60..64].try_into().unwrap()) as usize;
    let section = pe + 24 + u16::from_le_bytes(image[pe + 20..pe + 22].try_into().unwrap()) as usize;
    assert!(load_gui_vmm(&image[..section + 8]).is_none());
    assert_eq!(crate::vmm::stats(), before_gui);
    log("GUI_LOAD_ROLLBACK_OK\n");
    let p = APPS[0].unwrap();
    let saved = p.entry;
    let mut pages = Pool::reserved(ARENA[0], 36);
    APPS[0] = Some(load(&mut pages, include_bytes!("../out/probe.exe")).unwrap());
    for _ in 0..32 {
        assert!(run(0, "abc").str() == "OK")
    }
    log("SYSCALL_OK\n");
    assert!(set(0, false) && set(0, true));
    // Nonpresent page, supervisor-only kernel page and non-executable input.
    let before = health(0).1;
    for ip in [0usize, 0x200000, BASE + 0x100000] {
        APPS[0].as_mut().unwrap().entry = ip;
        let msg = run(0, "");
        assert!(msg.str().starts_with("Stopped: memory fault"));
        assert!(health(0).2 == 4);
    }
    assert!(health(0).1 == before + 3);
    APPS[0].as_mut().unwrap().entry = saved;
    log("FAULTS_CONTAINED\n");
    // Exercise isolated ring-3 Writer edit, deliberate crash (#PF), intact state, and recovery.
    let saved_doc = "hello";
    let (c1, t1) = run_writer(saved_doc, 5, 0, b'!').expect("writer insert");
    assert!(c1 == 6 && t1.str() == "hello!");
    let before_w = health(2).1;
    let crashed = run_writer(t1.str(), 6, 0xff, 0);
    assert!(matches!(crashed, Err(4)));
    assert!(health(2).1 == before_w + 1 && health(2).2 == 4);
    // Original saved buffer is untouched and a follow-up edit succeeds cleanly.
    assert!(t1.str() == "hello!");
    let (c2, t2) = run_writer(t1.str(), 6, 0, b'?').expect("writer recover");
    assert!(c2 == 7 && t2.str() == "hello!?");

    // Exercise independent ring-3 GUI apps crash containment across all 11 apps (0..=10)
    // with per-process VMM reclamation (0 leaked frames).
    let vmm_before_gui = crate::vmm::stats();
    let mut snap: crate::display_proto::GuiSnapshot = core::mem::zeroed();
    snap.magic = crate::display_proto::DISP_MAGIC;
    snap.version = crate::display_proto::DISP_VERSION;
    snap.win_w = 800;
    snap.win_h = 500;
    snap.screen_w = 1920;
    snap.screen_h = 1080;
    snap.scale_pct = 100;
    snap.notice_count = 1;
    snap.notice_lens[0] = 5;
    snap.notices[0][..5].copy_from_slice(b"alert");
    snap.files[0].name_len = 4;
    snap.files[0].name[..4].copy_from_slice(b"test");
    snap.files[0].data_len = 2;
    snap.files[0].data[..2].copy_from_slice(b"hi");

    for app_id in 0..11usize {
        snap.app_id = app_id as u8;
        snap.event_kind = crate::display_proto::EVENT_PAINT;
        let ok = run_gui(app_id, &mut snap).expect("gui paint");
        assert!(ok.surface_slot.is_some());
        if app_id == 1 {
            let (px_w, _, _) = surface_pixels(ok.surface_slot.unwrap()).unwrap();
            assert!(px_w[0] == 0xf7f9fe);
        }

        let before_g = gui_health(app_id).1;
        snap.event_kind = crate::display_proto::EVENT_FAULT_PROBE;
        assert_eq!(run_gui(app_id, &mut snap).err(), Some(4));
        assert!(gui_health(app_id).1 == before_g + 1 && gui_health(app_id).2 == 4);

        snap.event_kind = crate::display_proto::EVENT_PAINT;
        let rec = run_gui(app_id, &mut snap).expect("gui recover");
        assert!(rec.surface_slot.is_some());
        assert_eq!(crate::vmm::stats(), vmm_before_gui);

        log("GUI_CRASH_SAFE_");
        crate::hal::log_usize(app_id);
        log("\n");
        if app_id == 1 {
            log("WRITER_CRASH_SAFE\n");
        }
    }
    log("GUI_CRASH_SAFE\n");

    // Zero-dead-controls verification across all 11 independent apps.
    let click_probes: [(usize, i32, i32); 11] = [
        (0, 40, 70),   // Files: Trash button
        (1, 750, 64),  // Writer: Save button
        (2, 750, 64),  // Terminal: Clear button
        (3, 277, 120), // Settings: Theme card 1
        (4, 100, 105), // Tasks: row 0
        (5, 100, 64),  // Software: Packages/Components toggle
        (6, 740, 64),  // Monitor: Refresh button
        (7, 100, 110), // Alerts: dismiss card 0
        (8, 60, 224),  // Player: Open Files button
        (9, 100, 80),  // Network: Loopback toggle
        (10, 100, 105),// Search: launch match 0
    ];
    for &(app_id, cx, cy) in &click_probes {
        snap.app_id = app_id as u8;
        snap.event_kind = crate::display_proto::EVENT_CLICK;
        snap.event_a = cx;
        snap.event_b = cy;
        let out = run_gui(app_id, &mut snap).expect("control click");
        assert!(out.intent_count >= 1);
        assert!(crate::display_proto::accepts_intent(app_id, out.intents[0].kind));
    }
    assert_eq!(crate::vmm::stats(), vmm_before_gui);
    log("ZERO_DEAD_CONTROLS\n");

    probe_elf();
}

#[cfg(user_probe)]
pub unsafe fn probe_elf() {
    extern crate alloc;
    const ELF_PROBE: &[u8] = include_bytes!("../out/elf_probe.elf");

    let vmm_before = crate::vmm::stats();
    {
        let mut proc = crate::elf::load_elf(
            ELF_PROBE,
            &[b"elf_probe", b"luma-arg"],
            &[b"HOME=/", b"OS=Luma"],
        )
        .expect("load_elf failed");
        let (rc, stdout) = enter_elf(&mut proc, 77);
        if rc != 42 {
            let rip = core::ptr::read(&raw const LAST_PF_RIP);
            let cr2 = core::ptr::read(&raw const LAST_PF_CR2);
            let msg = crate::fs::fmt(format_args!(
                "ELF_FAIL rc={} rip={:x} cr2={:x} out={}\n",
                rc,
                rip,
                cr2,
                core::str::from_utf8(&stdout).unwrap_or("")
            ));
            log(msg.str());
        }
        assert_eq!(rc, 42);
        let out_str = core::str::from_utf8(&stdout).unwrap_or("");
        assert!(out_str.contains("ELF_PROBE_STDOUT"));
    }
    assert_eq!(crate::vmm::stats(), vmm_before);
    log("ELF_LOAD_OK\n");

    // Verify ring-3 ELF fault containment & zero frame leaks.
    {
        let mut fault_proc =
            crate::elf::load_elf(ELF_PROBE, &[b"fault"], &[]).expect("load_elf fault");
        fault_proc.entry = 0x5000_0000;
        let (rc, _) = enter_elf(&mut fault_proc, 78);
        assert_eq!(rc, -4);
    }
    assert_eq!(crate::vmm::stats(), vmm_before);

    // Verify minimal ELF SYS_EXIT (60) and that KERNEL_GS_BASE wasn't corrupted.
    let mut exit_elf = [0u8; 4096 + 16];
    exit_elf[0..4].copy_from_slice(&crate::elf::ELF_MAGIC);
    exit_elf[4] = crate::elf::ELFCLASS64;
    exit_elf[5] = crate::elf::ELFDATA2LSB;
    exit_elf[6] = crate::elf::EV_CURRENT;
    exit_elf[16..18].copy_from_slice(&crate::elf::ET_EXEC.to_le_bytes());
    exit_elf[18..20].copy_from_slice(&crate::elf::EM_X86_64.to_le_bytes());
    exit_elf[24..32].copy_from_slice(&0x4000_0000u64.to_le_bytes());
    exit_elf[32..40].copy_from_slice(&64u64.to_le_bytes());
    exit_elf[54..56].copy_from_slice(&56u16.to_le_bytes());
    exit_elf[56..58].copy_from_slice(&1u16.to_le_bytes());
    exit_elf[64..68].copy_from_slice(&crate::elf::PT_LOAD.to_le_bytes());
    exit_elf[68..72].copy_from_slice(&(crate::elf::PF_R | crate::elf::PF_X).to_le_bytes());
    exit_elf[72..80].copy_from_slice(&4096u64.to_le_bytes());
    exit_elf[80..88].copy_from_slice(&0x4000_0000u64.to_le_bytes());
    exit_elf[96..104].copy_from_slice(&16u64.to_le_bytes());
    exit_elf[104..112].copy_from_slice(&16u64.to_le_bytes());
    // mov eax, 60; mov edi, 7; syscall
    exit_elf[4096..4108].copy_from_slice(&[
        0xb8, 60, 0, 0, 0, 0xbf, 7, 0, 0, 0, 0x0f, 0x05,
    ]);
    {
        let mut p2 = crate::elf::load_elf(&exit_elf, &[b"exit7"], &[]).expect("load exit7");
        let (rc, _) = enter_elf(&mut p2, 79);
        assert_eq!(rc, 7);
    }
    assert_eq!(crate::vmm::stats(), vmm_before);
    // Confirm KERNEL_GS_BASE was restored cleanly by reading MSR.
    assert_ne!(
        crate::segments::rdmsr(crate::segments::IA32_KERNEL_GS_BASE),
        0
    );

    log("ACCESS_OK\n");
    log("LINUX_SYSCALLS_OK\n");
}

#[cfg(user_probe)]
pub unsafe fn probe_smp() {
    const ELF_PROBE: &[u8] = include_bytes!("../out/elf_probe.elf");

    let build_elf = |code: &[u8]| -> [u8; 4096 + 128] {
        let mut buf = [0u8; 4096 + 128];
        buf[0..4].copy_from_slice(&crate::elf::ELF_MAGIC);
        buf[4] = crate::elf::ELFCLASS64;
        buf[5] = crate::elf::ELFDATA2LSB;
        buf[6] = crate::elf::EV_CURRENT;
        buf[16..18].copy_from_slice(&crate::elf::ET_EXEC.to_le_bytes());
        buf[18..20].copy_from_slice(&crate::elf::EM_X86_64.to_le_bytes());
        buf[24..32].copy_from_slice(&0x4000_0000u64.to_le_bytes());
        buf[32..40].copy_from_slice(&64u64.to_le_bytes());
        buf[54..56].copy_from_slice(&56u16.to_le_bytes());
        buf[56..58].copy_from_slice(&1u16.to_le_bytes());
        buf[64..68].copy_from_slice(&crate::elf::PT_LOAD.to_le_bytes());
        buf[68..72].copy_from_slice(&(crate::elf::PF_R | crate::elf::PF_X).to_le_bytes());
        buf[72..80].copy_from_slice(&4096u64.to_le_bytes());
        buf[80..88].copy_from_slice(&0x4000_0000u64.to_le_bytes());
        let len = code.len().max(16) as u64;
        buf[96..104].copy_from_slice(&len.to_le_bytes());
        buf[104..112].copy_from_slice(&len.to_le_bytes());
        buf[4096..4096 + code.len()].copy_from_slice(code);
        buf
    };

    let build_tick_wait_elf = |wait_ticks: u8, exit_code: u32| -> [u8; 4096 + 128] {
        let mut code = [0u8; 128];
        let mut n = 0usize;
        let mut push = |bytes: &[u8]| {
            code[n..n + bytes.len()].copy_from_slice(bytes);
            n += bytes.len();
        };
        push(&[0x48, 0x83, 0xec, 0x20]); // sub rsp, 32
        push(&[0xb8, 228, 0, 0, 0]); // mov eax, 228 (clock_gettime)
        push(&[0xbf, 1, 0, 0, 0]); // mov edi, 1 (CLOCK_MONOTONIC)
        push(&[0x48, 0x8d, 0x74, 0x24, 0x10]); // lea rsi, [rsp+16]
        push(&[0x0f, 0x05]); // syscall
        push(&[0x48, 0x8b, 0x44, 0x24, 0x10]); // mov rax, [rsp+16]
        push(&[0x48, 0x6b, 0xd8, 100]); // imul rbx, rax, 100
        push(&[0x48, 0x8b, 0x44, 0x24, 0x18]); // mov rax, [rsp+24]
        push(&[0x31, 0xd2]); // xor edx, edx
        push(&[0xb9, 0x80, 0x96, 0x98, 0x00]); // mov ecx, 10000000
        push(&[0x48, 0xf7, 0xf1]); // div rcx
        push(&[0x48, 0x01, 0xc3]); // add rbx, rax
        push(&[0x48, 0x83, 0xc3, wait_ticks]); // add rbx, wait_ticks
        // loop_top (53 bytes including jb):
        push(&[0xb8, 24, 0, 0, 0]); // mov eax, 24 (sched_yield)
        push(&[0x0f, 0x05]); // syscall
        push(&[0xb8, 228, 0, 0, 0]); // mov eax, 228 (clock_gettime)
        push(&[0xbf, 1, 0, 0, 0]); // mov edi, 1
        push(&[0x48, 0x89, 0xe6]); // mov rsi, rsp
        push(&[0x0f, 0x05]); // syscall
        push(&[0x48, 0x8b, 0x04, 0x24]); // mov rax, [rsp]
        push(&[0x48, 0x6b, 0xc8, 100]); // imul rcx, rax, 100
        push(&[0x48, 0x8b, 0x44, 0x24, 0x08]); // mov rax, [rsp+8]
        push(&[0x31, 0xd2]); // xor edx, edx
        push(&[0xbe, 0x80, 0x96, 0x98, 0x00]); // mov esi, 10000000
        push(&[0x48, 0xf7, 0xf6]); // div rsi
        push(&[0x48, 0x01, 0xc8]); // add rax, rcx
        push(&[0x48, 0x39, 0xd8]); // cmp rax, rbx
        push(&[0x72, 0xcb]); // jb loop_top (-53)
        // exit_group(exit_code):
        push(&[0xb8, 231, 0, 0, 0]); // mov eax, 231
        push(&[0xbf]);
        push(&exit_code.to_le_bytes());
        push(&[0x0f, 0x05]); // syscall
        build_elf(&code[..n])
    };

    let vmm_before = crate::vmm::stats();

    // 1. Run two independent preemptive ring-3 processes concurrently on CPU 0 & CPU 1.
    let mut elf_buf = build_tick_wait_elf(5, 11);
    let p0 = spawn_elf(&elf_buf, &[b"smp0"], &[], 0).expect("spawn cpu0");
    elf_buf = build_tick_wait_elf(5, 22);
    let p1 = spawn_elf(&elf_buf, &[b"smp1"], &[], 1).expect("spawn cpu1");
    let (r0, m0, _) = wait_with_info(p0, 120).expect("wait p0");
    let (r1, m1, _) = wait_with_info(p1, 120).expect("wait p1");
    assert_eq!(r0, 11);
    assert_eq!(r1, 22);
    assert_eq!(m0, 1);
    assert_eq!(m1, 2);

    // 2. Run full elf_probe.elf natively on AP1 (CPU 1) across timer ticks.
    let p_ap_full = spawn_elf(
        ELF_PROBE,
        &[b"elf_probe", b"luma-arg"],
        &[b"HOME=/", b"OS=Luma"],
        1,
    )
    .expect("spawn elf_probe on ap1");
    let (rc_ap, m_ap, out_ap) = wait_with_info(p_ap_full, 150).expect("wait elf_probe on ap1");
    assert_eq!(rc_ap, 42);
    assert_eq!(m_ap, 2);
    assert!(core::str::from_utf8(&out_ap)
        .unwrap_or("")
        .contains("ELF_PROBE_STDOUT"));

    // 3. Exercise work-stealing (READY_Q[0] > 1 -> stolen to CPU 1).
    elf_buf = build_tick_wait_elf(6, 10);
    let p_hold = spawn_elf(&elf_buf, &[b"hold"], &[], 0).expect("spawn hold");
    elf_buf = build_tick_wait_elf(3, 21);
    let p_sa = spawn_elf(&elf_buf, &[b"sa"], &[], -1).expect("spawn stealable a");
    elf_buf = build_tick_wait_elf(3, 22);
    let p_sb = spawn_elf(&elf_buf, &[b"sb"], &[], -1).expect("spawn stealable b");
    crate::smp::notify_cpu(1);
    let (rh, mh, _) = wait_with_info(p_hold, 150).expect("wait hold");
    let (ra, ma, _) = wait_with_info(p_sa, 150).expect("wait sa");
    let (rb, mb, _) = wait_with_info(p_sb, 150).expect("wait sb");
    assert_eq!((rh, ra, rb), (10, 21, 22));
    assert_eq!(mh, 1);
    assert_ne!((ma | mb) & 2, 0);

    assert_eq!(crate::vmm::stats(), vmm_before);
    log("SMP_RING3_OK\n");

    // 4. Deliberate ring-3 fault containment (#PF, #GP, #UD, #DE, timeout, ABI gating)
    // on both AP1 (CPU 1) and BSP (CPU 0), with 0 leaked VMM frames.
    let elf_pf = build_elf(&[0x8b, 0x04, 0x25, 0x00, 0x00, 0x00, 0x50]); // mov eax, [0x50000000]
    let elf_gp = build_elf(&[0xf4]); // hlt in ring 3 -> #GP
    let elf_ud = build_elf(&[0x0f, 0x0b]); // ud2 -> #UD
    let elf_de = build_elf(&[0x31, 0xc0, 0x31, 0xd2, 0xf7, 0xf0]); // div by 0 -> #DE
    let elf_to = build_elf(&[0xeb, 0xfe]); // jmp . -> timeout
    let elf_int80 = build_elf(&[
        0xb8, 0x01, 0x00, 0x00, 0x00, // mov eax, 1 (PE exit op)
        0x31, 0xff, // xor edi, edi
        0xcd, 0x80, // int 0x80 -> gated to -38 (ENOSYS)
        0x89, 0xc7, // mov edi, eax
        0xb8, 0xe7, 0x00, 0x00, 0x00, // mov eax, 231 (exit_group)
        0x0f, 0x05, // syscall
    ]);

    for cpu in [1i8, 0i8] {
        let pf = spawn_elf(&elf_pf, &[b"pf"], &[], cpu).unwrap();
        assert_eq!(wait(pf, 80), Ok(-4));
        let gp = spawn_elf(&elf_gp, &[b"gp"], &[], cpu).unwrap();
        assert_eq!(wait(gp, 80), Ok(-3));
        let ud = spawn_elf(&elf_ud, &[b"ud"], &[], cpu).unwrap();
        assert_eq!(wait(ud, 80), Ok(-2));
        let de = spawn_elf(&elf_de, &[b"de"], &[], cpu).unwrap();
        assert_eq!(wait(de, 80), Ok(-2));
        let to = spawn_elf_with_budget(&elf_to, &[b"to"], &[], cpu, 8).unwrap();
        assert_eq!(wait(to, 100), Ok(-5));
        let gated = spawn_elf(&elf_int80, &[b"gate"], &[], cpu).unwrap();
        assert_eq!(wait(gated, 80), Ok((-38isize & 0xff) as i32));
    }

    // Confirm AP1 remains healthy after fault storms.
    let elf_ok = build_elf(&[0xb8, 231, 0, 0, 0, 0xbf, 0, 0, 0, 0, 0x0f, 0x05]);
    let alive = spawn_elf(&elf_ok, &[b"alive"], &[], 1).unwrap();
    assert_eq!(wait(alive, 80), Ok(0));

    assert_eq!(crate::vmm::stats(), vmm_before);
    log("AP_FAULT_CONTAINED\n");
}
