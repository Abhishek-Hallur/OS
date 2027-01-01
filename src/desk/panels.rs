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
        let bar = self.sc(BAR_H).min(76);
        let pw = (self.w * 78 / 100).clamp(720, self.sc(960)).min(self.w - 24);
        let ph = (self.h - bar - 24).min(620);
        let px = (self.w - pw) / 2;
        let py = bar + (self.h - bar - ph) / 2;
        (px, py, pw, ph)
    }
    fn quick_rect(&self) -> (i32, i32, i32, i32) {
        let pw = self.sc(396).min(self.w - 24);
        let top = self.sc(BAR_H).min(76) + 8;
        (self.w - pw - 12, top, pw, self.sc(344).min(self.h - top - 12))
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
        let bar_h = self.sc(BAR_H).min(76);
        let pw = self.sc(286).min(self.w - 24);
        let ph = (self.sc(66) + 6 * self.sc(42)).min(self.h - bar_h - 24);
        (12, bar_h + 8, pw, ph)
    }
    fn header_labels(&self) -> (&'static str, &'static str) {
        if self.w < self.sc(580) {
            ("All", "Search")
        } else {
            ("Overview", "Search  F12")
        }
    }
    fn mark_panel_damage(&mut self, p: u8) {
        match p {
            1 => {
                let (px, py, pw, ph) = self.menu_rect();
                self.damage.add(px - 20, py - 10, pw + 40, ph + 34);
            }
            2 => {
                let (px, py, pw, ph) = self.quick_rect();
                self.damage.add(px - 20, py - 10, pw + 40, ph + 34);
                self.damage.add(0, 0, self.w, self.sc(BAR_H).min(76));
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
    pub(super) fn chrome(&self, g: &mut Canvas) {
        let sc = g.scale_pct.max(100);
        let bar_h = self.sc(BAR_H).min(76);
        g.glass(0, 0, self.w, bar_h, 0, crate::palette::CHROME, 196);
        let mut lx = self.sc(18);
        for j in 0..3 {
            let bw = self.sc(4).max(3);
            let bh = self.sc(10 + j * 4);
            let by = (bar_h - self.sc(18)) / 2 + self.sc(8 - j * 4);
            g.rect(lx + j * self.sc(6), by, bw, bh, 2, crate::palette::ACCENT, 256);
        }
        lx += self.sc(24);
        lx = g.text(lx, (bar_h - self.sc(24)) / 2, "Luma", 1, WHITE) + self.sc(16);
        let desk_label = if self.space == 0 { "Desk 01" } else { "Desk 02" };
        let desk_w = Canvas::text_width_scaled(desk_label, 0, sc) + self.sc(24);
        let pill_h = self.sc(26).min(bar_h - 6);
        let pill_y = (bar_h - pill_h) / 2;
        g.border_rect(lx, pill_y, desk_w, pill_h, 8, WHITE, 16, WHITE, 22);
        g.text(lx + self.sc(12), pill_y + (pill_h - self.sc(18)) / 2, desk_label, 0, WHITE);
        lx += desk_w + self.sc(18);
        let (overview, search_lbl) = self.header_labels();
        g.text(lx, (bar_h - self.sc(18)) / 2, overview, 0, WHITE);

        let (clk_x, _, _, _) = self.clock_rect();
        let mut rx = clk_x - self.sc(16);
        let alerts_lbl = "Alerts";
        let alerts_w = Canvas::text_width_scaled(alerts_lbl, 0, sc);
        rx -= alerts_w + self.sc(14);
        g.text(rx, (bar_h - self.sc(18)) / 2, alerts_lbl, 0, WHITE);
        if self.notice.len() != 0 {
            g.rect(rx + alerts_w + 4, (bar_h - self.sc(12)) / 2, 7, 7, 3, 0x62e6c8, 256);
        }
        rx -= self.sc(20);
        let ctrl_lbl = "Controls";
        let ctrl_w = Canvas::text_width_scaled(ctrl_lbl, 0, sc);
        rx -= ctrl_w;
        if self.panel == 2 {
            g.border_rect(rx - 8, pill_y, ctrl_w + 16, pill_h, 9, WHITE, 30, WHITE, 38);
        }
        g.text(rx, (bar_h - self.sc(18)) / 2, ctrl_lbl, 0, WHITE);
        rx -= self.sc(22);
        let search_w = Canvas::text_width_scaled(search_lbl, 0, sc);
        rx -= search_w;
        g.text(rx, (bar_h - self.sc(18)) / 2, search_lbl, 0, 0xdbe5fa);
        self.clock(g)
    }
    pub(super) fn header_click(&mut self, x: i32) {
        let sc = self.effective_scale();
        let s = |v: i32| self.sc(v);
        let luma_end = s(42) + Canvas::text_width_scaled("Luma", 1, sc) + s(10);
        let desk_label = if self.space == 0 { "Desk 01" } else { "Desk 02" };
        let desk_w = Canvas::text_width_scaled(desk_label, 0, sc) + s(24);
        let desk_end = luma_end + desk_w + s(12);
        let (overview, search) = self.header_labels();
        let ov_end = desk_end + Canvas::text_width_scaled(overview, 0, sc) + s(18);

        let (clk_x, _, _, _) = self.clock_rect();
        let alerts_w = Canvas::text_width_scaled("Alerts", 0, sc);
        let alerts_x = clk_x - s(16) - alerts_w - s(14);
        let ctrl_w = Canvas::text_width_scaled("Controls", 0, sc);
        let ctrl_x = alerts_x - s(20) - ctrl_w;
        let search_w = Canvas::text_width_scaled(search, 0, sc);
        let search_x = ctrl_x - s(22) - search_w;

        if x >= 4 && x < luma_end {
            self.panel(1)
        } else if x >= luma_end && x < desk_end {
            self.dismiss_panel();
            self.key(138)
        } else if x >= desk_end && x < ov_end {
            self.panel(3)
        } else if x >= search_x - 10 && x < ctrl_x - 10 {
            self.dismiss_panel();
            self.key(139)
        } else if x >= ctrl_x - 10 && x < alerts_x - 10 {
            self.panel(2)
        } else if x >= alerts_x - 10 && x < clk_x - 4 {
            self.dismiss_panel();
            self.raise(7)
        } else {
            self.dismiss_panel();
        }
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
                let (px, py, pw, _) = self.menu_rect();
                let top = py + self.sc(58);
                let step = self.sc(42);
                if x >= px + 10 && x < px + pw - 10 && y >= top && y < top + step * 6 {
                    self.action(((y - top) / step) as usize)
                } else {
                    self.dismiss_panel();
                }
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
            let bar = self.sc(BAR_H).min(76);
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
            // KDE Plasma-inspired clean launcher
            let sc = g.scale_pct.max(100);
            let s = |v: i32| self.sc(v);
            for j in 0..3 {
                g.rect(x + s(22) + j * s(5), y + s(26) - j * s(3), s(3).max(2), s(8 + j * 3), 1, BLUE, 256)
            }
            g.text(x + s(44), y + s(14), "Luma   0.3", 1, c);
            g.rect(x + s(20), y + s(49), w - s(40), 1, 0, sub, 48);
            let step = s(42);
            let row_h = s(34);
            for (i, (label, hint)) in [
                ("Settings", "F4"),
                ("System monitor", "F8"),
                ("Software", "F6"),
                ("Window overview", "Ctrl O"),
                ("Switch desk", "F11"),
                ("Quick controls", "Ctrl K"),
            ]
            .iter()
            .enumerate()
            {
                let v = y + s(62) + i as i32 * step;
                if v + row_h > y + h - 8 {
                    break;
                }
                if i % 2 == 0 {
                    g.rect(x + s(12), v - s(3), w - s(24), row_h, 9, card, if dark { 110 } else { 140 });
                }
                g.text(x + s(22), v + s(3), label, 0, c);
                let hw = Canvas::text_width_scaled(hint, 0, sc) + s(14);
                let bh = s(24);
                g.border_rect(x + w - hw - s(18), v + (row_h - s(6) - bh) / 2, hw, bh, 6, card, 230, sub, 30);
                g.text(x + w - hw - s(11), v + (row_h - s(6) - s(18)) / 2, hint, 0, sub);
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
