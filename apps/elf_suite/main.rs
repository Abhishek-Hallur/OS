#![feature(no_core, lang_items, auto_traits, rustc_attrs, intrinsics)]
#![no_core]
#![no_main]
#![allow(internal_features, unused_macros, non_camel_case_types)]

#[lang = "pointee_sized"]
pub trait PointeeSized {}
#[lang = "meta_sized"]
pub trait MetaSized: PointeeSized {}
#[lang = "sized"]
pub trait Sized: MetaSized {}
#[lang = "copy"]
pub trait Copy {}
#[lang = "freeze"]
unsafe auto trait Freeze {}
#[lang = "sync"]
pub unsafe auto trait Sync {}
#[lang = "legacy_receiver"]
pub trait LegacyReceiver {}
impl<T: PointeeSized> LegacyReceiver for &T {}
impl<T: PointeeSized> LegacyReceiver for &mut T {}
#[lang = "drop_glue"]
pub unsafe fn drop_in_place<T: PointeeSized>(_: *mut T) {}

macro_rules! impl_copy {
    ($($t:ty),*) => {
        $(impl Copy for $t {})*
    };
}
impl_copy!(bool, u8, u16, u32, u64, usize, i8, i16, i32, i64, isize);
impl<T: PointeeSized> Copy for *const T {}
impl<T: PointeeSized> Copy for *mut T {}
impl<T: PointeeSized> Copy for &T {}
impl<T: Copy, const N: usize> Copy for [T; N] {}

#[lang = "not"]
pub trait Not {
    type Output;
    fn not(self) -> Self::Output;
}
impl Not for bool {
    type Output = bool;
    #[inline(always)]
    fn not(self) -> bool {
        !self
    }
}
impl Not for usize {
    type Output = usize;
    #[inline(always)]
    fn not(self) -> usize {
        !self
    }
}
impl Not for i32 {
    type Output = i32;
    #[inline(always)]
    fn not(self) -> i32 {
        !self
    }
}

#[lang = "neg"]
pub trait Neg {
    type Output;
    fn neg(self) -> Self::Output;
}
impl Neg for isize {
    type Output = isize;
    #[inline(always)]
    fn neg(self) -> isize {
        0isize - self
    }
}
impl Neg for i32 {
    type Output = i32;
    #[inline(always)]
    fn neg(self) -> i32 {
        0i32 - self
    }
}

#[lang = "eq"]
pub trait PartialEq<Rhs: PointeeSized = Self> {
    fn eq(&self, other: &Rhs) -> bool;
    fn ne(&self, other: &Rhs) -> bool {
        !self.eq(other)
    }
}
macro_rules! impl_eq {
    ($($t:ty),*) => {
        $(impl PartialEq for $t {
            #[inline(always)]
            fn eq(&self, other: &Self) -> bool {
                *self == *other
            }
        })*
    };
}
impl_eq!(bool, u8, u16, u32, u64, usize, i8, i16, i32, i64, isize);

pub enum Ordering {
    Less = -1,
    Equal = 0,
    Greater = 1,
}

#[lang = "partial_ord"]
pub trait PartialOrd<Rhs: PointeeSized = Self>: PartialEq<Rhs> {
    fn partial_cmp(&self, other: &Rhs) -> Option<Ordering>;
    fn lt(&self, other: &Rhs) -> bool;
    fn le(&self, other: &Rhs) -> bool;
    fn gt(&self, other: &Rhs) -> bool;
    fn ge(&self, other: &Rhs) -> bool;
}
pub enum Option<T> {
    None,
    Some(T),
}

