//! Bounded kernel IPC channel pool.
//! Channels are fixed-capacity, single-threaded inside the kernel syscall path,
//! with FIFO backpressure, handle-transfer move semantics, cancellation and
//! peer-close reporting. No heap allocation is used.
use core::sync::atomic::{AtomicBool, Ordering::*};

pub const MAX_CHANNELS: usize = 16;
pub const QUEUE_CAP: usize = 8;
pub const MAX_MSG_BYTES: usize = 128;
pub const MAX_WAIT_TICKS: usize = 50;

static LOCK: AtomicBool = AtomicBool::new(false);

fn lock() {
    while LOCK
        .compare_exchange_weak(false, true, Acquire, Relaxed)
        .is_err()
    {
        core::hint::spin_loop();
    }
}

fn unlock() {
    LOCK.store(false, Release);
}

pub const ERR_BAD_HANDLE: isize = -9;
pub const ERR_AGAIN: isize = -11;
pub const ERR_NO_MEM: isize = -12;
pub const ERR_DENIED: isize = -13;
pub const ERR_INVALID: isize = -22;
pub const ERR_PIPE: isize = -32;
pub const ERR_TIMEOUT: isize = -110;
pub const ERR_CANCELED: isize = -125;

#[derive(Clone, Copy)]
pub struct Transferred {
    pub channel: u8,
    pub side: u8,
    pub rights: u32,
}

#[derive(Clone, Copy)]
struct Message {
    len: u16,
    xfer: Option<Transferred>,
    data: [u8; MAX_MSG_BYTES],
}

impl Message {
    const fn empty() -> Self {
        Self {
            len: 0,
            xfer: None,
            data: [0; MAX_MSG_BYTES],
        }
    }
}

#[derive(Clone, Copy)]
struct Endpoint {
    open: bool,
    cancelled: bool,
    waiting: bool,
    head: u8,
    count: u8,
    waiters: [usize; 4],
    queue: [Message; QUEUE_CAP],
}

impl Endpoint {
    const fn empty() -> Self {
        Self {
            open: false,
            cancelled: false,
            waiting: false,
            head: 0,
            count: 0,
            waiters: [0; 4],
            queue: [Message::empty(); QUEUE_CAP],
        }
    }

    fn add_waiter(&mut self, tid: usize) {
        if tid == 0 {
            return;
        }
        if self.waiters.contains(&tid) {
            return;
        }
        if let Some(slot) = self.waiters.iter_mut().find(|w| **w == 0) {
            *slot = tid;
        }
    }

    fn remove_waiter(&mut self, tid: usize) {
        for w in &mut self.waiters {
            if *w == tid {
                *w = 0;
            }
        }
    }

    fn take_waiters(&mut self) -> [usize; 4] {
        let out = self.waiters;
        self.waiters = [0; 4];
        out
    }
}

fn wake_list(list: &[usize]) {
    for &tid in list {
        if tid != 0 {
            crate::sched::wake_task(tid);
        }
    }
}

struct Channel {
    used: bool,
    ends: [Endpoint; 2],
}

impl Channel {
    const fn empty() -> Self {
        Self {
            used: false,
            ends: [Endpoint::empty(); 2],
        }
    }
}

static mut CHANNELS: [Channel; MAX_CHANNELS] = [const { Channel::empty() }; MAX_CHANNELS];

pub unsafe fn create() -> Result<u8, isize> {
    lock();
    for (i, ch) in (&mut *(&raw mut CHANNELS)).iter_mut().enumerate() {
        if !ch.used {
            ch.used = true;
            for end in &mut ch.ends {
                *end = Endpoint::empty();
                end.open = true;
            }
            unlock();
            return Ok(i as u8);
        }
    }
    unlock();
    Err(ERR_NO_MEM)
}

