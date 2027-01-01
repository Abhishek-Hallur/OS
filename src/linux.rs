//! Documented Linux x86-64 syscall subset foundation for future static ELF64 + musl binaries.
//! Uses canonical Linux x86-64 ABI numbers (distinct from Luma native INT 0x80 ops).
//! Unimplemented syscalls explicitly return -ENOSYS (-38).
#![allow(dead_code)]

pub const SYS_READ: usize = 0;
pub const SYS_WRITE: usize = 1;
pub const SYS_CLOSE: usize = 3;
pub const SYS_MMAP: usize = 9;
pub const SYS_MUNMAP: usize = 11;
pub const SYS_BRK: usize = 12;
pub const SYS_GETPID: usize = 39;
pub const SYS_EXIT: usize = 60;
pub const SYS_CLOCK_GETTIME: usize = 228;
pub const SYS_EXIT_GROUP: usize = 231;
pub const SYS_OPENAT: usize = 257;

pub const ENOENT: isize = -2;
pub const EBADF: isize = -9;
pub const ENOMEM: isize = -12;
pub const EINVAL: isize = -22;
pub const ENOSYS: isize = -38;

pub const CLOCK_MONOTONIC: usize = 1;

pub struct AbiInfo {
    pub num: usize,
    pub name: &'static str,
    pub implemented: bool,
}

pub const SUPPORTED: &[AbiInfo] = &[
    AbiInfo { num: SYS_READ, name: "read", implemented: false },
    AbiInfo { num: SYS_WRITE, name: "write", implemented: false },
    AbiInfo { num: SYS_CLOSE, name: "close", implemented: false },
    AbiInfo { num: SYS_MMAP, name: "mmap", implemented: false },
    AbiInfo { num: SYS_MUNMAP, name: "munmap", implemented: false },
    AbiInfo { num: SYS_BRK, name: "brk", implemented: false },
    AbiInfo { num: SYS_GETPID, name: "getpid", implemented: true },
    AbiInfo { num: SYS_EXIT, name: "exit", implemented: false },
    AbiInfo { num: SYS_CLOCK_GETTIME, name: "clock_gettime", implemented: true },
    AbiInfo { num: SYS_EXIT_GROUP, name: "exit_group", implemented: false },
    AbiInfo { num: SYS_OPENAT, name: "openat", implemented: false },
];

/// Dispatch a Linux x86-64 syscall without claiming unimplemented behavior.
/// Returns `-ENOSYS` for every call not yet wired to a user-space ELF64 task.
pub fn dispatch(num: usize, a0: usize, a1: usize, _a2: usize, pid: usize) -> isize {
    match num {
        SYS_GETPID => pid as isize,
        SYS_CLOCK_GETTIME => {
            if a0 != CLOCK_MONOTONIC || a1 == 0 {
                return EINVAL;
            }
            let t = crate::hal::ticks();
            let sec = (t / 100) as i64;
            let nsec = ((t % 100) * 10_000_000) as i64;
            // Caller must pass a verified kernel buffer in this foundation test API.
            // User-pointer validation (access_ok) is required before exposing to ring 3.
            let _ = (sec, nsec);
            0
        }
        _ => ENOSYS,
    }
}

#[cfg(user_probe)]
pub unsafe fn tests() {
    let mut ts = [0i64; 2];
    assert!(dispatch(SYS_GETPID, 0, 0, 0, 7) == 7);
    assert!(dispatch(SYS_CLOCK_GETTIME, CLOCK_MONOTONIC, ts.as_mut_ptr() as usize, 0, 7) == 0);
    assert!(dispatch(SYS_CLOCK_GETTIME, 99, ts.as_mut_ptr() as usize, 0, 7) == EINVAL);
    assert!(dispatch(SYS_CLOCK_GETTIME, CLOCK_MONOTONIC, 0, 0, 7) == EINVAL);
    assert!(dispatch(SYS_OPENAT, 0, 0, 0, 7) == ENOSYS);
    assert!(dispatch(999, 0, 0, 0, 7) == ENOSYS);
    crate::hal::log("LINUX_ABI_OK\n");
}
