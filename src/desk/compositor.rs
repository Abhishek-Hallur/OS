//! Userspace-oriented desktop compositor primitives:
//! 16-rect coalescing `DamageTracker`, 8-px window resize hit-testing & geometry,
//! edge-snap zones, and cross-window drag-and-drop state.
#![allow(dead_code)]
use crate::{gfx::Canvas, hal::Screen};

pub const MIN_WIN_W: i32 = 360;
pub const MIN_WIN_H: i32 = 260;
pub const RESIZE_EDGE_PX: i32 = 8;
pub const RESIZE_CORNER_PX: i32 = 14;
pub const MAX_DAMAGE_RECTS: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct DamageRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl DamageRect {
    pub const fn empty() -> Self {
        Self {
            x: 0,
            y: 0,
            w: 0,
            h: 0,
        }
    }

    #[inline]
    pub fn area(&self) -> i64 {
        (self.w as i64).max(0) * (self.h as i64).max(0)
    }

    #[inline]
    fn touches_or_overlaps(&self, other: &Self) -> bool {
        let pad = 4;
        self.x - pad < other.x + other.w
            && other.x - pad < self.x + self.w
            && self.y - pad < other.y + other.h
            && other.y - pad < self.y + self.h
    }

    #[inline]
    fn union(&self, other: &Self) -> Self {
        let x0 = self.x.min(other.x);
        let y0 = self.y.min(other.y);
        let x1 = (self.x + self.w).max(other.x + other.w);
        let y1 = (self.y + self.h).max(other.y + other.h);
        Self {
            x: x0,
            y: y0,
            w: (x1 - x0).max(0),
            h: (y1 - y0).max(0),
        }
    }
}

pub struct DamageTracker {
    rects: [DamageRect; MAX_DAMAGE_RECTS],
    len: usize,
    full: bool,
    pub screen_w: i32,
    pub screen_h: i32,
}

impl DamageTracker {
    pub fn new(screen_w: i32, screen_h: i32) -> Self {
        Self {
            rects: [DamageRect::empty(); MAX_DAMAGE_RECTS],
            len: 0,
            full: true,
            screen_w: screen_w.max(1),
            screen_h: screen_h.max(1),
        }
    }

    pub fn clear(&mut self) {
        self.len = 0;
        self.full = false;
    }

    pub fn mark_full(&mut self) {
        self.full = true;
        self.len = 0;
    }

    pub fn is_full(&self) -> bool {
        self.full
    }

    pub fn is_empty(&self) -> bool {
        !self.full && self.len == 0
    }

    pub fn add(&mut self, x: i32, y: i32, w: i32, h: i32) {
        if self.full || w <= 0 || h <= 0 {
            return;
        }
        let x0 = x.clamp(0, self.screen_w);
        let y0 = y.clamp(0, self.screen_h);
        let x1 = x.saturating_add(w).clamp(x0, self.screen_w);
        let y1 = y.saturating_add(h).clamp(y0, self.screen_h);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let mut nr = DamageRect {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        };
        let screen_area = (self.screen_w as i64) * (self.screen_h as i64);
        if nr.area() * 100 >= screen_area * 88 {
            self.mark_full();
            return;
        }

        // Merge with overlapping/adjacent rects iteratively.
        let mut i = 0;
        while i < self.len {
            if self.rects[i].touches_or_overlaps(&nr) {
                nr = self.rects[i].union(&nr);
                self.len -= 1;
                self.rects[i] = self.rects[self.len];
                i = 0;
            } else {
                i += 1;
            }
        }

        if self.len < MAX_DAMAGE_RECTS {
            self.rects[self.len] = nr;
            self.len += 1;
        } else {
            // Coalesce into the rect with minimum wasted bounding-box expansion.
            let mut best_idx = 0;
            let mut best_waste = i64::MAX;
            for (idx, r) in self.rects.iter().enumerate() {
                let u = r.union(&nr);
                let waste = u.area() - r.area() - nr.area();
                if waste < best_waste {
                    best_waste = waste;
                    best_idx = idx;
                }
            }
            self.rects[best_idx] = self.rects[best_idx].union(&nr);
        }

        // Promote to full if coalesced coverage exceeds ~88% of screen.
        let sum_area: i64 = self.rects[..self.len].iter().map(|r| r.area()).sum();
        if sum_area * 100 >= screen_area * 88 {
            self.mark_full();
        }
    }

    pub fn add_window_bounds(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.add(x - 20, y - 10, w + 40, h + 34);
    }

