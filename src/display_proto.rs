//! Bounded zero-heap userspace window & display IPC protocol.
//! Defines the wire format used to migrate built-in GUI apps from ring 0 to ring 3
//! over `src/ipc.rs` channels (up to 128 bytes per message).
#![allow(dead_code)]

pub const DISP_MAGIC: u32 = 0x4C55_4D41; // "LUMA"
pub const DISP_VERSION: u16 = 1;
pub const MAX_WIRE: usize = crate::ipc::MAX_MSG_BYTES;

pub const OP_CREATE_SURFACE: u16 = 1;
pub const OP_COMMIT_DAMAGE: u16 = 2;
pub const OP_INPUT_KEY: u16 = 3;
pub const OP_INPUT_POINTER: u16 = 4;
pub const OP_WIN_CONTROL: u16 = 5;
pub const OP_CLOSE_SURFACE: u16 = 6;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub magic: u32,
    pub version: u16,
    pub op: u16,
    pub surface_id: u32,
    pub payload_len: u32,
}

pub const HEADER_SIZE: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Msg {
    CreateSurface { width: u16, height: u16 },
    CommitDamage { x: u16, y: u16, w: u16, h: u16 },
    InputKey { code: u8, mods: u8 },
    InputPointer { x: u16, y: u16, buttons: u8 },
    WinControl { action: u8 }, // 1=close, 2=min, 3=max/restore, 4=focus
    CloseSurface,
}

pub fn encode(surface_id: u32, msg: Msg, out: &mut [u8; MAX_WIRE]) -> Result<usize, &'static str> {
    let (op, plen): (u16, usize) = match msg {
        Msg::CreateSurface { width, height } => {
            if width == 0 || height == 0 || width > 4096 || height > 4096 {
                return Err("bad size");
            }
            out[HEADER_SIZE..HEADER_SIZE + 2].copy_from_slice(&width.to_le_bytes());
            out[HEADER_SIZE + 2..HEADER_SIZE + 4].copy_from_slice(&height.to_le_bytes());
            (OP_CREATE_SURFACE, 4)
        }
        Msg::CommitDamage { x, y, w, h } => {
            if w == 0 || h == 0 {
                return Err("empty damage");
            }
            out[HEADER_SIZE..HEADER_SIZE + 2].copy_from_slice(&x.to_le_bytes());
            out[HEADER_SIZE + 2..HEADER_SIZE + 4].copy_from_slice(&y.to_le_bytes());
            out[HEADER_SIZE + 4..HEADER_SIZE + 6].copy_from_slice(&w.to_le_bytes());
            out[HEADER_SIZE + 6..HEADER_SIZE + 8].copy_from_slice(&h.to_le_bytes());
            (OP_COMMIT_DAMAGE, 8)
        }
        Msg::InputKey { code, mods } => {
            out[HEADER_SIZE] = code;
            out[HEADER_SIZE + 1] = mods;
            (OP_INPUT_KEY, 2)
        }
        Msg::InputPointer { x, y, buttons } => {
            out[HEADER_SIZE..HEADER_SIZE + 2].copy_from_slice(&x.to_le_bytes());
            out[HEADER_SIZE + 2..HEADER_SIZE + 4].copy_from_slice(&y.to_le_bytes());
            out[HEADER_SIZE + 4] = buttons;
            (OP_INPUT_POINTER, 5)
        }
        Msg::WinControl { action } => {
            if !(1..=4).contains(&action) {
                return Err("bad action");
            }
            out[HEADER_SIZE] = action;
            (OP_WIN_CONTROL, 1)
        }
        Msg::CloseSurface => (OP_CLOSE_SURFACE, 0),
    };
    out[0..4].copy_from_slice(&DISP_MAGIC.to_le_bytes());
    out[4..6].copy_from_slice(&DISP_VERSION.to_le_bytes());
    out[6..8].copy_from_slice(&op.to_le_bytes());
    out[8..12].copy_from_slice(&surface_id.to_le_bytes());
    out[12..16].copy_from_slice(&(plen as u32).to_le_bytes());
    Ok(HEADER_SIZE + plen)
}

