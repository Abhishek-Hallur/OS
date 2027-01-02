//! The same rectangles drive the taskbar, title buttons and pointer routing.
use super::*;
use crate::palette;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Target {
    Start,
    Overview,
    Desktops,
    Controls,
    Alerts,
    App(usize),
}

#[derive(Clone, Copy)]
struct Slot {
    x: i32,
    w: i32,
    target: Target,
}

const CAPTION: i32 = 46;

impl Desk {
    pub(super) fn taskbar_y(&self) -> i32 {
        self.h - self.sc(60).min(92)
    }

    pub fn clock_rect(&self) -> (i32, i32, i32, i32) {
        let width = Canvas::text_width_scaled("00:00", 0, self.effective_scale()) + 18;
        let y = self.taskbar_y();
        (self.w - width - 8, y + 5, width, self.h - y - 10)
    }

    fn slots(&self) -> impl Iterator<Item = Slot> {
        let clock = self.clock_rect().0;
        let ctl = self.sc(46).min(62);
        let right = clock - ctl - 8;
        let room = right.min(self.w - 124);
        let step = self.sc(48).min((2 * room - self.w) / 11).max(24);
        let left = (self.w - step * 11) / 2;
        let start = self.sc(108).min(left - 12);
        let wide = left >= start + self.sc(146);
        let side = [
            Slot { x: 6, w: start, target: Target::Start },
            Slot { x: start + 10, w: if wide { self.sc(46) } else { 0 }, target: Target::Overview },
            Slot { x: start + 12 + self.sc(46), w: if wide { self.sc(84) } else { 0 }, target: Target::Desktops },
            Slot { x: clock - ctl - 3, w: ctl, target: Target::Controls },
            Slot { x: clock, w: self.w - clock, target: Target::Alerts },
        ];
        side.into_iter().filter(|s| s.w > 0).chain((0..11).map(move |i| Slot {
            x: left + i * step, w: step, target: Target::App(i as usize),
        }))
    }

    pub(super) fn target(&self, x: i32, y: i32) -> Option<Target> {
        if y < self.taskbar_y() { return None; }
        self.slots().find(|s| (s.x..s.x + s.w).contains(&x)).map(|s| s.target)
    }

    pub(super) fn taskbar_click(&mut self, x: i32, y: i32) {
        match self.target(x, y) {
            Some(Target::Start) => self.panel(1),
            Some(Target::Controls) => self.panel(2),
            Some(Target::Overview) => self.panel(3),
            target => {
                self.dismiss_panel();
                match target {
                    Some(Target::Desktops) => self.key(138),
                    Some(Target::Alerts) => self.raise(7),
                    Some(Target::App(i)) if i == self.top() => self.minimize(i),
                    Some(Target::App(i)) => self.key(if i == 10 { 139 } else { 128 + i as u8 }),
                    _ => {}
                }
            }
        }
    }

    pub(super) fn draw_taskbar(&self, g: &mut Canvas) {
        let y = self.taskbar_y();
        let h = self.h - y;
        let cy = y + h / 2;
        let top = self.top();
        let dark = self.vol.theme == 1;
        let ink = if dark { WHITE } else { 0x172038 };
        let accent = self.theme_accent(dark);
        g.rect(0, y, self.w, h, 0, if dark { palette::CHROME } else { 0xf2f6ff }, 242);
        g.rect(0, y, self.w, 1, 0, WHITE, 46);
        for slot in self.slots() {
            let cx = slot.x + slot.w / 2;
            let active = match slot.target {
                Target::App(i) => top == i,
                Target::Start => self.panel == 1,
                Target::Controls => self.panel == 2,
                Target::Overview => self.panel == 3,
                _ => false,
            };
            let hover = self.hovered == Some(slot.target);
            if active || hover {
                g.rect(slot.x + 2, y + 6, slot.w - 4, h - 12, 8, ink, if hover { 36 } else { 22 });
            }
            let hint;
            let shortcut;
            match slot.target {
                Target::App(i) => {
                    let size = self.sc(32).min(slot.w - 7).min(h - 18);
                    g.icon_scaled(cx - size / 2, cy - size / 2 - 1, i, size);
                    if self.windows[i].desk == self.space || self.windows[i].minimized {
                        let len = if active { size / 2 + 2 } else { 6 };
                        g.rect(cx - len / 2, y + h - 8, len, 3, 1, if active { accent } else { ink }, 224);
                    }
                    shortcut = fmt(format_args!("{}   F{}", APPS[i], if i == 10 { 12 } else { i + 1 }));
                    hint = shortcut.str();
                }
                Target::Start => {
                    let label = Canvas::text_width_scaled("Luma", 1, g.scale_pct);
                    let show = slot.w > label + 44;
                    let x = if show { cx - (label + 32) / 2 } else { cx - 11 };
                    for j in 0..3 {
                        g.rect(x + j * 8, cy - 4 - j * 4, 6, 14 + j * 4, 2, accent, 256);
                    }
                    if show { g.text(x + 32, cy - self.sc(12), "Luma", 1, ink); }
                    hint = "Menu";
                }
                Target::Overview => {
                    g.border_rect(cx - 11, cy - 9, 17, 13, 3, ink, 12, ink, 200);
                    g.border_rect(cx - 5, cy - 4, 17, 13, 3, palette::PRIMARY, 256, ink, 220);
                    hint = "Overview";
                }
                Target::Desktops => {
                    let text = if self.space == 0 { "Desk 1" } else { "Desk 2" };
                    let w = Canvas::text_width_scaled(text, 0, g.scale_pct);
                    g.text(cx - w / 2, cy - self.sc(9), text, 0, ink);
                    hint = "Switch desktop";
                }
                Target::Controls => {
                    for j in 0..3 {
                        let row = cy - 8 + j * 8;
                        g.rect(cx - 11, row, 22, 2, 1, ink, 230);
                        g.rect(cx - 9 + (j % 2) * 11, row - 2, 6, 6, 3, accent, 256);
                    }
                    hint = "Quick controls";
                }
                Target::Alerts => {
                    self.clock(g);
                    hint = "Alerts  /  Uptime";
                }
            }
            if hover && self.panel == 0 && !hint.is_empty() {
                let width = Canvas::text_width_scaled(hint, 0, g.scale_pct) + 24;
                let x = (cx - width / 2).clamp(6, self.w - width - 6);
                let top = y - self.sc(38);
                g.border_rect(x, top, width, self.sc(30), 7, palette::CHROME, 256, WHITE, 64);
                g.text(x + 12, top + self.sc(6), hint, 0, WHITE);
            }
        }
    }

