#![allow(dead_code)]
use core::arch::asm;
#[panic_handler]
fn panic(_: &core::panic::PanicInfo)->!{exit(4097)}
pub fn exit(n:usize)->!{
    unsafe{asm!("int 128",in("rax")1usize,in("rdx")n,options(noreturn))}
}
pub fn reply(s:&str)->!{
    let n=s.len().min(4096);
    unsafe{core::ptr::copy_nonoverlapping(s.as_ptr(),0x100101000usize as *mut u8,n)}
    exit(n)
}
pub fn input()->&'static [u8]{
    let addr=0x100100000usize as *const u8;
    unsafe{core::slice::from_raw_parts(addr.add(4),addr.cast::<u32>().read().min(4092) as usize)}
}
pub fn number(value:i64)->!{
    let mut buf=[0u8;22];
    let mut i=buf.len();
    let mut n=value.unsigned_abs();
    loop{i-=1;buf[i]=48+(n%10)as u8;n/=10;if n==0{break}}
    if value<0{i-=1;buf[i]=b'-'}
    reply(core::str::from_utf8(&buf[i..]).unwrap())
}
