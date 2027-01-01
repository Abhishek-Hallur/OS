#![allow(dead_code)]

use core::fmt::{Arguments, Write};

pub const WHITE: u32 = 0xffffff;
pub const ACC: [u32; 11] = [
    0x4b7ec9, 0xc79248, 0x36435e, 0x6b6fc8, 0x2e8e8b, 0x9c6282, 0x2f856e, 0xc0725a, 0x7c62b8,
    0x3f78b0, 0x55647f,
];

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GlyphEntry {
    pub offset: u32,
    pub x_off: i16,
    pub y_off: i16,
    pub width: u16,
    pub height: u16,
    pub advance: i16,
    pub _pad: u16,
}

const ATLAS_ENTRIES: usize = 3 * 95;

#[derive(Clone, Copy)]
pub struct FmtBuf<const N: usize> {
    buf: [u8; N],
    pub len: usize,
}

impl<const N: usize> FmtBuf<N> {
    pub const fn empty() -> Self {
        Self { buf: [0; N], len: 0 }
    }
    pub fn str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }
    pub fn push_byte(&mut self, b: u8) {
        if self.len < N {
            self.buf[self.len] = b;
            self.len += 1;
        }
    }
}

impl<const N: usize> Write for FmtBuf<N> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for b in s.bytes() {
            if self.len < N {
                self.buf[self.len] = b;
                self.len += 1;
            }
        }
        Ok(())
    }
}

pub fn fmt<const N: usize>(a: Arguments) -> FmtBuf<N> {
    let mut t = FmtBuf::empty();
    let _ = t.write_fmt(a);
    t
}

#[inline(always)]
pub fn mix(a: u32, b: u32, t: u32) -> u32 {
    let s = 256 - t;
    ((((a & 0xff00ff) * s + (b & 0xff00ff) * t) >> 8) & 0xff00ff)
        | ((((a & 0xff00) * s + (b & 0xff00) * t) >> 8) & 0xff00)
}

#[inline]
fn isqrt(mut n: u32) -> u32 {
    let mut res = 0u32;
    let mut bit = 1u32 << 30;
    while bit > n {
        bit >>= 2;
    }
    while bit != 0 {
        if n >= res + bit {
            n -= res + bit;
            res = (res >> 1) + bit;
        } else {
            res >>= 1;
        }
        bit >>= 2;
    }
    res
}

#[inline]
pub fn aa_cov(u: i32, v: i32, x: i32, y: i32, w: i32, h: i32, r: i32) -> u32 {
    if w <= 0 || h <= 0 {
        return 0;
    }
    let px = u * 16 + 8;
    let py = v * 16 + 8;
    let x0 = x * 16;
    let x1 = (x + w) * 16;
    let y0 = y * 16;
    let y1 = (y + h) * 16;
    if px <= x0 - 8 || px >= x1 + 8 || py <= y0 - 8 || py >= y1 + 8 {
        return 0;
    }
    if r <= 0 {
        return 256;
    }
    let r16 = (r * 16) as u32;
    let cx0 = (x + r) * 16;
    let cx1 = (x + w - r) * 16;
    let cy0 = (y + r) * 16;
    let cy1 = (y + h - r) * 16;
    let dx = (cx0 - px).max(px - cx1).max(0) as u32;
    let dy = (cy0 - py).max(py - cy1).max(0) as u32;
    if dx == 0 && dy == 0 {
        return 256;
    }
    let r_out = r16 + 8;
    let r_in = r16.saturating_sub(8);
    let d2 = dx * dx + dy * dy;
    if d2 <= r_in * r_in {
        return 256;
    }
    if d2 >= r_out * r_out {
        return 0;
    }
    let d = isqrt(d2);
    (r_out.saturating_sub(d) * 16).min(256)
}

pub struct Surface<'a> {
    pub pixels: &'a mut [u32],
    pub w: usize,
    pub h: usize,
    pub scale_pct: usize,
    pub atlas: &'a [u8],
}

impl<'a> Surface<'a> {
    pub fn sc(&self, v: i32) -> i32 {
        (v * self.scale_pct as i32 + 50) / 100
    }

    pub fn glyph_entry(&self, z: usize, b: u8) -> GlyphEntry {
        let z = z.min(2);
        let ch_idx = (b.clamp(32, 126) - 32) as usize;
        let slot = z * 95 + ch_idx;
        let base = self.atlas.as_ptr() as *const GlyphEntry;
        unsafe { *base.add(slot) }
    }