pub unsafe fn close_endpoint(channel: u8, side: u8) {
    let idx = channel as usize;
    let s = side as usize;
    if idx >= MAX_CHANNELS || s > 1 {
        return;
    }
    lock();
    let ch = &mut (&mut *(&raw mut CHANNELS))[idx];
    if !ch.used || !ch.ends[s].open {
        unlock();
        return;
    }
    ch.ends[s].open = false;
    ch.ends[s].cancelled = true;
    ch.ends[s].waiting = false;
    ch.ends[1 - s].waiting = false;
    let w_self = ch.ends[s].take_waiters();
    let w_peer = ch.ends[1 - s].take_waiters();
    // Drain any queued messages and close any transferred endpoints inside them.
    let pending = ch.ends[s].count as usize;
    let head = ch.ends[s].head as usize;
    ch.ends[s].count = 0;
    ch.ends[s].head = 0;
    let mut deferred = [None::<Transferred>; QUEUE_CAP];
    for i in 0..pending {
        let slot = (head + i) % QUEUE_CAP;
        deferred[i] = ch.ends[s].queue[slot].xfer.take();
        ch.ends[s].queue[slot].len = 0;
        ch.ends[s].queue[slot].data.fill(0);
    }
    let other_open = ch.ends[1 - s].open;
    if !other_open {
        ch.used = false;
    }
    unlock();
    wake_list(&w_self);
    wake_list(&w_peer);
    for item in deferred.into_iter().flatten() {
        close_endpoint(item.channel, item.side);
    }
}

pub unsafe fn send(
    channel: u8,
    side: u8,
    payload: &[u8],
    xfer: Option<Transferred>,
) -> Result<usize, isize> {
    if payload.len() > MAX_MSG_BYTES {
        return Err(ERR_INVALID);
    }
    let idx = channel as usize;
    let s = side as usize;
    if idx >= MAX_CHANNELS || s > 1 {
        return Err(ERR_BAD_HANDLE);
    }
    lock();
    let ch = &mut (&mut *(&raw mut CHANNELS))[idx];
    if !ch.used || !ch.ends[s].open {
        unlock();
        return Err(ERR_BAD_HANDLE);
    }
    let peer = &mut ch.ends[1 - s];
    if !peer.open {
        unlock();
        return Err(ERR_PIPE);
    }
    if peer.count as usize >= QUEUE_CAP {
        unlock();
        return Err(ERR_AGAIN);
    }
    let tail = (peer.head as usize + peer.count as usize) % QUEUE_CAP;
    let msg = &mut peer.queue[tail];
    msg.len = payload.len() as u16;
    msg.xfer = xfer;
    if !payload.is_empty() {
        msg.data[..payload.len()].copy_from_slice(payload);
    }
    peer.count += 1;
    peer.waiting = false;
    let waiters = peer.take_waiters();
    unlock();
    wake_list(&waiters);
    Ok(payload.len())
}

pub unsafe fn recv(
    channel: u8,
    side: u8,
    out: &mut [u8],
    timeout_ticks: usize,
) -> Result<(usize, Option<Transferred>), isize> {
    let idx = channel as usize;
    let s = side as usize;
    if idx >= MAX_CHANNELS || s > 1 {
        return Err(ERR_BAD_HANDLE);
    }
    let start = crate::hal::ticks();
    let deadline = start.saturating_add(timeout_ticks.min(MAX_WAIT_TICKS) as u64);
    let mut saved_flags: usize;
    core::arch::asm!("pushfq; pop {}", out(reg) saved_flags);
    let restore_flags = |flags: usize| {
        if flags & 0x200 != 0 {
            core::arch::asm!("sti");
        } else {
            core::arch::asm!("cli");
        }
    };
    let my_tid = crate::sched::current_id();
    let can_block = my_tid >= 2 && timeout_ticks > 0;
    loop {
        if can_block {
            crate::sched::prepare_block();
        }
        core::arch::asm!("cli");
        lock();
        let ch = &mut (&mut *(&raw mut CHANNELS))[idx];
        if !ch.used || !ch.ends[s].open {
            unlock();
            restore_flags(saved_flags);
            return Err(ERR_BAD_HANDLE);
        }
        let peer_open = ch.ends[1 - s].open;
        let me = &mut ch.ends[s];
        if me.count > 0 {
            me.waiting = false;
            me.remove_waiter(my_tid);
            let head = me.head as usize;
            let msg = &mut me.queue[head];
            let n = (msg.len as usize).min(out.len());
            if n > 0 {
                out[..n].copy_from_slice(&msg.data[..n]);
            }
            let xfer = msg.xfer.take();
            msg.len = 0;
            msg.data.fill(0);
            me.head = ((head + 1) % QUEUE_CAP) as u8;
            me.count -= 1;
            unlock();
            restore_flags(saved_flags);
            return Ok((n, xfer));
        }
        if me.cancelled {
            me.waiting = false;
            me.cancelled = false;
            me.remove_waiter(my_tid);
            unlock();
            restore_flags(saved_flags);
            return Err(ERR_CANCELED);
        }
        if !peer_open {
            me.waiting = false;
            me.remove_waiter(my_tid);
            unlock();
            restore_flags(saved_flags);
            return Err(ERR_PIPE);
        }
        if timeout_ticks == 0 {
            unlock();
            restore_flags(saved_flags);
            return Err(ERR_AGAIN);
        }
        if crate::hal::ticks() >= deadline {
            me.waiting = false;
            me.remove_waiter(my_tid);
            unlock();
            restore_flags(saved_flags);
            return Err(ERR_TIMEOUT);
        }
        me.waiting = true;
        if can_block {
            me.add_waiter(my_tid);
            unlock();
            restore_flags(saved_flags);
            let _ = crate::sched::commit_block(Some(deadline));
        } else {
            unlock();
            // Interruptible bounded wait: sleep until next PIT tick or wakeup.
            crate::hal::idle();
        }
    }
}