macro_rules! impl_ord {
    ($($t:ty),*) => {
        $(impl PartialOrd for $t {
            fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
                if *self < *other {
                    Option::Some(Ordering::Less)
                } else if *self > *other {
                    Option::Some(Ordering::Greater)
                } else {
                    Option::Some(Ordering::Equal)
                }
            }
            #[inline(always)]
            fn lt(&self, other: &Self) -> bool { *self < *other }
            #[inline(always)]
            fn le(&self, other: &Self) -> bool { *self <= *other }
            #[inline(always)]
            fn gt(&self, other: &Self) -> bool { *self > *other }
            #[inline(always)]
            fn ge(&self, other: &Self) -> bool { *self >= *other }
        })*
    };
}
impl_ord!(u8, u16, u32, u64, usize, i16, i32, i64, isize);

#[lang = "add"]
pub trait Add<Rhs = Self> {
    type Output;
    fn add(self, rhs: Rhs) -> Self::Output;
}
#[lang = "sub"]
pub trait Sub<Rhs = Self> {
    type Output;
    fn sub(self, rhs: Rhs) -> Self::Output;
}
#[lang = "mul"]
pub trait Mul<Rhs = Self> {
    type Output;
    fn mul(self, rhs: Rhs) -> Self::Output;
}
#[lang = "rem"]
pub trait Rem<Rhs = Self> {
    type Output;
    fn rem(self, rhs: Rhs) -> Self::Output;
}
#[lang = "bitand"]
pub trait BitAnd<Rhs = Self> {
    type Output;
    fn bitand(self, rhs: Rhs) -> Self::Output;
}
#[lang = "bitor"]
pub trait BitOr<Rhs = Self> {
    type Output;
    fn bitor(self, rhs: Rhs) -> Self::Output;
}
#[lang = "shl"]
pub trait Shl<Rhs = Self> {
    type Output;
    fn shl(self, rhs: Rhs) -> Self::Output;
}
#[lang = "shr"]
pub trait Shr<Rhs = Self> {
    type Output;
    fn shr(self, rhs: Rhs) -> Self::Output;
}
#[lang = "bitor_assign"]
pub trait BitOrAssign<Rhs = Self> {
    fn bitor_assign(&mut self, rhs: Rhs);
}
#[lang = "add_assign"]
pub trait AddAssign<Rhs = Self> {
    fn add_assign(&mut self, rhs: Rhs);
}

macro_rules! impl_binop {
    ($tr:ident, $fn:ident, $op:tt, $($t:ty),*) => {
        $(impl $tr for $t {
            type Output = $t;
            #[inline(always)]
            fn $fn(self, rhs: $t) -> $t { self $op rhs }
        })*
    };
}
impl_binop!(Add, add, +, u8, u16, u32, u64, usize, i32, i64, isize);
impl_binop!(Sub, sub, -, u8, u16, u32, u64, usize, i32, i64, isize);
impl_binop!(Mul, mul, *, u8, u16, u32, u64, usize, i32, i64, isize);
impl_binop!(Rem, rem, %, usize, u64);
impl_binop!(BitAnd, bitand, &, u8, u16, u32, u64, usize, i16, i32, i64, isize);
impl_binop!(BitOr, bitor, |, u8, u16, u32, u64, usize, i16, i32, i64, isize);

impl Shl<usize> for u64 {
    type Output = u64;
    #[inline(always)]
    fn shl(self, rhs: usize) -> u64 { self << rhs }
}
impl Shl<i32> for u16 {
    type Output = u16;
    #[inline(always)]
    fn shl(self, rhs: i32) -> u16 { self << rhs }
}
impl Shr<i32> for i32 {
    type Output = i32;
    #[inline(always)]
    fn shr(self, rhs: i32) -> i32 { self >> rhs }
}
impl BitOrAssign for u64 {
    #[inline(always)]
    fn bitor_assign(&mut self, rhs: u64) { *self = *self | rhs; }
}
impl AddAssign for usize {
    #[inline(always)]
    fn add_assign(&mut self, rhs: usize) { *self = *self + rhs; }
}

#[rustc_builtin_macro]
macro_rules! asm {
    () => {};
}
#[rustc_builtin_macro]
macro_rules! global_asm {
    () => {};
}

