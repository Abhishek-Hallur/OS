//! Global menu, quick settings and the responsive two-desktop overview.
use super::*;
const INK: u32 = 0x172038;
const MUTED: u32 = 0x586684;
const BLUE: u32 = crate::palette::PRIMARY;
const PALE: u32 = 0xe9eef9;
pub(super) struct Inbox {
    entries: [Text<64>; 6],
    len: usize,
}
impl Inbox {
    pub fn new() -> Self {
        Self {
            entries: [Text::empty(); 6],
            len: 0,
        }
    }
    pub fn len(&self) -> usize {
        self.len
    }
    pub fn entry(&self, i: usize) -> &str {
        if i < self.len {
            self.entries[i].str()
        } else {
            ""
        }
    }
    pub fn set(&mut self, msg: &str) {
        self.entries.rotate_right(1);
        self.entries[0].set(msg);
        self.len = (self.len + 1).min(6)
    }
    pub fn remove(&mut self, i: usize) {
        if i < self.len {
            self.entries[i..self.len].rotate_left(1);
            self.len -= 1
        }
    }
    pub fn clear(&mut self) {
        self.len = 0
    }
}
impl Desk {
    fn overview_rect(&self) -> (i32, i32, i32, i32) {
        let bar = 0;
        let pw = (self.w * 78 / 100).clamp(720, self.sc(960)).min(self.w - 24);
        let ph = (self.taskbar_y() - bar - 24).min(620);
        let px = (self.w - pw) / 2;
        let py = bar + (self.taskbar_y() - bar - ph) / 2;
        (px, py, pw, ph)
    }
    fn quick_rect(&self) -> (i32, i32, i32, i32) {
        let pw = self.sc(396).min(self.w - 24);
        let ph = self.sc(344).min(self.taskbar_y() - 20);
        (self.w - pw - 12, self.taskbar_y() - ph - 8, pw, ph)
    }
    // One source of geometry for all nine keyboard and pointer targets.
    fn quick_target(&self, index: usize) -> (i32, i32, i32, i32) {
        let (x, y, w, h) = self.quick_rect();
        let margin = self.sc(16);
        let gap = self.sc(8);
        let inner = w - 2 * margin;
        let column = (inner - 2 * gap) / 3;
        let left = x + margin + (index % 3) as i32 * (column + gap);
        match index {
            0..=2 => (left, y + h * 16 / 100, column, h * 20 / 100),
            3..=5 => {
                let top = y + h * (39 + (index - 3) as i32 * 14) / 100;
                (x + margin, top, inner, h * 14 / 100)
            }
            _ => (left, y + h * 83 / 100, column, h * 13 / 100),
        }
    }
    fn menu_rect(&self) -> (i32, i32, i32, i32) {
        let pw = self.sc(456).min(self.w - 24);
        let ph = self.sc(396).min(self.taskbar_y() - 20);
        (12, self.taskbar_y() - ph - 8, pw, ph)
    }
    // Search, twelve launcher tiles and the two system actions below.
    fn launcher_tile(&self, index: usize) -> (i32, i32, i32, i32) {
        let (x, y, w, h) = self.menu_rect();
        let inset = self.sc(14);
        let space = w - inset * 2;
        let band = (h / 6).min(self.sc(62));
        match index {
            12 => (x + inset, y + 10, space, band - 14),
            13 | 14 => (
                x + inset + (index - 13) as i32 * (space / 2),
                y + h - band + 6, space / 2 - 4, band - 16,
            ),
            _ => {
                let column = space / 4;
                let row = (h - 2 * band) / 3;
                (x + inset + index as i32 % 4 * column,
                 y + band + index as i32 / 4 * row, column - 4, row - 5)
            }
        }
    }
    fn mark_panel_damage(&mut self, p: u8) {
        self.mark_taskbar_damage();
        match p {
            1 => {
                let (px, py, pw, ph) = self.menu_rect();
                self.damage.add(px - 20, py - 10, pw + 40, ph + 34);
            }
            2 => {
                let (px, py, pw, ph) = self.quick_rect();
                self.damage.add(px - 20, py - 10, pw + 40, ph + 34);
            }
            3 => {
                self.damage.mark_full();
            }
            _ => {}
        }
        self.needs_full_compose = true;
    }
    pub(super) fn dismiss_panel(&mut self) {
        if self.panel != 0 {
            let old = self.panel;
            self.panel = 0;
            self.mark_panel_damage(old);
        }
    }
    pub(super) fn panel(&mut self, n: u8) {
        let old = self.panel;
        if old != 0 {
            self.mark_panel_damage(old);
        }
        self.panel = if self.panel == n { 0 } else { n };
        if self.panel != 0 {
            self.mark_panel_damage(self.panel);
        }
        self.drag_op = DragOp::None;
        self.anim = 0;
        log(match self.panel {
            1 => "MENU\n",
            2 => "QUICK\n",
            3 => "OVERVIEW\n",
            _ => "DISMISS\n",
        })
    }
    fn ordered(&self) -> impl Iterator<Item = usize> + '_ {
        self.order
            .iter()
            .rev()
            .copied()
            .filter(|&i| self.windows[i].desk < 2)
    }
    pub(super) fn action(&mut self, j: usize) {
        match self.panel {
            1 => {
                self.dismiss_panel();
                match j {
                    0 => self.raise(3),
                    1 => self.raise(6),
                    2 => self.raise(5),
                    3 => self.panel(3),
                    4 => self.key(138),
                    5 => self.panel(2),
                    _ => {}
                }
            }
            2 => match j {
                0..=2 => {
                    self.vol.theme = j;
                    crate::process::invalidate_all_gui();
                    self.damage.mark_full();
                    self.needs_full_compose = true;
                    log("PALETTE\n")
                }
                3 => {
                    self.vol.reduced = !self.vol.reduced;
                    self.anim = 0;
                    crate::process::invalidate_all_gui();
                    self.mark_panel_damage(2);
                    log("MOTION\n")
                }
                4 => {
                    self.vol.large = !self.vol.large;
                    crate::process::invalidate_all_gui();
                    self.mark_panel_damage(2);
                    log("POINTER\n")
                }
                5 => {
                    self.vol.online = !self.vol.online;
                    crate::process::invalidate_all_gui();
                    self.mark_panel_damage(2);
                    log("LOOPBACK\n")
                }
                6..=8 => {
                    self.dismiss_panel();
                    self.raise([3, 6, 9][j - 6])
                }
                _ => self.dismiss_panel(),
            },
            3 => {
                let i = self.ordered().nth(j);
                if let Some(i) = i {
                    self.dismiss_panel();
                    self.space = self.windows[i].desk;
                    self.damage.mark_full();
                    self.raise(i)
                }
            }
            _ => {}
        }
    }
    pub(super) fn panel_click(&mut self, x: i32, y: i32) {
        match self.panel {
            1 => {
                for i in 0..15 {
                    let (a, b, w, h) = self.launcher_tile(i);
                    if (a..a + w).contains(&x) && (b..b + h).contains(&y) {
                        self.dismiss_panel();
                        match i {
                            0..=9 => self.raise(i),
                            10 | 12 => self.key(139),
                            11 => self.panel(3),
                            13 => self.key(138),
                            _ => self.panel(2),
                        }
                        return;
                    }
                }
                self.dismiss_panel();
            }
            2 => {
                for i in 0..9 {
                    let (a, b, w, h) = self.quick_target(i);
                    if (a..a + w).contains(&x) && (b..b + h).contains(&y) {
                        self.action(i);
                        return;
                    }
                }
                let (px, py, pw, ph) = self.quick_rect();
                if !(px..px + pw).contains(&x) || !(py..py + ph).contains(&y) {
                    self.dismiss_panel();
                }
            }
            3 => {
                let (px, py, pw, ph) = self.overview_rect();
                let mid = px + pw / 2;
                let col_w = (pw - 76) / 2;
                let card_left = px + 28;
                let desk_y = py + 76;
                let grid_y = py + 158;
                if y >= desk_y && y < desk_y + 62 && x >= card_left && x < px + pw - 28 {
                    self.space = usize::from(x >= mid);
                    self.dismiss_panel();
                } else if y >= grid_y
                    && y < py + ph - 20
                    && x >= card_left
                    && x < card_left + col_w * 2 + 20
                {
                    self.action(((y - grid_y) / 70 * 2) as usize + usize::from(x >= mid))
                } else {
                    self.dismiss_panel();
                }
            }
            _ => self.dismiss_panel(),
        }
    }
    pub(super) fn draw_panel(&self, g: &mut Canvas) {
        if self.panel == 0 {
            return;
        }
        let (x, y, w, h) = match self.panel {
            1 => self.menu_rect(),
            2 => self.quick_rect(),
            _ => self.overview_rect(),
        };
        if self.panel == 3 {
            let bar = 0;
            g.rect(0, bar, self.w, self.h - bar, 0, 0x070c1e, 145)
        }
        g.shadow(x, y, w, h, 20);
        let dark = self.vol.theme == 1;
        let (paper, c, sub, card, _stroke, _stroke_a) = if dark {
            (crate::palette::WINDOW, WHITE, crate::palette::SECONDARY, crate::palette::CARD, crate::palette::ACCENT, 62)
        } else {
            (0xf6f8fe, INK, MUTED, PALE, 0xffffff, 185)
        };
        g.glass(x, y, w, h, 20, paper, if dark { 244 } else { 248 });
        if self.panel == 1 {
            let accent = self.theme_accent(dark);
            for i in 0..15 {
                let (tx, ty, tw, th) = self.launcher_tile(i);
                let center = tx + tw / 2;
                let text = match i {
                    0..=10 => APPS[i],
                    11 => "Overview",
                    12 => "Search apps and files    F12",
                    13 => if self.space == 0 { "Switch to Desk 2" } else { "Switch to Desk 1" },
                    _ => "Quick controls",
                };
                let label_w = Canvas::text_width_scaled(text, 0, g.scale_pct);
                let line = self.sc(18);
                let mut baseline = ty + (th - line) / 2;
                if i < 12 {
                    let icon = self.sc(36).min(th - line - 9);
                    g.rect(tx, ty, tw, th, 8, card, 130);
                    if icon >= 12 {
                        let iy = ty + (th - icon - line - 4) / 2;
                        if i == 11 {
                            let dim = icon * 2 / 3;
                            g.border_rect(center - icon / 2, iy, dim, dim, 4, accent, 70, accent, 255);
                            g.border_rect(center - icon / 6, iy + icon / 3, dim, dim, 4, BLUE, 255, WHITE, 180);
                        } else {
                            g.icon_scaled(center - icon / 2, iy, i, icon);
                        }
                        baseline = iy + icon + 4;
                    }
                } else {
                    g.border_rect(tx, ty, tw, th, 8, card, 240, sub, 55);
                    if i == 12 { g.rect(tx + 4, ty + th - 2, tw - 8, 2, 1, accent, 256); }
                }
                if label_w < tw && line <= th {
                    g.text(center - label_w / 2, baseline, text, 0, if i == 12 { accent } else { c });
                }
            }
        } else if self.panel == 2 {
            let sc = self.effective_scale();
            let accent = self.theme_accent(dark);
            let header = h * 16 / 100;
            let margin = self.sc(16);
            g.text(x + margin, y + (header - self.sc(22)) / 2, "Quick controls", 1, c);
            let status = self.store.status();
            let badge = Canvas::text_width_scaled(status, 0, sc) + 16;
            let badge_h = self.sc(24).min(header - 6);
            ui::badge(g, x + w - margin - badge, y + (header - badge_h) / 2,
                badge_h, status, card, 256, sub, sub, 48);

            // Each swatch previews the theme's surface and highlight colors.
            let swatches = [(0xf6f8fe, 0x3458c9), (crate::palette::WINDOW, crate::palette::ACCENT), (0xe2f6f4, 0x1c7c85)];
            for (i, label) in ["1  Daylight", "2  Night", "3  Lagoon"].iter().enumerate() {
                let (a, b, width, height) = self.quick_target(i);
                let picked = self.vol.theme == i;
                let (surface, ink) = swatches[i];
                let r = self.sc(10);
                g.border_rect(a, b, width, height, r, if picked { accent } else { card },
                    if picked { 42 } else { 230 }, if picked { accent } else { sub },
                    if picked { 240 } else { 42 });
                let line = self.sc(18);
                let swatch_h = (height - line - self.sc(12)).max(8);
                let pad = self.sc(7);
                g.border_rect(a + pad, b + pad, width - 2 * pad, swatch_h,
                    r / 2, surface, 256, ink, 72);
                let stripe = (swatch_h / 4).max(3);
                g.rect(a + 2 * pad, b + pad + (swatch_h - stripe) / 2,
                    width / 3, stripe, stripe / 2, ink, 256);
                if picked {
                    let dot = (swatch_h / 2).min(self.sc(10));
                    g.rect(a + width - 2 * pad - dot, b + pad + (swatch_h - dot) / 2,
                        dot, dot, dot / 2, ink, 256);
                }
                let tw = Canvas::text_width_scaled(label, 0, sc);
                g.text(a + (width - tw) / 2, b + height - line - self.sc(3), label, 0, c);
            }
            for (i, (label, on)) in [
                ("4    Reduce motion", self.vol.reduced),
                ("5    Large pointer", self.vol.large),
                ("6    Local loopback", self.vol.online),
            ].iter().enumerate() {
                let (a, b, width, height) = self.quick_target(i + 3);
                if i > 0 {
                    ui::divider(g, a, b, width, sub, 40);
                }
                g.text(a + self.sc(6), b + (height - self.sc(22)) / 2, label, 1, c);
                let th = self.sc(24).min(height - 6);
                ui::toggle(g, a + width - 2 * th - self.sc(6), b + (height - th) / 2,
                    2 * th, th, *on, accent);
            }
            for (i, label) in ["7  Settings", "8  Monitor", "9  Network"].iter().enumerate() {
                let (a, b, width, height) = self.quick_target(i + 6);
                ui::button(g, a, b, width, height, self.sc(10), label, card, 256, c, sub, 48);
            }
        } else {
            // Responsive 2-column Window Overview
            let sc = self.effective_scale();
            let title_end = g.text(x + 28, y + (76 - self.sc(29)) / 2, "Window overview", 2, c);
            let hint = "Select a window or switch desk";
            let hw = Canvas::text_width_scaled(hint, 0, sc);
            if title_end + 24 <= x + w - hw - 28 {
                g.text(x + w - hw - 28, y + (76 - self.sc(18)) / 2, hint, 0, sub);
            }
            let col_w = (w - 76) / 2;
            for i in 0..2 {
                let a = x + 28 + i as i32 * (col_w + 20);
                let selected = self.space == i;
                g.border_rect(
                    a,
                    y + 76,
                    col_w,
                    58,
                    15,
                    if selected { BLUE } else { card },
                    256,
                    if selected { 0x98bcff } else { sub },
                    if selected { 130 } else { 32 },
                );
                let n = self.windows.iter().filter(|w| w.desk == i).count();
                let label = fmt(format_args!("Desk 0{}   /   {} open", i + 1, n));
                let font = usize::from(Canvas::text_width_scaled(label.str(), 1, sc) <= col_w - 24);
                let tw = Canvas::text_width_scaled(label.str(), font, sc);
                let th = self.sc(if font == 1 { 22 } else { 18 });
                g.text(a + (col_w - tw) / 2, y + 76 + (58 - th) / 2, label.str(), font,
                    if selected { WHITE } else { c });
            }
            for (j, i) in self.ordered().enumerate() {
                let a = x + 28 + (j as i32 % 2) * (col_w + 20);
                let b = y + 158 + (j as i32 / 2) * 70;
                if b + 58 > y + h - 18 {
                    break;
                }
                g.border_rect(a, b, col_w, 58, 14, card, 256, sub, 34);
                let mut left = a + 14;
                // Never draw a native-size icon past the bottom of its card.
                if sc <= 150 {
                    let size = self.sc(46).min(50);
                    g.icon_scaled(a + 10, b + (58 - size) / 2, i, size);
                    left = a + size + 22;
                }
                let end = g.text(left, b + (58 - self.sc(22)) / 2, APPS[i], 1, c);
                let dtag = if self.windows[i].desk == 0 {
                    "Desk 01"
                } else {
                    "Desk 02"
                };
                let dtw = Canvas::text_width_scaled(dtag, 0, sc);
                let tag = if end + 24 + dtw > a + col_w { &dtag[5..] } else { dtag };
                let tx = a + col_w - Canvas::text_width_scaled(tag, 0, sc) - 14;
                g.text(tx, b + (58 - self.sc(18)) / 2, tag, 0, sub);
            }
        }
    }
}
