//! Fixed-capacity, synchronous process runner. Only the bundled PE files
//! can be launched. Each gets its own page tables, image, stack and mailboxes.
extern crate alloc;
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
const GUI_APPS: &[u8] = include_bytes!("../out/gui_apps.exe");
#[derive(Clone, Copy)]
struct Process {
    root: usize,
    heap: usize,
    entry: usize,
    io: usize,
    surf_pts: [usize; 4],
    atlas_pt: usize,
}
static mut APPS: [Option<Process>; 4] = [None; 4];
pub const MAX_CPUS: usize = 2;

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
    pub _pad: [u32; 2],          // 56..64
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
            _pad: [0; 2],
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
    // calc, writer, and gui_apps consume directly mapped read-only argument bytes.
    if image == CALC || image == WRITER || image == GUI_APPS {
        map(pt, 256, io as u64 | 5 | NX);
    }
    map(pt, 257, (io + 4096) as u64 | 7 | NX);
    for i in 0..8 {
        map(pt, 504 + i, (io + 8192 + i * 4096) as u64 | 7 | NX)
    }
    let mut surf_pts = [0usize; 4];
    let mut atlas_pt = 0usize;
    if image == GUI_APPS {
        for (k, slot) in surf_pts.iter_mut().enumerate() {
            let p = pool.alloc(1)?;
            map(pd, 1 + k, p as u64 | 7);
            *slot = p;
        }
        let apt = pool.alloc(1)?;
        map(pd, 5, apt as u64 | 7);
        atlas_pt = apt;
    }
    Some(Process {
        heap: pool.alloc(crate::services::PAGES)?,
        root,
        entry: BASE + entry,
        io,
        surf_pts,
        atlas_pt,
    })
}
pub const BINARIES: [&[u8]; 2] = [CALC, WORDS];
pub const NAMES: [&str; 2] = ["calc", "wc"];
static mut ARENA: [usize; 4] = [0; 4];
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
    // Load built-in 11 GUI apps binary into isolated ring-3 slot 3.
    ARENA[3] = pool.alloc(144).unwrap();
    crate::elf::register_kernel_range(ARENA[3], 144 * 4096);
    let mut gui_pages = Pool::reserved(ARENA[3], 144);
    APPS[3] = load(&mut gui_pages, GUI_APPS);
    assert!(APPS[3].is_some());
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

const MAX_SURF_SLOTS: usize = 4;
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
    clock: u64,
    slots: [SurfaceSlot; MAX_SURF_SLOTS],
}

