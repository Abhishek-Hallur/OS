use crate::hal::{out, read};
unsafe fn send(port: u16, b: u8) {
    for _ in 0..10000 {
        if read(100) & 2 == 0 {
            out(port, b);
            break;
        }
    }
}
pub unsafe fn start() {
    for _ in 0..128 {
        if read(100) & 1 == 0 {
            break;
        }
        read(96);
    }
    send(100, 0xa8);
    send(100, 0x60);
    send(96, 0x47);
    send(100, 0xd4);
    send(96, 0xf4);
    for _ in 0..20000 {
        if read(100) & 1 != 0 {
            read(96);
            break;
        }
    }
}
pub struct Input {
    pub x: i32,
    pub y: i32,
    pub down: bool,
    w: i32,
    h: i32,
    shift: bool,
    ctrl: bool,
    alt: bool,
    packet: [u8; 3],
    n: usize,
}
impl Input {
    pub fn new(width: i32, height: i32) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        Self {
            x: w / 2,
            y: h / 2,
            down: false,
            w,
            h,
            shift: false,
            ctrl: false,
            alt: false,
            packet: [0; 3],
            n: 0,
        }
    }
    pub unsafe fn poll(&mut self) -> Option<u8> {
        let s = read(100);
        if s & 1 == 0 {
            return None;
        }
        let b = read(96);
        if s & 32 != 0 {
            if self.n == 0 && b & 8 == 0 {
                return Some(0);
            }
            self.packet[self.n] = b;
            self.n += 1;
            if self.n == 3 {
                self.n = 0;
                let [a, u, v] = self.packet;
                self.x = (self.x + u as i32 - ((a & 16) as i32 * 16)).clamp(0, self.w - 1);
                self.y = (self.y - v as i32 + ((a & 32) as i32 * 8)).clamp(0, self.h - 1);
                self.down = a & 1 != 0;
            }
            return Some(0);
        }
        let k = b & 127;
        if k == 42 || k == 54 {
            self.shift = b < 128
        }
        if k == 29 {
            self.ctrl = b < 128
        }
        if k == 56 {
            self.alt = b < 128
        }
        if b >= 128 {
            return Some(0);
        }
        let low = b"  1234567890-=  qwertyuiop[]  asdfghjkl;'\x60 \\zxcvbnm,./";
        let high = b"  !@#$%^&*()_+  QWERTYUIOP{}  ASDFGHJKL:\"~ |ZXCVBNM<>?";
        Some(match b {
            1 => 27,
            14 => 8,
            15 => if self.alt { 145 } else { 9 },
            28 => 13,
            57 => 32,
            59..=68 => 128 + b - 59,
            87 => 138,
            88 => 139,
            75 => 140,
            77 => 141,
            72 => 142,
            80 => 143,
            83 => 144,
            2..=13 | 16..=27 | 30..=41 | 43..=53 => {
                if self.ctrl {
                    low[b as usize] & 31
                } else if self.shift {
                    high[b as usize]
                } else {
                    low[b as usize]
                }
            }
            _ => 0,
        })
    }
}
