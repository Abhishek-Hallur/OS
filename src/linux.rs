//! Linux x86-64 ABI syscall layer, 4-level page-table `access_ok` user-pointer
//! validation, page-by-page `read_user_cstr`, and ~46 `musl`-targeted syscalls
//! for isolated static ELF64 ring-3 processes.
#![allow(dead_code)]
extern crate alloc;

use crate::elf::{ElfProcess, USER_MAX_VA, USER_MIN_VA};
use alloc::vec::Vec;
use core::arch::asm;
use core::sync::atomic::{AtomicUsize, Ordering::*};

pub const SYS_READ: usize = 0;
pub const SYS_WRITE: usize = 1;
pub const SYS_OPEN: usize = 2;
pub const SYS_CLOSE: usize = 3;
pub const SYS_STAT: usize = 4;
pub const SYS_FSTAT: usize = 5;
pub const SYS_LSEEK: usize = 8;
pub const SYS_MMAP: usize = 9;
pub const SYS_MPROTECT: usize = 10;
pub const SYS_MUNMAP: usize = 11;
pub const SYS_BRK: usize = 12;
pub const SYS_RT_SIGACTION: usize = 13;
pub const SYS_RT_SIGPROCMASK: usize = 14;
pub const SYS_IOCTL: usize = 16;
pub const SYS_READV: usize = 19;
pub const SYS_WRITEV: usize = 20;
pub const SYS_PIPE: usize = 22;
pub const SYS_SCHED_YIELD: usize = 24;
pub const SYS_DUP: usize = 32;
pub const SYS_DUP2: usize = 33;
pub const SYS_NANOSLEEP: usize = 35;
pub const SYS_GETPID: usize = 39;
pub const SYS_SOCKET: usize = 41;
pub const SYS_CONNECT: usize = 42;
pub const SYS_SENDTO: usize = 44;
pub const SYS_RECVFROM: usize = 45;
pub const SYS_CLONE: usize = 56;
pub const SYS_EXIT: usize = 60;
pub const SYS_UNAME: usize = 63;
pub const SYS_FCNTL: usize = 72;
pub const SYS_GETCWD: usize = 79;
pub const SYS_CHDIR: usize = 80;
pub const SYS_GETUID: usize = 102;
pub const SYS_GETGID: usize = 104;
pub const SYS_GETEUID: usize = 107;
pub const SYS_GETEGID: usize = 108;
pub const SYS_ARCH_PRCTL: usize = 158;
pub const SYS_GETTID: usize = 186;
pub const SYS_FUTEX: usize = 202;
pub const SYS_SET_TID_ADDRESS: usize = 218;
pub const SYS_CLOCK_GETTIME: usize = 228;
pub const SYS_EXIT_GROUP: usize = 231;
pub const SYS_OPENAT: usize = 257;
pub const SYS_NEWFSTATAT: usize = 262;
pub const SYS_SET_ROBUST_LIST: usize = 273;
pub const SYS_GETRANDOM: usize = 318;

pub const ENOENT: isize = -2;
pub const EBADF: isize = -9;
pub const EAGAIN: isize = -11;
pub const ENOMEM: isize = -12;
pub const EACCES: isize = -13;
pub const EFAULT: isize = -14;
pub const EINVAL: isize = -22;
pub const EMFILE: isize = -24;
pub const ENOTTY: isize = -25;
pub const ESPIPE: isize = -29;
pub const EPIPE: isize = -32;
pub const ERANGE: isize = -34;
pub const ENAMETOOLONG: isize = -36;
pub const ENOSYS: isize = -38;
pub const ENOTSOCK: isize = -88;
pub const EAFNOSUPPORT: isize = -97;
pub const ENOTCONN: isize = -107;
pub const ETIMEDOUT: isize = -110;
pub const ECONNREFUSED: isize = -111;

pub const CLOCK_REALTIME: usize = 0;
pub const CLOCK_MONOTONIC: usize = 1;
pub const CLOCK_MONOTONIC_RAW: usize = 4;
pub const CLOCK_BOOTTIME: usize = 7;

const AT_FDCWD: isize = -100;
const PATH_MAX: usize = 256;
const MAX_FDS: usize = 32;
const MAX_PIPES: usize = 8;
const MAX_SOCKS: usize = 8;
const PIPE_CAP: usize = 4096;
const SOCK_CAP: usize = 2048;
const STDOUT_CAP: usize = 4096;

const SEEK_SET: usize = 0;
const SEEK_CUR: usize = 1;
const SEEK_END: usize = 2;

const TIOCGWINSZ: usize = 0x5413;
const TCGETS: usize = 0x5401;

const F_DUPFD: usize = 0;
const F_GETFD: usize = 1;
const F_SETFD: usize = 2;
const F_GETFL: usize = 3;
const F_SETFL: usize = 4;
const F_DUPFD_CLOEXEC: usize = 1030;

const ARCH_SET_GS: usize = 0x1001;
const ARCH_SET_FS: usize = 0x1002;
const ARCH_GET_FS: usize = 0x1003;
const ARCH_GET_GS: usize = 0x1004;

const AF_INET: usize = 2;
const SOCK_STREAM: usize = 1;
const SOCK_DGRAM: usize = 2;

const FUTEX_WAIT: usize = 0;
const FUTEX_WAKE: usize = 1;
const FUTEX_WAIT_BITSET: usize = 9;
const FUTEX_WAKE_BITSET: usize = 10;

const WELCOME_FILE: &[u8] = b"Luma OS 0.3\n";
const USER_LIMIT_END: usize = (USER_MAX_VA as usize) + 4096; // 0x0000_8000_0000_0000
const ADDR_MASK: u64 = 0x000f_ffff_ffff_f000;

#[repr(C)]
pub struct SyscallFrame {
    pub r9: usize,
    pub r8: usize,
    pub r10: usize,
    pub rdx: usize,
    pub rsi: usize,
    pub rdi: usize,
    pub rax: usize,
    pub user_rip: usize,
    pub user_rflags: usize,
    pub user_rsp: usize,
}

