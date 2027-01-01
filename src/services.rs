//! Luma ABI v1 with per-task invocation contexts, generation-checked handles,
//! access rights, close-on-exit and bounded IPC channel syscalls.
//! Only the boot CPU runs a userspace invocation; a single-caller guard
//! prevents nested entry until concurrent user dispatch is isolated.
use crate::{
    hal::ticks,
    ipc::{self, ERR_BAD_HANDLE, ERR_DENIED, ERR_INVALID, ERR_NO_MEM, MAX_MSG_BYTES},
};
use core::{
    arch::asm,
    sync::atomic::{AtomicUsize, Ordering::*},
};

pub const PAGES: usize = 16;
pub const MAX_TASKS: usize = 16;
pub const MAX_HANDLES: usize = 16;
pub const GUI_SNAP_MAX: usize = 32768;
pub const ERR_BUSY: isize = -16;
const START: usize = 0x1_0012_0000;
const NX: u64 = 1 << 63;

pub const RIGHT_READ: u32 = 1 << 0;
#[allow(dead_code)]
pub const RIGHT_WRITE: u32 = 1 << 1;
pub const RIGHT_STAT: u32 = 1 << 2;
pub const RIGHT_CLOSE: u32 = 1 << 3;
pub const RIGHT_IPC_SEND: u32 = 1 << 4;
pub const RIGHT_IPC_RECV: u32 = 1 << 5;
pub const RIGHT_TRANSFER: u32 = 1 << 6;
pub const RIGHT_IPC_DEFAULT: u32 =
    RIGHT_IPC_SEND | RIGHT_IPC_RECV | RIGHT_CLOSE | RIGHT_TRANSFER;

#[derive(Clone, Copy, PartialEq, Eq)]
enum HandleKind {
    Empty,
    Snapshot,
    Ipc { channel: u8, side: u8 },
}

#[derive(Clone, Copy)]
struct HandleEntry {
    kind: HandleKind,
    generation: u32,
    rights: u32,
    close_on_exit: bool,
}

impl HandleEntry {
    const fn empty() -> Self {
        Self {
            kind: HandleKind::Empty,
            generation: 1,
            rights: 0,
            close_on_exit: true,
        }
    }
}

pub struct TaskContext {
    pub active: bool,
    pub pt: usize,
    pub io: usize,
    pub heap: usize,
    pub len: usize,
    pub owned: u16,
    pub snap: [u8; 2048],
    pub use_snap: bool,
    pub use_gui_snap: bool,
    handles: [HandleEntry; MAX_HANDLES],
}

impl TaskContext {
    pub const fn empty() -> Self {
        Self {
            active: false,
            pt: 0,
            io: 0,
            heap: 0,
            len: 0,
            owned: 0,
            snap: [0; 2048],
            use_snap: false,
            use_gui_snap: false,
            handles: [HandleEntry::empty(); MAX_HANDLES],
        }
    }

    fn reset(&mut self, pt: usize, io: usize, heap: usize, len: usize) {
        self.active = true;
        self.pt = pt;
        self.io = io;
        self.heap = heap;
        self.len = len;
        self.owned = 0;
        self.use_snap = false;
        self.use_gui_snap = false;
        for h in &mut self.handles {
            h.kind = HandleKind::Empty;
            h.rights = 0;
            h.close_on_exit = true;
            h.generation = h.generation.wrapping_add(1).clamp(1, 0x7fff);
        }
        // Preserve descriptor 3 as the pre-opened read-only document snapshot.
        self.handles[3] = HandleEntry {
            kind: HandleKind::Snapshot,
            generation: 0,
            rights: RIGHT_READ | RIGHT_STAT | RIGHT_CLOSE,
            close_on_exit: true,
        };
    }

    fn pack_handle(slot: usize, generation: u32) -> usize {
        if slot == 3 && generation == 0 {
            3
        } else {
            ((generation as usize) << 8) | slot
        }
    }

