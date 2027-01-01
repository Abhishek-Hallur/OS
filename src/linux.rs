//! Linux x86-64 ABI syscall layer, 4-level page-table `access_ok` user-pointer
//! validation, page-by-page `read_user_cstr`, real `futex`/`poll`/`clone`/`execve`/`wait4`,
//! and VFS/virtual POSIX filesystem syscalls for static `musl`-ABI ELF64 processes.
#![allow(dead_code)]
extern crate alloc;

use crate::elf::{
    vm_brk, vm_mmap_anon, vm_mprotect, vm_munmap, virt_to_phys, ElfProcess, ProcessVm, SpinMutex,
    USER_MAX_VA, USER_MIN_VA,
};
use crate::fs::{BlockDevice, CallerCred, FsError, FsV2, InodeKind, SECTOR_SIZE};
use alloc::{boxed::Box, string::String, sync::Arc, vec, vec::Vec};
use core::arch::asm;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering::*};

pub const SYS_READ: usize = 0;
pub const SYS_WRITE: usize = 1;
pub const SYS_OPEN: usize = 2;
pub const SYS_CLOSE: usize = 3;
pub const SYS_STAT: usize = 4;
pub const SYS_FSTAT: usize = 5;
pub const SYS_POLL: usize = 7;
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
pub const SYS_EXECVE: usize = 59;
pub const SYS_EXIT: usize = 60;
pub const SYS_WAIT4: usize = 61;
pub const SYS_UNAME: usize = 63;
pub const SYS_FCNTL: usize = 72;
pub const SYS_GETCWD: usize = 79;
pub const SYS_CHDIR: usize = 80;
pub const SYS_GETUID: usize = 102;
pub const SYS_GETGID: usize = 104;
pub const SYS_GETEUID: usize = 107;
pub const SYS_GETEGID: usize = 108;
pub const SYS_GETPPID: usize = 110;
pub const SYS_ARCH_PRCTL: usize = 158;
pub const SYS_GETTID: usize = 186;
pub const SYS_FUTEX: usize = 202;
pub const SYS_GETDENTS64: usize = 217;
pub const SYS_SET_TID_ADDRESS: usize = 218;
pub const SYS_CLOCK_GETTIME: usize = 228;
pub const SYS_EXIT_GROUP: usize = 231;
pub const SYS_OPENAT: usize = 257;
pub const SYS_MKDIRAT: usize = 258;
pub const SYS_NEWFSTATAT: usize = 262;
pub const SYS_UNLINKAT: usize = 263;
pub const SYS_SET_ROBUST_LIST: usize = 273;
pub const SYS_DUP3: usize = 292;
pub const SYS_PIPE2: usize = 293;
pub const SYS_RENAMEAT2: usize = 316;
pub const SYS_GETRANDOM: usize = 318;

pub const ENOENT: isize = -2;
pub const EINTR: isize = -4;
pub const EIO: isize = -5;
pub const ENOEXEC: isize = -8;
pub const EBADF: isize = -9;
pub const ECHILD: isize = -10;
pub const EAGAIN: isize = -11;
pub const ENOMEM: isize = -12;
pub const EACCES: isize = -13;
pub const EFAULT: isize = -14;
pub const EEXIST: isize = -17;
pub const ENOTDIR: isize = -20;
pub const EISDIR: isize = -21;
pub const EINVAL: isize = -22;
pub const EMFILE: isize = -24;
pub const ENOTTY: isize = -25;
pub const ENOSPC: isize = -28;
pub const ESPIPE: isize = -29;
pub const EROFS: isize = -30;
pub const EPIPE: isize = -32;
pub const ERANGE: isize = -34;
pub const ENAMETOOLONG: isize = -36;
pub const ENOSYS: isize = -38;
pub const ENOTEMPTY: isize = -39;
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
const AT_REMOVEDIR: usize = 0x200;
const AT_EMPTY_PATH: usize = 0x1000;

const O_ACCMODE: usize = 0x3;
const O_RDONLY: usize = 0x0;
const O_WRONLY: usize = 0x1;
const O_RDWR: usize = 0x2;
const O_CREAT: usize = 0x40;
const O_EXCL: usize = 0x80;
const O_TRUNC: usize = 0x200;
const O_APPEND: usize = 0x400;
const O_NONBLOCK: usize = 0x800;
const O_DIRECTORY: usize = 0x10000;
const O_CLOEXEC: usize = 0x80000;

const POLLIN: i16 = 0x001;
const POLLOUT: i16 = 0x004;
const POLLERR: i16 = 0x008;
const POLLHUP: i16 = 0x010;
const POLLNVAL: i16 = 0x020;

const CLONE_VM: usize = 0x0000_0100;
const CLONE_FS: usize = 0x0000_0200;
const CLONE_FILES: usize = 0x0000_0400;
const CLONE_SIGHAND: usize = 0x0000_0800;
const CLONE_VFORK: usize = 0x0000_4000;
const CLONE_THREAD: usize = 0x0001_0000;
const CLONE_SETTLS: usize = 0x0008_0000;
const CLONE_PARENT_SETTID: usize = 0x0010_0000;
const CLONE_CHILD_CLEARTID: usize = 0x0020_0000;
const CLONE_CHILD_SETTID: usize = 0x0100_0000;

const PATH_MAX: usize = 256;
const MAX_FDS: usize = 32;
const MAX_PIPES: usize = 16;
const MAX_SOCKS: usize = 8;
const PIPE_CAP: usize = 4096;
const SOCK_CAP: usize = 2048;
const STDOUT_CAP: usize = 4096;
const WAITERS_PER_OBJ: usize = 4;
const MAX_FUTEX_WAITERS: usize = 64;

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
const USER_LIMIT_END: usize = (USER_MAX_VA as usize) + 4096;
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

// ============================================================================
// Futex Wait Queue (keyed by physical address `(pte & ADDR_MASK) + (uaddr & 4095)`)
// ============================================================================

#[derive(Clone, Copy)]
struct FutexWaiter {
    used: bool,
    woken: bool,
    phys_key: usize,
    bitset: u32,
    tid: usize,
}

impl FutexWaiter {
    const fn empty() -> Self {
        Self {
            used: false,
            woken: false,
            phys_key: 0,
            bitset: 0,
            tid: 0,
        }
    }
}

static FUTEX_LOCK: AtomicBool = AtomicBool::new(false);
static mut FUTEX_WAITERS: [FutexWaiter; MAX_FUTEX_WAITERS] =
    [const { FutexWaiter::empty() }; MAX_FUTEX_WAITERS];

struct CliSpinGuard(usize);

impl CliSpinGuard {
    fn acquire(lock: &'static AtomicBool) -> Self {
        let flags: usize;
        unsafe { asm!("pushfq; pop {}; cli", out(reg) flags) };
        while lock
            .compare_exchange_weak(false, true, Acquire, Relaxed)
            .is_err()
        {
            core::hint::spin_loop();
        }
        Self(flags)
    }

    fn release(self, lock: &'static AtomicBool) {
        lock.store(false, Release);
        if self.0 & 0x200 != 0 {
            unsafe { asm!("sti") };
        }
    }
}

fn futex_wake_phys(phys_key: usize, max_wake: usize, bitset: u32) -> usize {
    if max_wake == 0 || bitset == 0 {
        return 0;
    }
    let mut tids = [0usize; MAX_FUTEX_WAITERS];
    let mut count = 0usize;
    let g = CliSpinGuard::acquire(&FUTEX_LOCK);
    unsafe {
        let ws = &mut *(&raw mut FUTEX_WAITERS);
        for w in ws.iter_mut() {
            if w.used && !w.woken && w.phys_key == phys_key && (w.bitset & bitset) != 0 {
                w.woken = true;
                tids[count] = w.tid;
                count += 1;
                if count >= max_wake {
                    break;
                }
            }
        }
    }
    g.release(&FUTEX_LOCK);
    for &tid in &tids[..count] {
        crate::sched::wake_task(tid);
    }
    count
}

// ============================================================================
// Kernel VFS Bridge (FsV2 when mounted + virtual /dev, /etc, /bin, / fallback)
// ============================================================================

struct MemVfsBlock {
    data: Vec<u8>,
}

impl MemVfsBlock {
    fn new(sectors: u64) -> Self {
        let mut data = vec![0u8; (sectors as usize) * SECTOR_SIZE];
        data[..18].copy_from_slice(b"LUMA-VM-VOLUME-01\0");
        Self { data }
    }
}

impl BlockDevice for MemVfsBlock {
    fn capacity_sectors(&self) -> u64 {
        (self.data.len() / SECTOR_SIZE) as u64
    }
    fn read_sectors(&mut self, lba: u64, buf: &mut [u8]) -> bool {
        let off = (lba as usize) * SECTOR_SIZE;
        if buf.len() % SECTOR_SIZE != 0 || off + buf.len() > self.data.len() {
            return false;
        }
        buf.copy_from_slice(&self.data[off..off + buf.len()]);
        true
    }
    fn write_sectors(&mut self, lba: u64, buf: &mut [u8]) -> bool {
        let off = (lba as usize) * SECTOR_SIZE;
        if lba < 8 || buf.len() % SECTOR_SIZE != 0 || off + buf.len() > self.data.len() {
            return false;
        }
        self.data[off..off + buf.len()].copy_from_slice(buf);
        true
    }
    fn flush(&mut self) -> bool {
        true
    }
}

enum VfsDev {
    Mem(MemVfsBlock),
    Disk(crate::block::Disk),
}

impl BlockDevice for VfsDev {
    fn capacity_sectors(&self) -> u64 {
        match self {
            Self::Mem(d) => d.capacity_sectors(),
            Self::Disk(d) => d.capacity_sectors(),
        }
    }
    fn read_sectors(&mut self, lba: u64, buf: &mut [u8]) -> bool {
        match self {
            Self::Mem(d) => d.read_sectors(lba, buf),
            Self::Disk(d) => d.read_sectors(lba, buf),
        }
    }
    fn write_sectors(&mut self, lba: u64, buf: &mut [u8]) -> bool {
        match self {
            Self::Mem(d) => d.write_sectors(lba, buf),
            Self::Disk(d) => d.write_sectors(lba, buf),
        }
    }
    fn flush(&mut self) -> bool {
        match self {
            Self::Mem(d) => d.flush(),
            Self::Disk(d) => d.flush(),
        }
    }
}

struct VfsMount {
    fs: FsV2,
    dev: VfsDev,
}

static VFS: SpinMutex<Option<VfsMount>> = SpinMutex::new(None);

fn map_fs_err(e: FsError) -> isize {
    match e {
        FsError::NotFound => ENOENT,
        FsError::AlreadyExists => EEXIST,
        FsError::NotADir => ENOTDIR,
        FsError::IsADir => EISDIR,
        FsError::NotEmpty => ENOTEMPTY,
        FsError::NoSpace => ENOSPC,
        FsError::InvalidPath => EINVAL,
        FsError::NameTooLong => ENAMETOOLONG,
        FsError::PermissionDenied => EACCES,
        FsError::ReadOnly => EROFS,
        FsError::IoError | FsError::Corrupt | FsError::InvalidArchive => EIO,
    }
}

pub fn mount_mem_vfs(sectors: u64) -> Result<(), FsError> {
    let mut dev = MemVfsBlock::new(sectors);
    let fs = FsV2::format(&mut dev)?;
    *VFS.lock() = Some(VfsMount {
        fs,
        dev: VfsDev::Mem(dev),
    });
    Ok(())
}

pub fn unmount_vfs() {
    *VFS.lock() = None;
}