global_asm!(
    ".section .text._start, \"ax\", @progbits",
    ".global _start",
    "_start:",
    "mov rdi, rsp",
    "and rsp, -16",
    "call elf_main",
    "mov rdi, rax",
    "mov eax, 231",
    "syscall",
    "ud2",
    ".text",
    ".global musl_clone",
    "musl_clone:",
    "mov r11, rdi",
    "and rsi, -16",
    "sub rsi, 16",
    "mov [rsi], r11",
    "mov [rsi+8], rcx",
    "mov rdi, rdx",
    "mov rdx, r8",
    "mov r10, [rsp+8]",
    "mov r8, r9",
    "mov eax, 56",
    "syscall",
    "test rax, rax",
    "jnz 1f",
    "xor ebp, ebp",
    "pop rax",
    "pop rdi",
    "call rax",
    "mov edi, eax",
    "mov eax, 60",
    "syscall",
    "ud2",
    "1:",
    "ret"
);

extern "C" {
    fn musl_clone(
        func: extern "C" fn(usize) -> i32,
        stack_top: usize,
        flags: usize,
        arg: usize,
        ptid: usize,
        tls: usize,
        ctid: usize,
    ) -> isize;
}

#[no_mangle]
pub unsafe extern "C" fn memset(dst: *mut u8, val: i32, len: usize) -> *mut u8 {
    asm!(
        "cld",
        "rep stosb",
        inout("rdi") dst => _,
        in("al") val as u8,
        inout("rcx") len => _,
    );
    dst
}

#[no_mangle]
pub unsafe extern "C" fn memcpy(dst: *mut u8, src: *const u8, len: usize) -> *mut u8 {
    asm!(
        "cld",
        "rep movsb",
        inout("rdi") dst => _,
        inout("rsi") src => _,
        inout("rcx") len => _,
    );
    dst
}

#[inline(always)]
unsafe fn syscall1(num: usize, a0: usize) -> isize {
    let ret: isize;
    asm!("syscall", in("rax") num, in("rdi") a0, out("rcx") _, out("r11") _, lateout("rax") ret);
    ret
}

#[inline(always)]
unsafe fn syscall2(num: usize, a0: usize, a1: usize) -> isize {
    let ret: isize;
    asm!("syscall", in("rax") num, in("rdi") a0, in("rsi") a1, out("rcx") _, out("r11") _, lateout("rax") ret);
    ret
}

#[inline(always)]
unsafe fn syscall3(num: usize, a0: usize, a1: usize, a2: usize) -> isize {
    let ret: isize;
    asm!("syscall", in("rax") num, in("rdi") a0, in("rsi") a1, in("rdx") a2, out("rcx") _, out("r11") _, lateout("rax") ret);
    ret
}

#[inline(always)]
unsafe fn syscall4(num: usize, a0: usize, a1: usize, a2: usize, a3: usize) -> isize {
    let ret: isize;
    asm!("syscall", in("rax") num, in("rdi") a0, in("rsi") a1, in("rdx") a2, in("r10") a3, out("rcx") _, out("r11") _, lateout("rax") ret);
    ret
}

#[inline(always)]
unsafe fn syscall5(num: usize, a0: usize, a1: usize, a2: usize, a3: usize, a4: usize) -> isize {
    let ret: isize;
    asm!("syscall", in("rax") num, in("rdi") a0, in("rsi") a1, in("rdx") a2, in("r10") a3, in("r8") a4, out("rcx") _, out("r11") _, lateout("rax") ret);
    ret
}

#[inline(always)]
unsafe fn syscall6(
    num: usize,
    a0: usize,
    a1: usize,
    a2: usize,
    a3: usize,
    a4: usize,
    a5: usize,
) -> isize {
    let ret: isize;
    asm!(
        "syscall",
        in("rax") num,
        in("rdi") a0,
        in("rsi") a1,
        in("rdx") a2,
        in("r10") a3,
        in("r8") a4,
        in("r9") a5,
        out("rcx") _,
        out("r11") _,
        lateout("rax") ret,
    );
    ret
}