    pub fn flush_to_screen(&mut self, canvas: &Canvas, screen: &mut Screen) -> (u32, bool) {
        if self.full {
            canvas.show(screen, 0, 0, self.screen_w, self.screen_h);
            self.clear();
            return (100, true);
        }
        if self.len == 0 {
            return (0, false);
        }
        let screen_area = ((self.screen_w as i64) * (self.screen_h as i64)).max(1);
        let mut flushed_px: i64 = 0;
        for r in &self.rects[..self.len] {
            canvas.show(screen, r.x, r.y, r.w, r.h);
            flushed_px += r.area();
        }
        let pct = ((flushed_px.min(screen_area) * 100) / screen_area).clamp(1, 100) as u32;
        self.clear();
        (pct, false)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ResizeEdge {
    East,
    West,
    South,
    SouthEast,
    SouthWest,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SnapPreview {
    None,
    Left,
    Right,
    Maximize,
}

#[derive(Clone, Copy)]
pub enum DragOp {
    None,
    Move {
        app: usize,
        off_x: i32,
        off_y: i32,
        preview: SnapPreview,
    },
    Resize {
        app: usize,
        edge: ResizeEdge,
        start_x: i32,
        start_y: i32,
        orig: (i32, i32, i32, i32),
        changed: bool,
    },
    DndPending {
        src_app: usize,
        file_idx: usize,
        start_x: i32,
        start_y: i32,
        was_selected: bool,
    },
    DndActive {
        src_app: usize,
        file_idx: usize,
        cur_x: i32,
        cur_y: i32,
        name: [u8; 24],
        name_len: usize,
    },
}

pub fn hit_resize_edge(a: i32, b: i32, w: i32, h: i32, title_h: i32) -> Option<ResizeEdge> {
    if a < 0 || b < 0 || a >= w || b >= h {
        return None;
    }
    if a >= w - RESIZE_CORNER_PX && b >= h - RESIZE_CORNER_PX {
        Some(ResizeEdge::SouthEast)
    } else if a < RESIZE_CORNER_PX && b >= h - RESIZE_CORNER_PX {
        Some(ResizeEdge::SouthWest)
    } else if b >= h - RESIZE_EDGE_PX {
        Some(ResizeEdge::South)
    } else if a >= w - RESIZE_EDGE_PX && b >= title_h {
        Some(ResizeEdge::East)
    } else if a < RESIZE_EDGE_PX && b >= title_h {
        Some(ResizeEdge::West)
    } else {
        None
    }
}

pub fn apply_resize(
    orig: (i32, i32, i32, i32),
    edge: ResizeEdge,
    dx: i32,
    dy: i32,
    min_y: i32,
    max_bottom: i32,
    screen_w: i32,
) -> (i32, i32, i32, i32) {
    let (ox, oy, ow, oh) = orig;
    let mut nx = ox;
    let ny = oy.max(min_y);
    let mut nw = ow;
    let mut nh = oh;

    match edge {
        ResizeEdge::East => {
            nw = (ow + dx).clamp(MIN_WIN_W, (screen_w - ox).max(MIN_WIN_W));
        }
        ResizeEdge::West => {
            let right = ox + ow;
            nx = (ox + dx).clamp(0, right - MIN_WIN_W);
            nw = (right - nx).max(MIN_WIN_W);
        }
        ResizeEdge::South => {
            nh = (oh + dy).clamp(MIN_WIN_H, (max_bottom - ny).max(MIN_WIN_H));
        }
        ResizeEdge::SouthEast => {
            nw = (ow + dx).clamp(MIN_WIN_W, (screen_w - ox).max(MIN_WIN_W));
            nh = (oh + dy).clamp(MIN_WIN_H, (max_bottom - ny).max(MIN_WIN_H));
        }
        ResizeEdge::SouthWest => {
            let right = ox + ow;
            nx = (ox + dx).clamp(0, right - MIN_WIN_W);
            nw = (right - nx).max(MIN_WIN_W);
            nh = (oh + dy).clamp(MIN_WIN_H, (max_bottom - ny).max(MIN_WIN_H));
        }
    }
    (nx, ny, nw, nh)
}

pub fn snap_zone_at(mx: i32, my: i32, screen_w: i32, bar_h: i32) -> SnapPreview {
    if mx <= 12 {
        SnapPreview::Left
    } else if mx >= screen_w - 13 {
        SnapPreview::Right
    } else if my <= bar_h + 8 {
        SnapPreview::Maximize
    } else {
        SnapPreview::None
    }
}

pub fn snap_preview_rect(
    zone: SnapPreview,
    screen_w: i32,
    bar_h: i32,
    dock_top: i32,
) -> Option<(i32, i32, i32, i32)> {
    let top = bar_h + 10;
    let h = (dock_top - top - 10).max(MIN_WIN_H);
    let half_w = ((screen_w - 30) / 2).max(MIN_WIN_W);
    match zone {
        SnapPreview::None => None,
        SnapPreview::Left => Some((10, top, half_w, h)),
        SnapPreview::Right => Some((screen_w - half_w - 10, top, half_w, h)),
        SnapPreview::Maximize => Some((12, top, screen_w - 24, h)),
    }
}