    fn move_badge(&self, i: usize) -> Option<(i32, i32, &'static str)> {
        let win = self.windows[i];
        let label = if win.desk == 0 { "Move to Desk 2" } else { "Move to Desk 1" };
        let width = Canvas::text_width_scaled(label, 0, self.effective_scale()) + 16;
        let left = win.w - 3 * CAPTION - width - 12;
        (left > win.w / 2 + 30).then_some((left, width, label))
    }

    pub(super) fn title_click(&mut self, i: usize, x: i32, y: i32) {
        let w = self.windows[i];
        if let Some((left, width, _)) = self.move_badge(i) {
            if (left..left + width).contains(&x) {
                self.move_window_to_desk(i, w.desk ^ 1);
                return;
            }
        }
        match (w.w - 1 - x) / CAPTION {
            0 => self.close(i),
            1 => self.toggle_max(i),
            2 => self.minimize(i),
            _ if !w.maximized => {
                self.drag_op = DragOp::Move {
                    app: i, off_x: x, off_y: y, preview: SnapPreview::None,
                };
            }
            _ => {}
        }
    }

    pub(super) fn draw_title(&self, g: &mut Canvas, i: usize, x: i32, y: i32, w: i32, ink: u32) {
        let cy = y + TITLE_H / 2;
        g.icon_scaled(x + 13, cy - 11, i, 22);
        if let Some((left, _, label)) = self.move_badge(i) {
            let h = self.sc(26).min(38);
            ui::badge(g, x + left, cy - h / 2, h, label, ink, 15, ink, ink, 28);
        }
        let z = if Canvas::text_width_scaled(APPS[i], 1, g.scale_pct) < w - 190 { 1 } else { 0 };
        let size = if z == 1 { 24 } else { 18 };
        g.text(x + 46, cy - self.sc(size) / 2, APPS[i], z, ink);
        let close = x + w - CAPTION / 2;
        let max = close - CAPTION;
        g.rect(max - CAPTION - 6, cy, 12, 1, 0, ink, 256);
        let square = |g: &mut Canvas, x, y| {
            g.rect(x, y, 11, 1, 0, ink, 256);
            g.rect(x, y + 10, 11, 1, 0, ink, 256);
            g.rect(x, y, 1, 11, 0, ink, 256);
            g.rect(x + 10, y, 1, 11, 0, ink, 256);
        };
        if self.windows[i].maximized {
            g.rect(max - 3, cy - 7, 11, 1, 0, ink, 256);
            g.rect(max + 7, cy - 7, 1, 11, 0, ink, 256);
            square(g, max - 6, cy - 4);
        } else {
            square(g, max - 5, cy - 5);
        }
        for j in -5i32..=5 {
            g.rect(close + j, cy + j, 1, 1, 0, ink, 256);
            g.rect(close + j, cy - j, 1, 1, 0, ink, 256);
        }
    }
}