    fn lookup_index(&self, handle: usize) -> Option<usize> {
        if handle == 3 {
            let entry = &self.handles[3];
            return (entry.kind == HandleKind::Snapshot && entry.generation == 0).then_some(3);
        }
        let slot = handle & 0xff;
        let gen = (handle >> 8) as u32;
        if slot >= MAX_HANDLES || slot == 3 || gen == 0 {
            return None;
        }
        let entry = &self.handles[slot];
        (entry.kind != HandleKind::Empty && entry.generation == gen).then_some(slot)
    }

    fn install_ipc(&mut self, channel: u8, side: u8, rights: u32) -> Result<usize, isize> {
        for slot in 4..MAX_HANDLES {
            if self.handles[slot].kind == HandleKind::Empty {
                let entry = &mut self.handles[slot];
                entry.kind = HandleKind::Ipc { channel, side };
                entry.rights = rights;
                entry.close_on_exit = true;
                if entry.generation == 0 || entry.generation > 0x7fff {
                    entry.generation = 1;
                }
                return Ok(Self::pack_handle(slot, entry.generation));
            }
        }
        Err(ERR_NO_MEM)
    }

    fn remove_slot(&mut self, slot: usize) -> HandleEntry {
        let old = self.handles[slot];
        self.handles[slot].kind = HandleKind::Empty;
        self.handles[slot].rights = 0;
        self.handles[slot].generation = self.handles[slot]
            .generation
            .wrapping_add(1)
            .clamp(1, 0x7fff);
        old
    }

    pub unsafe fn close_handle(&mut self, handle: usize) -> isize {
        let Some(slot) = self.lookup_index(handle) else {
            return ERR_BAD_HANDLE;
        };
        if self.handles[slot].rights & RIGHT_CLOSE == 0 {
            return ERR_DENIED;
        }
        let old = self.remove_slot(slot);
        if let HandleKind::Ipc { channel, side } = old.kind {
            ipc::close_endpoint(channel, side);
        }
        0
    }

    pub unsafe fn close_all_handles(&mut self) {
        for slot in 0..MAX_HANDLES {
            if self.handles[slot].close_on_exit && self.handles[slot].kind != HandleKind::Empty {
                let old = self.remove_slot(slot);
                if let HandleKind::Ipc { channel, side } = old.kind {
                    ipc::close_endpoint(channel, side);
                }
            }
        }
    }

    pub fn handle_rights(&self, handle: usize) -> isize {
        let Some(slot) = self.lookup_index(handle) else {
            return ERR_BAD_HANDLE;
        };
        self.handles[slot].rights as isize
    }

    pub fn handle_attenuate(&mut self, handle: usize, new_rights: u32) -> isize {
        let Some(slot) = self.lookup_index(handle) else {
            return ERR_BAD_HANDLE;
        };
        let current = self.handles[slot].rights;
        if new_rights & !current != 0 {
            return ERR_DENIED;
        }
        self.handles[slot].rights = new_rights;
        0
    }

    pub unsafe fn ipc_create(&mut self, rights_a: u32, rights_b: u32) -> isize {
        let ra = if rights_a == 0 { RIGHT_IPC_DEFAULT } else { rights_a & RIGHT_IPC_DEFAULT };
        let rb = if rights_b == 0 { RIGHT_IPC_DEFAULT } else { rights_b & RIGHT_IPC_DEFAULT };
        let Ok(ch) = ipc::create() else {
            return ERR_NO_MEM;
        };
        let Ok(ha) = self.install_ipc(ch, 0, ra) else {
            ipc::close_endpoint(ch, 0);
            ipc::close_endpoint(ch, 1);
            return ERR_NO_MEM;
        };
        let Ok(hb) = self.install_ipc(ch, 1, rb) else {
            let _ = self.close_handle(ha);
            ipc::close_endpoint(ch, 1);
            return ERR_NO_MEM;
        };
        ((hb << 24) | ha) as isize
    }