pub unsafe fn cancel(channel: u8, side: u8) -> Result<(), isize> {
    let idx = channel as usize;
    let s = side as usize;
    if idx >= MAX_CHANNELS || s > 1 {
        return Err(ERR_BAD_HANDLE);
    }
    lock();
    let ch = &mut (&mut *(&raw mut CHANNELS))[idx];
    if !ch.used || !ch.ends[s].open {
        unlock();
        return Err(ERR_BAD_HANDLE);
    }
    ch.ends[s].cancelled = true;
    ch.ends[s].waiting = false;
    let waiters = ch.ends[s].take_waiters();
    unlock();
    wake_list(&waiters);
    Ok(())
}

#[allow(dead_code)]
pub unsafe fn register_waiter(channel: u8, side: u8, tid: usize) {
    let idx = channel as usize;
    let s = side as usize;
    if idx >= MAX_CHANNELS || s > 1 {
        return;
    }
    let mut saved_flags: usize;
    core::arch::asm!("pushfq; pop {}", out(reg) saved_flags);
    core::arch::asm!("cli");
    lock();
    let ch = &mut (&mut *(&raw mut CHANNELS))[idx];
    if ch.used && ch.ends[s].open {
        ch.ends[s].add_waiter(tid);
    }
    unlock();
    if saved_flags & 0x200 != 0 {
        core::arch::asm!("sti");
    }
}

#[allow(dead_code)]
pub unsafe fn unregister_waiter(channel: u8, side: u8, tid: usize) {
    let idx = channel as usize;
    let s = side as usize;
    if idx >= MAX_CHANNELS || s > 1 {
        return;
    }
    let mut saved_flags: usize;
    core::arch::asm!("pushfq; pop {}", out(reg) saved_flags);
    core::arch::asm!("cli");
    lock();
    let ch = &mut (&mut *(&raw mut CHANNELS))[idx];
    if ch.used {
        ch.ends[s].remove_waiter(tid);
    }
    unlock();
    if saved_flags & 0x200 != 0 {
        core::arch::asm!("sti");
    }
}

#[allow(dead_code)]
pub unsafe fn poll_state(channel: u8, side: u8) -> (bool, bool, bool) {
    let idx = channel as usize;
    let s = side as usize;
    if idx >= MAX_CHANNELS || s > 1 {
        return (false, false, false);
    }
    let mut saved_flags: usize;
    core::arch::asm!("pushfq; pop {}", out(reg) saved_flags);
    core::arch::asm!("cli");
    lock();
    let ch = &*(&raw const CHANNELS);
    let res = if !ch[idx].used || !ch[idx].ends[s].open {
        (false, false, false)
    } else {
        let has_msg = ch[idx].ends[s].count > 0 || ch[idx].ends[s].cancelled;
        let peer_open = ch[idx].ends[1 - s].open;
        let can_send = peer_open && (ch[idx].ends[1 - s].count as usize) < QUEUE_CAP;
        (has_msg, can_send, peer_open)
    };
    unlock();
    if saved_flags & 0x200 != 0 {
        core::arch::asm!("sti");
    }
    res
}

