#![no_std]
#![no_main]
mod abi;
#[no_mangle]
pub extern "C" fn app_entry()->!{
    let words=abi::input().split(|c|c.is_ascii_whitespace()).filter(|s|!s.is_empty()).count();
    abi::number(words as i64)
}
