//! Graphics compositor, `fontdue` TTF rasterizer with bounded glyph cache,
//! and `tiny-skia` anti-aliased vector rendering.
extern crate alloc;

use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};
use fontdue::{Font, FontSettings};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Transform};

use crate::hal::{Pool, Screen};

const WALL: &[u8] = include_bytes!("../out/dusk");
const MANROPE_TTF: &[u8] = include_bytes!("../assets/Manrope.ttf");
const ICON: &[u8] = include_bytes!("../out/glyph");
const ICON_125: &[u8] = include_bytes!("../out/glyph-125");
const ICON_150: &[u8] = include_bytes!("../out/glyph-150");
const ICON_200: &[u8] = include_bytes!("../out/glyph-200");

const SCALE_SIZES: [[u16; 3]; 4] = [
    [14, 17, 23], // 100%
    [18, 21, 29], // 125%
    [21, 26, 35], // 150%
    [28, 34, 46], // 200%
];

#[inline]
fn scale_bucket(scale_pct: usize) -> usize {
    match scale_pct {
        0..=112 => 0,
        113..=137 => 1,
        138..=174 => 2,
        _ => 3,
    }
}

#[derive(Clone)]
struct CachedGlyph {
    x_off: i32,
    y_off: i32,
    width: usize,
    height: usize,
    advance: i32,
    bitmap: Vec<u8>,
}

struct FontCache {
    font: Font,
    // 4 scale buckets * 3 size levels * 95 printable ASCII glyphs (32..=126)
    slots: Vec<Option<CachedGlyph>>,
}

static FONT_LOCK: AtomicBool = AtomicBool::new(false);
static mut FONT_CACHE: Option<FontCache> = None;

struct FontGuard;
impl FontGuard {
    fn acquire() -> Self {
        while FONT_LOCK
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            core::hint::spin_loop();
        }
        Self
    }
}
impl Drop for FontGuard {
    fn drop(&mut self) {
        FONT_LOCK.store(false, Ordering::Release);
    }
}

fn with_glyph<R>(scale_pct: usize, z: usize, b: u8, f: impl FnOnce(&CachedGlyph) -> R) -> R {
    let bucket = scale_bucket(scale_pct);
    let z = z.min(2);
    let ch_idx = (b.clamp(32, 126) - 32) as usize;
    let slot = (bucket * 3 + z) * 95 + ch_idx;

    let _guard = FontGuard::acquire();
    let cache = unsafe {
        let ptr = &raw mut FONT_CACHE;
        if (*ptr).is_none() {
            let font = Font::from_bytes(MANROPE_TTF, FontSettings::default())
                .expect("invalid embedded Manrope.ttf");
            let mut slots = Vec::with_capacity(4 * 3 * 95);
            slots.resize_with(4 * 3 * 95, || None);
            *ptr = Some(FontCache { font, slots });
        }
        (*ptr).as_mut().unwrap()
    };

    if cache.slots[slot].is_none() {
        let px = SCALE_SIZES[bucket][z] as i32;
        let ch = (ch_idx as u8 + 32) as char;
        let (metrics, mut bitmap) = cache.font.rasterize(ch, px as f32);
        if px <= 24 {
            for a in bitmap.iter_mut() {
                if *a > 0 && *a < 255 {
                    let v = libm::powf(*a as f32 / 255.0, 0.55) * 255.0;
                    *a = (v + 0.5).min(255.0) as u8;
                }
            }
        }
        let baseline = px + 1;
        let x_off = 1 + metrics.xmin;
        let y_off = baseline - metrics.ymin - metrics.height as i32;
        let advance = (libm::roundf(metrics.advance_width) as i32).max(1);
        cache.slots[slot] = Some(CachedGlyph {
            x_off,
            y_off,
            width: metrics.width,
            height: metrics.height,
            advance,
            bitmap,
        });
    }

    f(cache.slots[slot].as_ref().unwrap())
}

const ATLAS_PAGES: usize = 128;
const ATLAS_BYTES: usize = ATLAS_PAGES * 4096;
const ATLAS_ENTRIES: usize = 3 * 95;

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

const _: () = assert!(core::mem::size_of::<GlyphEntry>() == 16);

static mut ATLAS_BASE: usize = 0;
static mut ATLAS_BUCKET: usize = usize::MAX;
static mut ATLAS_SIZE: usize = 0;