#[cfg(user_probe)]
pub unsafe fn tests() {
    use crate::{hal::log, services};
    // Verify two independent task contexts, handle generation, rights,
    // backpressure, transfer move semantics, cancellation, peer-close,
    // bounded wait and fault cleanup.
    let mut a = services::TaskContext::empty();
    let mut b = services::TaskContext::empty();
    let (ha, hb) = a.ipc_create_pair(&mut b).unwrap();
    assert!(a.handle_rights(ha) == services::RIGHT_IPC_DEFAULT as isize);
    assert!(b.handle_rights(hb) == services::RIGHT_IPC_DEFAULT as isize);

    // Rights attenuation cannot escalate.
    assert!(a.handle_attenuate(ha, services::RIGHT_IPC_SEND | services::RIGHT_CLOSE) == 0);
    assert!(a.handle_attenuate(ha, services::RIGHT_IPC_DEFAULT) == ERR_DENIED);
    // Sending works, receiving from send-only handle is denied.
    let mut buf = [0u8; 16];
    assert!(a.ipc_recv_local(ha, &mut buf, 0) == Err(ERR_DENIED));
    // Fill peer queue to capacity and verify backpressure.
    for i in 0..QUEUE_CAP {
        assert!(a.ipc_send_local(ha, &[i as u8], 0) == Ok(1));
    }
    assert!(a.ipc_send_local(ha, &[99], 0) == Err(ERR_AGAIN));
    // Receive drains FIFO order.
    for i in 0..QUEUE_CAP {
        assert!(b.ipc_recv_local(hb, &mut buf, 0) == Ok((1, None)));
        assert!(buf[0] == i as u8);
    }
    // Empty queue: non-blocking returns EAGAIN, bounded wait actually sleeps and returns ETIMEDOUT.
    assert!(b.ipc_recv_local(hb, &mut buf, 0) == Err(ERR_AGAIN));
    let before = crate::hal::ticks();
    assert!(b.ipc_recv_local(hb, &mut buf, 2) == Err(ERR_TIMEOUT));
    assert!(crate::hal::ticks().saturating_sub(before) >= 2);

    // Cancel returns ECANCELED once.
    assert!(b.ipc_cancel_local(hb) == 0);
    assert!(b.ipc_recv_local(hb, &mut buf, 0) == Err(ERR_CANCELED));
    assert!(b.ipc_recv_local(hb, &mut buf, 0) == Err(ERR_AGAIN));

    // Handle transfer move semantics: create another channel and transfer it.
    let (h2a, h2b) = a.ipc_create_pair(&mut b).unwrap();
    let (h3a, h3b) = a.ipc_create_pair(&mut b).unwrap();
    // Sending a non-zero xfer handle with a handle lacking RIGHT_TRANSFER fails.
    assert!(a.handle_attenuate(h2a, services::RIGHT_IPC_SEND | services::RIGHT_CLOSE) == 0);
    assert!(a.ipc_send_local(h3a, b"no", h2a) == Err(ERR_DENIED));
    // Sending h2b on hb transfers it into ha's queue (cleaned up on close_all_handles).
    assert!(b.ipc_send_local(hb, b"mv", h2b) == Ok(2));
    assert!(b.handle_rights(h2b) == ERR_BAD_HANDLE);
    assert!(a.ipc_recv_local(ha, &mut buf, 0) == Err(ERR_DENIED)); // ha has no recv right
    // Test transfer between h3b -> h3a (both have full default rights).
    let (h4a, h4b) = a.ipc_create_pair(&mut b).unwrap();
    assert!(b.ipc_send_local(h3b, b"x", h4b) == Ok(1));
    assert!(b.handle_rights(h4b) == ERR_BAD_HANDLE);
    let Ok((n, Some(moved))) = a.ipc_recv_local(h3a, &mut buf, 0) else {
        panic!("expected transferred handle");
    };
    assert!(n == 1 && buf[0] == b'x');
    assert!(a.ipc_send_local(moved, b"ok", 0) == Ok(2));
    assert!(a.ipc_recv_local(h4a, &mut buf, 0) == Ok((2, None)) && &buf[..2] == b"ok");

    // Fault/exit cleanup closes all handles in b and notifies a with EPIPE.
    b.close_all_handles();
    assert!(a.ipc_send_local(h3a, b"z", 0) == Err(ERR_PIPE));
    assert!(a.ipc_recv_local(h3a, &mut buf, 0) == Err(ERR_PIPE));
    a.close_all_handles();

    // Ensure channel pool is completely released.
    for ch in (&*(&raw const CHANNELS)).iter() {
        assert!(!ch.used);
    }

    // Re-entry guard rejects nested caller while a slot is active.
    assert!(services::acquire_slot(0).is_ok());
    assert!(services::acquire_slot(1) == Err(services::ERR_BUSY));
    services::release_slot(0);
    log("IPC_OK\n");
}