fn builtin_elf(path: &str) -> Option<&'static [u8]> {
    #[cfg(user_probe)]
    {
        match path {
            "/bin/elf_probe" => return Some(include_bytes!("../out/elf_probe.elf")),
            "/bin/elf_suite" => return Some(include_bytes!("../out/elf_suite.elf")),
            _ => {}
        }
    }
    let _ = path;
    None
}

// ============================================================================
// Shared File Table, Pipes, Sockets, Signals & Task Struct
// ============================================================================

#[derive(Clone, Copy, PartialEq, Eq)]
enum FdKind {
    Empty,
    Stdin,
    Stdout,
    Stderr,
    DevNull,
    DevUrandom,
    DirVirtual,
    WelcomeFile,
    BuiltinElf,
    VfsFile,
    VfsDir,
    PipeRead(usize),
    PipeWrite(usize),
    Socket(usize),
    IpcEndpoint { channel: u8, side: u8 },
}

#[derive(Clone)]
struct FdEntry {
    kind: FdKind,
    pos: usize,
    fd_flags: u32,
    status_flags: u32,
    path: String,
}

impl FdEntry {
    const fn empty() -> Self {
        Self {
            kind: FdKind::Empty,
            pos: 0,
            fd_flags: 0,
            status_flags: 0,
            path: String::new(),
        }
    }
}

struct PipeBuf {
    readers: u16,
    writers: u16,
    head: usize,
    len: usize,
    waiters: [usize; WAITERS_PER_OBJ],
    data: [u8; PIPE_CAP],
}

impl PipeBuf {
    fn new() -> Self {
        Self {
            readers: 1,
            writers: 1,
            head: 0,
            len: 0,
            waiters: [0; WAITERS_PER_OBJ],
            data: [0; PIPE_CAP],
        }
    }

    fn add_waiter(&mut self, tid: usize) {
        if tid != 0 && !self.waiters.contains(&tid) {
            if let Some(s) = self.waiters.iter_mut().find(|w| **w == 0) {
                *s = tid;
            }
        }
    }

    fn remove_waiter(&mut self, tid: usize) {
        for w in &mut self.waiters {
            if *w == tid {
                *w = 0;
            }
        }
    }

    fn take_waiters(&mut self) -> [usize; WAITERS_PER_OBJ] {
        let out = self.waiters;
        self.waiters = [0; WAITERS_PER_OBJ];
        out
    }
}

struct SockState {
    sock_type: u8,
    connected: bool,
    peer_port: u16,
    rx_head: usize,
    rx_len: usize,
    waiters: [usize; WAITERS_PER_OBJ],
    rx_buf: [u8; SOCK_CAP],
}

impl SockState {
    fn new(sock_type: u8) -> Self {
        Self {
            sock_type,
            connected: false,
            peer_port: 0,
            rx_head: 0,
            rx_len: 0,
            waiters: [0; WAITERS_PER_OBJ],
            rx_buf: [0; SOCK_CAP],
        }
    }

    fn add_waiter(&mut self, tid: usize) {
        if tid != 0 && !self.waiters.contains(&tid) {
            if let Some(s) = self.waiters.iter_mut().find(|w| **w == 0) {
                *s = tid;
            }
        }
    }

    fn remove_waiter(&mut self, tid: usize) {
        for w in &mut self.waiters {
            if *w == tid {
                *w = 0;
            }
        }
    }

    fn take_waiters(&mut self) -> [usize; WAITERS_PER_OBJ] {
        let out = self.waiters;
        self.waiters = [0; WAITERS_PER_OBJ];
        out
    }
}

fn wake_waiters(w: &[usize; WAITERS_PER_OBJ]) {
    for &tid in w {
        if tid != 0 {
            crate::sched::wake_task(tid);
        }
    }
}

struct FileTable {
    fds: [FdEntry; MAX_FDS],
    pipes: [Option<Box<PipeBuf>>; MAX_PIPES],
    socks: [Option<Box<SockState>>; MAX_SOCKS],
    cwd: String,
    extra_stdout: Vec<u8>,
}

impl FileTable {
    fn new() -> Self {
        let mut fds = [const { FdEntry::empty() }; MAX_FDS];
        fds[0].kind = FdKind::Stdin;
        fds[1].kind = FdKind::Stdout;
        fds[2].kind = FdKind::Stderr;
        Self {
            fds,
            pipes: [const { None }; MAX_PIPES],
            socks: [const { None }; MAX_SOCKS],
            cwd: String::from("/"),
            extra_stdout: Vec::new(),
        }
    }

    fn clone_table(&mut self) -> Self {
        let mut fds = [const { FdEntry::empty() }; MAX_FDS];
        for i in 0..MAX_FDS {
            fds[i] = self.fds[i].clone();
            match fds[i].kind {
                FdKind::PipeRead(p) => {
                    if let Some(pb) = self.pipes[p].as_mut() {
                        pb.readers = pb.readers.saturating_add(1);
                    }
                }
                FdKind::PipeWrite(p) => {
                    if let Some(pb) = self.pipes[p].as_mut() {
                        pb.writers = pb.writers.saturating_add(1);
                    }
                }
                _ => {}
            }
        }
        Self {
            fds,
            pipes: [const { None }; MAX_PIPES],
            socks: [const { None }; MAX_SOCKS],
            cwd: self.cwd.clone(),
            extra_stdout: Vec::new(),
        }
    }

    fn alloc_fd_from(&self, min_fd: usize) -> Option<usize> {
        (min_fd..MAX_FDS).find(|&i| self.fds[i].kind == FdKind::Empty)
    }

    fn clone_fd_ref(&mut self, kind: FdKind) {
        match kind {
            FdKind::PipeRead(p) => {
                if let Some(pb) = self.pipes[p].as_mut() {
                    pb.readers = pb.readers.saturating_add(1);
                }
            }
            FdKind::PipeWrite(p) => {
                if let Some(pb) = self.pipes[p].as_mut() {
                    pb.writers = pb.writers.saturating_add(1);
                }
            }
            _ => {}
        }
    }

    fn close_fd(&mut self, fd: usize) -> (isize, [usize; WAITERS_PER_OBJ]) {
        if fd >= MAX_FDS || self.fds[fd].kind == FdKind::Empty {
            return (EBADF, [0; WAITERS_PER_OBJ]);
        }
        let kind = self.fds[fd].kind;
        self.fds[fd] = FdEntry::empty();
        let mut to_wake = [0usize; WAITERS_PER_OBJ];
        match kind {
            FdKind::PipeRead(p) => {
                if let Some(pb) = self.pipes[p].as_mut() {
                    pb.readers = pb.readers.saturating_sub(1);
                    to_wake = pb.take_waiters();
                    if pb.readers == 0 && pb.writers == 0 {
                        self.pipes[p] = None;
                    }
                }
            }
            FdKind::PipeWrite(p) => {
                if let Some(pb) = self.pipes[p].as_mut() {
                    pb.writers = pb.writers.saturating_sub(1);
                    to_wake = pb.take_waiters();
                    if pb.readers == 0 && pb.writers == 0 {
                        self.pipes[p] = None;
                    }
                }
            }
            FdKind::Socket(s) => {
                if let Some(sock) = self.socks[s].as_mut() {
                    to_wake = sock.take_waiters();
                }
                self.socks[s] = None;
            }
            FdKind::IpcEndpoint { channel, side } => unsafe {
                crate::ipc::close_endpoint(channel, side);
            },
            _ => {}
        }
        (0, to_wake)
    }

    fn close_cloexec(&mut self) {
        for fd in 0..MAX_FDS {
            if self.fds[fd].kind != FdKind::Empty && (self.fds[fd].fd_flags & 1) != 0 {
                let (_, w) = self.close_fd(fd);
                wake_waiters(&w);
            }
        }
    }

    fn resolve_dirfd_path(&self, dirfd: isize, rel: &str) -> Result<String, isize> {
        let base = if rel.starts_with('/') {
            "/"
        } else if dirfd == AT_FDCWD {
            self.cwd.as_str()
        } else if dirfd < 0 || (dirfd as usize) >= MAX_FDS {
            return Err(EBADF);
        } else {
            let e = &self.fds[dirfd as usize];
            if !matches!(e.kind, FdKind::DirVirtual | FdKind::VfsDir) {
                return Err(EBADF);
            }
            e.path.as_str()
        };
        crate::fs::normalize_path(base, rel).map_err(map_fs_err)
    }
}

impl Drop for FileTable {
    fn drop(&mut self) {
        for fd in 0..MAX_FDS {
            if self.fds[fd].kind != FdKind::Empty {
                let (_, w) = self.close_fd(fd);
                wake_waiters(&w);
            }
        }
    }
}

#[derive(Clone)]
struct SignalTable {
    sig_mask: u64,
    sig_handlers: [[u64; 4]; 65],
}

impl SignalTable {
    fn new() -> Self {
        Self {
            sig_mask: 0,
            sig_handlers: [[0; 4]; 65],
        }
    }
}

pub struct LinuxTask {
    pub pid: usize,
    pub tid: usize,
    pub tgid: usize,
    pub cr3: usize,
    vm: Arc<SpinMutex<ProcessVm>>,
    files: Arc<SpinMutex<FileTable>>,
    sig: Arc<SpinMutex<SignalTable>>,
    clear_child_tid: usize,
    robust_head: usize,
    fs_base: u64,
    is_clone_thread: bool,
    pub stdout_buf: Vec<u8>,
    pub exit_code: Option<isize>,
}

pub unsafe fn drop_boxed_task(ptr: usize) {
    if ptr != 0 {
        drop(Box::from_raw(ptr as *mut LinuxTask));
    }
}

impl LinuxTask {
    pub fn new(proc: *mut ElfProcess, pid: usize) -> Self {
        let ep = unsafe { &*proc };
        Self {
            pid,
            tid: pid,
            tgid: pid,
            cr3: ep.root_pml4,
            vm: ep.vm.clone(),
            files: Arc::new(SpinMutex::new(FileTable::new())),
            sig: Arc::new(SpinMutex::new(SignalTable::new())),
            clear_child_tid: 0,
            robust_head: 0,
            fs_base: 0,
            is_clone_thread: false,
            stdout_buf: Vec::with_capacity(256),
            exit_code: None,
        }
    }

    fn close_fd(&mut self, fd: usize) -> isize {
        let (rc, w) = self.files.lock().close_fd(fd);
        wake_waiters(&w);
        rc
    }

