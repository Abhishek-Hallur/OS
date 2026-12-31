use crate::hal::Screen;
const WALL: &[u8] = include_bytes!("../out/dusk");
const FONT: &[u8] = include_bytes!("../out/font");
const ICON: &[u8] = include_bytes!("../out/glyph");
pub const WHITE: u32 = 0xffffff;
pub const ACC: [u32; 11] = [
    0x3987ee, 0xe39837, 0x34415c, 0x7273df, 0x249d94, 0xc66393, 0x1b9270, 0xdf7150, 0x995dea,
    0x397ac8, 0x586483,
];
pub struct Canvas(pub [u32; 1024 * 768]);
fn mix(a: u32, b: u32, t: u32) -> u32 {
    let s = 256 - t;
    ((((a & 0xff00ff) * s + (b & 0xff00ff) * t) >> 8) & 0xff00ff)
        | ((((a & 0xff00) * s + (b & 0xff00) * t) >> 8) & 0xff00)
}
impl Canvas {
    pub fn wall(&mut self, theme: usize) {
        for (i, p) in WALL.chunks_exact(3).enumerate() {
            let mut c = u32::from_be_bytes([0, p[0], p[1], p[2]]);
            if theme == 1 {
                c = mix(c, 0x051733, 136)
            }
            if theme == 2 {
                c = u32::from_be_bytes([0, p[2] / 2, p[0], p[1]])
            }
            let j = i / 512 * 2048 + i % 512 * 2;
            for d in [0, 1, 1024, 1025] {
                self.0[j + d] = c
            }
        }
    }
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32, t: u32) {
        self.paint(x, y, w, h, r, c, t, false)
    }
    pub fn paint(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32, t: u32, border: bool) {
        for v in y.max(0)..(y + h).min(768) {
            let dy = (r - (v - y).min(y + h - v - 1)).max(0);
            let mut d = 0;
            while d < r && (r - d) * (r - d) + dy * dy > r * r {
                d += 1
            }
            let a = (x + d).clamp(0, 1024);
            let b = (x + w - d).clamp(a, 1024);
            let row = &mut self.0[(v * 1024 + a) as usize..(v * 1024 + b) as usize];
            if t == 256 {
                row.fill(c)
            } else {
                let len = row.len();
                // The opaque window covers the center of each shadow.
                let skip = border && v - y >= 32 && y + h - v >= 44 && len > 80;
                let (left, rest) = row.split_at_mut(if skip { 40 } else { len });
                for p in left.iter_mut().chain(rest.iter_mut().rev().take(40)) {
                    *p = mix(*p, c, t)
                }
            }
        }
    }
    fn mask(&mut self, x: i32, y: i32, c: u32, data: &[u8]) {
        for (j, row) in data.chunks_exact(32).enumerate() {
            let v = y + j as i32;
            if !(0..768).contains(&v) {
                continue;
            }
            for (i, &t) in row.iter().enumerate() {
                let u = x + i as i32;
                if t != 0 && (0..1024).contains(&u) {
                    let p = &mut self.0[(v * 1024 + u) as usize];
                    *p = mix(*p, c, t as u32 + 1)
                }
            }
        }
    }
    pub fn icon(&mut self, x: i32, y: i32, i: usize) {
        self.rect(x, y, 46, 46, 12, ACC[i], 256);
        self.rect(x + 1, y + 1, 44, 23, 10, WHITE, 21);
        self.mask(x + 7, y + 7, WHITE, &ICON[i * 1024..][..1024])
    }
    pub fn text(&mut self, mut x: i32, y: i32, s: &str, z: usize, c: u32) -> i32 {
        for b in s.bytes() {
            let k = (95 * z + (b.clamp(32, 126) - 32) as usize) * 1153;
            self.mask(x, y, c, &FONT[k + 1..k + 1153]);
            x += FONT[k] as i32;
        }
        x
    }
    pub fn show(&self, s: &mut Screen, x: i32, y: i32, w: i32, h: i32) {
        let a = x.clamp(0, 1024) as usize;
        let b = (x + w).clamp(0, 1024) as usize;
        for j in y.max(0) as usize..(y + h).min(768) as usize {
            let src = &self.0[j * 1024 + a..j * 1024 + b];
            let dst = &mut s.fb[j * s.stride + a..j * s.stride + b];
            if s.rgb {
                for (d, v) in dst.iter_mut().zip(src) {
                    *d = v.swap_bytes() >> 8
                }
            } else {
                dst.copy_from_slice(src)
            }
        }
    }
}
pub fn pointer(s: &mut Screen, x: i32, y: i32) {
    for j in 0..20 {
        for i in 0..=j / 2 {
            let (u, v) = (x + i, y + j);
            if u < 1024 && v < 768 && j + i < 21 {
                s.fb[(v as usize) * s.stride + u as usize] = if i == 0 || i == j / 2 || j + i == 20
                {
                    0x121226
                } else {
                    WHITE
                }
            }
        }
    }
}

pub fn advance(b: u8) -> i32 {
    FONT[(b - 32) as usize * 1153] as i32
}
impl Canvas {
    // Restricted Y4M profile. Accept only fixed-size frames and no frame tags.
    pub fn movie(&mut self, x: i32, y: i32, n: u64) {
        let data = include_bytes!("../out/orbit.y4m");
        let Some(frames) = data.strip_prefix(b"YUV4MPEG2 W144 H80 F20:1 Ip A1:1 Cmono\n") else {
            return;
        };
        let Some(frame) = frames.chunks_exact(6 + 144 * 80).nth((n % 80) as usize) else {
            return;
        };
        let Some(luma) = frame.strip_prefix(b"FRAME\n") else {
            return;
        };
        for (j, row) in luma.chunks_exact(144).enumerate() {
            for (i, &v) in row.iter().enumerate() {
                let color = mix(0x080b2a, 0xffe1ac, (v as u32 - 16) * 256 / 219);
                for d in 0..3 {
                    let k = (y as usize + 3 * j + d) * 1024 + x as usize + 3 * i;
                    self.0[k..k + 3].fill(color)
                }
            }
        }
    }
}
