//! Reusable Luma UI primitives shared across desktop chrome, panels, and apps.
use crate::gfx::{Canvas, WHITE};

pub(super) fn card(
    g: &mut Canvas,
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
    g.border_rect(x, y, w, h, r, fill, fill_a, stroke, stroke_a);
}

pub(super) fn divider(g: &mut Canvas, x: i32, y: i32, w: i32, color: u32, alpha: u32) {
    g.rect(x, y, w, 1, 0, color, alpha);
}

pub(super) fn badge(
    g: &mut Canvas,
    x: i32,
    y: i32,
    h: i32,
    label: &str,
    bg: u32,
    bg_a: u32,
    fg: u32,
    stroke: u32,
    stroke_a: u32,
) -> i32 {
    let bw = Canvas::text_width(label, 0) + 16;
    g.border_rect(x, y, bw, h, 7, bg, bg_a, stroke, stroke_a);
    g.text(x + 8, y + (h - 17).max(0) / 2, label, 0, fg);
    bw
}

pub(super) fn button(
    g: &mut Canvas,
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
    g.border_rect(x, y, w, h, r, fill, fill_a, stroke, stroke_a);
    let tw = Canvas::text_width(label, 0);
    g.text(x + (w - tw) / 2, y + (h - 18).max(0) / 2, label, 0, fg);
}

pub(super) fn toggle(g: &mut Canvas, x: i32, y: i32, w: i32, h: i32, on: bool, on_color: u32) {
    let r = h / 2;
    let knob = (h - 6).max(8);
    g.border_rect(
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
    g.rect(kx, y + 3, knob, knob, knob / 2, WHITE, 256);
}
