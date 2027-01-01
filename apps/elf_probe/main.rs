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
impl Neg for i64 {
    type Output = i64;
    #[inline(always)]
    fn neg(self) -> i64 {
        0i64 - self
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
impl_ord!(u8, u16, u32, u64, usize, i32, i64, isize);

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

impl Shl<usize> for u64 {
    type Output = u64;
    #[inline(always)]
    fn shl(self, rhs: usize) -> u64 { self << rhs }
}
impl Shl<i32> for u64 {
    type Output = u64;
    #[inline(always)]
    fn shl(self, rhs: i32) -> u64 { self << rhs }
}
impl Shr<i32> for u16 {
    type Output = u16;
    #[inline(always)]
    fn shr(self, rhs: i32) -> u16 { self >> rhs }
}
#[lang = "bitor"]
pub trait BitOr<Rhs = Self> {
    type Output;
    fn bitor(self, rhs: Rhs) -> Self::Output;
}
impl BitOr for u64 {
    type Output = u64;
    #[inline(always)]
    fn bitor(self, rhs: u64) -> u64 { self | rhs }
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
    "ud2"
);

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
unsafe fn syscall0(num: usize) -> isize {
    let ret: isize;
    asm!(
        "syscall",
        in("rax") num,
        out("rcx") _,
        out("r11") _,
        lateout("rax") ret,
    );
    ret
}

#[inline(always)]
unsafe fn syscall1(num: usize, a0: usize) -> isize {
    let ret: isize;
    asm!(
        "syscall",
        in("rax") num,
        in("rdi") a0,
        out("rcx") _,
        out("r11") _,
        lateout("rax") ret,
    );
    ret
}

#[inline(always)]
unsafe fn syscall2(num: usize, a0: usize, a1: usize) -> isize {
    let ret: isize;
    asm!(
        "syscall",
        in("rax") num,
        in("rdi") a0,
        in("rsi") a1,
        out("rcx") _,
        out("r11") _,
        lateout("rax") ret,
    );
    ret
}

#[inline(always)]
unsafe fn syscall3(num: usize, a0: usize, a1: usize, a2: usize) -> isize {
    let ret: isize;
    asm!(
        "syscall",
        in("rax") num,
        in("rdi") a0,
        in("rsi") a1,
        in("rdx") a2,
        out("rcx") _,
        out("r11") _,
        lateout("rax") ret,
    );
    ret
}

#[inline(always)]
unsafe fn syscall4(num: usize, a0: usize, a1: usize, a2: usize, a3: usize) -> isize {
    let ret: isize;
    asm!(
        "syscall",
        in("rax") num,
        in("rdi") a0,
        in("rsi") a1,
        in("rdx") a2,
        in("r10") a3,
        out("rcx") _,
        out("r11") _,
        lateout("rax") ret,
    );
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
unsafe fn at_u8(p: *const u8, off: usize) -> u8 {
    *((p as usize + off) as *const u8)
}

#[inline(always)]
unsafe fn set_u8(p: *mut u8, off: usize, val: u8) {
    *((p as usize + off) as *mut u8) = val;
}

#[inline(always)]
unsafe fn at_usize(p: *const usize, idx: usize) -> usize {
    *((p as usize + idx * 8) as *const usize)
}

#[inline(always)]
unsafe fn at_i32(p: *const i32, idx: usize) -> i32 {
    *((p as usize + idx * 4) as *const i32)
}

#[inline(always)]
unsafe fn at_u16(p: *const u16, idx: usize) -> u16 {
    *((p as usize + idx * 2) as *const u16)
}

#[inline(always)]
unsafe fn eq_bytes(a: *const u8, b: *const u8, len: usize) -> bool {
    let mut i = 0usize;
    while i < len {
        if at_u8(a, i) != at_u8(b, i) {
            return false;
        }
        i += 1;
    }
    true
}

#[inline(always)]
unsafe fn any_nonzero(a: *const u8, len: usize) -> bool {
    let mut i = 0usize;
    while i < len {
        if at_u8(a, i) != 0 {
            return true;
        }
        i += 1;
    }
    false
}

#[inline(always)]
unsafe fn read_i64_le(p: *const u8) -> i64 {
    let mut v = 0u64;
    let mut i = 0usize;
    while i < 8 {
        v |= (at_u8(p, i) as u64) << (i * 8);
        i += 1;
    }
    v as i64
}

#[inline(always)]
unsafe fn write_u16_le(p: *mut u8, val: u16) {
    set_u8(p, 0, val as u8);
    set_u8(p, 1, (val >> 8) as u8);
}

#[inline(always)]
unsafe fn write_u16_be(p: *mut u8, val: u16) {
    set_u8(p, 0, (val >> 8) as u8);
    set_u8(p, 1, val as u8);
}

const EBADF: isize = -9;
const EAGAIN: isize = -11;
const EFAULT: isize = -14;
const EINVAL: isize = -22;
const ENOTTY: isize = -25;
const ESPIPE: isize = -29;
const ENOSYS: isize = -38;
const ETIMEDOUT: isize = -110;
const ECONNREFUSED: isize = -111;

static RODATA_MSG: &[u8; 17] = b"ELF_PROBE_STDOUT\n";
static mut TLS_BLOCK: [u64; 4] = [0x1122_3344_5566_7788, 0, 0, 0];

#[repr(C)]
struct IoVec {
    base: usize,
    len: usize,
}

#[no_mangle]
pub unsafe extern "C" fn elf_main(sp: usize) -> usize {
    // 1. Verify SysV x86-64 initial stack alignment, argc, argv, envp, auxv.
    check(sp % 16 == 0, 100);
    let stack = sp as *const usize;
    let argc = *stack;
    check(argc == 2, 101);
    let argv0 = at_usize(stack, 1) as *const u8;
    check(*argv0 == b'e' && at_u8(argv0, 1) == b'l', 102);
    check(at_usize(stack, 3) == 0, 103); // argv NULL
    let env0 = at_usize(stack, 4) as *const u8;
    check(*env0 == b'H', 104);
    check(at_usize(stack, 6) == 0, 105); // envp NULL
    let mut aux_idx = 7usize;
    let mut saw_pagesz = false;
    let mut saw_entry = false;
    let mut saw_phdr = false;
    let mut saw_random = false;
    loop {
        let key = at_usize(stack, aux_idx);
        let val = at_usize(stack, aux_idx + 1);
        if key == 0 {
            break;
        }
        if key == 3 {
            saw_phdr = val != 0;
        } else if key == 6 {
            check(val == 4096, 106);
            saw_pagesz = true;
        } else if key == 9 {
            saw_entry = val >= 0x4000_0000;
        } else if key == 25 {
            check(any_nonzero(val as *const u8, 16), 107);
            saw_random = true;
        }
        aux_idx += 2;
    }
    check(saw_pagesz && saw_entry && saw_phdr && saw_random, 108);

    // 2. Identity & uname.
    check(syscall0(39) > 0, 110); // getpid
    check(syscall0(186) > 0, 111); // gettid
    check(syscall0(102) == 0, 112); // getuid
    check(syscall0(104) == 0, 113); // getgid
    check(syscall0(107) == 0, 114); // geteuid
    check(syscall0(108) == 0, 115); // getegid

    let mut uts = [0u8; 390];
    check(syscall1(63, (&raw mut uts) as usize) == 0, 116); // uname
    let exp_sys = *b"Luma\0";
    let exp_mach = *b"x86_64\0";
    check(eq_bytes((&raw const uts) as *const u8, (&raw const exp_sys) as *const u8, 5), 117);
    check(
        eq_bytes(((&raw const uts) as usize + 260) as *const u8, (&raw const exp_mach) as *const u8, 7),
        118,
    );

    // 3. arch_prctl(ARCH_SET_FS / ARCH_GET_FS) + %fs:0 TLS read.
    let tls_ptr = (&raw mut TLS_BLOCK) as usize;
    check(syscall2(158, 0x1002, 0xffff_8000_0000_0000) == EINVAL, 120);
    check(syscall2(158, 0x1002, tls_ptr) == 0, 121);
    let mut got_fs = 0usize;
    check(syscall2(158, 0x1003, (&raw mut got_fs) as usize) == 0, 122);
    check(got_fs == tls_ptr, 123);
    let fs_word: u64;
    asm!("mov {}, fs:[0]", out(reg) fs_word);
    check(fs_word == 0x1122_3344_5566_7788, 124);

    // 4. brk.
    let brk0 = syscall1(12, 0) as usize;
    check(brk0 >= 0x4000_0000, 130);
    let brk1 = syscall1(12, brk0 + 8192) as usize;
    check(brk1 == brk0 + 8192, 131);
    let bp = brk0 as *mut u8;
    set_u8(bp, 0, 0x5A);
    set_u8(bp, 8191, 0xA5);
    check(at_u8(bp as *const u8, 0) == 0x5A && at_u8(bp as *const u8, 8191) == 0xA5, 132);
    check(syscall1(12, brk0) as usize == brk0, 133);

    // 5. mmap / mprotect / munmap + W^X enforcement.
    check(syscall6(9, 0, 4096, 6, 0x22, !0usize, 0) == EINVAL, 140);
    check(syscall6(9, 0, 4096, 0, 0x22, !0usize, 0) == EINVAL, 147);
    let map_addr = syscall6(9, 0, 8192, 3, 0x22, !0usize, 0) as usize;
    check(map_addr >= 0x6000_0000 && map_addr < 0x7000_0000, 141);
    let mp = map_addr as *mut u8;
    set_u8(mp, 0, 77);
    set_u8(mp, 4096, 88);
    check(syscall3(10, map_addr, 8192, 6) == EINVAL, 142);
    check(syscall3(10, map_addr, 8192, 0) == EINVAL, 148);
    check(syscall3(10, map_addr, 8192, 1) == 0, 143);
    check(at_u8(mp as *const u8, 0) == 77 && at_u8(mp as *const u8, 4096) == 88, 144);
    let ur_path = *b"/dev/urandom\0";
    let ufd = syscall4(257, (-100isize) as usize, (&raw const ur_path) as usize, 0, 0);
    check(ufd >= 3, 145);
    check(syscall3(0, ufd as usize, map_addr, 16) == EFAULT, 146);
    check(syscall2(11, map_addr, 8192) == 0, 147);

    // 6. clock_gettime & nanosleep & sched_yield.
    let mut ts = [0i64; 2];
    check(syscall2(228, 1, (&raw mut ts) as usize) == 0, 150);
    check(syscall2(228, 0, (&raw mut ts) as usize) == ENOSYS, 151);
    let req = [0i64, 15_000_000i64];
    check(syscall2(35, (&raw const req) as usize, 0) == 0, 153);
    check(syscall0(24) == 0, 154);

    // 7. write / writev to stdout.
    check(
        syscall3(1, 1, RODATA_MSG as *const [u8; 17] as usize, 17) == 17,
        160,
    );
    let p1 = *b"VEC1";
    let p2 = *b"VEC2\n";
    let iovs = [
        IoVec { base: (&raw const p1) as usize, len: 4 },
        IoVec { base: (&raw const p2) as usize, len: 5 },
    ];
    check(syscall3(20, 1, (&raw const iovs) as usize, 2) == 9, 161);

    // 8. open / openat / stat / fstat / newfstatat / read / readv / lseek / close.
    let wpath = *b"/etc/welcome.txt\0";
    let wfd = syscall3(2, (&raw const wpath) as usize, 0, 0);
    check(wfd >= 3, 170);
    let mut st = [0u8; 144];
    check(syscall2(5, wfd as usize, (&raw mut st) as usize) == 0, 171);
    let fsize = read_i64_le(((&raw const st) as usize + 48) as *const u8);
    check(fsize == 12, 172);
    let mut st2 = [0u8; 144];
    check(syscall2(4, (&raw const wpath) as usize, (&raw mut st2) as usize) == 0, 173);
    check(
        syscall4(262, (-100isize) as usize, (&raw const wpath) as usize, (&raw mut st2) as usize, 0) == 0,
        174,
    );
    let mut fbuf = [0u8; 16];
    check(syscall3(0, wfd as usize, (&raw mut fbuf) as usize, 4) == 4, 175);
    let exp_luma = *b"Luma";
    let exp_rest = *b" OS 0.3\n";
    check(eq_bytes((&raw const fbuf) as *const u8, (&raw const exp_luma) as *const u8, 4), 176);
    check(syscall3(8, wfd as usize, 0, 0) == 0, 177);
    let mut rv1 = [0u8; 4];
    let mut rv2 = [0u8; 8];
    let riovs = [
        IoVec { base: (&raw mut rv1) as usize, len: 4 },
        IoVec { base: (&raw mut rv2) as usize, len: 8 },
    ];
    check(syscall3(19, wfd as usize, (&raw const riovs) as usize, 2) == 12, 178);
    check(eq_bytes((&raw const rv1) as *const u8, (&raw const exp_luma) as *const u8, 4), 179);
    check(eq_bytes((&raw const rv2) as *const u8, (&raw const exp_rest) as *const u8, 8), 180);
    check(syscall1(3, wfd as usize) == 0, 181);
    check(syscall1(3, wfd as usize) == EBADF, 182);

    let mut rand_a = [0u8; 16];
    check(syscall3(0, ufd as usize, (&raw mut rand_a) as usize, 16) == 16, 183);
    check(any_nonzero((&raw const rand_a) as *const u8, 16), 184);
    check(syscall1(3, ufd as usize) == 0, 185);

    let npath = *b"/dev/null\0";
    let nfd = syscall4(257, (-100isize) as usize, (&raw const npath) as usize, 0, 0);
    check(nfd >= 3, 186);
    check(syscall3(1, nfd as usize, (&raw const p1) as usize, 4) == 4, 187);
    check(syscall3(0, nfd as usize, (&raw mut fbuf) as usize, 4) == 0, 188);
    check(syscall1(3, nfd as usize) == 0, 189);

    // 9. pipe, dup, dup2, fcntl, ioctl.
    let mut pfds = [0i32; 2];
    check(syscall1(22, (&raw mut pfds) as usize) == 0, 190);
    let rfd = at_i32((&raw const pfds) as *const i32, 0) as usize;
    let p_wfd = at_i32((&raw const pfds) as *const i32, 1) as usize;
    check(syscall3(8, rfd, 0, 0) == ESPIPE, 191);
    check(syscall3(16, rfd, 0x5413, (&raw mut fbuf) as usize) == ENOTTY, 192);
    let mut ws = [0u16; 4];
    check(syscall3(16, 1, 0x5413, (&raw mut ws) as usize) == 0, 193);
    let wsp = (&raw const ws) as *const u16;
    check(at_u16(wsp, 0) == 25 && at_u16(wsp, 1) == 80, 194);

    let dup_w = syscall1(32, p_wfd);
    check(dup_w >= 3, 195);
    check(syscall3(72, dup_w as usize, 2, 1) == 0, 196);
    check(syscall3(72, dup_w as usize, 1, 0) == 1, 197);
    check(syscall2(33, rfd, 20) == 20, 198);
    let pipe_msg = *b"PIPE";
    check(syscall3(1, dup_w as usize, (&raw const pipe_msg) as usize, 4) == 4, 199);
    let mut pbuf = [0u8; 8];
    check(syscall3(0, 20, (&raw mut pbuf) as usize, 4) == 4, 200);
    check(eq_bytes((&raw const pbuf) as *const u8, (&raw const pipe_msg) as *const u8, 4), 201);
    check(syscall1(3, rfd) == 0, 202);
    check(syscall1(3, p_wfd) == 0, 203);
    check(syscall1(3, dup_w as usize) == 0, 204);
    check(syscall1(3, 20) == 0, 205);

    // 10. getrandom, getcwd, chdir.
    let mut rng = [0u8; 32];
    check(syscall3(318, (&raw mut rng) as usize, 32, 0) == 32, 210);
    check(any_nonzero((&raw const rng) as *const u8, 32), 211);
    let mut cwd = [0u8; 16];
    check(syscall2(79, (&raw mut cwd) as usize, 16) == 2, 212);
    let root_path = *b"/\0";
    check(eq_bytes((&raw const cwd) as *const u8, (&raw const root_path) as *const u8, 2), 213);
    check(syscall1(80, (&raw const root_path) as usize) == 0, 214);

    // 11. signals, tid, robust list, clone, futex.
    let mut old_mask = 0u64;
    let new_mask = 1u64 << 2;
    check(
        syscall4(14, 0, (&raw const new_mask) as usize, (&raw mut old_mask) as usize, 8) == 0,
        220,
    );
    let act = [0u64; 4];
    let mut old_act = [0u64; 4];
    check(
        syscall4(13, 15, (&raw const act) as usize, (&raw mut old_act) as usize, 8) == 0,
        221,
    );
    let mut ctid = 0u32;
    check(syscall1(218, (&raw mut ctid) as usize) > 0, 222);
    let robust = [0u64; 3];
    check(syscall2(273, (&raw const robust) as usize, 24) == 0, 223);
    check(syscall4(56, 0, 0, 0, 0) == ENOSYS, 224);

    let futex_word: u32 = 10;
    check(syscall4(202, (&raw const futex_word) as usize, 0, 99, 0) == EAGAIN, 225);
    let f_timeout = [0i64, 15_000_000i64];
    check(
        syscall4(
            202,
            (&raw const futex_word) as usize,
            0,
            10,
            (&raw const f_timeout) as usize,
        ) == ETIMEDOUT,
        226,
    );
    check(syscall4(202, (&raw const futex_word) as usize, 1, 1, 0) == 0, 227);

    // 12. socket / connect / sendto / recvfrom loopback.
    let sfd = syscall3(41, 2, 2, 0);
    check(sfd >= 3, 230);
    let mut sa_bad = [0u8; 16];
    let sap_bad = (&raw mut sa_bad) as *mut u8;
    write_u16_le(sap_bad, 2);
    write_u16_be((sap_bad as usize + 2) as *mut u8, 1);
    set_u8(sap_bad, 4, 127);
    set_u8(sap_bad, 7, 1);
    check(syscall3(42, sfd as usize, sap_bad as usize, 16) == ECONNREFUSED, 231);

    let mut sa_echo = [0u8; 16];
    let sap_echo = (&raw mut sa_echo) as *mut u8;
    write_u16_le(sap_echo, 2);
    write_u16_be((sap_echo as usize + 2) as *mut u8, 7);
    set_u8(sap_echo, 4, 127);
    set_u8(sap_echo, 7, 1);
    check(syscall3(42, sfd as usize, sap_echo as usize, 16) == 0, 232);
    let smsg = *b"luma-sock";
    check(syscall6(44, sfd as usize, (&raw const smsg) as usize, 9, 0, 0, 0) == 9, 233);
    let mut rx = [0u8; 32];
    let mut rx_sa = [0u8; 16];
    let mut rx_len: u32 = 16;
    check(
        syscall6(
            45,
            sfd as usize,
            (&raw mut rx) as usize,
            32,
            0,
            (&raw mut rx_sa) as usize,
            (&raw mut rx_len) as usize,
        ) == 9,
        234,
    );
    check(eq_bytes((&raw const rx) as *const u8, (&raw const smsg) as *const u8, 9), 235);
    check(syscall6(45, sfd as usize, (&raw mut rx) as usize, 32, 0, 0, 0) == EAGAIN, 236);
    check(syscall1(3, sfd as usize) == 0, 237);

    // 13. access_ok validation from Ring 3.
    check(syscall3(1, 1, 0x0, 4) == EFAULT, 240);
    check(syscall3(1, 1, 0x20_0000, 4) == EFAULT, 241);
    check(syscall3(1, 1, 0x5000_0000, 4) == EFAULT, 242);
    check(syscall3(1, 1, 0xffff_8000_0000_0000, 4) == EFAULT, 243);
    check(syscall3(318, RODATA_MSG as *const [u8; 17] as usize, 4, 0) == EFAULT, 244);
    check(syscall3(318, elf_main as *const () as usize, 4, 0) == EFAULT, 245);
    check(syscall4(257, (-100isize) as usize, 0x5000_0000, 0, 0) == EFAULT, 246);

    // 14. Unimplemented syscall returns -ENOSYS.
    check(syscall0(999) == ENOSYS, 250);

    42
}
