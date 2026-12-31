//! Native SDK for returning Luma calls. Only the exit primitive is divergent.
#![allow(dead_code)]
use core::arch::asm;

pub const RIGHT_READ: u32 = 1 << 0;
pub const RIGHT_WRITE: u32 = 1 << 1;
pub const RIGHT_STAT: u32 = 1 << 2;
pub const RIGHT_CLOSE: u32 = 1 << 3;
pub const RIGHT_IPC_SEND: u32 = 1 << 4;
pub const RIGHT_IPC_RECV: u32 = 1 << 5;
pub const RIGHT_TRANSFER: u32 = 1 << 6;
pub const RIGHT_IPC_DEFAULT: u32 =
    RIGHT_IPC_SEND | RIGHT_IPC_RECV | RIGHT_CLOSE | RIGHT_TRANSFER;
pub const MAX_MSG_BYTES: usize = 128;

pub unsafe fn call(op: usize, a: usize, b: usize, c: usize) -> isize {
    let value: isize;
    asm!("int 128", inlateout("rax") op => value, in("rdx") a, in("r8") b, in("r9") c);
    value
}

pub fn version() -> isize {
    unsafe { call(2, 0, 0, 0) }
}

pub fn ticks() -> isize {
    unsafe { call(3, 0, 0, 0) }
}

pub fn read_at(offset: usize, buf: &mut [u8]) -> Result<usize, isize> {
    let n = unsafe { call(4, 3, offset, buf.len().min(4096)) };
    if n < 0 {
        return Err(n);
    }
    let n = n as usize;
    if n > buf.len() {
        return Err(-22);
    }
    unsafe { core::ptr::copy_nonoverlapping(0x100101000usize as *const u8, buf.as_mut_ptr(), n) }
    Ok(n)
}

pub fn close() -> isize {
    close_handle(3)
}

pub fn close_handle(handle: usize) -> isize {
    unsafe { call(5, handle, 0, 0) }
}

pub fn size() -> isize {
    unsafe { call(9, 3, 0, 0) }
}

pub fn ipc_create(rights_a: u32, rights_b: u32) -> Result<(usize, usize), isize> {
    let packed = unsafe { call(10, rights_a as usize, rights_b as usize, 0) };
    if packed < 0 {
        return Err(packed);
    }
    let raw = packed as usize;
    Ok((raw & 0xff_ffff, (raw >> 24) & 0xff_ffff))
}

pub fn ipc_send(handle: usize, payload: &[u8], xfer_handle: usize) -> Result<usize, isize> {
    if payload.len() > MAX_MSG_BYTES {
        return Err(-22);
    }
    unsafe {
        if !payload.is_empty() {
            core::ptr::copy_nonoverlapping(
                payload.as_ptr(),
                0x100101000usize as *mut u8,
                payload.len(),
            );
        }
        let n = call(11, handle, payload.len(), xfer_handle);
        if n < 0 {
            Err(n)
        } else {
            Ok(n as usize)
        }
    }
}

pub fn ipc_recv(
    handle: usize,
    buf: &mut [u8],
    timeout_ticks: usize,
) -> Result<(usize, Option<usize>), isize> {
    let max = buf.len().min(MAX_MSG_BYTES);
    let packed = unsafe { call(12, handle, max, timeout_ticks) };
    if packed < 0 {
        return Err(packed);
    }
    let raw = packed as usize;
    let n = raw & 0xffff;
    let xfer = raw >> 16;
    if n > buf.len() {
        return Err(-22);
    }
    if n > 0 {
        unsafe {
            core::ptr::copy_nonoverlapping(0x100101000usize as *const u8, buf.as_mut_ptr(), n);
        }
    }
    Ok((n, if xfer == 0 { None } else { Some(xfer) }))
}

pub fn ipc_cancel(handle: usize) -> isize {
    unsafe { call(13, handle, 0, 0) }
}

pub fn handle_rights(handle: usize) -> isize {
    unsafe { call(14, handle, 0, 0) }
}

pub fn handle_attenuate(handle: usize, new_rights: u32) -> isize {
    unsafe { call(15, handle, new_rights as usize, 0) }
}