#[inline(always)]
unsafe fn check(cond: bool, err_code: usize) {
    if !cond {
        syscall1(231, err_code);
        loop {}
    }
}

#[inline(always)]
unsafe fn vload_u32(p: *const u32) -> u32 {
    let v: u32;
    asm!("mov {0:e}, [{1}]", out(reg) v, in(reg) p);
    v
}

#[inline(always)]
unsafe fn vstore_u32(p: *mut u32, v: u32) {
    asm!("lock xchg [{0}], {1:e}", in(reg) p, in(reg) v);
}

#[inline(always)]
unsafe fn at_u8(p: *const u8, off: usize) -> u8 {
    *((p as usize + off) as *const u8)
}

#[inline(always)]
unsafe fn at_u16(p: *const u8, off: usize) -> u16 {
    (at_u8(p, off) as u16) | ((at_u8(p, off + 1) as u16) << 8)
}

#[inline(always)]
unsafe fn at_i32(p: *const i32, idx: usize) -> i32 {
    *((p as usize + idx * 4) as *const i32)
}

#[inline(always)]
unsafe fn at_i64(p: *const u8, off: usize) -> i64 {
    let mut v = 0u64;
    let mut i = 0usize;
    while i < 8 {
        v |= (at_u8(p, off + i) as u64) << (i * 8);
        i += 1;
    }
    v as i64
}

#[inline(always)]
unsafe fn at_usize(p: *const usize, idx: usize) -> usize {
    *((p as usize + idx * 8) as *const usize)
}

unsafe fn cstr_eq(a: *const u8, b: *const u8) -> bool {
    let mut i = 0usize;
    loop {
        let ca = at_u8(a, i);
        let cb = at_u8(b, i);
        if ca != cb {
            return false;
        }
        if ca == 0 {
            return true;
        }
        i += 1;
    }
}

unsafe fn bytes_eq(a: *const u8, b: *const u8, n: usize) -> bool {
    let mut i = 0usize;
    while i < n {
        if at_u8(a, i) != at_u8(b, i) {
            return false;
        }
        i += 1;
    }
    true
}

const ECHILD: isize = -10;
const EAGAIN: isize = -11;
const EINVAL: isize = -22;
const ETIMEDOUT: isize = -110;

const AT_FDCWD: usize = (-100isize) as usize;
const AT_REMOVEDIR: usize = 0x200;

const O_RDONLY: usize = 0;
const O_RDWR: usize = 2;
const O_CREAT: usize = 0x40;
const O_DIRECTORY: usize = 0x10000;
const O_CLOEXEC: usize = 0x80000;

const POLLIN: i16 = 0x001;
const POLLHUP: i16 = 0x010;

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

const FUTEX_WAIT: usize = 0;
const FUTEX_WAKE: usize = 1;

static mut MAIN_TLS: [u64; 4] = [0x1234_5678_9ABC_DEF0, 0, 0, 0];
static mut CHILD_TLS: [u64; 4] = [0xCAFE_BABE_0000_0001, 0, 0, 0];

#[repr(C)]
struct FutexCtx {
    state: u32,
    go: u32,
    counter: u32,
    tls_ok: u32,
}

#[repr(C)]
struct PollCtx {
    wfd: usize,
}

#[repr(C)]
struct ExecArgs {
    path: usize,
    argv: usize,
    envp: usize,
}

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

extern "C" fn futex_child_entry(arg: usize) -> i32 {
    unsafe {
        let ctx = &mut *(arg as *mut FutexCtx);
        let fs0: u64;
        asm!("mov {}, fs:[0]", out(reg) fs0);
        if fs0 == 0xCAFE_BABE_0000_0001 {
            vstore_u32(&raw mut ctx.tls_ok, 1);
        }
        vstore_u32(&raw mut ctx.state, 1);
        syscall4(202, (&raw const ctx.state) as usize, FUTEX_WAKE, 1, 0);

        while vload_u32(&raw const ctx.go) == 0 {
            let r = syscall4(202, (&raw const ctx.go) as usize, FUTEX_WAIT, 0, 0);
            if r != 0 && r != EAGAIN {
                return 90;
            }
        }
        vstore_u32(&raw mut ctx.counter, 42);
        0
    }
}

