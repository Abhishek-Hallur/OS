#![no_std]
#![no_main]
mod abi;
mod services;
use services::*;
#[no_mangle]
pub extern "C" fn app_entry()->!{
    let mut buf=[0u8;8];
    assert!(version()==1&&ticks()>=0&&size()==3);
    assert!(read_at(1,&mut buf)==Ok(2)&&&buf[..2]==b"bc");
    assert!(read_at(usize::MAX,&mut buf)==Ok(0));
    assert!(close()==0&&close()==-9&&read_at(0,&mut buf)==Err(-9));
    unsafe{
        assert!(call(99,0,0,0)==-38&&call(6,0,17,2)==-22);
        let p=call(6,0,16,2)as usize;
        assert!(p==0x100120000&&call(6,0,1,2)==-12);
        let ptr=(p+65535)as *mut u8;
        assert!(ptr.read_volatile()==0);
        ptr.write_volatile(83);
        assert!(call(7,p,16,1)==0&&ptr.read_volatile()==83);
        assert!(call(7,p+1,1,1)==-22&&call(7,p,16,3)==-22);
        assert!(call(8,p,16,0)==0&&call(8,p,1,0)==-22);
        assert!(call(6,0,16,2)==p as isize&&ptr.read_volatile()==0);
        ptr.write_volatile(77);
    }
    abi::reply("OK")
}