    #[cfg(user_probe)]
    pub unsafe fn ipc_create_pair(&mut self, other: &mut Self) -> Result<(usize, usize), isize> {
        let ch = ipc::create()?;
        let Ok(ha) = self.install_ipc(ch, 0, RIGHT_IPC_DEFAULT) else {
            ipc::close_endpoint(ch, 0);
            ipc::close_endpoint(ch, 1);
            return Err(ERR_NO_MEM);
        };
        let Ok(hb) = other.install_ipc(ch, 1, RIGHT_IPC_DEFAULT) else {
            let _ = self.close_handle(ha);
            ipc::close_endpoint(ch, 1);
            return Err(ERR_NO_MEM);
        };
        Ok((ha, hb))
    }

    pub unsafe fn ipc_send_local(
        &mut self,
        handle: usize,
        payload: &[u8],
        xfer_handle: usize,
    ) -> Result<usize, isize> {
        let Some(slot) = self.lookup_index(handle) else {
            return Err(ERR_BAD_HANDLE);
        };
        let entry = self.handles[slot];
        if entry.rights & RIGHT_IPC_SEND == 0 {
            return Err(ERR_DENIED);
        }
        let HandleKind::Ipc { channel, side } = entry.kind else {
            return Err(ERR_BAD_HANDLE);
        };
        let mut xfer_info = None;
        let mut xfer_slot = None;
        if xfer_handle != 0 {
            if xfer_handle == handle {
                return Err(ERR_INVALID);
            }
            let Some(xs) = self.lookup_index(xfer_handle) else {
                return Err(ERR_BAD_HANDLE);
            };
            let xe = self.handles[xs];
            if xe.rights & RIGHT_TRANSFER == 0 {
                return Err(ERR_DENIED);
            }
            let HandleKind::Ipc {
                channel: xc,
                side: xside,
            } = xe.kind
            else {
                return Err(ERR_BAD_HANDLE);
            };
            xfer_info = Some(ipc::Transferred {
                channel: xc,
                side: xside,
                rights: xe.rights,
            });
            xfer_slot = Some(xs);
        }
        let sent = ipc::send(channel, side, payload, xfer_info)?;
        // Move semantics: remove sender's handle only after send succeeds.
        if let Some(xs) = xfer_slot {
            self.remove_slot(xs);
        }
        Ok(sent)
    }

    pub unsafe fn ipc_recv_local(
        &mut self,
        handle: usize,
        out: &mut [u8],
        timeout_ticks: usize,
    ) -> Result<(usize, Option<usize>), isize> {
        let Some(slot) = self.lookup_index(handle) else {
            return Err(ERR_BAD_HANDLE);
        };
        let entry = self.handles[slot];
        if entry.rights & RIGHT_IPC_RECV == 0 {
            return Err(ERR_DENIED);
        }
        let HandleKind::Ipc { channel, side } = entry.kind else {
            return Err(ERR_BAD_HANDLE);
        };
        let (n, xfer) = ipc::recv(channel, side, out, timeout_ticks)?;
        let installed = match xfer {
            Some(item) => match self.install_ipc(item.channel, item.side, item.rights) {
                Ok(h) => Some(h),
                Err(_) => {
                    ipc::close_endpoint(item.channel, item.side);
                    None
                }
            },
            None => None,
        };
        Ok((n, installed))
    }

    pub unsafe fn ipc_cancel_local(&mut self, handle: usize) -> isize {
        let Some(slot) = self.lookup_index(handle) else {
            return ERR_BAD_HANDLE;
        };
        let HandleKind::Ipc { channel, side } = self.handles[slot].kind else {
            return ERR_BAD_HANDLE;
        };
        match ipc::cancel(channel, side) {
            Ok(()) => 0,
            Err(e) => e,
        }
    }