    unsafe fn sys_read(&mut self, fd: usize, buf: usize, count: usize) -> isize {
        if !access_ok(self.cr3, buf, count, true) {
            return EFAULT;
        }
        let my_tid = crate::sched::current_id();
        loop {
            crate::sched::prepare_block();
            let (kind, pos, status_flags, path) = {
                let f = self.files.lock();
                if fd >= MAX_FDS || f.fds[fd].kind == FdKind::Empty {
                    return EBADF;
                }
                let e = &f.fds[fd];
                (e.kind, e.pos, e.status_flags, e.path.clone())
            };
            if count == 0 {
                return 0;
            }
            match kind {
                FdKind::Stdin | FdKind::DevNull => return 0,
                FdKind::Stdout | FdKind::Stderr | FdKind::DirVirtual | FdKind::VfsDir => {
                    return EISDIR;
                }
                FdKind::DevUrandom => {
                    let mut tmp = [0u8; 256];
                    let mut done = 0usize;
                    while done < count {
                        let take = (count - done).min(tmp.len());
                        crate::crypto::fill_random(&mut tmp[..take]);
                        core::ptr::copy_nonoverlapping(tmp.as_ptr(), (buf + done) as *mut u8, take);
                        done += take;
                    }
                    return count as isize;
                }
                FdKind::WelcomeFile => {
                    if pos >= WELCOME_FILE.len() {
                        return 0;
                    }
                    let take = (WELCOME_FILE.len() - pos).min(count);
                    core::ptr::copy_nonoverlapping(
                        WELCOME_FILE.as_ptr().add(pos),
                        buf as *mut u8,
                        take,
                    );
                    self.files.lock().fds[fd].pos = pos + take;
                    return take as isize;
                }
                FdKind::BuiltinElf => {
                    let Some(bytes) = builtin_elf(&path) else {
                        return EBADF;
                    };
                    if pos >= bytes.len() {
                        return 0;
                    }
                    let take = (bytes.len() - pos).min(count);
                    core::ptr::copy_nonoverlapping(bytes.as_ptr().add(pos), buf as *mut u8, take);
                    self.files.lock().fds[fd].pos = pos + take;
                    return take as isize;
                }
                FdKind::VfsFile => {
                    let mut tmp = vec![0u8; count.min(16384)];
                    let mut vfs_g = VFS.lock();
                    let Some(m) = vfs_g.as_mut() else {
                        return EIO;
                    };
                    let n = match m.fs.read_at(&mut m.dev, "/", &path, pos as u64, &mut tmp, CallerCred::ROOT) {
                        Ok(n) => n,
                        Err(e) => return map_fs_err(e),
                    };
                    drop(vfs_g);
                    if n > 0 {
                        core::ptr::copy_nonoverlapping(tmp.as_ptr(), buf as *mut u8, n);
                        self.files.lock().fds[fd].pos = pos + n;
                    }
                    return n as isize;
                }
                FdKind::PipeRead(p) => {
                    let mut should_block = false;
                    let res = {
                        let mut f = self.files.lock();
                        let Some(pipe) = f.pipes[p].as_mut() else {
                            return EBADF;
                        };
                        if pipe.len == 0 {
                            if pipe.writers == 0 {
                                Ok(0usize)
                            } else if (status_flags & O_NONBLOCK as u32) != 0 || my_tid < 2 {
                                Err(EAGAIN)
                            } else {
                                pipe.add_waiter(my_tid);
                                should_block = true;
                                Err(EAGAIN)
                            }
                        } else {
                            let take = pipe.len.min(count);
                            for i in 0..take {
                                let b = pipe.data[(pipe.head + i) % PIPE_CAP];
                                ((buf + i) as *mut u8).write(b);
                            }
                            pipe.head = (pipe.head + take) % PIPE_CAP;
                            pipe.len -= take;
                            let w = pipe.take_waiters();
                            drop(f);
                            wake_waiters(&w);
                            return take as isize;
                        }
                    };
                    if !should_block {
                        return match res {
                            Ok(n) => n as isize,
                            Err(e) => e,
                        };
                    }
                    let _ = crate::sched::commit_block(None);
                    {
                        let mut f = self.files.lock();
                        if let Some(pipe) = f.pipes[p].as_mut() {
                            pipe.remove_waiter(my_tid);
                        }
                    }
                    if crate::sched::is_kill_pending_current() {
                        return EINTR;
                    }
                }
                FdKind::PipeWrite(_) | FdKind::Empty => return EBADF,
                FdKind::Socket(s) => {
                    let mut f = self.files.lock();
                    let Some(sock) = f.socks[s].as_mut() else {
                        return EBADF;
                    };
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
                    return take as isize;
                }
                FdKind::IpcEndpoint { channel, side } => {
                    let mut tmp = [0u8; crate::ipc::MAX_MSG_BYTES];
                    let max = count.min(tmp.len());
                    let timeout = if (status_flags & O_NONBLOCK as u32) != 0 {
                        0
                    } else {
                        crate::ipc::MAX_WAIT_TICKS
                    };
                    return match crate::ipc::recv(channel, side, &mut tmp[..max], timeout) {
                        Ok((n, _)) => {
                            if n > 0 {
                                core::ptr::copy_nonoverlapping(tmp.as_ptr(), buf as *mut u8, n);
                            }
                            n as isize
                        }
                        Err(e) => e,
                    };
                }
            }
        }
    }

    unsafe fn sys_write(&mut self, fd: usize, buf: usize, count: usize) -> isize {
        if !access_ok(self.cr3, buf, count, false) {
            return EFAULT;
        }
        let (kind, pos, status_flags, path) = {
            let f = self.files.lock();
            if fd >= MAX_FDS || f.fds[fd].kind == FdKind::Empty {
                return EBADF;
            }
            let e = &f.fds[fd];
            (e.kind, e.pos, e.status_flags, e.path.clone())
        };
        if count == 0 {
            return 0;
        }
        let src = core::slice::from_raw_parts(buf as *const u8, count);
        match kind {
            FdKind::Stdout | FdKind::Stderr => {
                if !self.is_clone_thread {
                    let space = STDOUT_CAP.saturating_sub(self.stdout_buf.len());
                    let keep = count.min(space);
                    if keep > 0 {
                        self.stdout_buf.extend_from_slice(&src[..keep]);
                    }
                } else {
                    let mut f = self.files.lock();
                    let space = STDOUT_CAP.saturating_sub(f.extra_stdout.len());
                    let keep = count.min(space);
                    if keep > 0 {
                        f.extra_stdout.extend_from_slice(&src[..keep]);
                    }
                }
                count as isize
            }
            FdKind::DevNull => count as isize,
            FdKind::VfsFile => {
                let mut vfs_g = VFS.lock();
                let Some(m) = vfs_g.as_mut() else {
                    return EIO;
                };
                let write_off = if (status_flags & O_APPEND as u32) != 0 {
                    match m.fs.stat(&mut m.dev, "/", &path, CallerCred::ROOT) {
                        Ok(info) => info.size,
                        Err(e) => return map_fs_err(e),
                    }
                } else {
                    pos as u64
                };
                let n = match m.fs.write_at(&mut m.dev, "/", &path, write_off, src, CallerCred::ROOT) {
                    Ok(n) => n,
                    Err(e) => return map_fs_err(e),
                };
                drop(vfs_g);
                self.files.lock().fds[fd].pos = write_off as usize + n;
                n as isize
            }
            FdKind::PipeWrite(p) => {
                let (res, waiters) = {
                    let mut f = self.files.lock();
                    let Some(pipe) = f.pipes[p].as_mut() else {
                        return EBADF;
                    };
                    if pipe.readers == 0 {
                        (Err(EPIPE), [0; WAITERS_PER_OBJ])
                    } else {
                        let space = PIPE_CAP - pipe.len;
                        if space == 0 {
                            (Err(EAGAIN), [0; WAITERS_PER_OBJ])
                        } else {
                            let take = count.min(space);
                            for (i, &b) in src[..take].iter().enumerate() {
                                let idx = (pipe.head + pipe.len + i) % PIPE_CAP;
                                pipe.data[idx] = b;
                            }
                            pipe.len += take;
                            (Ok(take), pipe.take_waiters())
                        }
                    }
                };
                wake_waiters(&waiters);
                match res {
                    Ok(n) => n as isize,
                    Err(e) => e,
                }
            }
            FdKind::Socket(s) => {
                let (res, waiters) = {
                    let mut f = self.files.lock();
                    let Some(sock) = f.socks[s].as_mut() else {
                        return EBADF;
                    };
                    if !sock.connected {
                        (Err(ENOTCONN), [0; WAITERS_PER_OBJ])
                    } else {
                        let space = SOCK_CAP - sock.rx_len;
                        if space == 0 {
                            (Err(EAGAIN), [0; WAITERS_PER_OBJ])
                        } else {
                            let take = count.min(space);
                            for (i, &b) in src[..take].iter().enumerate() {
                                let idx = (sock.rx_head + sock.rx_len + i) % SOCK_CAP;
                                sock.rx_buf[idx] = b;
                            }
                            sock.rx_len += take;
                            (Ok(take), sock.take_waiters())
                        }
                    }
                };
                wake_waiters(&waiters);
                match res {
                    Ok(n) => n as isize,
                    Err(e) => e,
                }
            }
            FdKind::IpcEndpoint { channel, side } => {
                match crate::ipc::send(channel, side, src, None) {
                    Ok(n) => n as isize,
                    Err(e) => e,
                }
            }
            _ => EBADF,
        }
    }

    fn fill_stat_raw(ino: u64, mode: u32, size: i64, nlink: u64) -> [u8; 144] {
        let mut st = [0u8; 144];
        st[0..8].copy_from_slice(&1u64.to_le_bytes()); // st_dev
        st[8..16].copy_from_slice(&ino.to_le_bytes()); // st_ino
        st[16..24].copy_from_slice(&nlink.to_le_bytes()); // st_nlink
        st[24..28].copy_from_slice(&mode.to_le_bytes());
        st[48..56].copy_from_slice(&size.to_le_bytes());
        st[56..64].copy_from_slice(&4096i64.to_le_bytes());
        st[64..72].copy_from_slice(&(((size.max(0) as u64).div_ceil(512)) as i64).to_le_bytes());
        st
    }

    fn stat_virtual(kind: FdKind, path: &str) -> [u8; 144] {
        match kind {
            FdKind::Stdin | FdKind::Stdout | FdKind::Stderr | FdKind::DevNull | FdKind::DevUrandom => {
                Self::fill_stat_raw(1, 0o020000 | 0o666, 0, 1)
            }
            FdKind::PipeRead(_) | FdKind::PipeWrite(_) => {
                Self::fill_stat_raw(1, 0o010000 | 0o600, 0, 1)
            }
            FdKind::Socket(_) | FdKind::IpcEndpoint { .. } => {
                Self::fill_stat_raw(1, 0o140000 | 0o600, 0, 1)
            }
            FdKind::DirVirtual => Self::fill_stat_raw(1, 0o040000 | 0o755, 0, 2),
            FdKind::WelcomeFile => {
                Self::fill_stat_raw(2, 0o100000 | 0o444, WELCOME_FILE.len() as i64, 1)
            }
            FdKind::BuiltinElf => {
                let sz = builtin_elf(path).map_or(0, |b| b.len() as i64);
                Self::fill_stat_raw(3, 0o100000 | 0o555, sz, 1)
            }
            _ => [0u8; 144],
        }
    }

    fn lookup_virtual_kind(canon: &str) -> Option<(FdKind, &'static str)> {
        match canon {
            "/dev/null" => Some((FdKind::DevNull, "/dev/null")),
            "/dev/urandom" | "/dev/random" => Some((FdKind::DevUrandom, "/dev/urandom")),
            "/etc/welcome.txt" | "/Welcome.txt" | "/hello.txt" => {
                Some((FdKind::WelcomeFile, "/etc/welcome.txt"))
            }
            "/dev" => Some((FdKind::DirVirtual, "/dev")),
            "/etc" => Some((FdKind::DirVirtual, "/etc")),
            "/bin" => Some((FdKind::DirVirtual, "/bin")),
            "/" => Some((FdKind::DirVirtual, "/")),
            p if builtin_elf(p).is_some() => Some((FdKind::BuiltinElf, "")),
            _ => None,
        }
    }

