#![no_std]
#![no_main]
mod abi;
mod services;
#[no_mangle]
pub extern "C" fn app_entry()->!{
    let mut chunk=[0u8;128];
    let mut at=0;
    let mut words=0;
    let mut inside=false;
    loop{
        let Ok(n)=services::read_at(at,&mut chunk)else{abi::reply("File read failed")};
        if n==0{break}
        for c in &chunk[..n]{
            if c.is_ascii_whitespace(){inside=false}
            else if !inside{words+=1;inside=true}
        }
        at+=n
    }
    if services::close()!=0{abi::reply("File close failed")}
    abi::number(words)
}
