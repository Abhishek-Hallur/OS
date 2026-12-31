use crate::hal::Screen;

const WALL: &[u8] = include_bytes!("../out/dusk");
const FONT: &[u8] = include_bytes!("../out/font");
const ICON: &[u8] = include_bytes!("../out/glyph");

const WALL_W: usize = 640;
const WALL_H: usize = 360;

pub const WHITE: u32 = 0xffffff;
// Harmonious midnight-blue / slate / soft-violet / aurora-teal palette
pub const ACC: [u32; 11] = [
    0x4b7ec9, // Files - steel sky blue
    0xc79248, // Writer - muted warm amber
    0x36435e, // Terminal - deep slate blue
    0x6b6fc8, // Settings - soft indigo violet
    0x2e8e8b, // Tasks - aurora teal
    0x9c6282, // Overview - muted mauve
    0x2f856e, // Monitor - calm emerald slate
    0xc0725a, // Alerts - muted terracotta
    0x7c62b8, // Player - soft amethyst
    0x3f78b0, // Network - cerulean slate
    0x55647f, // Search - cool slate
];

pub struct Canvas {
    pub pixels: &'static mut [u32],
    pub w: usize,
    pub h: usize,
    pub scale_pct: usize,
}

#[inline(always)]
fn mix(a: u32, b: u32, t: u32) -> u32 {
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

/// Anti-aliased coverage (0..=256) for a rounded rect of radius `r` at pixel `(u, v)`.
#[inline]
fn aa_cov(u: i32, v: i32, x: i32, y: i32, w: i32, h: i32, r: i32) -> u32 {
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

#[inline(always)]
fn sample_rgb(row: &[u8], x: usize) -> u32 {
    let i = x * 3;
    ((row[i] as u32) << 16) | ((row[i + 1] as u32) << 8) | (row[i + 2] as u32)
}

#[inline(always)]
fn apply_theme(c: u32, theme: usize) -> u32 {
    match theme {
        1 => mix(c, 0x080c16, 158),
        2 => {
            let r = (c >> 16) & 255;
            let g = (c >> 8) & 255;
            let b = c & 255;
            let nr = (b + (r >> 1)) >> 2;
            let ng = (g * 5 + b * 3) >> 3;
            let nb = (b * 4 + g * 3 + r) >> 3;
            let teal = (nr.min(255) << 16) | (ng.min(255) << 8) | nb.min(255);
            mix(teal, 0x0c2430, 56)
        }
        _ => c,
    }
}

impl Canvas {
    pub fn new(pixels: &'static mut [u32], w: usize, h: usize) -> Self {
        Self {
            pixels,
            w,
            h,
            scale_pct: 100,
        }
    }

    /// Cover-fit bilinear wallpaper scaling supporting 640x360 (and legacy 512x384 fallback)
    /// across any aspect ratio with zero stretching, distortion, or black borders.
    /// Themes: 0 = Midnight Dusk, 1 = Deep Obsidian Dark, 2 = Aurora Teal/Slate.
    pub fn wall(&mut self, theme: usize) {
        let dw = self.w;
        let dh = self.h;
        if dw == 0 || dh == 0 {
            return;
        }
        let (sw, sh) = if WALL.len() == WALL_W * WALL_H * 3 {
            (WALL_W, WALL_H)
        } else if WALL.len() == 512 * 384 * 3 {
            (512, 384)
        } else {
            let fallback = apply_theme(0x111a33, theme);
            self.pixels[..dw * dh].fill(fallback);
            return;
        };

        let row_bytes = sw * 3;
        let max_sx = sw - 1;
        let max_sy = sh - 1;

        // 16.16 fixed-point uniform scale (cover-fit: smallest scale that fills destination)
        let step: u64 = if (dw as u64) * (sh as u64) >= (dh as u64) * (sw as u64) {
            ((sw as u64) << 16) / (dw as u64)
        } else {
            ((sh as u64) << 16) / (dh as u64)
        };
        let x0 = (((sw as u64) << 16).saturating_sub((dw as u64) * step)) >> 1;
        let y0 = (((sh as u64) << 16).saturating_sub((dh as u64) * step)) >> 1;

        let mut sy = y0;
        for y in 0..dh {
            let sy0 = ((sy >> 16) as usize).min(max_sy);
            let fy = ((sy & 0xffff) >> 8) as u32;
            let r0 = &WALL[sy0 * row_bytes..sy0 * row_bytes + row_bytes];
            let dst = &mut self.pixels[y * dw..y * dw + dw];

            let mut sx = x0;
            if fy == 0 {
                // Fast path: exact source row hit (no vertical blend)
                for p in dst.iter_mut() {
                    let sx0 = ((sx >> 16) as usize).min(max_sx);
                    let fx = ((sx & 0xffff) >> 8) as u32;
                    let c = if fx == 0 {
                        sample_rgb(r0, sx0)
                    } else {
                        let sx1 = (sx0 + 1).min(max_sx);
                        mix(sample_rgb(r0, sx0), sample_rgb(r0, sx1), fx)
                    };
                    *p = apply_theme(c, theme);
                    sx += step;
                }
            } else {
                let sy1 = (sy0 + 1).min(max_sy);
                let r1 = &WALL[sy1 * row_bytes..sy1 * row_bytes + row_bytes];
                for p in dst.iter_mut() {
                    let sx0 = ((sx >> 16) as usize).min(max_sx);
                    let fx = ((sx & 0xffff) >> 8) as u32;
                    let c = if fx == 0 {
                        mix(sample_rgb(r0, sx0), sample_rgb(r1, sx0), fy)
                    } else {
                        let sx1 = (sx0 + 1).min(max_sx);
                        let c0 = mix(sample_rgb(r0, sx0), sample_rgb(r0, sx1), fx);
                        let c1 = mix(sample_rgb(r1, sx0), sample_rgb(r1, sx1), fx);
                        mix(c0, c1, fy)
                    };
                    *p = apply_theme(c, theme);
                    sx += step;
                }
            }
            sy += step;
        }
    }

    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32, t: u32) {
        self.paint(x, y, w, h, r, c, t, false)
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
                // Left corner region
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
                // Middle straight span between corners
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
                // Right corner region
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

    /// Rounded rectangle with crisp 1px anti-aliased border (for window frames, cards, dock pills).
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
                // Fast vertical straight segment: 1px left stroke, interior fill, 1px right stroke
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
                // Left corner region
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
                // Horizontal straight segment between corners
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
                // Right corner region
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

    #[allow(clippy::too_many_arguments)]
    fn shadow_layer(
        &mut self,
        sx: i32,
        sy: i32,
        sw: i32,
        sh: i32,
        sr: i32,
        alpha: u32,
        ix: i32,
        iy: i32,
        iw: i32,
        ih: i32,
        ir: i32,
    ) {
        if sw <= 0 || sh <= 0 || alpha == 0 {
            return;
        }
        let cw = self.w as i32;
        let ch = self.h as i32;
        let sr = sr.clamp(0, sw.min(sh) / 2);
        let ir = ir.clamp(0, iw.min(ih) / 2);
        let y_start = sy.max(0);
        let y_end = (sy + sh).min(ch);
        let x_start = sx.max(0);
        let x_end = (sx + sw).min(cw);
        if y_start >= y_end || x_start >= x_end {
            return;
        }

        let s_mid0 = sy + sr;
        let s_mid1 = sy + sh - sr;
        let s_left = (sx + sr).clamp(x_start, x_end);
        let s_right = (sx + sw - sr).clamp(s_left, x_end);
        let i_mid0 = iy + ir;
        let i_mid1 = iy + ih - ir;
        let i_x0 = (ix + 2).clamp(x_start, x_end);
        let i_x1 = (ix + iw - 2).clamp(i_x0, x_end);

        for v in y_start..y_end {
            let row_off = (v as usize) * self.w;
            let skip_center = v >= i_mid0 && v < i_mid1 && i_x0 < i_x1;
            if v >= s_mid0 && v < s_mid1 {
                if skip_center {
                    for p in &mut self.pixels[row_off + x_start as usize..row_off + i_x0 as usize] {
                        *p = mix(*p, 0x03050c, alpha);
                    }
                    for p in &mut self.pixels[row_off + i_x1 as usize..row_off + x_end as usize] {
                        *p = mix(*p, 0x03050c, alpha);
                    }
                } else {
                    for p in &mut self.pixels[row_off + x_start as usize..row_off + x_end as usize]
                    {
                        *p = mix(*p, 0x03050c, alpha);
                    }
                }
            } else {
                for u in x_start..s_left {
                    let cov = aa_cov(u, v, sx, sy, sw, sh, sr);
                    if cov != 0 {
                        let a = (alpha * cov) >> 8;
                        if a != 0 {
                            let p = &mut self.pixels[row_off + u as usize];
                            *p = mix(*p, 0x03050c, a);
                        }
                    }
                }
                if s_left < s_right {
                    if skip_center {
                        let sl = i_x0.clamp(s_left, s_right);
                        let sr_ = i_x1.clamp(sl, s_right);
                        for p in &mut self.pixels[row_off + s_left as usize..row_off + sl as usize]
                        {
                            *p = mix(*p, 0x03050c, alpha);
                        }
                        for p in &mut self.pixels[row_off + sr_ as usize..row_off + s_right as usize]
                        {
                            *p = mix(*p, 0x03050c, alpha);
                        }
                    } else {
                        for p in self.pixels[row_off + s_left as usize..row_off + s_right as usize]
                            .iter_mut()
                        {
                            *p = mix(*p, 0x03050c, alpha);
                        }
                    }
                }
                for u in s_right..x_end {
                    let cov = aa_cov(u, v, sx, sy, sw, sh, sr);
                    if cov != 0 {
                        let a = (alpha * cov) >> 8;
                        if a != 0 {
                            let p = &mut self.pixels[row_off + u as usize];
                            *p = mix(*p, 0x03050c, a);
                        }
                    }
                }
            }
        }
    }

    /// Soft multi-layer drop shadow that skips the opaque interior for speed.
    pub fn shadow(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32) {
        for (pad, dy, dr, alpha) in [
            (16, 10, 12, 12u32),
            (10, 6, 8, 18u32),
            (4, 2, 4, 28u32),
        ] {
            self.shadow_layer(
                x - pad,
                y - pad + dy,
                w + pad * 2,
                h + pad * 2,
                r + dr,
                alpha,
                x,
                y,
                w,
                h,
                r,
            );
        }
    }

    fn mask(&mut self, x: i32, y: i32, c: u32, data: &[u8]) {
        let cw = self.w as i32;
        let ch = self.h as i32;
        for (j, row) in data.chunks_exact(32).enumerate() {
            let v = y + j as i32;
            if v < 0 || v >= ch {
                continue;
            }
            let row_off = (v as usize) * self.w;
            for (i, &t) in row.iter().enumerate() {
                if t == 0 {
                    continue;
                }
                let u = x + i as i32;
                if u >= 0 && u < cw {
                    let p = &mut self.pixels[row_off + u as usize];
                    *p = mix(*p, c, t as u32 + 1);
                }
            }
        }
    }

    pub fn icon(&mut self, x: i32, y: i32, i: usize) {
        let sc = self.scale_pct.max(100);
        let sz = (46 * sc as i32 + 50) / 100;
        self.icon_scaled(x, y, i, sz);
    }

    pub fn icon_scaled(&mut self, x: i32, y: i32, i: usize, size: i32) {
        let idx = i % ACC.len();
        let sz = size.max(16);
        let r = (sz * 12 / 46).max(4);
        self.border_rect(x, y, sz, sz, r, ACC[idx], 256, WHITE, 46);
        self.rect(x + 1, y + 1, sz - 2, (sz - 2) / 2, (r - 2).max(2), WHITE, 24);
        let pad = (sz * 7 / 46).max(2);
        let dst = sz - pad * 2;
        self.mask_scaled(
            x + pad,
            y + pad,
            32,
            32,
            dst,
            dst,
            WHITE,
            &ICON[idx * 1024..][..1024],
        );
    }

    fn mask_scaled(
        &mut self,
        x: i32,
        y: i32,
        sw: usize,
        sh: usize,
        dw: i32,
        dh: i32,
        c: u32,
        data: &[u8],
    ) {
        if dw <= 0 || dh <= 0 || sw == 0 || sh == 0 {
            return;
        }
        let cw = self.w as i32;
        let ch = self.h as i32;
        let y0 = y.max(0);
        let y1 = (y + dh).min(ch);
        let x0 = x.max(0);
        let x1 = (x + dw).min(cw);
        if y0 >= y1 || x0 >= x1 {
            return;
        }
        let sx_step = ((sw - 1) << 16) / (dw.max(2) as usize - 1);
        let sy_step = ((sh - 1) << 16) / (dh.max(2) as usize - 1);
        for v in y0..y1 {
            let sy_fp = ((v - y) as usize) * sy_step;
            let sy = (sy_fp >> 16).min(sh - 1);
            let sy1 = (sy + 1).min(sh - 1);
            let fy = sy_fp & 0xffff;
            let r0 = &data[sy * sw..(sy + 1) * sw];
            let r1 = &data[sy1 * sw..(sy1 + 1) * sw];
            let row_off = (v as usize) * self.w;
            for u in x0..x1 {
                let sx_fp = ((u - x) as usize) * sx_step;
                let sx = (sx_fp >> 16).min(sw - 1);
                let sx1 = (sx + 1).min(sw - 1);
                let fx = sx_fp & 0xffff;
                let top = ((r0[sx] as usize * (65536 - fx) + r0[sx1] as usize * fx) >> 16) as usize;
                let bot = ((r1[sx] as usize * (65536 - fx) + r1[sx1] as usize * fx) >> 16) as usize;
                let a = (top * (65536 - fy) + bot * fy) >> 16;
                if a != 0 {
                    let p = &mut self.pixels[row_off + u as usize];
                    *p = mix(*p, c, (a as u32 + 1).min(256));
                }
            }
        }
    }

    pub fn text(&mut self, mut x: i32, y: i32, s: &str, z: usize, c: u32) -> i32 {
        let z = z.min(2);
        let sc = self.scale_pct.max(100);
        if sc <= 100 {
            for b in s.bytes() {
                let k = (95 * z + (b.clamp(32, 126) - 32) as usize) * 1153;
                self.mask(x, y, c, &FONT[k + 1..k + 1153]);
                x += FONT[k] as i32;
            }
            return x;
        }
        let dw = (32 * sc as i32 + 50) / 100;
        let dh = (36 * sc as i32 + 50) / 100;
        for b in s.bytes() {
            let k = (95 * z + (b.clamp(32, 126) - 32) as usize) * 1153;
            self.mask_scaled(x, y, 32, 36, dw, dh, c, &FONT[k + 1..k + 1153]);
            x += ((FONT[k] as i32) * sc as i32 + 50) / 100;
        }
        x
    }

    pub fn text_width(s: &str, z: usize) -> i32 {
        let z = z.min(2);
        let mut w = 0i32;
        for b in s.bytes() {
            let k = (95 * z + (b.clamp(32, 126) - 32) as usize) * 1153;
            w += FONT[k] as i32;
        }
        w
    }

    pub fn text_width_scaled(s: &str, z: usize, scale_pct: usize) -> i32 {
        let sc = scale_pct.max(100) as i32;
        (Self::text_width(s, z) * sc + 50) / 100
    }

    /// Frosted glass surface with subtle vertical specular sheen and crisp 1px AA bevel border.
    #[allow(clippy::too_many_arguments)]
    pub fn glass(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, tint: u32, alpha: u32) {
        let alpha = alpha.min(256);
        if w <= 0 || h <= 0 {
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
        let h_u = h.max(1) as u32;
        let top_shine = mix(tint, WHITE, 52);
        let bot_shade = mix(tint, 0x050812, 34);

        for v in y_start..y_end {
            let row_off = (v as usize) * self.w;
            let rel_y = (v - y) as u32;
            let row_col = if rel_y * 2 < h_u {
                let t = ((rel_y * 2 * 256) / h_u).min(256);
                mix(top_shine, tint, t)
            } else {
                let t = (((rel_y * 2 - h_u) * 256) / h_u).min(256);
                mix(tint, bot_shade, t)
            };
            let stroke_a = if rel_y == 0 {
                68u32
            } else if rel_y == 1 {
                50u32
            } else if rel_y + 1 == h_u {
                28u32
            } else {
                38u32
            };

            if v >= mid_y0 && v < mid_y1 {
                if x >= 0 && x < cw {
                    let p = &mut self.pixels[row_off + x as usize];
                    *p = mix(*p, WHITE, stroke_a);
                }
                if has_inner && alpha != 0 {
                    let ix0 = (x + 1).max(x_start);
                    let ix1 = (x + w - 1).min(x_end);
                    if ix0 < ix1 {
                        let row = &mut self.pixels[row_off + ix0 as usize..row_off + ix1 as usize];
                        if alpha == 256 {
                            row.fill(row_col);
                        } else {
                            for p in row.iter_mut() {
                                *p = mix(*p, row_col, alpha);
                            }
                        }
                    }
                }
                let rx = x + w - 1;
                if rx > x && rx >= 0 && rx < cw {
                    let p = &mut self.pixels[row_off + rx as usize];
                    *p = mix(*p, WHITE, stroke_a);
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
                    if alpha != 0 && in_cov != 0 {
                        let fa = (alpha * in_cov) >> 8;
                        if fa != 0 {
                            *p = if fa == 256 {
                                row_col
                            } else {
                                mix(*p, row_col, fa)
                            };
                        }
                    }
                    let ring = out_cov.saturating_sub(in_cov);
                    if ring != 0 {
                        let sa = (stroke_a * ring) >> 8;
                        if sa != 0 {
                            *p = mix(*p, WHITE, sa);
                        }
                    }
                }
                if left_end < right_start {
                    let is_edge = v == y || v == y + h - 1;
                    let row = &mut self.pixels
                        [row_off + left_end as usize..row_off + right_start as usize];
                    if is_edge {
                        for p in row.iter_mut() {
                            *p = mix(*p, WHITE, stroke_a);
                        }
                    } else if alpha == 256 {
                        row.fill(row_col);
                    } else if alpha != 0 {
                        for p in row.iter_mut() {
                            *p = mix(*p, row_col, alpha);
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
                    if alpha != 0 && in_cov != 0 {
                        let fa = (alpha * in_cov) >> 8;
                        if fa != 0 {
                            *p = if fa == 256 {
                                row_col
                            } else {
                                mix(*p, row_col, fa)
                            };
                        }
                    }
                    let ring = out_cov.saturating_sub(in_cov);
                    if ring != 0 {
                        let sa = (stroke_a * ring) >> 8;
                        if sa != 0 {
                            *p = mix(*p, WHITE, sa);
                        }
                    }
                }
            }
        }
        if h >= 6 && w > 8 {
            let hx = x + r.max(2);
            let hw = w - r.max(2) * 2;
            if hw > 0 {
                self.rect(hx, y + 1, hw, 1, 0, WHITE, 24);
            }
        }
    }

    pub fn show(&self, s: &mut Screen, x: i32, y: i32, w: i32, h: i32) {
        self.show_clamped(s, x, y, w, h)
    }

    /// Bounds-safe dirty-rectangle blit handling negative origins, overflow, and empty rects.
    pub fn show_clamped(&self, s: &mut Screen, x: i32, y: i32, w: i32, h: i32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let mw = self.w.min(s.width) as i32;
        let mh = self.h.min(s.height) as i32;
        if mw <= 0 || mh <= 0 {
            return;
        }
        let a = x.clamp(0, mw) as usize;
        let b = x.saturating_add(w).clamp(a as i32, mw) as usize;
        if a >= b {
            return;
        }
        let y0 = y.clamp(0, mh) as usize;
        let y1 = y.saturating_add(h).clamp(y0 as i32, mh) as usize;
        if y0 >= y1 {
            return;
        }
        for j in y0..y1 {
            let src = &self.pixels[j * self.w + a..j * self.w + b];
            let dst = &mut s.fb[j * s.stride + a..j * s.stride + b];
            if s.rgb {
                for (d, v) in dst.iter_mut().zip(src) {
                    *d = v.swap_bytes() >> 8;
                }
            } else {
                dst.copy_from_slice(src);
            }
        }
    }
}

pub fn pointer(s: &mut Screen, x: i32, y: i32, large: bool) {
    let scale = if large { 2 } else { 1 };
    let sw = s.width as i32;
    let sh = s.height as i32;
    let outline = if s.rgb {
        0x121226u32.swap_bytes() >> 8
    } else {
        0x121226
    };
    for j in 0..20 * scale {
        let v = y + j;
        if v < 0 || v >= sh {
            continue;
        }
        for i in 0..=j / 2 {
            let u = x + i;
            if u >= 0 && u < sw && j + i < 21 * scale {
                s.fb[(v as usize) * s.stride + u as usize] =
                    if i < scale || i + scale > j / 2 || j + i >= 20 * scale {
                        outline
                    } else {
                        WHITE
                    };
            }
        }
    }
}

pub fn advance(b: u8) -> i32 {
    FONT[(b.clamp(32, 126) - 32) as usize * 1153] as i32
}