    unsafe fn sys_openat(&mut self, dirfd: isize, path_ptr: usize, flags: usize, mode: usize) -> isize {
        let mut path_buf = [0u8; PATH_MAX];
        let len = match read_user_cstr(self.cr3, path_ptr, &mut path_buf) {
            Ok(n) => n,
            Err(e) => return e,
        };
        let raw_path = match core::str::from_utf8(&path_buf[..len]) {
            Ok(s) => s,
            Err(_) => return EINVAL,
        };
        let canon = match self.files.lock().resolve_dirfd_path(dirfd, raw_path) {
            Ok(p) => p,
            Err(e) => return e,
        };

        let acc = flags & O_ACCMODE;
        if let Some((vkind, fixed_path)) = Self::lookup_virtual_kind(&canon) {
            if matches!(vkind, FdKind::DirVirtual) {
                let mut f = self.files.lock();
                let Some(fd) = f.alloc_fd_from(0) else {
                    return EMFILE;
                };
                f.fds[fd] = FdEntry {
                    kind: FdKind::DirVirtual,
                    pos: 0,
                    fd_flags: if (flags & O_CLOEXEC) != 0 { 1 } else { 0 },
                    status_flags: (flags & (O_APPEND | O_NONBLOCK)) as u32,
                    path: canon,
                };
                return fd as isize;
            }
            if (flags & O_DIRECTORY) != 0 {
                return ENOTDIR;
            }
            if (flags & (O_CREAT | O_EXCL)) == (O_CREAT | O_EXCL) {
                return EEXIST;
            }
            let stored = if fixed_path.is_empty() {
                canon
            } else {
                String::from(fixed_path)
            };
            let mut f = self.files.lock();
            let Some(fd) = f.alloc_fd_from(0) else {
                return EMFILE;
            };
            f.fds[fd] = FdEntry {
                kind: vkind,
                pos: 0,
                fd_flags: if (flags & O_CLOEXEC) != 0 { 1 } else { 0 },
                status_flags: (flags & (O_APPEND | O_NONBLOCK)) as u32,
                path: stored,
            };
            return fd as isize;
        }

        // Fall through to FsV2 if mounted
        let mut vfs_g = VFS.lock();
        let Some(m) = vfs_g.as_mut() else {
            return ENOENT;
        };
        let stat_res = m.fs.stat(&mut m.dev, "/", &canon, CallerCred::ROOT);
        let kind = match stat_res {
            Ok(info) => {
                if (flags & (O_CREAT | O_EXCL)) == (O_CREAT | O_EXCL) {
                    return EEXIST;
                }
                if info.kind == InodeKind::Dir {
                    if acc != O_RDONLY {
                        return EISDIR;
                    }
                    FdKind::VfsDir
                } else {
                    if (flags & O_DIRECTORY) != 0 {
                        return ENOTDIR;
                    }
                    if (flags & O_TRUNC) != 0 && (acc == O_WRONLY || acc == O_RDWR) {
                        if let Err(e) = m.fs.truncate(&mut m.dev, "/", &canon, 0, CallerCred::ROOT) {
                            return map_fs_err(e);
                        }
                    }
                    FdKind::VfsFile
                }
            }
            Err(FsError::NotFound) if (flags & O_CREAT) != 0 && (flags & O_DIRECTORY) == 0 => {
                let fmode = if mode == 0 { 0o644 } else { (mode & 0o777) as u16 };
                if let Err(e) = m.fs.create_file(&mut m.dev, "/", &canon, fmode, CallerCred::ROOT) {
                    return map_fs_err(e);
                }
                FdKind::VfsFile
            }
            Err(e) => return map_fs_err(e),
        };
        drop(vfs_g);

        let mut f = self.files.lock();
        let Some(fd) = f.alloc_fd_from(0) else {
            return EMFILE;
        };
        f.fds[fd] = FdEntry {
            kind,
            pos: 0,
            fd_flags: if (flags & O_CLOEXEC) != 0 { 1 } else { 0 },
            status_flags: (flags & (O_APPEND | O_NONBLOCK)) as u32,
            path: canon,
        };
        fd as isize
    }

    unsafe fn sys_stat_path(&self, dirfd: isize, path_ptr: usize, statbuf: usize, flags: usize) -> isize {
        if (flags & AT_EMPTY_PATH) != 0 && dirfd >= 0 {
            let mut path_buf = [0u8; 4];
            if read_user_cstr(self.cr3, path_ptr, &mut path_buf) == Ok(0) {
                return self.sys_fstat(dirfd as usize, statbuf);
            }
        }
        let mut path_buf = [0u8; PATH_MAX];
        let len = match read_user_cstr(self.cr3, path_ptr, &mut path_buf) {
            Ok(n) => n,
            Err(e) => return e,
        };
        let raw_path = match core::str::from_utf8(&path_buf[..len]) {
            Ok(s) => s,
            Err(_) => return EINVAL,
        };
        let canon = match self.files.lock().resolve_dirfd_path(dirfd, raw_path) {
            Ok(p) => p,
            Err(e) => return e,
        };
        if let Some((vkind, fixed)) = Self::lookup_virtual_kind(&canon) {
            let p = if fixed.is_empty() { canon.as_str() } else { fixed };
            let st = Self::stat_virtual(vkind, p);
            return if copy_to_user(self.cr3, statbuf, &st).is_err() {
                EFAULT
            } else {
                0
            };
        }
        let mut vfs_g = VFS.lock();
        let Some(m) = vfs_g.as_mut() else {
            return ENOENT;
        };
        let info = match m.fs.stat(&mut m.dev, "/", &canon, CallerCred::ROOT) {
            Ok(i) => i,
            Err(e) => return map_fs_err(e),
        };
        drop(vfs_g);
        let type_bits: u32 = match info.kind {
            InodeKind::Dir => 0o040000,
            InodeKind::File => 0o100000,
            InodeKind::Symlink => 0o120000,
            InodeKind::Free => 0,
        };
        let st = Self::fill_stat_raw(
            info.ino as u64,
            type_bits | (info.mode as u32 & 0o7777),
            info.size as i64,
            info.nlink as u64,
        );
        if copy_to_user(self.cr3, statbuf, &st).is_err() {
            return EFAULT;
        }
        0
    }

    unsafe fn sys_fstat(&self, fd: usize, statbuf: usize) -> isize {
        let (kind, path) = {
            let f = self.files.lock();
            if fd >= MAX_FDS || f.fds[fd].kind == FdKind::Empty {
                return EBADF;
            }
            (f.fds[fd].kind, f.fds[fd].path.clone())
        };
        let st = match kind {
            FdKind::VfsFile | FdKind::VfsDir => {
                let mut vfs_g = VFS.lock();
                let Some(m) = vfs_g.as_mut() else {
                    return EIO;
                };
                let info = match m.fs.stat(&mut m.dev, "/", &path, CallerCred::ROOT) {
                    Ok(i) => i,
                    Err(e) => return map_fs_err(e),
                };
                let type_bits: u32 = if info.kind == InodeKind::Dir {
                    0o040000
                } else {
                    0o100000
                };
                Self::fill_stat_raw(
                    info.ino as u64,
                    type_bits | (info.mode as u32 & 0o7777),
                    info.size as i64,
                    info.nlink as u64,
                )
            }
            _ => Self::stat_virtual(kind, &path),
        };
        if copy_to_user(self.cr3, statbuf, &st).is_err() {
            return EFAULT;
        }
        0
    }

    fn sys_lseek(&mut self, fd: usize, offset: isize, whence: usize) -> isize {
        let (kind, pos, path) = {
            let f = self.files.lock();
            if fd >= MAX_FDS || f.fds[fd].kind == FdKind::Empty {
                return EBADF;
            }
            (f.fds[fd].kind, f.fds[fd].pos, f.fds[fd].path.clone())
        };
        match kind {
            FdKind::PipeRead(_)
            | FdKind::PipeWrite(_)
            | FdKind::Socket(_)
            | FdKind::IpcEndpoint { .. }
            | FdKind::Stdin
            | FdKind::Stdout
            | FdKind::Stderr => ESPIPE,
            FdKind::DevNull | FdKind::DevUrandom => 0,
            FdKind::WelcomeFile | FdKind::BuiltinElf | FdKind::VfsFile => {
                let len = match kind {
                    FdKind::WelcomeFile => WELCOME_FILE.len() as isize,
                    FdKind::BuiltinElf => builtin_elf(&path).map_or(0, |b| b.len() as isize),
                    FdKind::VfsFile => {
                        let mut vfs_g = VFS.lock();
                        let Some(m) = vfs_g.as_mut() else {
                            return EIO;
                        };
                        match m.fs.stat(&mut m.dev, "/", &path, CallerCred::ROOT) {
                            Ok(i) => i.size as isize,
                            Err(e) => return map_fs_err(e),
                        }
                    }
                    _ => 0,
                };
                let base = match whence {
                    SEEK_SET => 0isize,
                    SEEK_CUR => pos as isize,
                    SEEK_END => len,
                    _ => return EINVAL,
                };
                let Some(next) = base.checked_add(offset) else {
                    return EINVAL;
                };
                if next < 0 {
                    return EINVAL;
                }
                self.files.lock().fds[fd].pos = next as usize;
                next
            }
            FdKind::DirVirtual | FdKind::VfsDir | FdKind::Empty => EINVAL,
        }
    }

