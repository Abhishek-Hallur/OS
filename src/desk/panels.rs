//! Global menu, quick settings and the two-desktop switcher.
use super::*;
const INK: u32 = 0x192338;
const MUTED: u32 = 0x54647b;
const BLUE: u32 = 0x3864db;
const PALE: u32 = 0xe5ebfb;
const MODES: [&str; 3] = ["Daylight", "Night", "Lagoon"];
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
    pub fn paint(&self, g: &mut Canvas, x: i32, y: i32, w: i32, c: u32, sub: u32) {
        let label = if self.len == 0 {
            "No notifications"
        } else {
            "Click to dismiss   /   Space clears all"
        };
        g.text(x + 24, y + 65, label, 0, sub);
        for i in 0..self.len {
            let v = y + 98 + i as i32 * 55;
            g.rect(x + 15, v, w - 30, 48, 11, BLUE, 28);
            g.rect(x + 30, v + 20, 8, 8, 4, BLUE, 256);
            let s = self.entries[i].str();
            let end = if w < 550 { 41 } else { 55 };
            g.text(x + 48, v + 13, &s[..s.len().min(end)], 0, c);
        }
    }
    pub fn clear(&mut self) {
        self.len = 0
    }
}
impl Desk {
    pub(super) fn panel(&mut self, n: u8) {
        self.panel = if self.panel == n { 0 } else { n };
        self.drag = None;
        self.anim = 0;
        log(match self.panel {
            1 => "MENU\n",
            2 => "QUICK\n",
            3 => "OVERVIEW\n",
            _ => "DISMISS\n",
        })
    }
    pub(super) fn chrome(&self, g: &mut Canvas) {
        g.rect(0, 0, 1024, 38, 0, 0x101932, 177);
        for j in 0..3 {
            g.rect(21 + j * 6, 17 - j * 4, 4, 10 + j * 4, 2, WHITE, 256)
        }
        g.text(49, 6, "Luma", 1, WHITE);
        g.text(
            123,
            9,
            if self.space == 0 {
                "Desk 01"
            } else {
                "Desk 02"
            },
            0,
            WHITE,
        );
        g.text(212, 9, "Overview", 0, WHITE);
        g.text(639, 9, "Search   F12", 0, WHITE);
        g.text(761, 9, "Controls", 0, WHITE);
        g.text(850, 9, "Alerts", 0, WHITE);
        if self.notice.len != 0 {
            g.rect(897, 11, 7, 7, 3, 0x79e6d3, 256)
        }
        self.clock(g)
    }
    pub(super) fn header_click(&mut self, x: i32) {
        match x {
            8..=105 => self.panel(1),
            106..=196 => {
                self.panel = 0;
                self.key(138)
            }
            197..=307 => self.panel(3),
            624..=746 => {
                self.panel = 0;
                self.key(139)
            }
            747..=840 => self.panel(2),
            841..=922 => {
                self.panel = 0;
                self.raise(7)
            }
            _ => self.panel = 0,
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
                self.panel = 0;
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
                    log("PALETTE\n")
                }
                3 => {
                    self.vol.reduced = !self.vol.reduced;
                    self.anim = 0;
                    log("MOTION\n")
                }
                4 => {
                    self.vol.large = !self.vol.large;
                    log("POINTER\n")
                }
                5 => {
                    self.vol.online = !self.vol.online;
                    log("LOOPBACK\n")
                }
                6 => {
                    self.panel = 0;
                    self.raise(3)
                }
                _ => self.panel = 0,
            },
            3 => {
                let i = self.ordered().nth(j);
                if let Some(i) = i {
                    self.panel = 0;
                    self.space = self.windows[i].desk;
                    self.raise(i)
                }
            }
            _ => {}
        }
    }
    pub(super) fn panel_click(&mut self, x: i32, y: i32) {
        match self.panel {
            1 if (14..278).contains(&x) && (103..355).contains(&y) => {
                self.action(((y - 103) / 42) as usize)
            }
            2 if (652..1004).contains(&x) && (107..167).contains(&y) => {
                self.action(((x - 652) / 118) as usize)
            }
            2 if (652..1004).contains(&x) && (180..336).contains(&y) => {
                self.action(3 + ((y - 180) / 52) as usize)
            }
            2 if (652..1004).contains(&x) && (349..397).contains(&y) => self.action(6),
            3 if (130..894).contains(&x) && (140..210).contains(&y) => {
                self.space = usize::from(x >= 512);
                self.panel = 0
            }
            3 if (130..894).contains(&x) && (242..662).contains(&y) => {
                self.action(((y - 242) / 70 * 2) as usize + usize::from(x >= 512))
            }
            _ => self.panel = 0,
        }
    }
    pub(super) fn draw_panel(&self, g: &mut Canvas) {
        if self.panel == 0 {
            return;
        }
        let (x, y, w, h) = match self.panel {
            1 => (12, 46, 267, 318),
            2 => (634, 46, 378, 363),
            _ => (101, 64, 822, 613),
        };
        if self.panel == 3 {
            g.rect(0, 38, 1024, 730, 0, 0x090e23, 124)
        }
        for d in 1..6 {
            g.rect(
                x - 2 * d,
                y - d + 6,
                w + 4 * d,
                h + 3 * d,
                19 + d,
                0x0a132b,
                16,
            )
        }
        let dark = self.vol.theme == 1;
        let (paper, c, sub, card) = if dark {
            (0x172237, WHITE, 0xc2cde1, 0x243553)
        } else {
            (0xf8faff, INK, MUTED, PALE)
        };
        g.rect(x, y, w, h, 20, paper, 256);
        if self.panel == 1 {
            g.text(32, 61, "Luma   0.3", 1, c);
            g.rect(31, 96, 228, 1, 0, sub, 52);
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
                let v = 113 + i as i32 * 42;
                g.text(33, v, label, 0, c);
                g.text(206, v, hint, 0, sub);
            }
        } else if self.panel == 2 {
            g.text(656, 62, "Quick controls", 2, c);
            for i in 0..3 {
                let a = 652 + 118 * i as i32;
                let picked = self.vol.theme == i;
                g.rect(a, 107, 108, 60, 14, if picked { BLUE } else { card }, 256);
                g.rect(
                    a + 12,
                    120,
                    15,
                    15,
                    7,
                    [0xffb584, 0x6858bb, 0x30b79e][i],
                    256,
                );
                g.text(a + 12, 138, MODES[i], 0, if picked { WHITE } else { c });
            }
            for (i, (label, on)) in [
                ("4    Reduce motion", self.vol.reduced),
                ("5    Large pointer", self.vol.large),
                ("6    Local loopback", self.vol.online),
            ]
            .iter()
            .enumerate()
            {
                let v = 184 + i as i32 * 52;
                g.text(658, v + 9, label, 1, c);
                g.rect(
                    934,
                    v + 7,
                    53,
                    29,
                    14,
                    if *on { BLUE } else { 0x778397 },
                    256,
                );
                g.rect(if *on { 961 } else { 938 }, v + 10, 23, 23, 11, WHITE, 256);
            }
            g.rect(652, 349, 340, 44, 12, card, 256);
            g.text(672, 360, "All settings", 1, c);
            g.text(951, 362, "F4", 0, sub);
        } else {
            g.text(133, 89, "Window overview", 2, c);
            g.text(641, 97, "Select a window or switch desk", 0, sub);
            for i in 0..2 {
                let a = 130 + i as i32 * 382;
                let selected = self.space == i;
                g.rect(a, 144, 368, 60, 16, if selected { BLUE } else { card }, 256);
                let n = self.windows.iter().filter(|w| w.desk == i).count();
                g.text(
                    a + 23,
                    162,
                    fmt(format_args!("Desk 0{}     /     {} open", i + 1, n)).str(),
                    1,
                    if selected { WHITE } else { c },
                );
            }
            for (j, i) in self.ordered().enumerate() {
                let a = 130 + j as i32 % 2 * 382;
                let b = 242 + j as i32 / 2 * 70;
                g.rect(a, b, 368, 60, 14, card, 256);
                g.icon(a + 10, b + 7, i);
                g.text(a + 69, b + 17, APPS[i], 1, c);
                g.text(
                    a + 273,
                    b + 20,
                    if self.windows[i].desk == 0 {
                        "Desk 01"
                    } else {
                        "Desk 02"
                    },
                    0,
                    sub,
                );
            }
        }
    }
    pub(super) fn settings(
        &self,
        g: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        c: u32,
        sub: u32,
        accent: u32,
    ) {
        g.text(x + 25, y + 61, "Appearance", 2, c);
        for (i, label) in MODES.iter().enumerate() {
            let v = y + 95 + i as i32 * 35;
            let active = self.vol.theme == i;
            if active {
                g.rect(x + 15, v, w - 30, 33, 10, accent, 32)
            }
            g.rect(
                x + 26,
                v + 6,
                33,
                20,
                6,
                [0xe48b94, 0x393669, 0x329a9d][i],
                256,
            );
            g.text(
                x + 76,
                v + 5,
                fmt(format_args!("{}     {}", i + 1, label)).str(),
                0,
                c,
            );
            if active {
                g.text(x + w - 89, v + 5, "Active", 0, accent);
            }
        }
        g.text(x + 25, y + 209, "Accessibility", 1, c);
        for (j, (label, on)) in [
            ("4    Reduce motion", self.vol.reduced),
            ("5    Large pointer", self.vol.large),
        ]
        .iter()
        .enumerate()
        {
            let v = y + 238 + 35 * j as i32;
            g.text(x + 26, v, label, 0, c);
            g.text(x + w - 82, v, if *on { "On" } else { "Off" }, 0, accent);
        }
        g.rect(x + 25, y + 300, w - 50, 1, 0, sub, 56);
        g.text(x + 25, y + 307, "System services", 1, c);
        for (j, (label, value)) in [
            ("Storage", self.store.status()),
            (
                "Network",
                if self.vol.online {
                    "Loopback only"
                } else {
                    "Offline"
                },
            ),
            ("Default browser", "Unsupported"),
        ]
        .iter()
        .enumerate()
        {
            let v = y + 339 + j as i32 * 31;
            g.text(x + 25, v, label, 0, sub);
            g.text(x + 233, v, value, 0, c);
        }
    }
}