/// Validate that `[ptr, ptr + len)` lies entirely within canonical ring-3 user
/// virtual memory and every 4 KiB page has Present (`1`) and User (`4`) bits
/// (plus Writable (`2`) when `write == true`) across all 4 page-table levels.
/// Always checks `PS` (bit 7) BEFORE descending at `PDPTE` and `PDE`.
pub unsafe fn access_ok(cr3: usize, ptr: usize, len: usize, write: bool) -> bool {
    if len == 0 {
        return ptr >= USER_MIN_VA as usize && ptr < USER_LIMIT_END;
    }
    let Some(end) = ptr.checked_add(len) else {
        return false;
    };
    if ptr < USER_MIN_VA as usize || end > USER_LIMIT_END {
        return false;
    }
    let root = (cr3 & !4095) as *const u64;
    if root.is_null() {
        return false;
    }

    let first_page = ptr & !4095;
    let last_page = (end - 1) & !4095;
    let mut va = first_page;
    loop {
        let pml4_e = root.add((va >> 39) & 511).read();
        if (pml4_e & 5) != 5 || (write && (pml4_e & 2) == 0) {
            return false;
        }
        let pdpt = (pml4_e & ADDR_MASK) as *const u64;
        let pdpt_e = pdpt.add((va >> 30) & 511).read();
        if (pdpt_e & 5) != 5 || (write && (pdpt_e & 2) == 0) {
            return false;
        }
        if (pdpt_e & 128) != 0 {
            if va == last_page {
                break;
            }
            va += 4096;
            continue;
        }
        let pd = (pdpt_e & ADDR_MASK) as *const u64;
        let pd_e = pd.add((va >> 21) & 511).read();
        if (pd_e & 5) != 5 || (write && (pd_e & 2) == 0) {
            return false;
        }
        if (pd_e & 128) != 0 {
            if va == last_page {
                break;
            }
            va += 4096;
            continue;
        }
        let pt = (pd_e & ADDR_MASK) as *const u64;
        let pt_e = pt.add((va >> 12) & 511).read();
        if (pt_e & 5) != 5 || (write && (pt_e & 2) == 0) {
            return false;
        }
        if va == last_page {
            break;
        }
        va += 4096;
    }
    true
}

/// Read a NUL-terminated string from user space page-by-page without crossing
/// onto an unmapped/kernel page. Returns byte length (excluding NUL).
pub unsafe fn read_user_cstr(cr3: usize, ptr: usize, out: &mut [u8]) -> Result<usize, isize> {
    if ptr < USER_MIN_VA as usize || ptr >= USER_LIMIT_END {
        return Err(EFAULT);
    }
    let max_len = out.len();
    for i in 0..max_len {
        let va = ptr.checked_add(i).ok_or(EFAULT)?;
        if i == 0 || (va & 4095) == 0 {
            if !access_ok(cr3, va, 1, false) {
                return Err(EFAULT);
            }
        }
        let b = (va as *const u8).read();
        if b == 0 {
            return Ok(i);
        }
        out[i] = b;
    }
    Err(ENAMETOOLONG)
}

unsafe fn copy_from_user(cr3: usize, dst: &mut [u8], src_ptr: usize) -> Result<(), isize> {
    if !access_ok(cr3, src_ptr, dst.len(), false) {
        return Err(EFAULT);
    }
    if !dst.is_empty() {
        core::ptr::copy_nonoverlapping(src_ptr as *const u8, dst.as_mut_ptr(), dst.len());
    }
    Ok(())
}