extern "C" fn poll_writer_entry(arg: usize) -> i32 {
    unsafe {
        let ctx = &*(arg as *const PollCtx);
        let req = [0i64, 30_000_000i64]; // 30 ms
        syscall2(35, (&raw const req) as usize, 0);
        let msg = *b"ASYNC_PING";
        let w = syscall3(1, ctx.wfd, (&raw const msg) as usize, 10);
        if w != 10 {
            return 91;
        }
        let req2 = [0i64, 15_000_000i64];
        syscall2(35, (&raw const req2) as usize, 0);
        syscall1(3, ctx.wfd);
        0
    }
}

extern "C" fn vfork_exec_entry(arg: usize) -> i32 {
    unsafe {
        let ea = &*(arg as *const ExecArgs);
        syscall3(59, ea.path, ea.argv, ea.envp);
        127
    }
}

unsafe fn test_startup_and_tls(sp: usize) {
    check(sp % 16 == 0, 10);
    let stack = sp as *const usize;
    let argc = *stack;
    check(argc >= 1, 11);

    let mut idx = 1 + argc + 1;
    while at_usize(stack, idx) != 0 {
        idx += 1;
    }
    idx += 1;
    let mut saw_pagesz = false;
    let mut saw_phdr = false;
    let mut saw_entry = false;
    loop {
        let k = at_usize(stack, idx);
        let v = at_usize(stack, idx + 1);
        if k == 0 {
            break;
        }
        if k == 3 {
            saw_phdr = v != 0;
        } else if k == 6 {
            check(v == 4096, 12);
            saw_pagesz = true;
        } else if k == 9 {
            saw_entry = v >= 0x4000_0000;
        }
        idx += 2;
    }
    check(saw_pagesz && saw_phdr && saw_entry, 13);

    let tls = (&raw mut MAIN_TLS) as usize;
    check(syscall2(158, 0x1002, tls) == 0, 14);
    let fs0: u64;
    asm!("mov {}, fs:[0]", out(reg) fs0);
    check(fs0 == 0x1234_5678_9ABC_DEF0, 15);
}

unsafe fn test_futex_and_clone() {
    let stack = syscall6(9, 0, 16384, 3, 0x22, !0usize, 0) as usize;
    check(stack >= 0x6000_0000 && stack < 0x7000_0000, 20);

    // Exercise mprotect + munmap TLB shootdown path.
    let scratch = syscall6(9, 0, 4096, 3, 0x22, !0usize, 0) as usize;
    check(scratch >= 0x6000_0000, 21);
    check(syscall3(10, scratch, 4096, 1) == 0, 22);
    check(syscall2(11, scratch, 4096) == 0, 23);

    let mut ctx = FutexCtx {
        state: 0,
        go: 0,
        counter: 0,
        tls_ok: 0,
    };
    let mut ptid: i32 = 0;
    let mut ctid: i32 = 0;
    let flags = CLONE_VM
        | CLONE_THREAD
        | CLONE_SIGHAND
        | CLONE_FS
        | CLONE_FILES
        | CLONE_SETTLS
        | CLONE_PARENT_SETTID
        | CLONE_CHILD_CLEARTID
        | CLONE_CHILD_SETTID;
    let tid = musl_clone(
        futex_child_entry,
        stack + 16384,
        flags,
        (&raw mut ctx) as usize,
        (&raw mut ptid) as usize,
        (&raw mut CHILD_TLS) as usize,
        (&raw mut ctid) as usize,
    );
    check(tid > 0 && ptid == tid as i32, 24);

    while vload_u32(&raw const ctx.state) == 0 {
        let r = syscall4(202, (&raw const ctx.state) as usize, FUTEX_WAIT, 0, 0);
        check(r == 0 || r == EAGAIN, 25);
    }
    check(vload_u32(&raw const ctx.tls_ok) == 1, 26);

    // Verify main thread's %fs TLS was preserved.
    let main_fs0: u64;
    asm!("mov {}, fs:[0]", out(reg) main_fs0);
    check(main_fs0 == 0x1234_5678_9ABC_DEF0, 27);

    vstore_u32(&raw mut ctx.go, 1);
    let woken = syscall4(202, (&raw const ctx.go) as usize, FUTEX_WAKE, 1, 0);
    check(woken >= 0, 28);

    // Wait for child exit clear_child_tid == 0 via futex.
    let dl = [2i64, 0i64];
    loop {
        let cur = vload_u32((&raw const ctid) as *const u32);
        if cur == 0 {
            break;
        }
        let r = syscall4(
            202,
            (&raw const ctid) as usize,
            FUTEX_WAIT,
            cur as usize,
            (&raw const dl) as usize,
        );
        check(r == 0 || r == EAGAIN, 29);
    }
    check(vload_u32(&raw const ctx.counter) == 42, 30);

    // Verify mismatch -> EAGAIN and timeout -> ETIMEDOUT.
    let fw: u32 = 77;
    check(syscall4(202, (&raw const fw) as usize, FUTEX_WAIT, 11, 0) == EAGAIN, 31);
    let short_to = [0i64, 20_000_000i64];
    check(
        syscall4(
            202,
            (&raw const fw) as usize,
            FUTEX_WAIT,
            77,
            (&raw const short_to) as usize,
        ) == ETIMEDOUT,
        32,
    );

    check(syscall2(11, stack, 16384) == 0, 33);
}