pub unsafe fn init_glyph_atlas(pool: &mut Pool) {
    if ATLAS_BASE == 0 {
        ATLAS_BASE = pool.alloc(ATLAS_PAGES).expect("glyph atlas OOM");
    }
}

#[allow(dead_code)]
pub unsafe fn export_glyph_atlas(pool: &mut Pool, scale_pct: usize) -> (*const u8, usize) {
    if ATLAS_BASE == 0 {
        ATLAS_BASE = pool.alloc(ATLAS_PAGES).expect("glyph atlas OOM");
    }
    glyph_atlas(scale_pct)
}

pub unsafe fn glyph_atlas(scale_pct: usize) -> (*const u8, usize) {
    assert!(ATLAS_BASE != 0, "glyph atlas not initialized");
    let bucket = scale_bucket(scale_pct);
    if ATLAS_BUCKET != bucket {
        let base = ATLAS_BASE as *mut u8;
        core::ptr::write_bytes(base, 0, ATLAS_BYTES);
        let entries = core::slice::from_raw_parts_mut(base as *mut GlyphEntry, ATLAS_ENTRIES);
        let mut cursor = ATLAS_ENTRIES * core::mem::size_of::<GlyphEntry>();
        for z in 0..3 {
            for ch_idx in 0..95 {
                let ch = (ch_idx + 32) as u8;
                with_glyph(scale_pct, z, ch, |g| {
                    let slot = z * 95 + ch_idx;
                    let len = g.bitmap.len();
                    let copy_len = len.min(ATLAS_BYTES.saturating_sub(cursor));
                    if copy_len > 0 {
                        core::ptr::copy_nonoverlapping(g.bitmap.as_ptr(), base.add(cursor), copy_len);
                    }
                    entries[slot] = GlyphEntry {
                        offset: cursor as u32,
                        x_off: g.x_off as i16,
                        y_off: g.y_off as i16,
                        width: g.width as u16,
                        height: g.height as u16,
                        advance: g.advance as i16,
                        _pad: 0,
                    };
                    cursor += copy_len;
                });
            }
        }
        ATLAS_BUCKET = bucket;
        ATLAS_SIZE = cursor;
    }
    (ATLAS_BASE as *const u8, ATLAS_SIZE)
}

fn icon_atlas(scale_pct: usize) -> (&'static [u8], usize) {
    match scale_pct {
        0..=112 => (ICON, 32),
        113..=137 => (ICON_125, 40),
        138..=174 => (ICON_150, 48),
        _ => (ICON_200, 64),
    }
}