    pub fn text_width(&self, s: &str, z: usize) -> i32 {
        let mut w = 0i32;
        for b in s.bytes() {
            w += self.glyph_entry(z, b).advance as i32;
        }
        w
    }

    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32, t: u32) {
        self.paint(x, y, w, h, r, c, t, false);
    }

    pub fn paint(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32, t: u32, border: bool) {
        let t = t.min(256);
        if w <= 0 || h <= 0 || t == 0 {
            return;
        }
        let cw = self.w as i32;
        let ch = self.h as i32;
        let r = r.clamp(0, w.min(h) / 2);
        let y_start = y.max(0);
        let y_end = (y + h).min(ch);
        let x_start = x.max(0);
        let x_end = (x + w).min(cw);
        if y_start >= y_end || x_start >= x_end {
            return;
        }
        let mid_y0 = y + r;
        let mid_y1 = y + h - r;
        let left_end = (x + r).clamp(x_start, x_end);
        let right_start = (x + w - r).clamp(left_end, x_end);

        for v in y_start..y_end {
            let row_off = (v as usize) * self.w;
            if v >= mid_y0 && v < mid_y1 {
                let row = &mut self.pixels[row_off + x_start as usize..row_off + x_end as usize];
                if t == 256 {
                    row.fill(c);
                } else {
                    let len = row.len();
                    let skip = border && v - y >= 32 && y + h - v >= 44 && len > 80;
                    if skip {
                        let (left, rest) = row.split_at_mut(40);
                        for p in left.iter_mut().chain(rest.iter_mut().rev().take(40)) {
                            *p = mix(*p, c, t);
                        }
                    } else {
                        for p in row.iter_mut() {
                            *p = mix(*p, c, t);
                        }
                    }
                }
            } else {
                for u in x_start..left_end {
                    let cov = aa_cov(u, v, x, y, w, h, r);
                    if cov != 0 {
                        let a = (t * cov) >> 8;
                        if a != 0 {
                            let p = &mut self.pixels[row_off + u as usize];
                            *p = if a == 256 { c } else { mix(*p, c, a) };
                        }
                    }
                }
                if left_end < right_start {
                    let row =
                        &mut self.pixels[row_off + left_end as usize..row_off + right_start as usize];
                    if t == 256 {
                        row.fill(c);
                    } else {
                        for p in row.iter_mut() {
                            *p = mix(*p, c, t);
                        }
                    }
                }
                for u in right_start..x_end {
                    let cov = aa_cov(u, v, x, y, w, h, r);
                    if cov != 0 {
                        let a = (t * cov) >> 8;
                        if a != 0 {
                            let p = &mut self.pixels[row_off + u as usize];
                            *p = if a == 256 { c } else { mix(*p, c, a) };
                        }
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn border_rect(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        r: i32,
        fill: u32,
        fill_a: u32,
        stroke: u32,
        stroke_a: u32,
    ) {
        let fill_a = fill_a.min(256);
        let stroke_a = stroke_a.min(256);
        if w <= 0 || h <= 0 || (fill_a == 0 && stroke_a == 0) {
            return;
        }
        let cw = self.w as i32;
        let ch = self.h as i32;
        let r = r.clamp(0, w.min(h) / 2);
        let r_in = (r - 1).max(0);
        let y_start = y.max(0);
        let y_end = (y + h).min(ch);
        let x_start = x.max(0);
        let x_end = (x + w).min(cw);
        if y_start >= y_end || x_start >= x_end {
            return;
        }
        let mid_y0 = y + r.max(1);
        let mid_y1 = y + h - r.max(1);
        let left_end = (x + r).clamp(x_start, x_end);
        let right_start = (x + w - r).clamp(left_end, x_end);
        let has_inner = w > 2 && h > 2;

        for v in y_start..y_end {
            let row_off = (v as usize) * self.w;
            if v >= mid_y0 && v < mid_y1 {
                if stroke_a != 0 && x >= 0 && x < cw {
                    let p = &mut self.pixels[row_off + x as usize];
                    *p = if stroke_a == 256 {
                        stroke
                    } else {
                        mix(*p, stroke, stroke_a)
                    };
                }
                if has_inner && fill_a != 0 {
                    let ix0 = (x + 1).max(x_start);
                    let ix1 = (x + w - 1).min(x_end);
                    if ix0 < ix1 {
                        let row = &mut self.pixels[row_off + ix0 as usize..row_off + ix1 as usize];
                        if fill_a == 256 {
                            row.fill(fill);
                        } else {
                            for p in row.iter_mut() {
                                *p = mix(*p, fill, fill_a);
                            }
                        }
                    }
                }
                let rx = x + w - 1;
                if stroke_a != 0 && rx > x && rx >= 0 && rx < cw {
                    let p = &mut self.pixels[row_off + rx as usize];
                    *p = if stroke_a == 256 {
                        stroke
                    } else {
                        mix(*p, stroke, stroke_a)
                    };
                }
            } else {
                for u in x_start..left_end {
                    let out_cov = aa_cov(u, v, x, y, w, h, r);
                    if out_cov == 0 {
                        continue;
                    }
                    let in_cov = if has_inner {
                        aa_cov(u, v, x + 1, y + 1, w - 2, h - 2, r_in)
                    } else {
                        0
                    };
                    let p = &mut self.pixels[row_off + u as usize];
                    if fill_a != 0 && in_cov != 0 {
                        let fa = (fill_a * in_cov) >> 8;
                        if fa != 0 {
                            *p = if fa == 256 { fill } else { mix(*p, fill, fa) };
                        }
                    }
                    let ring = out_cov.saturating_sub(in_cov);
                    if stroke_a != 0 && ring != 0 {
                        let sa = (stroke_a * ring) >> 8;
                        if sa != 0 {
                            *p = if sa == 256 { stroke } else { mix(*p, stroke, sa) };
                        }
                    }
                }
                if left_end < right_start {
                    let is_edge = v == y || v == y + h - 1;
                    let col = if is_edge { stroke } else { fill };
                    let a = if is_edge { stroke_a } else { fill_a };
                    if a != 0 {
                        let row = &mut self.pixels
                            [row_off + left_end as usize..row_off + right_start as usize];
                        if a == 256 {
                            row.fill(col);
                        } else {
                            for p in row.iter_mut() {
                                *p = mix(*p, col, a);
                            }
                        }
                    }
                }
                for u in right_start..x_end {
                    let out_cov = aa_cov(u, v, x, y, w, h, r);
                    if out_cov == 0 {
                        continue;
                    }
                    let in_cov = if has_inner {
                        aa_cov(u, v, x + 1, y + 1, w - 2, h - 2, r_in)
                    } else {
                        0
                    };
                    let p = &mut self.pixels[row_off + u as usize];
                    if fill_a != 0 && in_cov != 0 {
                        let fa = (fill_a * in_cov) >> 8;
                        if fa != 0 {
                            *p = if fa == 256 { fill } else { mix(*p, fill, fa) };
                        }
                    }
                    let ring = out_cov.saturating_sub(in_cov);
                    if stroke_a != 0 && ring != 0 {
                        let sa = (stroke_a * ring) >> 8;
                        if sa != 0 {
                            *p = if sa == 256 { stroke } else { mix(*p, stroke, sa) };
                        }
                    }
                }
            }
        }
    }

    fn mask_sized(&mut self, x: i32, y: i32, mw: usize, c: u32, data: &[u8]) {
        let cw = self.w as i32;
        let ch = self.h as i32;
        if mw == 0 {
            return;
        }
        for (j, row) in data.chunks_exact(mw).enumerate() {
            let v = y + j as i32;
            if v < 0 || v >= ch {
                continue;
            }
            let row_off = (v as usize) * self.w;
            for (i, &t) in row.iter().enumerate() {
                let u = x + i as i32;
                if t != 0 && u >= 0 && u < cw {
                    let p = &mut self.pixels[row_off + u as usize];
                    *p = mix(*p, c, t as u32 + 1);
                }
            }
        }
    }

    pub fn text(&mut self, mut x: i32, y: i32, s: &str, z: usize, c: u32) -> i32 {
        let base_off = ATLAS_ENTRIES * core::mem::size_of::<GlyphEntry>();
        for b in s.bytes() {
            let ge = self.glyph_entry(z, b);
            let gw = ge.width as usize;
            let gh = ge.height as usize;
            let off = ge.offset as usize;
            let len = gw * gh;
            if gw > 0 && gh > 0 && off >= base_off && off + len <= self.atlas.len() {
                let bitmap = &self.atlas[off..off + len];
                self.mask_sized(x + ge.x_off as i32, y + ge.y_off as i32, gw, c, bitmap);
            }
            x += ge.advance as i32;
        }
        x
    }

    pub fn card(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        r: i32,
        fill: u32,
        fill_a: u32,
        stroke: u32,
        stroke_a: u32,
    ) {
        self.border_rect(x, y, w, h, r, fill, fill_a, stroke, stroke_a);
    }

    pub fn divider(&mut self, x: i32, y: i32, w: i32, color: u32, alpha: u32) {
        self.rect(x, y, w, 1, 0, color, alpha);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn button(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        r: i32,
        label: &str,
        fill: u32,
        fill_a: u32,
        fg: u32,
        stroke: u32,
        stroke_a: u32,
    ) {
        let sc = self.scale_pct.max(100) as i32;
        let th = 18 * sc / 100;
        self.border_rect(x, y, w, h, r, fill, fill_a, stroke, stroke_a);
        let tw = self.text_width(label, 0);
        self.text(x + (w - tw) / 2, y + (h - th).max(0) / 2, label, 0, fg);
    }

    pub fn toggle(&mut self, x: i32, y: i32, w: i32, h: i32, on: bool, on_color: u32) {
        let r = h / 2;
        let knob = (h - 6).max(8);
        self.border_rect(
            x,
            y,
            w,
            h,
            r,
            if on { on_color } else { 0x5c6882 },
            256,
            WHITE,
            28,
        );
        let kx = if on { x + w - knob - 3 } else { x + 3 };
        self.rect(kx, y + 3, knob, knob, knob / 2, WHITE, 256);
    }
}