unsafe fn test_pipe2_and_poll() {
    let mut pfds = [0i32; 2];
    check(syscall2(293, (&raw mut pfds) as usize, O_CLOEXEC) == 0, 40);
    let rfd = at_i32((&raw const pfds) as *const i32, 0) as usize;
    let wfd = at_i32((&raw const pfds) as *const i32, 1) as usize;

    check(syscall3(292, rfd, 25, O_CLOEXEC) == 25, 41);
    check(syscall3(292, 25, 25, 0) == EINVAL, 42);
    check(syscall1(3, 25) == 0, 43);

    let stack = syscall6(9, 0, 16384, 3, 0x22, !0usize, 0) as usize;
    check(stack >= 0x6000_0000, 44);
    let ctx = PollCtx { wfd };
    let mut ctid: i32 = 0;
    let flags = CLONE_VM
        | CLONE_THREAD
        | CLONE_SIGHAND
        | CLONE_FS
        | CLONE_FILES
        | CLONE_CHILD_CLEARTID
        | CLONE_CHILD_SETTID;
    let tid = musl_clone(
        poll_writer_entry,
        stack + 16384,
        flags,
        (&raw const ctx) as usize,
        0,
        0,
        (&raw mut ctid) as usize,
    );
    check(tid > 0, 45);

    let mut pfd = PollFd {
        fd: rfd as i32,
        events: POLLIN,
        revents: 0,
    };
    let n = syscall3(7, (&raw mut pfd) as usize, 1, 3000);
    check(n == 1 && (pfd.revents & POLLIN) != 0, 46);

    let mut buf = [0u8; 16];
    let rd = syscall3(0, rfd, (&raw mut buf) as usize, 16);
    let exp = *b"ASYNC_PING";
    check(rd == 10 && bytes_eq((&raw const buf) as *const u8, (&raw const exp) as *const u8, 10), 47);

    // Wait for POLLHUP when writer closes wfd.
    pfd.revents = 0;
    let n2 = syscall3(7, (&raw mut pfd) as usize, 1, 3000);
    check(n2 == 1 && (pfd.revents & POLLHUP) != 0, 48);
    check(syscall3(0, rfd, (&raw mut buf) as usize, 16) == 0, 49);
    check(syscall1(3, rfd) == 0, 50);

    let dl = [2i64, 0i64];
    loop {
        let cur = vload_u32((&raw const ctid) as *const u32);
        if cur == 0 {
            break;
        }
        let _ = syscall4(
            202,
            (&raw const ctid) as usize,
            FUTEX_WAIT,
            cur as usize,
            (&raw const dl) as usize,
        );
    }
    check(syscall2(11, stack, 16384) == 0, 51);
}