const WALL_W: usize = 1280;
const WALL_H: usize = 720;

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
pub(crate) fn mix(a: u32, b: u32, t: u32) -> u32 {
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
pub(crate) fn aa_cov(u: i32, v: i32, x: i32, y: i32, w: i32, h: i32, r: i32) -> u32 {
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
        1 => {
            // Preserve the highlights of the original aurora, with a
            // cooler blue gradient behind neutral charcoal windows.
            let r = (c >> 16) & 255;
            let g = (c >> 8) & 255;
            let b = c & 255;
            ((r * 3 / 8) << 16) | (((g * 3 + b) / 5) << 8) | (b * 3 / 4)
        }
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

fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
    let mut pb = PathBuilder::new();
    if r <= 0.0 {
        pb.push_rect(tiny_skia::Rect::from_xywh(x, y, w, h)?);
        return pb.finish();
    }
    // Cubic Bezier quarter-circle approximation constant
    let k = r * 0.55228475;
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(
        x + w,
        y + h - r + k,
        x + w - r + k,
        y + h,
        x + w - r,
        y + h,
    );
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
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

    fn blit_pixmap_premul(&mut self, x: i32, y: i32, pm: &Pixmap) {
        let pw = pm.width() as usize;
        let ph = pm.height() as usize;
        let data = pm.data();
        let cw = self.w as i32;
        let ch = self.h as i32;
        for row in 0..ph {
            let dy = y + row as i32;
            if dy < 0 || dy >= ch {
                continue;
            }
            let dst_off = dy as usize * self.w;
            for col in 0..pw {
                let dx = x + col as i32;
                if dx < 0 || dx >= cw {
                    continue;
                }
                let s = (row * pw + col) * 4;
                let sr = data[s] as u32;
                let sg = data[s + 1] as u32;
                let sb = data[s + 2] as u32;
                let sa = data[s + 3] as u32;
                if sa == 0 {
                    continue;
                }
                let p = &mut self.pixels[dst_off + dx as usize];
                if sa == 255 {
                    *p = (sr << 16) | (sg << 8) | sb;
                } else {
                    let inv = 255 - sa;
                    let dr = (*p >> 16) & 255;
                    let dg = (*p >> 8) & 255;
                    let db = *p & 255;
                    let rr = (sr + ((dr * inv) >> 8)).min(255);
                    let rg = (sg + ((dg * inv) >> 8)).min(255);
                    let rb = (sb + ((db * inv) >> 8)).min(255);
                    *p = (rr << 16) | (rg << 8) | rb;
                }
            }
        }
    }

    /// Cover-fit bilinear wallpaper scaling supporting 1280x720 (and legacy 512x384 fallback)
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

    /// Render app icon using `tiny-skia` anti-aliased rounded vector backdrop + glyph mask.
    pub fn icon_scaled(&mut self, x: i32, y: i32, i: usize, size: i32) {
        let idx = i % ACC.len();
        let (atlas, isz) = icon_atlas(self.scale_pct);
        if size < 4 { return; }
        let sz = size;
        let r = (sz * 12 / 46).max(4) as f32;
        if let Some(mut pm) = Pixmap::new(sz as u32, sz as u32) {
            let acc = ACC[idx];
            let mut paint = Paint::default();
            paint.anti_alias = true;
            paint.set_color(Color::from_rgba8(
                ((acc >> 16) & 255) as u8,
                ((acc >> 8) & 255) as u8,
                (acc & 255) as u8,
                255,
            ));
            if let Some(path) = rounded_rect_path(0.0, 0.0, sz as f32, sz as f32, r) {
                pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
            }
            let mut sheen = Paint::default();
            sheen.anti_alias = true;
            sheen.set_color(Color::from_rgba8(255, 255, 255, 24));
            if let Some(path) = rounded_rect_path(
                1.0,
                1.0,
                (sz - 2) as f32,
                ((sz - 2) / 2) as f32,
                (r - 2.0).max(2.0),
            ) {
                pm.fill_path(&path, &sheen, FillRule::Winding, Transform::identity(), None);
            }
            self.blit_pixmap_premul(x, y, &pm);
            self.border_rect(x, y, sz, sz, r as i32, acc, 0, WHITE, 46);
        } else {
            self.border_rect(x, y, sz, sz, r as i32, ACC[idx], 256, WHITE, 46);
            self.rect(x + 1, y + 1, sz - 2, (sz - 2) / 2, (r as i32 - 2).max(2), WHITE, 24);
        }
        let bytes = isz * isz;
        let src = &atlas[idx * bytes..][..bytes];
        if sz >= isz as i32 {
            let pad = (sz - isz as i32) / 2;
            self.mask_sized(x + pad, y + pad, isz, WHITE, src);
        } else {
            // A compact caption icon can be smaller than the selected DPI
            // atlas. Resample one scanline at a time, within the caller's box.
            let mut row = [0u8; 64];
            let n = sz as usize;
            for j in 0..n {
                let y0 = j * isz / n;
                let y1 = (j + 1) * isz / n;
                for (i, pixel) in row[..n].iter_mut().enumerate() {
                    let x0 = i * isz / n;
                    let x1 = (i + 1) * isz / n;
                    let mut sum = 0;
                    for v in y0..y1 {
                        for u in x0..x1 {
                            sum += src[v * isz + u] as usize;
                        }
                    }
                    *pixel = (sum / ((x1 - x0) * (y1 - y0))) as u8;
                }
                self.mask_sized(x, y + j as i32, n, WHITE, &row[..n]);
            }
        }
    }

    pub fn text(&mut self, mut x: i32, y: i32, s: &str, z: usize, c: u32) -> i32 {
        let scale_pct = self.scale_pct;
        for b in s.bytes() {
            let adv = with_glyph(scale_pct, z, b, |g| {
                if g.width > 0 && g.height > 0 {
                    self.mask_sized(x + g.x_off, y + g.y_off, g.width, c, &g.bitmap);
                }
                g.advance
            });
            x += adv;
        }
        x
    }

    pub fn text_width_scaled(s: &str, z: usize, scale_pct: usize) -> i32 {
        let mut w = 0i32;
        for b in s.bytes() {
            w += with_glyph(scale_pct, z, b, |g| g.advance);
        }
        w
    }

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

    #[allow(clippy::too_many_arguments)]
    pub fn blit_client_surface(
        &mut self,
        win_x: i32,
        win_y: i32,
        win_w: i32,
        win_h: i32,
        surf: &[u32],
        surf_w: usize,
        surf_h: usize,
        bg: u32,
    ) {
        const TITLE_H: i32 = 48;
        let client_h = win_h - TITLE_H;
        if win_w <= 2 || client_h <= 1 || surf_w == 0 || surf_h == 0 {
            return;
        }
        let cw = self.w as i32;
        let ch = self.h as i32;
        let copy_w = (win_w - 2).min(surf_w as i32 - 1);
        let copy_h = (client_h - 1).min(surf_h as i32);
        if copy_w <= 0 || copy_h <= 1 {
            return;
        }
        let x0 = (win_x + 1).max(0);
        let x1 = (win_x + 1 + copy_w).min(cw);
        if x0 >= x1 {
            return;
        }
        let cy0 = 1i32;
        let cy1 = copy_h;
        let r = 18i32.clamp(0, win_w.min(win_h) / 2);
        let r_in = (r - 1).max(0);
        let mid_y1 = win_y + win_h - r.max(1);

        for cy in cy0..cy1 {
            let v = win_y + TITLE_H + cy;
            if v < 0 || v >= ch {
                continue;
            }
            let src_row = &surf[cy as usize * surf_w..cy as usize * surf_w + surf_w];
            let dst_row_off = v as usize * self.w;
            if v < mid_y1 {
                let sx0 = (x0 - win_x) as usize;
                let sx1 = (x1 - win_x) as usize;
                self.pixels[dst_row_off + x0 as usize..dst_row_off + x1 as usize]
                    .copy_from_slice(&src_row[sx0..sx1]);
            } else {
                let left_end = (win_x + r).clamp(x0, x1);
                let right_start = (win_x + win_w - r).clamp(left_end, x1);
                for u in x0..left_end {
                    let in_cov = aa_cov(u, v, win_x + 1, win_y + 1, win_w - 2, win_h - 2, r_in);
                    if in_cov == 0 {
                        continue;
                    }
                    let px = src_row[(u - win_x) as usize];
                    let dst = &mut self.pixels[dst_row_off + u as usize];
                    if in_cov == 256 {
                        *dst = px;
                    } else if px != bg {
                        *dst = mix(*dst, px, in_cov);
                    }
                }
                if left_end < right_start {
                    let sx0 = (left_end - win_x) as usize;
                    let sx1 = (right_start - win_x) as usize;
                    self.pixels[dst_row_off + left_end as usize..dst_row_off + right_start as usize]
                        .copy_from_slice(&src_row[sx0..sx1]);
                }
                for u in right_start..x1 {
                    let in_cov = aa_cov(u, v, win_x + 1, win_y + 1, win_w - 2, win_h - 2, r_in);
                    if in_cov == 0 {
                        continue;
                    }
                    let px = src_row[(u - win_x) as usize];
                    let dst = &mut self.pixels[dst_row_off + u as usize];
                    if in_cov == 256 {
                        *dst = px;
                    } else if px != bg {
                        *dst = mix(*dst, px, in_cov);
                    }
                }
            }
        }
    }

    pub fn show(&self, s: &mut Screen, x: i32, y: i32, w: i32, h: i32) {
        self.show_clamped(s, x, y, w, h)
    }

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

#[cfg(user_probe)]
pub fn tests() {
    for ch in [b'A', b'0', b'h', b'i'] {
        with_glyph(100, 0, ch, |g| {
            assert!(g.width > 0 && g.height > 0 && g.advance > 0);
            assert!(g.bitmap.iter().any(|&a| a > 128));
        });
    }
    assert!(Canvas::text_width_scaled("Luma", 1, 100) > 0);

    let mut pm = Pixmap::new(32, 32).unwrap();
    let mut paint = Paint::default();
    paint.anti_alias = true;
    paint.set_color(Color::from_rgba8(0x4b, 0x7e, 0xc9, 255));
    let path = rounded_rect_path(2.0, 2.0, 28.0, 28.0, 8.0).unwrap();
    pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    let center = pm.pixel(16, 16).unwrap();
    assert!(center.alpha() == 255 && center.blue() == 0xc9);
    let corner = pm.pixel(0, 0).unwrap();
    assert_eq!(corner.alpha(), 0);

    crate::hal::log("GFX_CRATES_OK\n");
}