pub fn decode(bytes: &[u8]) -> Result<(u32, Msg), &'static str> {
    if bytes.len() < HEADER_SIZE || bytes.len() > MAX_WIRE {
        return Err("bounds");
    }
    let magic = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let version = u16::from_le_bytes([bytes[4], bytes[5]]);
    let op = u16::from_le_bytes([bytes[6], bytes[7]]);
    let surface_id = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    let plen = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
    if magic != DISP_MAGIC || version != DISP_VERSION {
        return Err("bad header");
    }
    if HEADER_SIZE + plen != bytes.len() {
        return Err("length mismatch");
    }
    let p = &bytes[HEADER_SIZE..];
    let msg = match op {
        OP_CREATE_SURFACE if plen == 4 => {
            let width = u16::from_le_bytes([p[0], p[1]]);
            let height = u16::from_le_bytes([p[2], p[3]]);
            if width == 0 || height == 0 || width > 4096 || height > 4096 {
                return Err("bad size");
            }
            Msg::CreateSurface { width, height }
        }
        OP_COMMIT_DAMAGE if plen == 8 => {
            let x = u16::from_le_bytes([p[0], p[1]]);
            let y = u16::from_le_bytes([p[2], p[3]]);
            let w = u16::from_le_bytes([p[4], p[5]]);
            let h = u16::from_le_bytes([p[6], p[7]]);
            if w == 0 || h == 0 {
                return Err("empty damage");
            }
            Msg::CommitDamage { x, y, w, h }
        }
        OP_INPUT_KEY if plen == 2 => Msg::InputKey {
            code: p[0],
            mods: p[1],
        },
        OP_INPUT_POINTER if plen == 5 => Msg::InputPointer {
            x: u16::from_le_bytes([p[0], p[1]]),
            y: u16::from_le_bytes([p[2], p[3]]),
            buttons: p[4],
        },
        OP_WIN_CONTROL if plen == 1 && (1..=4).contains(&p[0]) => {
            Msg::WinControl { action: p[0] }
        }
        OP_CLOSE_SURFACE if plen == 0 => Msg::CloseSurface,
        _ => return Err("bad op"),
    };
    Ok((surface_id, msg))
}

#[cfg(user_probe)]
pub unsafe fn tests() {
    let mut wire = [0u8; MAX_WIRE];
    let cases = [
        Msg::CreateSurface { width: 800, height: 600 },
        Msg::CommitDamage { x: 10, y: 20, w: 120, h: 40 },
        Msg::InputKey { code: b'a', mods: 1 },
        Msg::InputPointer { x: 400, y: 300, buttons: 1 },
        Msg::WinControl { action: 3 },
        Msg::CloseSurface,
    ];
    for (i, msg) in cases.iter().enumerate() {
        let n = encode(i as u32 + 1, *msg, &mut wire).unwrap();
        let (sid, decoded) = decode(&wire[..n]).unwrap();
        assert!(sid == i as u32 + 1 && decoded == *msg);
    }
    assert!(encode(1, Msg::CreateSurface { width: 0, height: 600 }, &mut wire) == Err("bad size"));
    assert!(encode(1, Msg::CommitDamage { x: 0, y: 0, w: 0, h: 10 }, &mut wire) == Err("empty damage"));
    assert!(encode(1, Msg::WinControl { action: 9 }, &mut wire) == Err("bad action"));
    assert!(decode(&wire[..4]) == Err("bounds"));
    let n = encode(1, Msg::CloseSurface, &mut wire).unwrap();
    wire[0] ^= 0xff;
    assert!(decode(&wire[..n]) == Err("bad header"));
    crate::hal::log("DISP_PROTO_OK\n");
}