unsafe fn dir_contains(dir_path: *const u8, target_name: *const u8) -> bool {
    let dfd = syscall4(257, AT_FDCWD, dir_path as usize, O_RDONLY | O_DIRECTORY, 0);
    if dfd < 0 {
        return false;
    }
    let mut dbuf = [0u8; 512];
    let mut found = false;
    loop {
        let n = syscall3(217, dfd as usize, (&raw mut dbuf) as usize, 512);
        if n <= 0 {
            break;
        }
        let mut off = 0usize;
        while off < n as usize {
            let p = ((&raw const dbuf) as usize + off) as *const u8;
            let reclen = at_u16(p, 16) as usize;
            let name_ptr = (p as usize + 19) as *const u8;
            if cstr_eq(name_ptr, target_name) {
                found = true;
            }
            off += reclen;
        }
    }
    syscall1(3, dfd as usize);
    found
}

unsafe fn test_vfs_and_spawn_wait() {
    let root_p = *b"/\0";
    let bin_n = *b"bin\0";
    let bin_p = *b"/bin\0";
    let suite_n = *b"elf_suite\0";
    check(dir_contains((&raw const root_p) as *const u8, (&raw const bin_n) as *const u8), 60);
    check(dir_contains((&raw const bin_p) as *const u8, (&raw const suite_n) as *const u8), 61);

    let tmp_dir = *b"/posix_tmp\0";
    let file_a = *b"/posix_tmp/a.txt\0";
    let file_b = *b"/posix_tmp/b.txt\0";
    let name_b = *b"b.txt\0";
    check(syscall3(258, AT_FDCWD, (&raw const tmp_dir) as usize, 0o755) == 0, 62);
    let fd = syscall4(257, AT_FDCWD, (&raw const file_a) as usize, O_CREAT | O_RDWR, 0o644);
    check(fd >= 3, 63);
    let payload = *b"hello-v2";
    check(syscall3(1, fd as usize, (&raw const payload) as usize, 8) == 8, 64);
    check(syscall3(8, fd as usize, 0, 0) == 0, 65);
    let mut rbuf = [0u8; 16];
    check(syscall3(0, fd as usize, (&raw mut rbuf) as usize, 16) == 8, 66);
    check(bytes_eq((&raw const rbuf) as *const u8, (&raw const payload) as *const u8, 8), 67);
    let mut st = [0u8; 144];
    check(syscall2(5, fd as usize, (&raw mut st) as usize) == 0, 68);
    check(at_i64((&raw const st) as *const u8, 48) == 8, 69);
    check(syscall1(3, fd as usize) == 0, 70);

    check(
        syscall5(
            316,
            AT_FDCWD,
            (&raw const file_a) as usize,
            AT_FDCWD,
            (&raw const file_b) as usize,
            0,
        ) == 0,
        71,
    );
    check(
        dir_contains((&raw const tmp_dir) as *const u8, (&raw const name_b) as *const u8),
        72,
    );
    check(syscall3(263, AT_FDCWD, (&raw const file_b) as usize, 0) == 0, 73);
    check(syscall3(263, AT_FDCWD, (&raw const tmp_dir) as usize, AT_REMOVEDIR) == 0, 74);

    // Spawn child_ok via CLONE_VM | CLONE_VFORK + execve("/bin/elf_suite", ["elf_suite", "child_ok"])
    let stack = syscall6(9, 0, 16384, 3, 0x22, !0usize, 0) as usize;
    check(stack >= 0x6000_0000, 75);

    let bin_suite = *b"/bin/elf_suite\0";
    let arg_ok = *b"child_ok\0";
    let arg_fault = *b"child_fault\0";
    let env_os = *b"OS=Luma\0";
    let envp = [(&raw const env_os) as usize, 0];

    let argv_ok = [(&raw const bin_suite) as usize, (&raw const arg_ok) as usize, 0];
    let ea_ok = ExecArgs {
        path: (&raw const bin_suite) as usize,
        argv: (&raw const argv_ok) as usize,
        envp: (&raw const envp) as usize,
    };
    let pid1 = musl_clone(
        vfork_exec_entry,
        stack + 16384,
        CLONE_VM | CLONE_VFORK | 17,
        (&raw const ea_ok) as usize,
        0,
        0,
        0,
    );
    check(pid1 > 0, 76);
    let mut st1: i32 = -1;
    let w1 = syscall4(61, pid1 as usize, (&raw mut st1) as usize, 0, 0);
    check(w1 == pid1, 77);
    check(st1 == 0x2a00, 81); // Normal exit with status 42.
    check(syscall4(61, pid1 as usize, (&raw mut st1) as usize, 0, 0) == ECHILD, 78);

    // Spawn child_fault via CLONE_VM | CLONE_VFORK + execve("/bin/elf_suite", ["elf_suite", "child_fault"])
    let argv_fault = [
        (&raw const bin_suite) as usize,
        (&raw const arg_fault) as usize,
        0,
    ];
    let ea_fault = ExecArgs {
        path: (&raw const bin_suite) as usize,
        argv: (&raw const argv_fault) as usize,
        envp: (&raw const envp) as usize,
    };
    let pid2 = musl_clone(
        vfork_exec_entry,
        stack + 16384,
        CLONE_VM | CLONE_VFORK | 17,
        (&raw const ea_fault) as usize,
        0,
        0,
        0,
    );
    check(pid2 > 0, 79);
    let mut st2: i32 = -1;
    let w2 = syscall4(61, pid2 as usize, (&raw mut st2) as usize, 0, 0);
    check(w2 == pid2 && (st2 & 0x7f) == 11, 80); // SIGSEGV = 11

    check(syscall2(11, stack, 16384) == 0, 81);
}