    unsafe fn sys_readv_writev(&mut self, fd: usize, iov_ptr: usize, iovcnt: usize, is_write: bool) -> isize {
        if iovcnt > 1024 {
            return EINVAL;
        }
        {
            let f = self.files.lock();
            if fd >= MAX_FDS || f.fds[fd].kind == FdKind::Empty {
                return EBADF;
            }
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

    unsafe fn sys_pipe2(&mut self, pipefd_ptr: usize, flags: usize) -> isize {
        if (flags & !(O_CLOEXEC | O_NONBLOCK)) != 0 {
            return EINVAL;
        }
        if !access_ok(self.cr3, pipefd_ptr, 8, true) {
            return EFAULT;
        }
        let mut f = self.files.lock();
        let Some(p) = f.pipes.iter().position(|p| p.is_none()) else {
            return EMFILE;
        };
        let Some(rfd) = f.alloc_fd_from(0) else {
            return EMFILE;
        };
        let Some(wfd) = f.alloc_fd_from(rfd + 1) else {
            return EMFILE;
        };
        f.pipes[p] = Some(Box::new(PipeBuf::new()));
        let fd_flags = if (flags & O_CLOEXEC) != 0 { 1 } else { 0 };
        let st_flags = if (flags & O_NONBLOCK) != 0 { O_NONBLOCK as u32 } else { 0 };
        f.fds[rfd] = FdEntry {
            kind: FdKind::PipeRead(p),
            pos: 0,
            fd_flags,
            status_flags: st_flags,
            path: String::new(),
        };
        f.fds[wfd] = FdEntry {
            kind: FdKind::PipeWrite(p),
            pos: 0,
            fd_flags,
            status_flags: st_flags,
            path: String::new(),
        };
        drop(f);
        let out = pipefd_ptr as *mut i32;
        out.write(rfd as i32);
        out.add(1).write(wfd as i32);
        0
    }

    fn sys_dup(&mut self, oldfd: usize, min_fd: usize, cloexec: bool) -> isize {
        let mut f = self.files.lock();
        if oldfd >= MAX_FDS || f.fds[oldfd].kind == FdKind::Empty {
            return EBADF;
        }
        let Some(newfd) = f.alloc_fd_from(min_fd) else {
            return EMFILE;
        };
        let mut entry = f.fds[oldfd].clone();
        if cloexec {
            entry.fd_flags |= 1;
        }
        f.clone_fd_ref(entry.kind);
        f.fds[newfd] = entry;
        newfd as isize
    }

    fn sys_dup3(&mut self, oldfd: usize, newfd: usize, flags: usize, reject_same: bool) -> isize {
        if (flags & !O_CLOEXEC) != 0 {
            return EINVAL;
        }
        if oldfd >= MAX_FDS || newfd >= MAX_FDS {
            return EBADF;
        }
        let mut f = self.files.lock();
        if f.fds[oldfd].kind == FdKind::Empty {
            return EBADF;
        }
        if oldfd == newfd {
            return if reject_same { EINVAL } else { newfd as isize };
        }
        let mut w = [0; WAITERS_PER_OBJ];
        if f.fds[newfd].kind != FdKind::Empty {
            let (_, wake) = f.close_fd(newfd);
            w = wake;
        }
        let mut entry = f.fds[oldfd].clone();
        entry.fd_flags = if (flags & O_CLOEXEC) != 0 { 1 } else { 0 };
        f.clone_fd_ref(entry.kind);
        f.fds[newfd] = entry;
        drop(f);
        wake_waiters(&w);
        newfd as isize
    }

    unsafe fn sys_poll(&mut self, fds_ptr: usize, nfds: usize, timeout_ms: isize) -> isize {
        if nfds > 64 {
            return EINVAL;
        }
        if nfds == 0 {
            if timeout_ms > 0 {
                let ticks_req = (timeout_ms as u64).div_ceil(10).max(1);
                let dl = crate::hal::ticks().saturating_add(ticks_req);
                crate::sched::prepare_block();
                let _ = crate::sched::commit_block(Some(dl));
            }
            return 0;
        }
        let bytes = nfds * 8;
        if !access_ok(self.cr3, fds_ptr, bytes, true) {
            return EFAULT;
        }
        let deadline = if timeout_ms < 0 {
            None
        } else if timeout_ms == 0 {
            Some(0)
        } else {
            let ticks_req = (timeout_ms as u64).div_ceil(10).max(1);
            Some(crate::hal::ticks().saturating_add(ticks_req))
        };
        let my_tid = crate::sched::current_id();

        loop {
            crate::sched::prepare_block();
            let mut ready_cnt = 0isize;
            let mut ipc_regs: [(u8, u8); 16] = [(0, 0); 16];
            let mut ipc_reg_n = 0usize;

            {
                let mut f = self.files.lock();
                for i in 0..nfds {
                    let entry_ptr = (fds_ptr + i * 8) as *mut u8;
                    let fd = (entry_ptr as *const i32).read();
                    let events = (entry_ptr.add(4) as *const i16).read();
                    let mut revents: i16 = 0;

                    if fd < 0 {
                        revents = 0;
                    } else if (fd as usize) >= MAX_FDS || f.fds[fd as usize].kind == FdKind::Empty {
                        revents = POLLNVAL;
                    } else {
                        match f.fds[fd as usize].kind {
                            FdKind::Stdout | FdKind::Stderr | FdKind::DevNull => {
                                revents = events & POLLOUT;
                            }
                            FdKind::Stdin => {
                                revents = 0;
                            }
                            FdKind::DevUrandom
                            | FdKind::WelcomeFile
                            | FdKind::BuiltinElf
                            | FdKind::VfsFile => {
                                revents = events & (POLLIN | POLLOUT);
                            }
                            FdKind::DirVirtual | FdKind::VfsDir => {
                                revents = events & POLLIN;
                            }
                            FdKind::PipeRead(p) => {
                                if let Some(pb) = f.pipes[p].as_mut() {
                                    if pb.len > 0 || pb.writers == 0 {
                                        revents |= events & POLLIN;
                                    }
                                    if pb.writers == 0 {
                                        revents |= POLLHUP;
                                    }
                                    if revents == 0 && timeout_ms != 0 {
                                        pb.add_waiter(my_tid);
                                    }
                                } else {
                                    revents = POLLNVAL;
                                }
                            }
                            FdKind::PipeWrite(p) => {
                                if let Some(pb) = f.pipes[p].as_mut() {
                                    if pb.readers == 0 {
                                        revents |= POLLERR;
                                    } else if pb.len < PIPE_CAP {
                                        revents |= events & POLLOUT;
                                    }
                                    if revents == 0 && timeout_ms != 0 {
                                        pb.add_waiter(my_tid);
                                    }
                                } else {
                                    revents = POLLNVAL;
                                }
                            }
                            FdKind::Socket(s) => {
                                if let Some(sock) = f.socks[s].as_mut() {
                                    if sock.rx_len > 0 {
                                        revents |= events & POLLIN;
                                    }
                                    if sock.connected && sock.rx_len < SOCK_CAP {
                                        revents |= events & POLLOUT;
                                    }
                                    if !sock.connected {
                                        revents |= POLLHUP;
                                    }
                                    if revents == 0 && timeout_ms != 0 {
                                        sock.add_waiter(my_tid);
                                    }
                                } else {
                                    revents = POLLNVAL;
                                }
                            }
                            FdKind::IpcEndpoint { channel, side } => {
                                let (has_msg, can_send, peer_open) =
                                    crate::ipc::poll_state(channel, side);
                                if has_msg {
                                    revents |= events & POLLIN;
                                }
                                if can_send {
                                    revents |= events & POLLOUT;
                                }
                                if !peer_open {
                                    revents |= POLLHUP;
                                }
                                if revents == 0 && timeout_ms != 0 && ipc_reg_n < ipc_regs.len() {
                                    ipc_regs[ipc_reg_n] = (channel, side);
                                    ipc_reg_n += 1;
                                }
                            }
                            FdKind::Empty => revents = POLLNVAL,
                        }
                    }

                    (entry_ptr.add(6) as *mut i16).write(revents);
                    if revents != 0 {
                        ready_cnt += 1;
                    }
                }
            }

            if ready_cnt > 0 || timeout_ms == 0 {
                self.cleanup_poll_waiters(my_tid, &ipc_regs[..ipc_reg_n]);
                return ready_cnt;
            }
            for &(ch, s) in &ipc_regs[..ipc_reg_n] {
                crate::ipc::register_waiter(ch, s, my_tid);
            }
            let timed_out = crate::sched::commit_block(deadline);
            self.cleanup_poll_waiters(my_tid, &ipc_regs[..ipc_reg_n]);
            if crate::sched::is_kill_pending_current() {
                return EINTR;
            }
            if timed_out {
                return 0;
            }
        }
    }

    unsafe fn cleanup_poll_waiters(&self, tid: usize, ipc_regs: &[(u8, u8)]) {
        for &(ch, s) in ipc_regs {
            crate::ipc::unregister_waiter(ch, s, tid);
        }
        let mut f = self.files.lock();
        for pb in f.pipes.iter_mut().flatten() {
            pb.remove_waiter(tid);
        }
        for sock in f.socks.iter_mut().flatten() {
            sock.remove_waiter(tid);
        }
    }

    unsafe fn sys_getdents64(&mut self, fd: usize, dirp: usize, count: usize) -> isize {
        if !access_ok(self.cr3, dirp, count, true) {
            return EFAULT;
        }
        let (kind, pos, path) = {
            let f = self.files.lock();
            if fd >= MAX_FDS || f.fds[fd].kind == FdKind::Empty {
                return EBADF;
            }
            let e = &f.fds[fd];
            (e.kind, e.pos, e.path.clone())
        };
        if !matches!(kind, FdKind::DirVirtual | FdKind::VfsDir) {
            return ENOTDIR;
        }

        let mut entries: Vec<(u64, u8, String)> = Vec::new();
        entries.push((1, 4, String::from(".")));
        entries.push((1, 4, String::from("..")));
        if path == "/" {
            entries.push((2, 4, String::from("dev")));
            entries.push((3, 4, String::from("etc")));
            entries.push((4, 4, String::from("bin")));
            let mut vfs_g = VFS.lock();
            if let Some(m) = vfs_g.as_mut() {
                if let Ok(list) = m.fs.readdir(&mut m.dev, "/", "/", CallerCred::ROOT) {
                    for e in list {
                        if !matches!(e.name.as_str(), "dev" | "etc" | "bin") {
                            let dtype = if e.kind == InodeKind::Dir { 4 } else { 8 };
                            entries.push((e.ino as u64, dtype, e.name));
                        }
                    }
                }
            }
        } else if path == "/dev" {
            entries.push((10, 2, String::from("null")));
            entries.push((11, 2, String::from("urandom")));
        } else if path == "/etc" {
            entries.push((20, 8, String::from("welcome.txt")));
        } else if path == "/bin" {
            if builtin_elf("/bin/elf_probe").is_some() {
                entries.push((30, 8, String::from("elf_probe")));
            }
            if builtin_elf("/bin/elf_suite").is_some() {
                entries.push((31, 8, String::from("elf_suite")));
            }
        } else if kind == FdKind::VfsDir {
            let mut vfs_g = VFS.lock();
            let Some(m) = vfs_g.as_mut() else {
                return EIO;
            };
            let list = match m.fs.readdir(&mut m.dev, "/", &path, CallerCred::ROOT) {
                Ok(l) => l,
                Err(e) => return map_fs_err(e),
            };
            for e in list {
                let dtype = if e.kind == InodeKind::Dir { 4 } else { 8 };
                entries.push((e.ino as u64, dtype, e.name));
            }
        }

        if pos >= entries.len() {
            return 0;
        }
        let mut offset = 0usize;
        let mut idx = pos;
        while idx < entries.len() {
            let (ino, dtype, ref name) = entries[idx];
            let nb = name.as_bytes();
            let reclen = (19 + nb.len() + 1 + 7) & !7;
            if offset + reclen > count {
                if offset == 0 {
                    return EINVAL;
                }
                break;
            }
            let base = dirp + offset;
            let mut hdr = [0u8; 19];
            hdr[0..8].copy_from_slice(&ino.to_le_bytes());
            hdr[8..16].copy_from_slice(&((idx + 1) as i64).to_le_bytes());
            hdr[16..18].copy_from_slice(&(reclen as u16).to_le_bytes());
            hdr[18] = dtype;
            core::ptr::copy_nonoverlapping(hdr.as_ptr(), base as *mut u8, 19);
            core::ptr::copy_nonoverlapping(nb.as_ptr(), (base + 19) as *mut u8, nb.len());
            let tail_start = 19 + nb.len();
            core::ptr::write_bytes((base + tail_start) as *mut u8, 0, reclen - tail_start);
            offset += reclen;
            idx += 1;
        }
        self.files.lock().fds[fd].pos = idx;
        offset as isize
    }

    unsafe fn sys_mkdirat(&self, dirfd: isize, path_ptr: usize, mode: usize) -> isize {
        let mut path_buf = [0u8; PATH_MAX];
        let len = match read_user_cstr(self.cr3, path_ptr, &mut path_buf) {
            Ok(n) => n,
            Err(e) => return e,
        };
        let raw = match core::str::from_utf8(&path_buf[..len]) {
            Ok(s) => s,
            Err(_) => return EINVAL,
        };
        let canon = match self.files.lock().resolve_dirfd_path(dirfd, raw) {
            Ok(p) => p,
            Err(e) => return e,
        };
        if Self::lookup_virtual_kind(&canon).is_some() {
            return EEXIST;
        }
        let mut vfs_g = VFS.lock();
        let Some(m) = vfs_g.as_mut() else {
            return EROFS;
        };
        let dmode = if mode == 0 { 0o755 } else { (mode & 0o777) as u16 };
        match m.fs.mkdir(&mut m.dev, "/", &canon, dmode, CallerCred::ROOT) {
            Ok(_) => 0,
            Err(e) => map_fs_err(e),
        }
    }

    unsafe fn sys_unlinkat(&self, dirfd: isize, path_ptr: usize, flags: usize) -> isize {
        if (flags & !AT_REMOVEDIR) != 0 {
            return EINVAL;
        }
        let mut path_buf = [0u8; PATH_MAX];
        let len = match read_user_cstr(self.cr3, path_ptr, &mut path_buf) {
            Ok(n) => n,
            Err(e) => return e,
        };
        let raw = match core::str::from_utf8(&path_buf[..len]) {
            Ok(s) => s,
            Err(_) => return EINVAL,
        };
        let canon = match self.files.lock().resolve_dirfd_path(dirfd, raw) {
            Ok(p) => p,
            Err(e) => return e,
        };
        if Self::lookup_virtual_kind(&canon).is_some() {
            return EACCES;
        }
        let mut vfs_g = VFS.lock();
        let Some(m) = vfs_g.as_mut() else {
            return EROFS;
        };
        let r = if (flags & AT_REMOVEDIR) != 0 {
            m.fs.rmdir(&mut m.dev, "/", &canon, CallerCred::ROOT)
        } else {
            m.fs.unlink(&mut m.dev, "/", &canon, CallerCred::ROOT)
        };
        match r {
            Ok(()) => 0,
            Err(e) => map_fs_err(e),
        }
    }

    unsafe fn sys_renameat2(
        &self,
        olddirfd: isize,
        oldpath_ptr: usize,
        newdirfd: isize,
        newpath_ptr: usize,
        flags: usize,
    ) -> isize {
        if flags != 0 {
            return EINVAL;
        }
        let mut old_buf = [0u8; PATH_MAX];
        let olen = match read_user_cstr(self.cr3, oldpath_ptr, &mut old_buf) {
            Ok(n) => n,
            Err(e) => return e,
        };
        let mut new_buf = [0u8; PATH_MAX];
        let nlen = match read_user_cstr(self.cr3, newpath_ptr, &mut new_buf) {
            Ok(n) => n,
            Err(e) => return e,
        };
        let (Ok(old_raw), Ok(new_raw)) = (
            core::str::from_utf8(&old_buf[..olen]),
            core::str::from_utf8(&new_buf[..nlen]),
        ) else {
            return EINVAL;
        };
        let f = self.files.lock();
        let old_canon = match f.resolve_dirfd_path(olddirfd, old_raw) {
            Ok(p) => p,
            Err(e) => return e,
        };
        let new_canon = match f.resolve_dirfd_path(newdirfd, new_raw) {
            Ok(p) => p,
            Err(e) => return e,
        };
        drop(f);
        if Self::lookup_virtual_kind(&old_canon).is_some()
            || Self::lookup_virtual_kind(&new_canon).is_some()
        {
            return EACCES;
        }
        let mut vfs_g = VFS.lock();
        let Some(m) = vfs_g.as_mut() else {
            return EROFS;
        };
        match m.fs.mv(&mut m.dev, "/", &old_canon, &new_canon, CallerCred::ROOT) {
            Ok(()) => 0,
            Err(e) => map_fs_err(e),
        }
    }

    unsafe fn sys_ioctl(&self, fd: usize, req: usize, arg: usize) -> isize {
        let kind = {
            let f = self.files.lock();
            if fd >= MAX_FDS || f.fds[fd].kind == FdKind::Empty {
                return EBADF;
            }
            f.fds[fd].kind
        };
        match kind {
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
        {
            let f = self.files.lock();
            if fd >= MAX_FDS || f.fds[fd].kind == FdKind::Empty {
                return EBADF;
            }
        }
        match cmd {
            F_DUPFD => self.sys_dup(fd, arg, false),
            F_DUPFD_CLOEXEC => self.sys_dup(fd, arg, true),
            F_GETFD => self.files.lock().fds[fd].fd_flags as isize,
            F_SETFD => {
                self.files.lock().fds[fd].fd_flags = arg as u32;
                0
            }
            F_GETFL => self.files.lock().fds[fd].status_flags as isize,
            F_SETFL => {
                self.files.lock().fds[fd].status_flags = arg as u32;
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
            let dl = crate::hal::ticks().saturating_add(ticks_req);
            crate::sched::prepare_block();
            let _ = crate::sched::commit_block(Some(dl));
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
        let mut f = self.files.lock();
        let Some(s) = f.socks.iter().position(|s| s.is_none()) else {
            return EMFILE;
        };
        let Some(fd) = f.alloc_fd_from(0) else {
            return EMFILE;
        };
        f.socks[s] = Some(Box::new(SockState::new(base_type as u8)));
        f.fds[fd] = FdEntry {
            kind: FdKind::Socket(s),
            pos: 0,
            fd_flags: if (sock_type & O_CLOEXEC) != 0 { 1 } else { 0 },
            status_flags: if (sock_type & O_NONBLOCK) != 0 { O_NONBLOCK as u32 } else { 0 },
            path: String::new(),
        };
        fd as isize
    }

    unsafe fn sys_connect(&mut self, fd: usize, addr_ptr: usize, addrlen: usize) -> isize {
        let s = {
            let f = self.files.lock();
            if fd >= MAX_FDS || f.fds[fd].kind == FdKind::Empty {
                return EBADF;
            }
            let FdKind::Socket(s) = f.fds[fd].kind else {
                return ENOTSOCK;
            };
            s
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
        if ip == [127, 0, 0, 1] && port == 7 {
            let mut f = self.files.lock();
            if let Some(sock) = f.socks[s].as_mut() {
                sock.connected = true;
                sock.peer_port = port;
            }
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
        let s = {
            let f = self.files.lock();
            if fd >= MAX_FDS || f.fds[fd].kind == FdKind::Empty {
                return EBADF;
            }
            let FdKind::Socket(s) = f.fds[fd].kind else {
                return ENOTSOCK;
            };
            s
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
        let connected = {
            let f = self.files.lock();
            f.socks[s].as_ref().is_some_and(|sk| sk.connected)
        };
        if !connected {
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
        let s = {
            let f = self.files.lock();
            if fd >= MAX_FDS || f.fds[fd].kind == FdKind::Empty {
                return EBADF;
            }
            let FdKind::Socket(s) = f.fds[fd].kind else {
                return ENOTSOCK;
            };
            s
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
        let peer_port = {
            let f = self.files.lock();
            f.socks[s].as_ref().map_or(0, |sk| sk.peer_port)
        };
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

    unsafe fn sys_arch_prctl(&mut self, code: usize, addr: usize) -> isize {
        let cpu = crate::segments::cpu_idx();
        match code {
            ARCH_SET_FS => {
                if addr >= USER_LIMIT_END {
                    return EINVAL;
                }
                self.fs_base = addr as u64;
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

    unsafe fn sys_futex(
        &self,
        uaddr: usize,
        op: usize,
        val: u32,
        timeout_ptr: usize,
        val3: u32,
    ) -> isize {
        if uaddr % 4 != 0 || !access_ok(self.cr3, uaddr, 4, false) {
            return EFAULT;
        }
        let Some(phys_key) = virt_to_phys(self.cr3, uaddr) else {
            return EFAULT;
        };
        let cmd = op & 0x7f;
        match cmd {
            FUTEX_WAIT | FUTEX_WAIT_BITSET => {
                let bitset = if cmd == FUTEX_WAIT { u32::MAX } else { val3 };
                if bitset == 0 {
                    return EINVAL;
                }
                let deadline = if timeout_ptr != 0 {
                    if !access_ok(self.cr3, timeout_ptr, 16, false) {
                        return EFAULT;
                    }
                    let tp = timeout_ptr as *const i64;
                    let sec = tp.read();
                    let nsec = tp.add(1).read();
                    if sec < 0 || nsec < 0 || nsec >= 1_000_000_000 {
                        return EINVAL;
                    }
                    let ticks_req = (sec as u64)
                        .saturating_mul(100)
                        .saturating_add((nsec as u64).div_ceil(10_000_000));
                    if cmd == FUTEX_WAIT {
                        if ticks_req == 0 {
                            Some(0)
                        } else {
                            Some(crate::hal::ticks().saturating_add(ticks_req))
                        }
                    } else {
                        Some(ticks_req)
                    }
                } else {
                    None
                };

                let my_tid = crate::sched::current_id();
                crate::sched::prepare_block();
                let slot = {
                    let g = CliSpinGuard::acquire(&FUTEX_LOCK);
                    let cur = (uaddr as *const u32).read_volatile();
                    if cur != val {
                        g.release(&FUTEX_LOCK);
                        return EAGAIN;
                    }
                    if let Some(dl) = deadline {
                        if dl == 0 || crate::hal::ticks() >= dl {
                            g.release(&FUTEX_LOCK);
                            return ETIMEDOUT;
                        }
                    }
                    let ws = &mut *(&raw mut FUTEX_WAITERS);
                    let Some(idx) = ws.iter().position(|w| !w.used) else {
                        g.release(&FUTEX_LOCK);
                        return ENOMEM;
                    };
                    ws[idx] = FutexWaiter {
                        used: true,
                        woken: false,
                        phys_key,
                        bitset,
                        tid: my_tid,
                    };
                    g.release(&FUTEX_LOCK);
                    idx
                };

                loop {
                    let timed_out = crate::sched::commit_block(deadline);
                    let g = CliSpinGuard::acquire(&FUTEX_LOCK);
                    let w = &mut (&mut *(&raw mut FUTEX_WAITERS))[slot];
                    if w.woken {
                        w.used = false;
                        g.release(&FUTEX_LOCK);
                        return 0;
                    }
                    if timed_out || deadline.is_some_and(|dl| crate::hal::ticks() >= dl) {
                        w.used = false;
                        g.release(&FUTEX_LOCK);
                        return ETIMEDOUT;
                    }
                    if crate::sched::is_kill_pending_current() {
                        w.used = false;
                        g.release(&FUTEX_LOCK);
                        return EINTR;
                    }
                    g.release(&FUTEX_LOCK);
                }
            }
            FUTEX_WAKE | FUTEX_WAKE_BITSET => {
                let bitset = if cmd == FUTEX_WAKE { u32::MAX } else { val3 };
                if bitset == 0 {
                    return EINVAL;
                }
                futex_wake_phys(phys_key, val as usize, bitset) as isize
            }
            _ => ENOSYS,
        }
    }

    unsafe fn sys_clone(&mut self, frame: &SyscallFrame) -> isize {
        let flags = frame.rdi;
        let newsp = frame.rsi;
        let parent_tid = frame.rdx;
        let child_tid = frame.r10;
        let tls = frame.r8;

        if (flags & CLONE_PARENT_SETTID) != 0 && !access_ok(self.cr3, parent_tid, 4, true) {
            return EFAULT;
        }
        if (flags & CLONE_CHILD_SETTID) != 0 && !access_ok(self.cr3, child_tid, 4, true) {
            return EFAULT;
        }
        if (flags & CLONE_CHILD_CLEARTID) != 0
            && (child_tid < USER_MIN_VA as usize || child_tid >= USER_LIMIT_END)
        {
            return EFAULT;
        }
        if (flags & CLONE_SETTLS) != 0 && tls >= USER_LIMIT_END {
            return EINVAL;
        }
        if (flags & CLONE_VM) == 0 {
            return ENOSYS;
        }
        if newsp != 0 && !access_ok(self.cr3, newsp.saturating_sub(8), 8, true) {
            return EFAULT;
        }

        let is_thread = (flags & CLONE_THREAD) != 0;
        let is_vfork = (flags & CLONE_VFORK) != 0 && !is_thread;
        let child_files = if (flags & CLONE_FILES) != 0 {
            self.files.clone()
        } else {
            Arc::new(SpinMutex::new(self.files.lock().clone_table()))
        };
        let child_sig = if (flags & CLONE_SIGHAND) != 0 {
            self.sig.clone()
        } else {
            Arc::new(SpinMutex::new(self.sig.lock().clone()))
        };
        let child_fs_base = if (flags & CLONE_SETTLS) != 0 {
            tls as u64
        } else {
            self.fs_base
        };
        let child_lt = Box::into_raw(Box::new(LinuxTask {
            pid: self.pid,
            tid: 0,
            tgid: self.tgid,
            cr3: self.cr3,
            vm: self.vm.clone(),
            files: child_files,
            sig: child_sig,
            clear_child_tid: if (flags & CLONE_CHILD_CLEARTID) != 0 {
                child_tid
            } else {
                0
            },
            robust_head: 0,
            fs_base: child_fs_base,
            is_clone_thread: is_thread,
            stdout_buf: Vec::new(),
            exit_code: None,
        }));

        let child_rsp = if newsp != 0 { newsp } else { frame.user_rsp };
        let regs = [
            frame.rdi,
            frame.rsi,
            frame.rdx,
            frame.r8,
            frame.r9,
            frame.r10,
        ];
        let parent_tid_cur = crate::sched::current_id();
        let res = crate::sched::spawn_clone_thread(
            self.cr3,
            frame.user_rip,
            child_rsp,
            frame.user_rflags,
            child_fs_base,
            regs,
            is_thread,
            self.tgid,
            parent_tid_cur,
            is_vfork,
            child_lt as usize,
        );
        let new_tid = match res {
            Ok(tid) => tid,
            Err(_) => {
                drop(Box::from_raw(child_lt));
                return ENOMEM;
            }
        };

        if (flags & CLONE_PARENT_SETTID) != 0 {
            (parent_tid as *mut i32).write(new_tid as i32);
        }
        if (flags & CLONE_CHILD_SETTID) != 0 {
            (child_tid as *mut i32).write(new_tid as i32);
        }
        if is_vfork {
            crate::sched::wait_vfork_child(new_tid);
        }
        new_tid as isize
    }

    unsafe fn sys_execve(&mut self, frame: &mut SyscallFrame) -> isize {
        let mut path_buf = [0u8; PATH_MAX];
        let plen = match read_user_cstr(self.cr3, frame.rdi, &mut path_buf) {
            Ok(n) => n,
            Err(e) => return e,
        };
        let Ok(raw_path) = core::str::from_utf8(&path_buf[..plen]) else {
            return EINVAL;
        };
        let canon = match self.files.lock().resolve_dirfd_path(AT_FDCWD, raw_path) {
            Ok(p) => p,
            Err(e) => return e,
        };

        let mut argv_owned: Vec<Vec<u8>> = Vec::new();
        if frame.rsi != 0 {
            for i in 0..16usize {
                let slot_va = frame.rsi + i * 8;
                if !access_ok(self.cr3, slot_va, 8, false) {
                    return EFAULT;
                }
                let ptr = (slot_va as *const usize).read();
                if ptr == 0 {
                    break;
                }
                let mut tmp = [0u8; 256];
                let n = match read_user_cstr(self.cr3, ptr, &mut tmp) {
                    Ok(n) => n,
                    Err(e) => return e,
                };
                argv_owned.push(tmp[..n].to_vec());
            }
        }
        if argv_owned.is_empty() {
            argv_owned.push(canon.as_bytes().to_vec());
        }

        let mut envp_owned: Vec<Vec<u8>> = Vec::new();
        if frame.rdx != 0 {
            for i in 0..16usize {
                let slot_va = frame.rdx + i * 8;
                if !access_ok(self.cr3, slot_va, 8, false) {
                    return EFAULT;
                }
                let ptr = (slot_va as *const usize).read();
                if ptr == 0 {
                    break;
                }
                let mut tmp = [0u8; 256];
                let n = match read_user_cstr(self.cr3, ptr, &mut tmp) {
                    Ok(n) => n,
                    Err(e) => return e,
                };
                envp_owned.push(tmp[..n].to_vec());
            }
        }

        let vfs_bytes = {
            let mut vfs_g = VFS.lock();
            vfs_g
                .as_mut()
                .and_then(|m| m.fs.read_file(&mut m.dev, "/", &canon, CallerCred::ROOT).ok())
        };
        let elf_slice: &[u8] = if let Some(ref b) = vfs_bytes {
            b.as_slice()
        } else if let Some(b) = builtin_elf(&canon) {
            b
        } else {
            return ENOENT;
        };

        let argv_refs: Vec<&[u8]> = argv_owned.iter().map(|v| v.as_slice()).collect();
        let envp_refs: Vec<&[u8]> = envp_owned.iter().map(|v| v.as_slice()).collect();
        let Ok(new_proc) = crate::elf::load_elf(elf_slice, &argv_refs, &envp_refs) else {
            return ENOEXEC;
        };

        self.files.lock().close_cloexec();
        {
            let mut s = self.sig.lock();
            *s = SignalTable::new();
        }
        self.clear_child_tid = 0;
        self.robust_head = 0;
        self.fs_base = 0;

        let new_cr3 = new_proc.root_pml4;
        self.cr3 = new_cr3;
        crate::sched::set_current_cr3(new_cr3);
        let cpu = crate::segments::cpu_idx();
        crate::process::CPU_FRAMES[cpu].fs_base = 0;
        crate::segments::wrmsr(crate::segments::IA32_FS_BASE, 0);
        asm!("mov cr3, {}", in(reg) new_cr3);

        // Swap VM after CR3 is switched so old ProcessVm drops safely when no longer active.
        self.vm = new_proc.vm.clone();
        crate::sched::clear_vfork_parent_current();

        frame.user_rip = new_proc.entry as usize;
        frame.user_rsp = new_proc.initial_rsp as usize;
        frame.user_rflags = 0x202;
        frame.rdi = 0;
        frame.rsi = 0;
        frame.rdx = 0;
        frame.r8 = 0;
        frame.r9 = 0;
        frame.r10 = 0;
        0
    }

    unsafe fn sys_wait4(
        &self,
        pid: isize,
        wstatus_ptr: usize,
        options: usize,
        rusage_ptr: usize,
    ) -> isize {
        if wstatus_ptr != 0 && !access_ok(self.cr3, wstatus_ptr, 4, true) {
            return EFAULT;
        }
        if rusage_ptr != 0 && !access_ok(self.cr3, rusage_ptr, 144, true) {
            return EFAULT;
        }
        let nohang = (options & 1) != 0;
        match crate::sched::wait_child_pid(self.pid, pid, nohang) {
            Ok(Some((cpid, exit_status, fault_code))) => {
                #[cfg(user_probe)]
                {
                    crate::hal::log("WAIT_CHILD ");
                    crate::hal::log_usize(cpid);
                    crate::hal::log(" status ");
                    crate::hal::log_usize(exit_status as usize);
                    crate::hal::log(" fault ");
                    crate::hal::log_usize(fault_code as usize);
                    crate::hal::log("\n");
                }
                if wstatus_ptr != 0 {
                    let status: i32 = if fault_code == 0 {
                        ((exit_status & 0xff) << 8) as i32
                    } else {
                        let sig: i32 = match fault_code {
                            4 | 3 => 11, // SIGSEGV
                            2 => 4,      // SIGILL
                            5 => 9,      // SIGKILL
                            _ => 9,
                        };
                        sig & 0x7f
                    };
                    (wstatus_ptr as *mut i32).write(status);
                }
                if rusage_ptr != 0 {
                    core::ptr::write_bytes(rusage_ptr as *mut u8, 0, 144);
                }
                cpid as isize
            }
            Ok(None) => 0,
            Err(e) => e,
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

    unsafe fn handle_thread_exit(&mut self, code: usize, is_group: bool) -> isize {
        if self.clear_child_tid != 0 && access_ok(self.cr3, self.clear_child_tid, 4, true) {
            (self.clear_child_tid as *mut u32).write_volatile(0);
            if let Some(phys_key) = virt_to_phys(self.cr3, self.clear_child_tid) {
                futex_wake_phys(phys_key, 1, u32::MAX);
            }
        }
        crate::sched::clear_vfork_parent_current();
        if is_group {
            crate::sched::kill_thread_group(self.tgid, self.tid);
        }
        if !self.is_clone_thread {
            let mut f = self.files.lock();
            if !f.extra_stdout.is_empty() {
                let space = STDOUT_CAP.saturating_sub(self.stdout_buf.len());
                let keep = f.extra_stdout.len().min(space);
                if keep > 0 {
                    self.stdout_buf.extend_from_slice(&f.extra_stdout[..keep]);
                }
                f.extra_stdout.clear();
            }
        }
        let c = (code & 0xff) as isize;
        self.exit_code = Some(c);
        c
    }

    pub unsafe fn syscall(&mut self, frame: &mut SyscallFrame) -> isize {
        let num = frame.rax;
        let a0 = frame.rdi;
        let a1 = frame.rsi;
        let a2 = frame.rdx;
        let a3 = frame.r10;
        let a4 = frame.r8;
        let a5 = frame.r9;

        match num {
            SYS_READ => self.sys_read(a0, a1, a2),
            SYS_WRITE => self.sys_write(a0, a1, a2),
            SYS_OPEN => self.sys_openat(AT_FDCWD, a0, a1, a2),
            SYS_CLOSE => self.close_fd(a0),
            SYS_STAT => self.sys_stat_path(AT_FDCWD, a0, a1, 0),
            SYS_FSTAT => self.sys_fstat(a0, a1),
            SYS_POLL => self.sys_poll(a0, a1, a2 as isize),
            SYS_LSEEK => self.sys_lseek(a0, a1 as isize, a2),
            SYS_MMAP => {
                const MAP_FIXED: usize = 0x10;
                const MAP_ANONYMOUS: usize = 0x20;
                if a3 & MAP_ANONYMOUS == 0 || (a4 as i32) != -1 {
                    return EINVAL;
                }
                match vm_mmap_anon(&self.vm, a0, a1, a2, (a3 & MAP_FIXED) != 0) {
                    Ok(va) => va as isize,
                    Err(e) => e,
                }
            }
            SYS_MPROTECT => vm_mprotect(&self.vm, a0, a1, a2),
            SYS_MUNMAP => vm_munmap(&self.vm, a0, a1),
            SYS_BRK => vm_brk(&self.vm, a0) as isize,
            SYS_RT_SIGACTION => {
                let sig = a0;
                if sig == 0 || sig >= 65 || sig == 9 || sig == 19 || a3 != 8 {
                    return EINVAL;
                }
                if a2 != 0 {
                    let s = self.sig.lock();
                    let old_bytes = core::slice::from_raw_parts(
                        s.sig_handlers[sig].as_ptr() as *const u8,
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
                    let mut s = self.sig.lock();
                    for (i, chunk) in new_act.chunks_exact(8).enumerate() {
                        s.sig_handlers[sig][i] = u64::from_le_bytes(chunk.try_into().unwrap());
                    }
                }
                0
            }
            SYS_RT_SIGPROCMASK => {
                if a3 != 8 {
                    return EINVAL;
                }
                if a2 != 0 {
                    let mask = self.sig.lock().sig_mask;
                    if copy_to_user(self.cr3, a2, &mask.to_le_bytes()).is_err() {
                        return EFAULT;
                    }
                }
                if a1 != 0 {
                    let mut set_b = [0u8; 8];
                    if copy_from_user(self.cr3, &mut set_b, a1).is_err() {
                        return EFAULT;
                    }
                    let set = u64::from_le_bytes(set_b);
                    let mut s = self.sig.lock();
                    match a0 {
                        0 => s.sig_mask |= set,
                        1 => s.sig_mask &= !set,
                        2 => s.sig_mask = set,
                        _ => return EINVAL,
                    }
                }
                0
            }
            SYS_IOCTL => self.sys_ioctl(a0, a1, a2),
            SYS_READV => self.sys_readv_writev(a0, a1, a2, false),
            SYS_WRITEV => self.sys_readv_writev(a0, a1, a2, true),
            SYS_PIPE => self.sys_pipe2(a0, 0),
            SYS_SCHED_YIELD => {
                crate::sched::yield_now();
                0
            }
            SYS_DUP => self.sys_dup(a0, 0, false),
            SYS_DUP2 => self.sys_dup3(a0, a1, 0, false),
            SYS_NANOSLEEP => self.sys_nanosleep(a0, a1),
            SYS_GETPID => self.pid as isize,
            SYS_SOCKET => self.sys_socket(a0, a1),
            SYS_CONNECT => self.sys_connect(a0, a1, a2),
            SYS_SENDTO => self.sys_sendto(a0, a1, a2, a4, a5),
            SYS_RECVFROM => self.sys_recvfrom(a0, a1, a2, a4, a5),
            SYS_CLONE => self.sys_clone(frame),
            SYS_EXECVE => self.sys_execve(frame),
            SYS_EXIT => self.handle_thread_exit(a0, false),
            SYS_WAIT4 => self.sys_wait4(a0 as isize, a1, a2, a3),
            SYS_UNAME => self.sys_uname(a0),
            SYS_FCNTL => self.sys_fcntl(a0, a1, a2),
            SYS_GETCWD => {
                if a1 == 0 {
                    return EINVAL;
                }
                let cwd = self.files.lock().cwd.clone();
                let need = cwd.len() + 1;
                if a1 < need {
                    return ERANGE;
                }
                let mut tmp = cwd.into_bytes();
                tmp.push(0);
                if copy_to_user(self.cr3, a0, &tmp).is_err() {
                    return EFAULT;
                }
                need as isize
            }
            SYS_CHDIR => {
                let mut path_buf = [0u8; PATH_MAX];
                let len = match read_user_cstr(self.cr3, a0, &mut path_buf) {
                    Ok(n) => n,
                    Err(e) => return e,
                };
                let Ok(raw) = core::str::from_utf8(&path_buf[..len]) else {
                    return EINVAL;
                };
                let canon = match self.files.lock().resolve_dirfd_path(AT_FDCWD, raw) {
                    Ok(p) => p,
                    Err(e) => return e,
                };
                let ok = if let Some((vkind, _)) = Self::lookup_virtual_kind(&canon) {
                    if vkind == FdKind::DirVirtual {
                        Ok(())
                    } else {
                        Err(ENOTDIR)
                    }
                } else {
                    let mut vfs_g = VFS.lock();
                    if let Some(m) = vfs_g.as_mut() {
                        match m.fs.stat(&mut m.dev, "/", &canon, CallerCred::ROOT) {
                            Ok(info) if info.kind == InodeKind::Dir => Ok(()),
                            Ok(_) => Err(ENOTDIR),
                            Err(e) => Err(map_fs_err(e)),
                        }
                    } else {
                        Err(ENOENT)
                    }
                };
                match ok {
                    Ok(()) => {
                        self.files.lock().cwd = canon;
                        0
                    }
                    Err(e) => e,
                }
            }
            SYS_GETUID | SYS_GETGID | SYS_GETEUID | SYS_GETEGID => 0,
            SYS_GETPPID => 1,
            SYS_ARCH_PRCTL => self.sys_arch_prctl(a0, a1),
            SYS_GETTID => self.tid as isize,
            SYS_FUTEX => self.sys_futex(a0, a1, a2 as u32, a3, a5 as u32),
            SYS_GETDENTS64 => self.sys_getdents64(a0, a1, a2),
            SYS_SET_TID_ADDRESS => {
                if a0 != 0 && (a0 < USER_MIN_VA as usize || a0 >= USER_LIMIT_END) {
                    return EFAULT;
                }
                self.clear_child_tid = a0;
                self.tid as isize
            }
            SYS_CLOCK_GETTIME => self.sys_clock_gettime(a0, a1),
            SYS_EXIT_GROUP => self.handle_thread_exit(a0, true),
            SYS_OPENAT => self.sys_openat(a0 as isize, a1, a2, a3),
            SYS_MKDIRAT => self.sys_mkdirat(a0 as isize, a1, a2),
            SYS_NEWFSTATAT => self.sys_stat_path(a0 as isize, a1, a2, a3),
            SYS_UNLINKAT => self.sys_unlinkat(a0 as isize, a1, a2),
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
            SYS_DUP3 => self.sys_dup3(a0, a1, a2, true),
            SYS_PIPE2 => self.sys_pipe2(a0, a1),
            SYS_RENAMEAT2 => self.sys_renameat2(a0 as isize, a1, a2 as isize, a3, a4),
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

pub unsafe fn set_active_task(cpu: usize, ptr: usize) {
    if cpu < crate::process::MAX_CPUS {
        ACTIVE_LINUX_TASK[cpu].store(ptr, Release);
    }
}

pub unsafe fn active_task_ptr(cpu: usize) -> usize {
    if cpu < crate::process::MAX_CPUS {
        ACTIVE_LINUX_TASK[cpu].load(Acquire)
    } else {
        0
    }
}

pub unsafe fn attach_task(task: *mut LinuxTask) {
    set_active_task(crate::segments::cpu_idx(), task as usize);
}

pub unsafe fn detach_task() {
    set_active_task(crate::segments::cpu_idx(), 0);
    crate::sched::reap_finished_clones();
}

#[no_mangle]
pub unsafe extern "C" fn linux_syscall_entry(frame: *mut SyscallFrame) -> isize {
    let cpu = crate::segments::cpu_idx();
    if crate::process::CPU_FRAMES[cpu].abi != 2 {
        return ENOSYS;
    }
    let ptr = ACTIVE_LINUX_TASK[cpu].load(Acquire) as *mut LinuxTask;
    if ptr.is_null() {
        crate::process::CPU_FRAMES[cpu].syscall_exit = 1;
        return ENOSYS;
    }
    let task = &mut *ptr;
    let f = &mut *frame;
    let ret = task.syscall(f);
    let cpu = crate::segments::cpu_idx();
    if let Some(code) = task.exit_code {
        crate::process::CPU_FRAMES[cpu].syscall_exit = 1;
        return code;
    }
    if crate::sched::is_kill_pending_current() {
        crate::process::CPU_FRAMES[cpu].syscall_exit = 1;
        return 0;
    }
    if f.user_rip < USER_MIN_VA as usize
        || f.user_rip > USER_MAX_VA as usize
        || (f.user_rip >> 47) != 0
    {
        crate::process::CPU_FRAMES[cpu].syscall_exit = 1;
        return -3;
    }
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

    let vmm_before = crate::vmm::stats();
    let pml4 = crate::vmm::alloc_frame().unwrap();
    let pdpt = crate::vmm::alloc_frame().unwrap();
    let pd = crate::vmm::alloc_frame().unwrap();
    let pt = crate::vmm::alloc_frame().unwrap();
    let data = crate::vmm::alloc_frame().unwrap();

    (pml4 as *mut u64).write(pdpt as u64 | 7);
    (pdpt as *mut u64).write(pd as u64 | 7);
    (pd as *mut u64).add(1).write(0x20_0000u64 | 0x83);
    (pd as *mut u64).add(2).write(pt as u64 | 7);
    (pt as *mut u64).write(data as u64 | 5);

    assert!(!access_ok(pml4, 0, 4, false));
    assert!(!access_ok(pml4, 0x20_0000, 4, false));
    assert!(access_ok(pml4, 0x40_0000, 4096, false));
    assert!(!access_ok(pml4, 0x40_0000, 4, true));
    assert!(!access_ok(pml4, 0x40_1000, 4, false));
    assert!(!access_ok(pml4, 0x40_0ff0, 32, false));
    assert!(!access_ok(pml4, 0xffff_8000_0000_0000, 4, false));
    assert!(!access_ok(pml4, usize::MAX - 8, 16, false));

    for f in [data, pt, pd, pdpt, pml4] {
        crate::vmm::free_frame(f).unwrap();
    }
    assert_eq!(crate::vmm::stats(), vmm_before);
    crate::hal::log("LINUX_ABI_OK\n");
}

#[cfg(user_probe)]
pub unsafe fn probe_posix() {
    const ELF_SUITE: &[u8] = include_bytes!("../out/elf_suite.elf");
    let vmm_before = crate::vmm::stats();

    // Ensure LinuxTask fits well inside 16 KiB scheduler stacks.
    assert!(core::mem::size_of::<LinuxTask>() <= 512);

    // Mount an in-memory FsV2 volume so VFS syscalls (mkdirat, openat, getdents64,
    // renameat2, unlinkat) are exercised cleanly on both diskless and disk boots
    // without touching the physical disk before Storage::new runs.
    mount_mem_vfs(2048).expect("mount_mem_vfs");

    // 1. Futex + clone + %fs TLS + clear_child_tid + TLB shootdown on munmap.
    {
        let p = crate::process::spawn_elf(
            ELF_SUITE,
            &[b"elf_suite", b"stage_futex"],
            &[b"HOME=/", b"OS=Luma"],
            -1,
        )
        .expect("spawn stage_futex");
        let (rc, _, _) = crate::process::wait_with_info(p, 300).expect("wait stage_futex");
        assert_eq!(rc, 0);
        crate::sched::reap_finished_clones();
        assert_eq!(crate::vmm::stats(), vmm_before);
        crate::hal::log("FUTEX_OK\n");
    }

    // 2. Async IPC Endpoint wakeup + pipe2/poll non-busy wakeup.
    {
        static IPC_CH: AtomicUsize = AtomicUsize::new(usize::MAX);
        extern "C" fn ipc_waiter(_: usize) -> i32 {
            let ch = IPC_CH.load(Acquire) as u8;
            let mut buf = [0u8; 8];
            match unsafe { crate::ipc::recv(ch, 1, &mut buf, 50) } {
                Ok((4, None)) if &buf[..4] == b"WAKE" => 99,
                _ => -1,
            }
        }
        let ch = crate::ipc::create().expect("ipc::create");
        IPC_CH.store(ch as usize, Release);
        let tid = crate::sched::spawn(ipc_waiter, 0, -1).expect("spawn ipc_waiter");
        let start = crate::hal::ticks();
        while crate::hal::ticks().saturating_sub(start) < 2 {
            crate::sched::yield_now();
            crate::hal::idle();
        }
        assert_eq!(crate::ipc::send(ch, 0, b"WAKE", None), Ok(4));
        assert_eq!(crate::sched::join(tid, 40), Ok(99));
        assert!(crate::hal::ticks().saturating_sub(start) < 20);
        crate::ipc::close_endpoint(ch, 0);
        crate::ipc::close_endpoint(ch, 1);
        IPC_CH.store(usize::MAX, Release);

        let p = crate::process::spawn_elf(
            ELF_SUITE,
            &[b"elf_suite", b"stage_poll"],
            &[b"HOME=/", b"OS=Luma"],
            -1,
        )
        .expect("spawn stage_poll");
        let (rc, _, _) = crate::process::wait_with_info(p, 300).expect("wait stage_poll");
        assert_eq!(rc, 0);
        crate::sched::reap_finished_clones();
        assert_eq!(crate::vmm::stats(), vmm_before);
        crate::hal::log("POLL_OK\n");
    }

    // 3. getdents64 + VFS ops + execve + wait4 (exit status & fault signal).
    {
        let p = crate::process::spawn_elf(
            ELF_SUITE,
            &[b"elf_suite", b"stage_spawn_wait"],
            &[b"HOME=/", b"OS=Luma"],
            -1,
        )
        .expect("spawn stage_spawn_wait");
        let (rc, _, _) = crate::process::wait_with_info(p, 300).expect("wait stage_spawn_wait");
        assert_eq!(rc, 0);
        crate::sched::reap_finished_clones();
        assert_eq!(crate::vmm::stats(), vmm_before);
        crate::hal::log("SPAWN_WAIT_OK\n");
    }

    // 4. Full freestanding Rust ELF64 suite execution.
    {
        let p = crate::process::spawn_elf(
            ELF_SUITE,
            &[b"elf_suite"],
            &[b"HOME=/", b"OS=Luma"],
            -1,
        )
        .expect("spawn elf_suite");
        let (rc, _, out) = crate::process::wait_with_info(p, 400).expect("wait elf_suite");
        assert_eq!(rc, 0);
        assert!(core::str::from_utf8(&out)
            .unwrap_or("")
            .contains("RUST_SUITE_PASS"));
        crate::sched::reap_finished_clones();
        assert_eq!(crate::vmm::stats(), vmm_before);
        crate::hal::log("ELF_SUITE_OK\n");
    }

    unmount_vfs();
}
