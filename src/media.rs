//! Text media reader: P1 portable bitmaps, optionally concatenated.
//! Frame data always comes from a document in the user's volume.
use crate::gfx::Canvas;
pub struct Bitmaps {
    width: usize,
    height: usize,
    count: usize,
    pixels: [u8; 2048],
}
impl Bitmaps {
    pub fn parse(s: &str) -> Option<Self> {
        let mut words = s.lines().flat_map(|line| {
            line.split('#')
                .next()
                .unwrap_or("")
                .split_ascii_whitespace()
        });
        let mut result = Self {
            width: 0,
            height: 0,
            count: 0,
            pixels: [0; 2048],
        };
        let mut i = 0;
        while let Some(tag) = words.next() {
            if tag != "P1" && tag != "p1" {
                return None;
            }
            let w = words.next()?.parse::<usize>().ok()?;
            let h = words.next()?.parse::<usize>().ok()?;
            if !(1..=128).contains(&w) || !(1..=96).contains(&h) {
                return None;
            }
            if i != 0 && (w != result.width || h != result.height) {
                return None;
            }
            result.width = w;
            result.height = h;
            let end = i + w * h;
            while i < end {
                for b in words.next()?.bytes() {
                    if i == end || !matches!(b, 48 | 49) {
                        return None;
                    }
                    *result.pixels.get_mut(i)? = b - 48;
                    i += 1;
                }
            }
            result.count += 1;
        }
        if result.count == 0 {
            None
        } else {
            Some(result)
        }
    }
    pub fn frames(&self) -> u64 {
        self.count as u64
    }
    #[allow(dead_code)]
    pub fn draw(&self, g: &mut Canvas, x: i32, y: i32, n: u64) {
        self.paint(g, x, y, n, 432, 240)
    }
    #[allow(dead_code)]
    pub fn paint(&self, g: &mut Canvas, x: i32, y: i32, n: u64, max_w: usize, max_h: usize) {
        let zoom = (max_w / self.width).min(max_h / self.height) as i32;
        let x = x - self.width as i32 * zoom / 2;
        let y = y - self.height as i32 * zoom / 2;
        let first = (n % self.frames()) as usize * self.width * self.height;
        for i in 0..self.width * self.height {
            let color = if self.pixels[first + i] == 0 {
                0xf4f6ff
            } else {
                0x101521
            };
            g.rect(
                x + (i % self.width) as i32 * zoom,
                y + (i / self.width) as i32 * zoom,
                zoom,
                zoom,
                0,
                color,
                256,
            )
        }
    }
}