    #[allow(dead_code)]
    pub unsafe fn ipc_poll_local(&self, handle: usize) -> Result<(bool, bool, bool), isize> {
        let Some(slot) = self.lookup_index(handle) else {
            return Err(ERR_BAD_HANDLE);
        };
        let HandleKind::Ipc { channel, side } = self.handles[slot].kind else {
            return Err(ERR_BAD_HANDLE);
        };
        Ok(ipc::poll_state(channel, side))
    }

    #[allow(dead_code)]
    pub fn ipc_endpoint(&self, handle: usize) -> Option<(u8, u8)> {
        let slot = self.lookup_index(handle)?;
        match self.handles[slot].kind {
            HandleKind::Ipc { channel, side } => Some((channel, side)),
            _ => None,
        }
    }

    unsafe fn mapping(&mut self, op: usize, addr: usize, n: usize, mode: usize) -> isize {
        if !(1..=PAGES).contains(&n) || mode > 2 {
            return ERR_INVALID;
        }
        let mask = ((1u32 << n) - 1) as u16;
        let index = if op == 6 {
            let Some(i) = (0..=PAGES - n).find(|i| self.owned & (mask << i) == 0) else {
                return ERR_NO_MEM;
            };
            self.owned |= mask << i;
            i
        } else {
            if addr < START || addr % 4096 != 0 {
                return ERR_INVALID;
            }
            let i = (addr - START) / 4096;
            if i > PAGES - n || self.owned & (mask << i) != mask << i {
                return ERR_INVALID;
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

static mut TASKS: [TaskContext; MAX_TASKS] = [const { TaskContext::empty() }; MAX_TASKS];
static mut GUI_SNAP: [u8; GUI_SNAP_MAX] = [0; GUI_SNAP_MAX];
static CPU_TASK: [AtomicUsize; crate::process::MAX_CPUS] =
    [const { AtomicUsize::new(usize::MAX) }; crate::process::MAX_CPUS];

#[inline]
fn current_cpu() -> usize {
    ((core::arch::x86_64::__cpuid(1).ebx >> 24) & 1) as usize
}

pub fn acquire_slot(slot: usize) -> Result<(), isize> {
    if slot >= MAX_TASKS {
        return Err(ERR_INVALID);
    }
    let cpu = current_cpu();
    CPU_TASK[cpu]
        .compare_exchange(usize::MAX, slot, AcqRel, Acquire)
        .map(|_| ())
        .map_err(|_| ERR_BUSY)
}

pub fn release_slot(slot: usize) {
    let cpu = current_cpu();
    let _ = CPU_TASK[cpu].compare_exchange(slot, usize::MAX, Release, Relaxed);
}

pub unsafe fn begin(slot: usize, pt: usize, io: usize, heap: usize, len: usize) -> Result<(), isize> {
    acquire_slot(slot)?;
    (&mut *(&raw mut TASKS))[slot].reset(pt, io, heap, len);
    Ok(())
}

pub unsafe fn begin_writer(
    slot: usize,
    pt: usize,
    io: usize,
    heap: usize,
    doc: &[u8],
) -> Result<(), isize> {
    acquire_slot(slot)?;
    let c = &mut (&mut *(&raw mut TASKS))[slot];
    let n = doc.len().min(2048);
    c.reset(pt, io, heap, n);
    c.snap[..n].copy_from_slice(&doc[..n]);
    c.use_snap = true;
    Ok(())
}

pub unsafe fn begin_gui(
    slot: usize,
    pt: usize,
    io: usize,
    heap: usize,
    snap: &[u8],
) -> Result<(u8, usize), isize> {
    if snap.len() > GUI_SNAP_MAX {
        return Err(ERR_INVALID);
    }
    acquire_slot(slot)?;
    let ch = match ipc::create() {
        Ok(ch) => ch,
        Err(e) => {
            release_slot(slot);
            return Err(e);
        }
    };
    let c = &mut (&mut *(&raw mut TASKS))[slot];
    c.reset(pt, io, heap, snap.len());
    let dst = &mut *(&raw mut GUI_SNAP);
    if !snap.is_empty() {
        dst[..snap.len()].copy_from_slice(snap);
    }
    c.use_gui_snap = true;
    let Ok(app_handle) = c.install_ipc(ch, 1, RIGHT_IPC_DEFAULT) else {
        ipc::close_endpoint(ch, 0);
        ipc::close_endpoint(ch, 1);
        dst[..snap.len()].fill(0);
        c.use_gui_snap = false;
        c.active = false;
        release_slot(slot);
        return Err(ERR_NO_MEM);
    };
    Ok((ch, app_handle))
}

pub unsafe fn finish(slot: usize) {
    let c = &mut (&mut *(&raw mut TASKS))[slot];
    if c.active {
        c.close_all_handles();
        for i in 0..PAGES {
            if c.owned & (1 << i) != 0 {
                ((c.pt as *mut u64).add(288 + i)).write(0);
                core::ptr::write_bytes((c.heap + i * 4096) as *mut u8, 0, 4096);
            }
        }
        if c.use_gui_snap {
            let n = c.len.min(GUI_SNAP_MAX);
            (&mut *(&raw mut GUI_SNAP))[..n].fill(0);
            c.use_gui_snap = false;
        }
        c.owned = 0;
        c.active = false;
    }
    release_slot(slot);
}

#[no_mangle]
unsafe extern "C" fn dispatch_service(op: usize, a: usize, b: usize, d: usize) -> isize {
    let slot = CPU_TASK[current_cpu()].load(Acquire);
    if slot >= MAX_TASKS {
        return -1;
    }
    let c = &mut (&mut *(&raw mut TASKS))[slot];
    if !c.active {
        return -1;
    }
    match op {
        2 => 1,
        3 => ticks() as isize,
        4 => {
            let Some(h) = c.lookup_index(a) else {
                return ERR_BAD_HANDLE;
            };
            if c.handles[h].rights & RIGHT_READ == 0 {
                return ERR_DENIED;
            }
            if c.handles[h].kind != HandleKind::Snapshot {
                return ERR_BAD_HANDLE;
            }
            if d > 4096 {
                return ERR_INVALID;
            }
            let n = c.len.saturating_sub(b).min(d);
            if n != 0 {
                let src = if c.use_gui_snap {
                    (&*(&raw const GUI_SNAP))[b..].as_ptr()
                } else if c.use_snap {
                    c.snap[b..].as_ptr()
                } else {
                    (c.io + 4 + b) as *const u8
                };
                core::ptr::copy_nonoverlapping(src, (c.io + 4096) as *mut u8, n);
            }
            n as isize
        }
        5 => c.close_handle(a),
        6..=8 => c.mapping(op, a, b, d),
        9 => {
            let Some(h) = c.lookup_index(a) else {
                return ERR_BAD_HANDLE;
            };
            if c.handles[h].rights & RIGHT_STAT == 0 {
                return ERR_DENIED;
            }
            if c.handles[h].kind != HandleKind::Snapshot {
                return ERR_BAD_HANDLE;
            }
            c.len as isize
        }
        10 => c.ipc_create(a as u32, b as u32),
        11 => {
            if b > MAX_MSG_BYTES {
                return ERR_INVALID;
            }
            let payload = core::slice::from_raw_parts((c.io + 4096) as *const u8, b);
            match c.ipc_send_local(a, payload, d) {
                Ok(n) => n as isize,
                Err(e) => e,
            }
        }
        12 => {
            let max = b.min(MAX_MSG_BYTES);
            let out = core::slice::from_raw_parts_mut((c.io + 4096) as *mut u8, max);
            match c.ipc_recv_local(a, out, d) {
                Ok((n, xfer)) => match xfer {
                    Some(h) => ((h << 16) | n) as isize,
                    None => n as isize,
                },
                Err(e) => e,
            }
        }
        13 => c.ipc_cancel_local(a),
        14 => c.handle_rights(a),
        15 => c.handle_attenuate(a, b as u32),
        _ => -38,
    }
}