#[no_mangle]
pub unsafe extern "C" fn elf_main(sp: usize) -> usize {
    test_startup_and_tls(sp);

    let stack = sp as *const usize;
    let argc = *stack;
    if argc >= 2 {
        let arg1 = at_usize(stack, 2) as *const u8;
        let s_child_ok = *b"child_ok\0";
        let s_child_fault = *b"child_fault\0";
        let s_futex = *b"stage_futex\0";
        let s_poll = *b"stage_poll\0";
        let s_spawn = *b"stage_spawn_wait\0";

        if cstr_eq(arg1, (&raw const s_child_ok) as *const u8) {
            let msg = *b"CHILD_OK\n";
            syscall3(1, 1, (&raw const msg) as usize, 9);
            return 42;
        }
        if cstr_eq(arg1, (&raw const s_child_fault) as *const u8) {
            // An unused Rust load can disappear under optimization. Issue a real
            // CPU load from the reserved gap to exercise fault delivery.
            asm!("mov {scratch:e}, [{addr}]", scratch = out(reg) _, addr = in(reg) 0x5000_0000usize, options(nostack));
            return 99;
        }
        if cstr_eq(arg1, (&raw const s_futex) as *const u8) {
            test_futex_and_clone();
            return 0;
        }
        if cstr_eq(arg1, (&raw const s_poll) as *const u8) {
            test_pipe2_and_poll();
            return 0;
        }
        if cstr_eq(arg1, (&raw const s_spawn) as *const u8) {
            test_vfs_and_spawn_wait();
            return 0;
        }
    }

    test_futex_and_clone();
    test_pipe2_and_poll();
    test_vfs_and_spawn_wait();

    let pass = *b"RUST_SUITE_PASS\n";
    check(syscall3(1, 1, (&raw const pass) as usize, 16) == 16, 90);
    0
}