unsafe fn copy_to_user(cr3: usize, dst_ptr: usize, src: &[u8]) -> Result<(), isize> {
    if !access_ok(cr3, dst_ptr, src.len(), true) {
        return Err(EFAULT);
    }
    if !src.is_empty() {
        core::ptr::copy_nonoverlapping(src.as_ptr(), dst_ptr as *mut u8, src.len());
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FdKind {
    Empty,
    Stdin,
    Stdout,
    Stderr,
    DevNull,
    DevUrandom,
    DirRoot,
    WelcomeFile,
    PipeRead(usize),
    PipeWrite(usize),
    Socket(usize),
}

#[derive(Clone, Copy)]
struct FdEntry {
    kind: FdKind,
    pos: usize,
    fd_flags: u32,
    status_flags: u32,
}

impl FdEntry {
    const fn empty() -> Self {
        Self {
            kind: FdKind::Empty,
            pos: 0,
            fd_flags: 0,
            status_flags: 0,
        }
    }
}

struct PipeBuf {
    used: bool,
    readers: u16,
    writers: u16,
    head: usize,
    len: usize,
    data: [u8; PIPE_CAP],
}

impl PipeBuf {
    const fn empty() -> Self {
        Self {
            used: false,
            readers: 0,
            writers: 0,
            head: 0,
            len: 0,
            data: [0; PIPE_CAP],
        }
    }
}

#[derive(Clone, Copy)]
struct SockState {
    used: bool,
    sock_type: u8,
    connected: bool,
    peer_port: u16,
    rx_head: usize,
    rx_len: usize,
    rx_buf: [u8; SOCK_CAP],
}

impl SockState {
    const fn empty() -> Self {
        Self {
            used: false,
            sock_type: 0,
            connected: false,
            peer_port: 0,
            rx_head: 0,
            rx_len: 0,
            rx_buf: [0; SOCK_CAP],
        }
    }
}

pub struct LinuxTask {
    pub pid: usize,
    pub tid: usize,
    pub cr3: usize,
    proc: *mut ElfProcess,
    fds: [FdEntry; MAX_FDS],
    pipes: [PipeBuf; MAX_PIPES],
    socks: [SockState; MAX_SOCKS],
    sig_mask: u64,
    sig_handlers: [[u64; 4]; 65],
    clear_child_tid: usize,
    robust_head: usize,
    pub stdout_buf: Vec<u8>,
    pub exit_code: Option<isize>,
}

impl LinuxTask {
    pub fn new(proc: *mut ElfProcess, pid: usize) -> Self {
        let cr3 = unsafe { (*proc).root_pml4 };
        let mut fds = [FdEntry::empty(); MAX_FDS];
        fds[0].kind = FdKind::Stdin;
        fds[1].kind = FdKind::Stdout;
        fds[2].kind = FdKind::Stderr;
        Self {
            pid,
            tid: pid,
            cr3,
            proc,
            fds,
            pipes: [const { PipeBuf::empty() }; MAX_PIPES],
            socks: [const { SockState::empty() }; MAX_SOCKS],
            sig_mask: 0,
            sig_handlers: [[0; 4]; 65],
            clear_child_tid: 0,
            robust_head: 0,
            stdout_buf: Vec::with_capacity(256),
            exit_code: None,
        }
    }

    fn alloc_fd_from(&self, min_fd: usize) -> Option<usize> {
        (min_fd..MAX_FDS).find(|&i| self.fds[i].kind == FdKind::Empty)
    }

    fn clone_fd_ref(&mut self, kind: FdKind) {
        match kind {
            FdKind::PipeRead(p) => self.pipes[p].readers = self.pipes[p].readers.saturating_add(1),
            FdKind::PipeWrite(p) => self.pipes[p].writers = self.pipes[p].writers.saturating_add(1),
            _ => {}
        }
    }

    fn close_fd(&mut self, fd: usize) -> isize {
        if fd >= MAX_FDS || self.fds[fd].kind == FdKind::Empty {
            return EBADF;
        }
        let kind = self.fds[fd].kind;
        self.fds[fd] = FdEntry::empty();
        match kind {
            FdKind::PipeRead(p) => {
                self.pipes[p].readers = self.pipes[p].readers.saturating_sub(1);
                if self.pipes[p].readers == 0 && self.pipes[p].writers == 0 {
                    self.pipes[p].used = false;
                    self.pipes[p].len = 0;
                    self.pipes[p].head = 0;
                }
            }
            FdKind::PipeWrite(p) => {
                self.pipes[p].writers = self.pipes[p].writers.saturating_sub(1);
                if self.pipes[p].readers == 0 && self.pipes[p].writers == 0 {
                    self.pipes[p].used = false;
                    self.pipes[p].len = 0;
                    self.pipes[p].head = 0;
                }
            }
            FdKind::Socket(s) => {
                self.socks[s] = SockState::empty();
            }
            _ => {}
        }
        0
    }

    unsafe fn sys_read(&mut self, fd: usize, buf: usize, count: usize) -> isize {
        if fd >= MAX_FDS || self.fds[fd].kind == FdKind::Empty {
            return EBADF;
        }
        if !access_ok(self.cr3, buf, count, true) {
            return EFAULT;
        }
        if count == 0 {
            return 0;
        }
        match self.fds[fd].kind {
            FdKind::Stdin | FdKind::DevNull => 0,
            FdKind::Stdout | FdKind::Stderr | FdKind::DirRoot => EBADF,
            FdKind::DevUrandom => {
                let mut tmp = [0u8; 256];
                let mut done = 0usize;
                while done < count {
                    let take = (count - done).min(tmp.len());
                    crate::crypto::fill_random(&mut tmp[..take]);
                    core::ptr::copy_nonoverlapping(tmp.as_ptr(), (buf + done) as *mut u8, take);
                    done += take;
                }
                count as isize
            }
            FdKind::WelcomeFile => {
                let pos = self.fds[fd].pos;
                if pos >= WELCOME_FILE.len() {
                    return 0;
                }
                let take = (WELCOME_FILE.len() - pos).min(count);
                core::ptr::copy_nonoverlapping(
                    WELCOME_FILE.as_ptr().add(pos),
                    buf as *mut u8,
                    take,
                );
                self.fds[fd].pos = pos + take;
                take as isize
            }
            FdKind::PipeRead(p) => {
                let pipe = &mut self.pipes[p];
                if pipe.len == 0 {
                    return if pipe.writers == 0 { 0 } else { EAGAIN };
                }
                let take = pipe.len.min(count);
                for i in 0..take {
                    let b = pipe.data[(pipe.head + i) % PIPE_CAP];
                    ((buf + i) as *mut u8).write(b);
                }
                pipe.head = (pipe.head + take) % PIPE_CAP;
                pipe.len -= take;
                take as isize
            }
            FdKind::PipeWrite(_) => EBADF,
            FdKind::Socket(s) => {
                let sock = &mut self.socks[s];
                if sock.rx_len == 0 {
                    return if sock.connected { EAGAIN } else { ENOTCONN };
                }
                let take = sock.rx_len.min(count);
                for i in 0..take {
                    let b = sock.rx_buf[(sock.rx_head + i) % SOCK_CAP];
                    ((buf + i) as *mut u8).write(b);
                }
                sock.rx_head = (sock.rx_head + take) % SOCK_CAP;
                sock.rx_len -= take;
                take as isize
            }
            FdKind::Empty => EBADF,
        }
    }

    unsafe fn sys_write(&mut self, fd: usize, buf: usize, count: usize) -> isize {
        if fd >= MAX_FDS || self.fds[fd].kind == FdKind::Empty {
            return EBADF;
        }
        if !access_ok(self.cr3, buf, count, false) {
            return EFAULT;
        }
        if count == 0 {
            return 0;
        }
        let src = core::slice::from_raw_parts(buf as *const u8, count);
        match self.fds[fd].kind {
            FdKind::Stdout | FdKind::Stderr => {
                let space = STDOUT_CAP.saturating_sub(self.stdout_buf.len());
                let keep = count.min(space);
                if keep > 0 {
                    self.stdout_buf.extend_from_slice(&src[..keep]);
                }
                count as isize
            }
            FdKind::DevNull => count as isize,
            FdKind::PipeWrite(p) => {
                let pipe = &mut self.pipes[p];
                if pipe.readers == 0 {
                    return EPIPE;
                }
                let space = PIPE_CAP - pipe.len;
                if space == 0 {
                    return EAGAIN;
                }
                let take = count.min(space);
                for (i, &b) in src[..take].iter().enumerate() {
                    let idx = (pipe.head + pipe.len + i) % PIPE_CAP;
                    pipe.data[idx] = b;
                }
                pipe.len += take;
                take as isize
            }
            FdKind::Socket(s) => {
                let sock = &mut self.socks[s];
                if !sock.connected {
                    return ENOTCONN;
                }
                let space = SOCK_CAP - sock.rx_len;
                if space == 0 {
                    return EAGAIN;
                }
                let take = count.min(space);
                for (i, &b) in src[..take].iter().enumerate() {
                    let idx = (sock.rx_head + sock.rx_len + i) % SOCK_CAP;
                    sock.rx_buf[idx] = b;
                }
                sock.rx_len += take;
                take as isize
            }
            _ => EBADF,
        }
    }

    fn fill_stat(kind: FdKind) -> [u8; 144] {
        let mut st = [0u8; 144];
        let (mode, size): (u32, i64) = match kind {
            FdKind::Stdin | FdKind::Stdout | FdKind::Stderr | FdKind::DevNull | FdKind::DevUrandom => {
                (0o020000 | 0o666, 0)
            }
            FdKind::PipeRead(_) | FdKind::PipeWrite(_) => (0o010000 | 0o600, 0),
            FdKind::Socket(_) => (0o140000 | 0o600, 0),
            FdKind::DirRoot => (0o040000 | 0o755, 0),
            FdKind::WelcomeFile => (0o100000 | 0o444, WELCOME_FILE.len() as i64),
            FdKind::Empty => (0, 0),
        };
        st[0..8].copy_from_slice(&1u64.to_le_bytes()); // st_dev
        st[8..16].copy_from_slice(&1u64.to_le_bytes()); // st_ino
        st[16..24].copy_from_slice(&1u64.to_le_bytes()); // st_nlink
        st[24..28].copy_from_slice(&mode.to_le_bytes());
        st[48..56].copy_from_slice(&size.to_le_bytes());
        st[56..64].copy_from_slice(&4096i64.to_le_bytes());
        st
    }

    fn lookup_path_kind(path: &[u8]) -> Option<FdKind> {
        match path {
            b"/dev/null" => Some(FdKind::DevNull),
            b"/dev/urandom" | b"/dev/random" => Some(FdKind::DevUrandom),
            b"/etc/welcome.txt" | b"/Welcome.txt" | b"/hello.txt" => Some(FdKind::WelcomeFile),
            b"/" | b"." => Some(FdKind::DirRoot),
            _ => None,
        }
    }

    unsafe fn sys_openat(&mut self, dirfd: isize, path_ptr: usize) -> isize {
        if dirfd != AT_FDCWD {
            if dirfd < 0
                || (dirfd as usize) >= MAX_FDS
                || self.fds[dirfd as usize].kind != FdKind::DirRoot
            {
                return EBADF;
            }
        }
        let mut path_buf = [0u8; PATH_MAX];
        let len = match read_user_cstr(self.cr3, path_ptr, &mut path_buf) {
            Ok(n) => n,
            Err(e) => return e,
        };
        let Some(kind) = Self::lookup_path_kind(&path_buf[..len]) else {
            return ENOENT;
        };
        let Some(fd) = self.alloc_fd_from(0) else {
            return EMFILE;
        };
        self.fds[fd] = FdEntry {
            kind,
            pos: 0,
            fd_flags: 0,
            status_flags: 0,
        };
        fd as isize
    }

    unsafe fn sys_stat_path(&self, dirfd: isize, path_ptr: usize, statbuf: usize) -> isize {
        if dirfd != AT_FDCWD {
            if dirfd < 0
                || (dirfd as usize) >= MAX_FDS
                || self.fds[dirfd as usize].kind != FdKind::DirRoot
            {
                return EBADF;
            }
        }
        let mut path_buf = [0u8; PATH_MAX];
        let len = match read_user_cstr(self.cr3, path_ptr, &mut path_buf) {
            Ok(n) => n,
            Err(e) => return e,
        };
        let Some(kind) = Self::lookup_path_kind(&path_buf[..len]) else {
            return ENOENT;
        };
        let st = Self::fill_stat(kind);
        if copy_to_user(self.cr3, statbuf, &st).is_err() {
            return EFAULT;
        }
        0
    }

    unsafe fn sys_fstat(&self, fd: usize, statbuf: usize) -> isize {
        if fd >= MAX_FDS || self.fds[fd].kind == FdKind::Empty {
            return EBADF;
        }
        let st = Self::fill_stat(self.fds[fd].kind);
        if copy_to_user(self.cr3, statbuf, &st).is_err() {
            return EFAULT;
        }
        0
    }

    fn sys_lseek(&mut self, fd: usize, offset: isize, whence: usize) -> isize {
        if fd >= MAX_FDS || self.fds[fd].kind == FdKind::Empty {
            return EBADF;
        }
        match self.fds[fd].kind {
            FdKind::PipeRead(_) | FdKind::PipeWrite(_) | FdKind::Socket(_) | FdKind::Stdin | FdKind::Stdout | FdKind::Stderr => {
                ESPIPE
            }
            FdKind::DevNull | FdKind::DevUrandom => 0,
            FdKind::WelcomeFile => {
                let len = WELCOME_FILE.len() as isize;
                let base = match whence {
                    SEEK_SET => 0isize,
                    SEEK_CUR => self.fds[fd].pos as isize,
                    SEEK_END => len,
                    _ => return EINVAL,
                };
                let Some(next) = base.checked_add(offset) else {
                    return EINVAL;
                };
                if next < 0 {
                    return EINVAL;
                }
                self.fds[fd].pos = next as usize;
                next
            }
            FdKind::DirRoot | FdKind::Empty => EINVAL,
        }
    }

    unsafe fn sys_readv_writev(&mut self, fd: usize, iov_ptr: usize, iovcnt: usize, is_write: bool) -> isize {
        if iovcnt > 1024 {
            return EINVAL;
        }
        if fd >= MAX_FDS || self.fds[fd].kind == FdKind::Empty {
            return EBADF;
        }
        if iovcnt == 0 {
            return 0;
        }
        let Some(table_bytes) = iovcnt.checked_mul(16) else {
            return EINVAL;
        };
        if !access_ok(self.cr3, iov_ptr, table_bytes, false) {
            return EFAULT;
        }
        let mut total = 0isize;
        for i in 0..iovcnt {
            let entry = (iov_ptr + i * 16) as *const usize;
            let base = entry.read();
            let len = entry.add(1).read();
            if len == 0 {
                continue;
            }
            let r = if is_write {
                self.sys_write(fd, base, len)
            } else {
                self.sys_read(fd, base, len)
            };
            if r < 0 {
                return if total > 0 { total } else { r };
            }
            total += r;
            if (r as usize) < len {
                break;
            }
        }
        total
    }

    unsafe fn sys_pipe(&mut self, pipefd_ptr: usize) -> isize {
        if !access_ok(self.cr3, pipefd_ptr, 8, true) {
            return EFAULT;
        }
        let Some(p) = self.pipes.iter().position(|p| !p.used) else {
            return EMFILE;
        };
        let Some(rfd) = self.alloc_fd_from(0) else {
            return EMFILE;
        };
        let Some(wfd) = self.alloc_fd_from(rfd + 1) else {
            return EMFILE;
        };
        self.pipes[p].used = true;
        self.pipes[p].readers = 1;
        self.pipes[p].writers = 1;
        self.pipes[p].head = 0;
        self.pipes[p].len = 0;
        self.fds[rfd] = FdEntry {
            kind: FdKind::PipeRead(p),
            pos: 0,
            fd_flags: 0,
            status_flags: 0,
        };
        self.fds[wfd] = FdEntry {
            kind: FdKind::PipeWrite(p),
            pos: 0,
            fd_flags: 0,
            status_flags: 0,
        };
        let out = pipefd_ptr as *mut i32;
        out.write(rfd as i32);
        out.add(1).write(wfd as i32);
        0
    }

    fn sys_dup(&mut self, oldfd: usize, min_fd: usize) -> isize {
        if oldfd >= MAX_FDS || self.fds[oldfd].kind == FdKind::Empty {
            return EBADF;
        }
        let Some(newfd) = self.alloc_fd_from(min_fd) else {
            return EMFILE;
        };
        let entry = self.fds[oldfd];
        self.clone_fd_ref(entry.kind);
        self.fds[newfd] = entry;
        newfd as isize
    }

    fn sys_dup2(&mut self, oldfd: usize, newfd: usize) -> isize {
        if oldfd >= MAX_FDS || newfd >= MAX_FDS || self.fds[oldfd].kind == FdKind::Empty {
            return EBADF;
        }
        if oldfd == newfd {
            return newfd as isize;
        }
        if self.fds[newfd].kind != FdKind::Empty {
            self.close_fd(newfd);
        }
        let entry = self.fds[oldfd];
        self.clone_fd_ref(entry.kind);
        self.fds[newfd] = entry;
        newfd as isize
    }

    unsafe fn sys_ioctl(&self, fd: usize, req: usize, arg: usize) -> isize {
        if fd >= MAX_FDS || self.fds[fd].kind == FdKind::Empty {
            return EBADF;
        }
        match self.fds[fd].kind {
            FdKind::Stdin | FdKind::Stdout | FdKind::Stderr => match req {
                TIOCGWINSZ => {
                    let ws: [u16; 4] = [25, 80, 0, 0];
                    let bytes = core::slice::from_raw_parts(ws.as_ptr() as *const u8, 8);
                    if copy_to_user(self.cr3, arg, bytes).is_err() {
                        return EFAULT;
                    }
                    0
                }
                TCGETS => {
                    let termios = [0u8; 36];
                    if copy_to_user(self.cr3, arg, &termios).is_err() {
                        return EFAULT;
                    }
                    0
                }
                _ => ENOTTY,
            },
            _ => ENOTTY,
        }
    }

    fn sys_fcntl(&mut self, fd: usize, cmd: usize, arg: usize) -> isize {
        if fd >= MAX_FDS || self.fds[fd].kind == FdKind::Empty {
            return EBADF;
        }
        match cmd {
            F_DUPFD => self.sys_dup(fd, arg),
            F_DUPFD_CLOEXEC => {
                let r = self.sys_dup(fd, arg);
                if r >= 0 {
                    self.fds[r as usize].fd_flags |= 1;
                }
                r
            }
            F_GETFD => self.fds[fd].fd_flags as isize,
            F_SETFD => {
                self.fds[fd].fd_flags = arg as u32;
                0
            }
            F_GETFL => self.fds[fd].status_flags as isize,
            F_SETFL => {
                self.fds[fd].status_flags = arg as u32;
                0
            }
            _ => EINVAL,
        }
    }

    unsafe fn sys_nanosleep(&self, req_ptr: usize, rem_ptr: usize) -> isize {
        if !access_ok(self.cr3, req_ptr, 16, false) {
            return EFAULT;
        }
        if rem_ptr != 0 && !access_ok(self.cr3, rem_ptr, 16, true) {
            return EFAULT;
        }
        let req = req_ptr as *const i64;
        let sec = req.read();
        let nsec = req.add(1).read();
        if sec < 0 || nsec < 0 || nsec >= 1_000_000_000 {
            return EINVAL;
        }
        let ticks_req = (sec as u64)
            .saturating_mul(100)
            .saturating_add((nsec as u64).div_ceil(10_000_000));
        if ticks_req > 500 {
            return EINVAL;
        }
        if ticks_req > 0 {
            let start = crate::hal::ticks();
            while crate::hal::ticks().saturating_sub(start) < ticks_req {
                crate::hal::idle();
            }
            asm!("cli");
        }
        if rem_ptr != 0 {
            let zero = [0u8; 16];
            let _ = copy_to_user(self.cr3, rem_ptr, &zero);
        }
        0
    }

    unsafe fn sys_socket(&mut self, domain: usize, sock_type: usize) -> isize {
        if domain != AF_INET {
            return EAFNOSUPPORT;
        }
        let base_type = sock_type & 0xf;
        if base_type != SOCK_STREAM && base_type != SOCK_DGRAM {
            return EINVAL;
        }
        let Some(s) = self.socks.iter().position(|s| !s.used) else {
            return EMFILE;
        };
        let Some(fd) = self.alloc_fd_from(0) else {
            return EMFILE;
        };
        self.socks[s] = SockState {
            used: true,
            sock_type: base_type as u8,
            connected: false,
            peer_port: 0,
            rx_head: 0,
            rx_len: 0,
            rx_buf: [0; SOCK_CAP],
        };
        self.fds[fd] = FdEntry {
            kind: FdKind::Socket(s),
            pos: 0,
            fd_flags: 0,
            status_flags: 0,
        };
        fd as isize
    }

    unsafe fn sys_connect(&mut self, fd: usize, addr_ptr: usize, addrlen: usize) -> isize {
        if fd >= MAX_FDS || self.fds[fd].kind == FdKind::Empty {
            return EBADF;
        }
        let FdKind::Socket(s) = self.fds[fd].kind else {
            return ENOTSOCK;
        };
        if addrlen < 16 {
            return EINVAL;
        }
        let mut sa = [0u8; 16];
        if copy_from_user(self.cr3, &mut sa, addr_ptr).is_err() {
            return EFAULT;
        }
        let family = u16::from_le_bytes([sa[0], sa[1]]) as usize;
        if family != AF_INET {
            return EAFNOSUPPORT;
        }
        let port = u16::from_be_bytes([sa[2], sa[3]]);
        let ip = [sa[4], sa[5], sa[6], sa[7]];
        // M2 loopback responder: 127.0.0.1 port 7 (RFC 862 Echo); unbound ports refuse.
        if ip == [127, 0, 0, 1] && port == 7 {
            self.socks[s].connected = true;
            self.socks[s].peer_port = port;
            0
        } else {
            ECONNREFUSED
        }
    }

    unsafe fn sys_sendto(
        &mut self,
        fd: usize,
        buf: usize,
        len: usize,
        dst_addr: usize,
        addrlen: usize,
    ) -> isize {
        if fd >= MAX_FDS || self.fds[fd].kind == FdKind::Empty {
            return EBADF;
        }
        let FdKind::Socket(s) = self.fds[fd].kind else {
            return ENOTSOCK;
        };
        if !access_ok(self.cr3, buf, len, false) {
            return EFAULT;
        }
        if dst_addr != 0 {
            if addrlen < 16 {
                return EINVAL;
            }
            let r = self.sys_connect(fd, dst_addr, addrlen);
            if r < 0 {
                return r;
            }
        }
        if !self.socks[s].connected {
            return ENOTCONN;
        }
        self.sys_write(fd, buf, len)
    }

    unsafe fn sys_recvfrom(
        &mut self,
        fd: usize,
        buf: usize,
        len: usize,
        src_addr: usize,
        addrlen_ptr: usize,
    ) -> isize {
        if fd >= MAX_FDS || self.fds[fd].kind == FdKind::Empty {
            return EBADF;
        }
        let FdKind::Socket(s) = self.fds[fd].kind else {
            return ENOTSOCK;
        };
        if !access_ok(self.cr3, buf, len, true) {
            return EFAULT;
        }
        if src_addr != 0 {
            if !access_ok(self.cr3, addrlen_ptr, 4, true) {
                return EFAULT;
            }
            let alen = (addrlen_ptr as *const u32).read() as usize;
            if alen > 0 && !access_ok(self.cr3, src_addr, alen.min(16), true) {
                return EFAULT;
            }
        }
        let peer_port = self.socks[s].peer_port;
        let r = self.sys_read(fd, buf, len);
        if r >= 0 && src_addr != 0 && addrlen_ptr != 0 {
            let mut sa = [0u8; 16];
            sa[0..2].copy_from_slice(&(AF_INET as u16).to_le_bytes());
            sa[2..4].copy_from_slice(&peer_port.to_be_bytes());
            sa[4..8].copy_from_slice(&[127, 0, 0, 1]);
            let user_len = (addrlen_ptr as *const u32).read() as usize;
            let copy_len = user_len.min(16);
            if copy_to_user(self.cr3, src_addr, &sa[..copy_len]).is_err() {
                return EFAULT;
            }
            (addrlen_ptr as *mut u32).write(16);
        }
        r
    }

    unsafe fn sys_uname(&self, buf: usize) -> isize {
        let mut uts = [0u8; 390];
        let fields: [(usize, &[u8]); 5] = [
            (0, b"Luma\0"),
            (65, b"luma\0"),
            (130, b"0.3\0"),
            (195, b"Luma 0.3\0"),
            (260, b"x86_64\0"),
        ];
        for (off, val) in fields {
            uts[off..off + val.len()].copy_from_slice(val);
        }
        if copy_to_user(self.cr3, buf, &uts).is_err() {
            return EFAULT;
        }
        0
    }

    unsafe fn sys_arch_prctl(&self, code: usize, addr: usize) -> isize {
        let cpu = ((core::arch::x86_64::__cpuid(1).ebx >> 24) & 1) as usize;
        match code {
            ARCH_SET_FS => {
                if addr >= USER_LIMIT_END {
                    return EINVAL;
                }
                crate::segments::wrmsr(crate::segments::IA32_FS_BASE, addr as u64);
                crate::process::CPU_FRAMES[cpu].fs_base = addr as u64;
                0
            }
            ARCH_GET_FS => {
                let fs = crate::segments::rdmsr(crate::segments::IA32_FS_BASE);
                if copy_to_user(self.cr3, addr, &fs.to_le_bytes()).is_err() {
                    return EFAULT;
                }
                0
            }
            ARCH_SET_GS => {
                if addr >= USER_LIMIT_END {
                    return EINVAL;
                }
                // User GS sits in IA32_KERNEL_GS_BASE while inside syscall_entry after swapgs.
                crate::segments::wrmsr(crate::segments::IA32_KERNEL_GS_BASE, addr as u64);
                0
            }
            ARCH_GET_GS => {
                let gs = crate::segments::rdmsr(crate::segments::IA32_KERNEL_GS_BASE);
                if copy_to_user(self.cr3, addr, &gs.to_le_bytes()).is_err() {
                    return EFAULT;
                }
                0
            }
            _ => EINVAL,
        }
    }

    unsafe fn sys_futex(&self, uaddr: usize, op: usize, val: u32) -> isize {
        if uaddr % 4 != 0 || !access_ok(self.cr3, uaddr, 4, false) {
            return EFAULT;
        }
        let cmd = op & 0x7f;
        match cmd {
            FUTEX_WAIT | FUTEX_WAIT_BITSET => {
                let cur = (uaddr as *const u32).read();
                if cur != val {
                    EAGAIN
                } else {
                    // There is no wait queue for Linux tasks yet.
                    ENOSYS
                }
            }
            FUTEX_WAKE | FUTEX_WAKE_BITSET => 0,
            _ => ENOSYS,
        }
    }

    unsafe fn sys_clock_gettime(&self, clk_id: usize, tp_ptr: usize) -> isize {
        match clk_id {
            CLOCK_REALTIME | CLOCK_MONOTONIC | CLOCK_MONOTONIC_RAW | CLOCK_BOOTTIME => {}
            _ => return EINVAL,
        }
        let t = crate::hal::ticks();
        if clk_id == CLOCK_REALTIME {
            return ENOSYS;
        }
        let sec = (t / 100) as i64;
        let nsec = ((t % 100) * 10_000_000) as i64;
        let mut buf = [0u8; 16];
        buf[0..8].copy_from_slice(&sec.to_le_bytes());
        buf[8..16].copy_from_slice(&nsec.to_le_bytes());
        if copy_to_user(self.cr3, tp_ptr, &buf).is_err() {
            return EFAULT;
        }
        0
    }

    pub unsafe fn syscall(&mut self, frame: &mut SyscallFrame) -> isize {
        let num = frame.rax;
        let a0 = frame.rdi;
        let a1 = frame.rsi;
        let a2 = frame.rdx;
        let a3 = frame.r10;
        let a4 = frame.r8;
        let _a5 = frame.r9;

        match num {
            SYS_READ => self.sys_read(a0, a1, a2),
            SYS_WRITE => self.sys_write(a0, a1, a2),
            SYS_OPEN => self.sys_openat(AT_FDCWD, a0),
            SYS_CLOSE => self.close_fd(a0),
            SYS_STAT => self.sys_stat_path(AT_FDCWD, a0, a1),
            SYS_FSTAT => self.sys_fstat(a0, a1),
            SYS_LSEEK => self.sys_lseek(a0, a1 as isize, a2),
            SYS_MMAP => {
                // a0=addr, a1=len, a2=prot, a3=flags, a4=fd, a5=offset
                const MAP_FIXED: usize = 0x10;
                const MAP_ANONYMOUS: usize = 0x20;
                if a3 & MAP_ANONYMOUS == 0 || (a4 as i32) != -1 {
                    return EINVAL;
                }
                match (*self.proc).sys_mmap_anon(a0, a1, a2, (a3 & MAP_FIXED) != 0) {
                    Ok(va) => va as isize,
                    Err(e) => e,
                }
            }
            SYS_MPROTECT => (*self.proc).sys_mprotect(a0, a1, a2),
            SYS_MUNMAP => (*self.proc).sys_munmap(a0, a1),
            SYS_BRK => (*self.proc).sys_brk(a0) as isize,
            SYS_RT_SIGACTION => {
                let sig = a0;
                if sig == 0 || sig >= 65 || sig == 9 || sig == 19 || a3 != 8 {
                    return EINVAL;
                }
                if a2 != 0 {
                    let old_bytes = core::slice::from_raw_parts(
                        self.sig_handlers[sig].as_ptr() as *const u8,
                        32,
                    );
                    if copy_to_user(self.cr3, a2, old_bytes).is_err() {
                        return EFAULT;
                    }
                }
                if a1 != 0 {
                    let mut new_act = [0u8; 32];
                    if copy_from_user(self.cr3, &mut new_act, a1).is_err() {
                        return EFAULT;
                    }
                    for (i, chunk) in new_act.chunks_exact(8).enumerate() {
                        self.sig_handlers[sig][i] = u64::from_le_bytes(chunk.try_into().unwrap());
                    }
                }
                0
            }
            SYS_RT_SIGPROCMASK => {
                if a3 != 8 {
                    return EINVAL;
                }
                if a2 != 0 && copy_to_user(self.cr3, a2, &self.sig_mask.to_le_bytes()).is_err() {
                    return EFAULT;
                }
                if a1 != 0 {
                    let mut set_b = [0u8; 8];
                    if copy_from_user(self.cr3, &mut set_b, a1).is_err() {
                        return EFAULT;
                    }
                    let set = u64::from_le_bytes(set_b);
                    match a0 {
                        0 => self.sig_mask |= set,  // SIG_BLOCK
                        1 => self.sig_mask &= !set, // SIG_UNBLOCK
                        2 => self.sig_mask = set,   // SIG_SETMASK
                        _ => return EINVAL,
                    }
                }
                0
            }
            SYS_IOCTL => self.sys_ioctl(a0, a1, a2),
            SYS_READV => self.sys_readv_writev(a0, a1, a2, false),
            SYS_WRITEV => self.sys_readv_writev(a0, a1, a2, true),
            SYS_PIPE => self.sys_pipe(a0),
            SYS_SCHED_YIELD => 0,
            SYS_DUP => self.sys_dup(a0, 0),
            SYS_DUP2 => self.sys_dup2(a0, a1),
            SYS_NANOSLEEP => self.sys_nanosleep(a0, a1),
            SYS_GETPID => self.pid as isize,
            SYS_SOCKET => self.sys_socket(a0, a1),
            SYS_CONNECT => self.sys_connect(a0, a1, a2),
            SYS_SENDTO => self.sys_sendto(a0, a1, a2, a4, _a5),
            SYS_RECVFROM => self.sys_recvfrom(a0, a1, a2, a4, _a5),
            SYS_CLONE => {
                // Single-process ELF runner: validate user pointers, reject multi-thread clone cleanly.
                if (a0 & 0x0010_0000 != 0 && !access_ok(self.cr3, a2, 4, true))
                    || (a0 & 0x0100_0000 != 0 && !access_ok(self.cr3, a3, 4, true))
                {
                    return EFAULT;
                }
                ENOSYS
            }
            SYS_EXIT | SYS_EXIT_GROUP => {
                self.exit_code = Some((a0 & 0xff) as isize);
                (a0 & 0xff) as isize
            }
            SYS_UNAME => self.sys_uname(a0),
            SYS_FCNTL => self.sys_fcntl(a0, a1, a2),
            SYS_GETCWD => {
                if a1 < 2 {
                    return if a1 == 0 { EINVAL } else { ERANGE };
                }
                if copy_to_user(self.cr3, a0, b"/\0").is_err() {
                    return EFAULT;
                }
                2
            }
            SYS_CHDIR => {
                let mut path_buf = [0u8; PATH_MAX];
                let len = match read_user_cstr(self.cr3, a0, &mut path_buf) {
                    Ok(n) => n,
                    Err(e) => return e,
                };
                if &path_buf[..len] == b"/" || &path_buf[..len] == b"." {
                    0
                } else {
                    ENOENT
                }
            }
            SYS_GETUID | SYS_GETGID | SYS_GETEUID | SYS_GETEGID => 0,
            SYS_ARCH_PRCTL => self.sys_arch_prctl(a0, a1),
            SYS_GETTID => self.tid as isize,
            SYS_FUTEX => self.sys_futex(a0, a1, a2 as u32),
            SYS_SET_TID_ADDRESS => {
                if a0 != 0 && (a0 < USER_MIN_VA as usize || a0 >= USER_LIMIT_END) {
                    return EFAULT;
                }
                self.clear_child_tid = a0;
                self.tid as isize
            }
            SYS_CLOCK_GETTIME => self.sys_clock_gettime(a0, a1),
            SYS_OPENAT => self.sys_openat(a0 as isize, a1),
            SYS_NEWFSTATAT => self.sys_stat_path(a0 as isize, a1, a2),
            SYS_SET_ROBUST_LIST => {
                if a1 != 24 {
                    return EINVAL;
                }
                if !access_ok(self.cr3, a0, 24, false) {
                    return EFAULT;
                }
                self.robust_head = a0;
                0
            }
            SYS_GETRANDOM => {
                if !access_ok(self.cr3, a0, a1, true) {
                    return EFAULT;
                }
                if a1 > 0 {
                    let slice = core::slice::from_raw_parts_mut(a0 as *mut u8, a1);
                    crate::crypto::fill_random(slice);
                }
                a1 as isize
            }
            _ => ENOSYS,
        }
    }
}

static ACTIVE_LINUX_TASK: [AtomicUsize; crate::process::MAX_CPUS] =
    [const { AtomicUsize::new(0) }; crate::process::MAX_CPUS];

pub unsafe fn attach_task(task: *mut LinuxTask) {
    let cpu = ((core::arch::x86_64::__cpuid(1).ebx >> 24) & 1) as usize;
    ACTIVE_LINUX_TASK[cpu].store(task as usize, Release);
}

pub unsafe fn detach_task() {
    let cpu = ((core::arch::x86_64::__cpuid(1).ebx >> 24) & 1) as usize;
    ACTIVE_LINUX_TASK[cpu].store(0, Release);
}

#[no_mangle]
pub unsafe extern "C" fn linux_syscall_entry(frame: *mut SyscallFrame) -> isize {
    let cpu = ((core::arch::x86_64::__cpuid(1).ebx >> 24) & 1) as usize;
    let ptr = ACTIVE_LINUX_TASK[cpu].load(Acquire) as *mut LinuxTask;
    if ptr.is_null() {
        crate::process::CPU_FRAMES[cpu].syscall_exit = 1;
        return ENOSYS;
    }
    let task = &mut *ptr;
    let f = &mut *frame;
    let ret = task.syscall(f);
    if let Some(code) = task.exit_code {
        crate::process::CPU_FRAMES[cpu].syscall_exit = 1;
        return code;
    }
    // Validate canonical user RIP before sysretq; non-canonical RCX aborts via user_resume.
    if f.user_rip < USER_MIN_VA as usize
        || f.user_rip > USER_MAX_VA as usize
        || (f.user_rip >> 47) != 0
    {
        crate::process::CPU_FRAMES[cpu].syscall_exit = 1;
        return -3;
    }
    // Sanitize user RFLAGS: preserve arithmetic/DF flags, enforce IF=1 and reserved bit 1.
    f.user_rflags = (f.user_rflags & 0x0cd5) | 0x202;
    ret
}

/// Foundation pure-kernel dispatcher retained for unit sanity checks.
pub fn dispatch(num: usize, a0: usize, a1: usize, _a2: usize, pid: usize) -> isize {
    match num {
        SYS_GETPID => pid as isize,
        SYS_CLOCK_GETTIME => {
            if a0 != CLOCK_MONOTONIC || a1 == 0 {
                return EINVAL;
            }
            0
        }
        _ => ENOSYS,
    }
}

#[cfg(user_probe)]
pub unsafe fn tests() {
    assert!(dispatch(SYS_GETPID, 0, 0, 0, 7) == 7);
    assert!(dispatch(SYS_CLOCK_GETTIME, CLOCK_MONOTONIC, 0x1000, 0, 7) == 0);
    assert!(dispatch(SYS_CLOCK_GETTIME, 99, 0x1000, 0, 7) == EINVAL);
    assert!(dispatch(SYS_CLOCK_GETTIME, CLOCK_MONOTONIC, 0, 0, 7) == EINVAL);
    assert!(dispatch(SYS_OPENAT, 0, 0, 0, 7) == ENOSYS);
    assert!(dispatch(999, 0, 0, 0, 7) == ENOSYS);

    // Test access_ok with a synthetic 4-level page table + PS=1 huge-page entry.
    let vmm_before = crate::vmm::stats();
    let pml4 = crate::vmm::alloc_frame().unwrap();
    let pdpt = crate::vmm::alloc_frame().unwrap();
    let pd = crate::vmm::alloc_frame().unwrap();
    let pt = crate::vmm::alloc_frame().unwrap();
    let data = crate::vmm::alloc_frame().unwrap();

    // Map 0x40_0000 as Present + User + RO (no W), and 0x20_0000 as 2 MiB PS=1 supervisor.
    (pml4 as *mut u64).write(pdpt as u64 | 7);
    (pdpt as *mut u64).write(pd as u64 | 7);
    (pd as *mut u64).add(1).write(0x20_0000u64 | 0x83); // 2 MiB PS=1, U/S=0
    (pd as *mut u64).add(2).write(pt as u64 | 7); // 0x40_0000..0x60_0000
    (pt as *mut u64).write(data as u64 | 5); // 0x40_0000: P | U, RO

    assert!(!access_ok(pml4, 0, 4, false));
    assert!(!access_ok(pml4, 0x20_0000, 4, false)); // PS=1 supervisor rejected before descent
    assert!(access_ok(pml4, 0x40_0000, 4096, false));
    assert!(!access_ok(pml4, 0x40_0000, 4, true)); // RO rejects write
    assert!(!access_ok(pml4, 0x40_1000, 4, false)); // unmapped
    assert!(!access_ok(pml4, 0x40_0ff0, 32, false)); // crosses mapped -> unmapped
    assert!(!access_ok(pml4, 0xffff_8000_0000_0000, 4, false)); // non-canonical
    assert!(!access_ok(pml4, usize::MAX - 8, 16, false)); // overflow

    for f in [data, pt, pd, pdpt, pml4] {
        crate::vmm::free_frame(f).unwrap();
    }
    assert_eq!(crate::vmm::stats(), vmm_before);
    crate::hal::log("LINUX_ABI_OK\n");
}
