//! Native SDK for returning Luma calls. Only the exit primitive is divergent.
#![allow(dead_code)]
use core::arch::asm;
pub unsafe fn call(op:usize,a:usize,b:usize,c:usize)->isize{
    let value:isize;
    asm!("int 128",inlateout("rax")op=>value,in("rdx")a,in("r8")b,in("r9")c);
    value
}
pub fn version()->isize{unsafe{call(2,0,0,0)}}
pub fn ticks()->isize{unsafe{call(3,0,0,0)}}
pub fn read_at(offset:usize,buf:&mut [u8])->Result<usize,isize>{
    let n=unsafe{call(4,3,offset,buf.len().min(4096))};
    if n<0{return Err(n)}
    let n=n as usize;
    if n>buf.len(){return Err(-22)}
    unsafe{core::ptr::copy_nonoverlapping(0x100101000usize as *const u8,buf.as_mut_ptr(),n)}
    Ok(n)
}
pub fn close()->isize{unsafe{call(5,3,0,0)}}
pub fn size()->isize{unsafe{call(9,3,0,0)}}

