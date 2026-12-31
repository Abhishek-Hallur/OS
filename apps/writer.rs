#![no_std]
#![no_main]
mod abi;
mod services;

const MAX_DOC: usize = 2048;

#[no_mangle]
pub extern "C" fn app_entry() -> ! {
    // Argument page layout (read-only at 0x100100000):
    // [0..4]:   arg_len (u32 LE)
    // [4]:      op (0=insert, 1=backspace, 2=delete, 0xff=fault probe)
    // [5..7]:   cursor (u16 LE)
    // [7]:      byte to insert (for op=0)
    // Document bytes are read from snapshot descriptor 3 (read-only).
    let arg = abi::input();
    if arg.len() < 4 {
        abi::reply("ERR");
    }
    let op = arg[0];
    if op == 0xff {
        // Deliberate ring-3 null dereference for crash-isolation testing.
        unsafe {
            let p = 0x10usize as *const u8;
            let _ = core::ptr::read_volatile(p);
        }
        abi::reply("UNREACHABLE");
    }
    let mut cursor = u16::from_le_bytes([arg[1], arg[2]]) as usize;
    let ch = arg[3];

    let mut doc = [0u8; MAX_DOC];
    let mut len = 0usize;
    let mut chunk = [0u8; 256];
    loop {
        let Ok(n) = services::read_at(len, &mut chunk) else {
            abi::reply("ERR");
        };
        if n == 0 {
            break;
        }
        let take = n.min(MAX_DOC - len);
        doc[len..len + take].copy_from_slice(&chunk[..take]);
        len += take;
        if len >= MAX_DOC {
            break;
        }
    }
    let _ = services::close();

    if cursor > len {
        cursor = len;
    }
    match op {
        0 if len < MAX_DOC && (ch.is_ascii_graphic() || ch == 32 || ch == 10) => {
            doc.copy_within(cursor..len, cursor + 1);
            doc[cursor] = ch;
            len += 1;
            cursor += 1;
        }
        1 if cursor > 0 => {
            cursor -= 1;
            doc.copy_within(cursor + 1..len, cursor);
            len -= 1;
        }
        2 if cursor < len => {
            doc.copy_within(cursor + 1..len, cursor);
            len -= 1;
        }
        _ => {}
    }

    // Write output format to writable reply page 0x100101000:
    // [0..2]: new_cursor (u16 LE)
    // [2..4]: new_len (u16 LE)
    // [4..4+len]: updated document bytes
    let out = 0x100101000usize as *mut u8;
    unsafe {
        let cur_b = (cursor as u16).to_le_bytes();
        let len_b = (len as u16).to_le_bytes();
        out.write(cur_b[0]);
        out.add(1).write(cur_b[1]);
        out.add(2).write(len_b[0]);
        out.add(3).write(len_b[1]);
        if len > 0 {
            core::ptr::copy_nonoverlapping(doc.as_ptr(), out.add(4), len);
        }
    }
    abi::exit(4 + len)
}