impl SurfacePool {
    const fn empty() -> Self {
        Self {
            base: 0,
            cap_pages: 0,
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
        for (idx, s) in self.slots.iter().enumerate() {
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
        for s in &self.slots {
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
        if let Some(existing) = self.slots.iter().position(|s| s.used && s.app_id == app_id) {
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

        let slot_idx = match self.slots.iter().position(|s| !s.used) {
            Some(idx) => idx,
            None => {
                if !self.evict_lru() {
                    return None;
                }
                self.slots.iter().position(|s| !s.used)?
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
    let cap = if ram_pages < 32768 {
        SMALL_SURF_PAGES
    } else {
        LARGE_SURF_PAGES
    };
    let base = pool.alloc(cap).expect("surface pool OOM");
    let sp = &mut *(&raw mut SURF_POOL);
    sp.base = base;
    sp.cap_pages = cap;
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
        for s in &mut (&mut *(&raw mut SURF_POOL)).slots {
            if s.used && s.app_id as usize == app_id {
                s.dirty = true;
            }
        }
    }
}

pub fn invalidate_all_gui() {
    unsafe {
        for s in &mut (&mut *(&raw mut SURF_POOL)).slots {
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
        let idx = sp
            .slots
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
    if slot_idx >= MAX_SURF_SLOTS {
        return None;
    }
    unsafe {
        let sp = &*(&raw const SURF_POOL);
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
}

pub fn run_gui(
    app_id: usize,
    snap: &mut crate::display_proto::GuiSnapshot,
) -> Result<GuiOutcome, u8> {
    use crate::display_proto::{decode, Msg, EVENT_PAINT};
    if app_id >= 11 {
        return Err(1);
    }
    let Some(p) = (unsafe { APPS[3] }) else {
        return Err(1);
    };
    unsafe {
        let sp = &mut *(&raw mut SURF_POOL);
        let mut slot_idx: Option<usize> = None;
        let (sw, sh) = clamp_gui_surface(snap.win_w, (snap.win_h - 48).max(1));
        if snap.event_kind == EVENT_PAINT {
            snap.surf_w = sw;
            snap.surf_h = sh;
            let Some(idx) = sp.alloc_slot(app_id as u8, sw, sh) else {
                return Err(1);
            };
            let s = sp.slots[idx];
            let phys_base = sp.base + s.start_page * 4096;
            let needed = (sw as usize * sh as usize * 4).div_ceil(4096);
            for k in 0..4 {
                core::ptr::write_bytes(p.surf_pts[k] as *mut u8, 0, 4096);
            }
            for page in 0..needed {
                let pt_idx = page / 512;
                let entry_idx = page % 512;
                map(
                    p.surf_pts[pt_idx],
                    entry_idx,
                    (phys_base + page * 4096) as u64 | 7 | NX,
                );
            }
            let (atlas_ptr, _) = crate::gfx::glyph_atlas(snap.scale_pct as usize);
            core::ptr::write_bytes(p.atlas_pt as *mut u8, 0, 4096);
            for page in 0..128 {
                map(
                    p.atlas_pt,
                    page,
                    (atlas_ptr as usize + page * 4096) as u64 | 5 | NX,
                );
            }
            slot_idx = Some(idx);
        } else {
            for k in 0..4 {
                core::ptr::write_bytes(p.surf_pts[k] as *mut u8, 0, 4096);
            }
            core::ptr::write_bytes(p.atlas_pt as *mut u8, 0, 4096);
        }

        let buf = core::slice::from_raw_parts_mut(p.io as *mut u8, 40960);
        buf.fill(0);
        let Ok((ch, app_handle)) = crate::services::begin_gui(
            3,
            p.root + 3 * 4096,
            p.io,
            p.heap,
            snap.as_bytes(),
        ) else {
            if let Some(idx) = slot_idx {
                sp.free_slot(idx);
            }
            for k in 0..4 {
                core::ptr::write_bytes(p.surf_pts[k] as *mut u8, 0, 4096);
            }
            core::ptr::write_bytes(p.atlas_pt as *mut u8, 0, 4096);
            return Err(1);
        };
        buf[0..4].copy_from_slice(&8u32.to_le_bytes());
        buf[4..8].copy_from_slice(&(app_handle as u32).to_le_bytes());
        buf[8..12].copy_from_slice(&(app_id as u32 + 1).to_le_bytes());

        GUI_HEALTH[app_id].runs = GUI_HEALTH[app_id].runs.saturating_add(1);
        let n = enter_gui_user(p.root, p.entry, BASE + 0x200000 - 40, 3);
        crate::services::finish(3);
        buf.fill(0);
        for k in 0..4 {
            core::ptr::write_bytes(p.surf_pts[k] as *mut u8, 0, 4096);
        }
        core::ptr::write_bytes(p.atlas_pt as *mut u8, 0, 4096);

        let code = n as isize;
        if code != 0 {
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
        };
        let mut saw_create = false;
        let mut saw_commit = false;
        let mut wire = [0u8; crate::ipc::MAX_MSG_BYTES];
        let mut proto_err = false;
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
                Ok(_) => {}
                Err(_) => {
                    proto_err = true;
                }
            }
        }
        crate::ipc::close_endpoint(ch, 0);

        if proto_err || (snap.event_kind == EVENT_PAINT && (!saw_create || !saw_commit)) {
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
    "jmp enter_ring3",
    ".global enter_gui_user",
    "enter_gui_user:",
    "mov eax,100",
    "jmp enter_ring3",
    ".global enter_elf_raw",
    "enter_elf_raw:",
    "mov eax,60",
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
    "and ebx,1",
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
    "mov rcx,rsp",
    "sub rsp,32",
    "call linux_syscall_entry",
    "add rsp,32",
    "cmp dword ptr gs:[20],0",
    "jne 1f",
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
    "1:",
    "mov dword ptr gs:[20],0",
    "jmp user_resume",
    ".global user_exit",
    "user_exit:",
    "test byte ptr [rsp+8],3",
    "jz fault",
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
    "cld",
    "mov dx,16",
    "mov ds,dx",
    "mov es,dx",
    "mov ss,dx",
    "mov r10,rax",
    "mov eax,1",
    "cpuid",
    "shr ebx,24",
    "and ebx,1",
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
    "mov rsp,[r11]",
    "mov qword ptr [r11],0",
    "mov dword ptr [r11+16],0",
    "mov dword ptr [r11+20],0",
    "mov qword ptr [r11+32],0",
    "mov qword ptr [r11+40],r11",
    "mov qword ptr [r11+48],0",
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
    "ret"
);

// Exercise fault termination with disposable mappings, with no extra code in release.
#[cfg(user_probe)]
pub unsafe fn probe() {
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

    // Exercise ring-3 gui_apps crash containment for both Writer UI (app_id=1) and Files (app_id=0).
    let mut snap: crate::display_proto::GuiSnapshot = core::mem::zeroed();
    snap.magic = crate::display_proto::DISP_MAGIC;
    snap.version = crate::display_proto::DISP_VERSION;
    snap.win_w = 800;
    snap.win_h = 500;
    snap.screen_w = 1920;
    snap.screen_h = 1080;
    snap.scale_pct = 100;
    snap.files[0].name_len = 4;
    snap.files[0].name[..4].copy_from_slice(b"test");
    snap.files[0].data_len = 2;
    snap.files[0].data[..2].copy_from_slice(b"hi");

    // 1) Writer UI (app_id=1): normal Paint -> FaultProbe (#PF, discards pending intent) -> Paint recovery.
    snap.app_id = 1;
    snap.event_kind = crate::display_proto::EVENT_PAINT;
    let ok_w = run_gui(1, &mut snap).expect("writer ui paint");
    assert!(ok_w.surface_slot.is_some());
    let (px_w, _, _) = surface_pixels(ok_w.surface_slot.unwrap()).unwrap();
    assert!(px_w[0] == 0xf7f9fe);

    let before_gw = gui_health(1).1;
    snap.event_kind = crate::display_proto::EVENT_FAULT_PROBE;
    assert_eq!(run_gui(1, &mut snap).err(), Some(4));
    assert!(gui_health(1).1 == before_gw + 1 && gui_health(1).2 == 4);

    snap.event_kind = crate::display_proto::EVENT_PAINT;
    let rec_w = run_gui(1, &mut snap).expect("writer ui recover");
    assert!(rec_w.surface_slot.is_some());
    log("WRITER_CRASH_SAFE\n");

    // 2) Files (app_id=0): normal Paint -> FaultProbe (#PF, discards pending intent) -> Paint recovery.
    snap.app_id = 0;
    snap.event_kind = crate::display_proto::EVENT_PAINT;
    let ok_f = run_gui(0, &mut snap).expect("files ui paint");
    assert!(ok_f.surface_slot.is_some());

    let before_gf = gui_health(0).1;
    snap.event_kind = crate::display_proto::EVENT_FAULT_PROBE;
    assert_eq!(run_gui(0, &mut snap).err(), Some(4));
    assert!(gui_health(0).1 == before_gf + 1 && gui_health(0).2 == 4);

    snap.event_kind = crate::display_proto::EVENT_PAINT;
    let rec_f = run_gui(0, &mut snap).expect("files ui recover");
    assert!(rec_f.surface_slot.is_some());
    log("GUI_CRASH_SAFE\n");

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
