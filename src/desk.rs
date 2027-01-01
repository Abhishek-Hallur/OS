mod compositor;
mod files;
mod panels;
mod ui;
use crate::{fs::*, gfx::*, hal::*};
pub(super) use compositor::{DragOp, SnapPreview};
use core::fmt::Write;
pub(super) const BAR_H: i32 = 38;
pub(super) const TITLE_H: i32 = 48;

const HIST_CAP: usize = 4;
static mut UNDO_BUF: [(usize, [u8; 2048], usize); HIST_CAP] = [(0, [0; 2048], 0); HIST_CAP];
static mut UNDO_LEN: usize = 0;
static mut REDO_BUF: [(usize, [u8; 2048], usize); HIST_CAP] = [(0, [0; 2048], 0); HIST_CAP];
static mut REDO_LEN: usize = 0;

fn push_slot(
    buf: *mut [(usize, [u8; 2048], usize); HIST_CAP],
    len: *mut usize,
    cursor: usize,
    data: &Text<2048>,
) {
    unsafe {
        let b = &mut *buf;
        let l = &mut *len;
        if *l == HIST_CAP {
            b.rotate_left(1);
            *l = HIST_CAP - 1;
        }
        let n = data.len.min(2048);
        let slot = &mut b[*l];
        slot.0 = cursor;
        slot.1[..n].copy_from_slice(&data.str().as_bytes()[..n]);
        slot.2 = n;
        *l += 1;
    }
}

fn pop_slot(
    buf: *mut [(usize, [u8; 2048], usize); HIST_CAP],
    len: *mut usize,
) -> Option<(usize, Text<2048>)> {
    unsafe {
        let b = &*buf;
        let l = &mut *len;
        if *l == 0 {
            return None;
        }
        *l -= 1;
        let (cursor, bytes, n) = &b[*l];
        let mut out = Text::empty();
        if let Ok(s) = core::str::from_utf8(&bytes[..(*n).min(2048)]) {
            out.set(s);
        }
        Some((*cursor, out))
    }
}

fn push_undo(cursor: usize, data: &Text<2048>) {
    push_slot(
        core::ptr::addr_of_mut!(UNDO_BUF),
        core::ptr::addr_of_mut!(UNDO_LEN),
        cursor,
        data,
    );
}

fn pop_undo() -> Option<(usize, Text<2048>)> {
    pop_slot(
        core::ptr::addr_of_mut!(UNDO_BUF),
        core::ptr::addr_of_mut!(UNDO_LEN),
    )
}

fn push_redo(cursor: usize, data: &Text<2048>) {
    push_slot(
        core::ptr::addr_of_mut!(REDO_BUF),
        core::ptr::addr_of_mut!(REDO_LEN),
        cursor,
        data,
    );
}

fn pop_redo() -> Option<(usize, Text<2048>)> {
    pop_slot(
        core::ptr::addr_of_mut!(REDO_BUF),
        core::ptr::addr_of_mut!(REDO_LEN),
    )
}

fn clear_redo() {
    unsafe {
        *core::ptr::addr_of_mut!(REDO_LEN) = 0;
    }
}

fn clear_history() {
    unsafe {
        *core::ptr::addr_of_mut!(UNDO_LEN) = 0;
        *core::ptr::addr_of_mut!(REDO_LEN) = 0;
    }
}
const DOCK_STEP: i32 = 56;
const DOCK_PAD: i32 = 14;
const DOCK_H: i32 = 72;
const DOCK_MARGIN: i32 = 14;
// Ring-3 GUI snapshot staging buffer (single-threaded desktop loop on BSP).
static mut KERNEL_SNAP: crate::display_proto::GuiSnapshot = unsafe { core::mem::zeroed() };
const APPS: [&str; 11] = [
    "Files", "Writer", "Terminal", "Settings", "Tasks", "Software", "Monitor", "Alerts", "Player",
    "Network", "Search",
];
#[derive(Clone, Copy)]
struct Window {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    desk: usize,
    maximized: bool,
    minimized: bool,
    saved: (i32, i32, i32, i32),
}
pub struct Desk {
    pub w: i32,
    pub h: i32,
    windows: [Window; 11],
    order: [usize; 11],
    space: usize,
    pub drag_op: DragOp,
    pub damage: compositor::DamageTracker,
    needs_full_compose: bool,
    hovered: usize,

    ram: usize,
    frames: u64,
    last: u64,
    anim: u64,
    store: crate::storage::Storage,
    vol: Volume,
    sel: usize,
    doc: usize,
    cursor: usize,
    dirty_doc: bool,
    writer_sel_all: bool,
    trash: bool,
    mode: u8,
    name: Text<24>,
    query: Text<24>,
    cmd: Text<64>,
    output: Text<512>,
    panel: u8,
    choice: usize,
    notice: panels::Inbox,

    packages: bool,
    playing: bool,
    frame: u64,

    packets: u64,
    modes: [(u16, u16); 16],
    mode_count: usize,
    set_scroll: i32,
    redraw_pending: bool,
    paint_blocked: [bool; 11],
    dnd_pending: (u8, u8, u8, [u8; 96]),
    did_resize: bool,
    did_snap: bool,
    resize_snap_logged: bool,
    clipboard_had_set: bool,
    last_damage_pct: u8,
}
impl Desk {
    pub fn new(ram: usize, mut store: crate::storage::Storage, width: i32, height: i32) -> Self {
        let mut vol = Volume::new();
        store.mount(&mut vol);
        for i in 0..2 {
            assert!(crate::process::set(i, vol.installed[i]))
        }
        let w = width.max(640);
        let h = height.max(480);
        let win_w = (w * 60 / 100).clamp(624, 920);
        let win_h = (h - 178).clamp(456, 560);
        let start_x = ((w - win_w) / 2).max(12);
        let start_y = (BAR_H + ((h - BAR_H - (DOCK_H + DOCK_MARGIN) - win_h) / 2).max(16))
            .min(h - DOCK_H - DOCK_MARGIN - 60);
        let mut s = Self {
            w,
            h,
            windows: [Window {
                x: start_x,
                y: start_y,
                w: win_w,
                h: win_h,
                desk: 2,
                maximized: false,
                minimized: false,
                saved: (start_x, start_y, win_w, win_h),
            }; 11],
            order: core::array::from_fn(|i| 10 - i),
            space: 0,
            drag_op: DragOp::None,
            damage: compositor::DamageTracker::new(w, h),
            needs_full_compose: true,
            hovered: 11,

            ram,
            frames: 0,
            last: 0,
            anim: 0,
            vol,
            store,
            sel: 0,
            doc: 0,
            cursor: 0,
            dirty_doc: false,
            writer_sel_all: false,
            trash: false,
            mode: 0,
            name: Text::empty(),
            query: Text::empty(),
            cmd: Text::empty(),
            output: Text::empty(),
            notice: panels::Inbox::new(),
            panel: 0,
            choice: 0,

            packages: true,
            playing: false,
            frame: 0,

            packets: 0,
            modes: [(0, 0); 16],
            mode_count: 0,
            set_scroll: 0,
            redraw_pending: false,
            paint_blocked: [false; 11],
            dnd_pending: (0, 0, 0, [0; 96]),
            did_resize: false,
            did_snap: false,
            resize_snap_logged: false,
            clipboard_had_set: false,
            last_damage_pct: 100,
        };
        if s.vol.enabled[0] {
            s.windows[0].desk = 0;
        }
        if s.effective_scale() != 100 {
            s.apply_scale();
        }
        s.output.set("Luma shell   /   Type help for commands.");
        s.notice
            .set(fmt(format_args!("Session started   /   {}", s.store.status())).str());
        if let Some(i) = s.vol.files.iter().position(|f| !f.trash && f.name.len > 0) {
            s.doc = i;
            s.sel = i
        }
        s
    }
    pub(super) fn default_win_w(&self) -> i32 {
        (self.w * 60 / 100).clamp(624, 920)
    }
    pub(super) fn win_h(&self) -> i32 {
        (self.h - 178).clamp(456, 560)
    }
    fn win_height(&self, i: usize) -> i32 {
        if self.windows[i].h > 0 {
            self.windows[i].h
        } else {
            self.win_h()
        }
    }
    pub(super) fn theme_accent(&self, dark: bool) -> u32 {
        match (self.vol.theme, dark) {
            (2, false) => 0x1c7c85,
            (2, true) => 0x5dd4c7,
            (_, true) => crate::palette::ACCENT,
            _ => 0x3458c9,
        }
    }
    pub(super) fn sc(&self, v: i32) -> i32 {
        (v * self.effective_scale() as i32 + 50) / 100
    }
    fn settings_scroll_max(&self) -> i32 {
        let s = |v| self.sc(v);
        let appearance = (TITLE_H + 14 + s(30)).max(96);
        let end = appearance
            + s(106)
            + s(116)
            + s(134)
            + s(42)
            + s(32)
            + s(12)
            + s(32)
            + s(12)
            + s(30);
        (end + 12 - self.win_height(3)).max(0)
    }
    pub(super) fn dock_metrics(&self) -> (i32, i32, i32, i32) {
        let sc = self.effective_scale() as i32;
        let max_step = ((self.w - 40) / 11).max(36);
        let step = ((DOCK_STEP * sc + 50) / 100).min(max_step);
        // Leave at least four physical pixels on both sides on narrow displays.
        let pad = ((DOCK_PAD * sc + 50) / 100).min((self.w - 8 - step * 11) / 2).max(6);
        let icon = ((46 * sc + 50) / 100).min(step - 6).max(24);
        let h = icon + (pad * 2).max(16);
        (step, pad, icon, h)
    }
    pub(super) fn dock_rect(&self) -> (i32, i32, i32, i32) {
        let (step, pad, _, dh) = self.dock_metrics();
        let dw = 11 * step + pad * 2;
        let dx = (self.w - dw) / 2;
        let dy = self.h - dh - DOCK_MARGIN;
        (dx, dy, dw, dh)
    }
    pub fn clock_rect(&self) -> (i32, i32, i32, i32) {
        let sc = self.effective_scale();
        let bar_h = self.sc(BAR_H).min(76);
        let cw = Canvas::text_width_scaled("00:00", 0, sc) + 22;
        let ch = ((28 * sc as i32 + 50) / 100).min(bar_h - 6).max(24);
        (self.w - cw - 10, (bar_h - ch) / 2, cw, ch)
    }
    pub fn set_modes(&mut self, modes: &[(u16, u16)]) {
        let n = modes.len().min(16);
        self.modes[..n].copy_from_slice(&modes[..n]);
        self.mode_count = n;
    }
    fn scaled_bounds(&self) -> (i32, i32, i32, i32) {
        let sc = self.effective_scale() as i32;
        let (_, dy, _, _) = self.dock_rect();
        let bar = self.sc(BAR_H).min(76);
        let max_w = (self.w - 24).max(480);
        let max_h = (dy - bar - 20).max(TITLE_H);
        let base_w = (self.w * 60 / 100).clamp(624, 920);
        let base_h = (self.h - 178).clamp(420, 560);
        let nw = (base_w * sc / 100).clamp(520, max_w);
        let nh = (base_h * sc / 100).min(max_h);
        (((self.w - nw) / 2).max(12), bar + ((dy - bar - nh) / 2).max(6), nw, nh)
    }
    pub fn apply_scale(&mut self) {
        let normal = self.scaled_bounds();
        let maximized = self.maximized_bounds();
        for w in &mut self.windows {
            if w.maximized {
                // Keep the titlebar reachable if scale changes while maximized.
                (w.x, w.y, w.w, w.h) = maximized;
                w.saved = normal;
            } else {
                (w.x, w.y, w.w, w.h) = normal;
            }
        }
        crate::process::invalidate_all_gui();
        self.damage.mark_full();
        self.needs_full_compose = true;
    }
    pub fn effective_scale(&self) -> usize {
        match self.vol.ui_scale {
            1 => 100,
            2 => 125,
            3 => 150,
            4 => 200,
            _ => {
                if self.h > 1900 {
                    200
                } else if self.h > 1500 {
                    150
                } else if self.h > 1100 {
                    125
                } else {
                    100
                }
            }
        }
    }
    pub fn large(&self) -> bool {
        self.vol.large
    }
    pub fn save(&mut self) {
        if self.store.sync(&self.vol) {
            if self.dirty_doc {
                self.dirty_doc = false;
                crate::process::invalidate_gui(1);
                self.mark_app_client_damage(1);
            }
        } else {
            self.notice
                .set("Save failed. Changes remain in memory only.");
            self.raise(7);
            crate::process::invalidate_gui(7);
        }
    }
    pub fn take_redraw_pending(&mut self) -> bool {
        let p = self.redraw_pending;
        self.redraw_pending = false;
        p
    }
    pub(super) fn mark_win_damage(&mut self, i: usize) {
        if i < 11 {
            let w = self.windows[i];
            if w.desk == self.space {
                self.damage.add_window_bounds(w.x, w.y, w.w, self.win_height(i));
            }
        }
    }
    pub(super) fn mark_app_client_damage(&mut self, i: usize) {
        if i < 11 {
            let w = self.windows[i];
            if w.desk == self.space {
                let wh = self.win_height(i);
                self.damage.add(w.x + 1, w.y + TITLE_H, (w.w - 2).max(1), (wh - TITLE_H - 1).max(1));
            }
        }
    }
    pub(super) fn mark_dock_damage(&mut self) {
        let (dx, dy, dw, dh) = self.dock_rect();
        self.damage.add(dx - 24, dy - self.sc(48), dw + 48, dh + 60);
    }
    fn maybe_log_resize_snap(&mut self) {
        if self.did_resize && self.did_snap && !self.resize_snap_logged {
            self.resize_snap_logged = true;
            log("RESIZE_SNAP_OK\n");
        }
    }
    fn media(&self) -> Option<crate::media::Bitmaps> {
        let f = &self.vol.files[self.doc];
        if f.trash || f.name.len == 0 {
            return None;
        }
        crate::media::Bitmaps::parse(f.data.str())
    }
    fn top(&self) -> usize {
        self.order
            .iter()
            .rev()
            .copied()
            .find(|&i| self.windows[i].desk == self.space)
            .unwrap_or(11)
    }
    fn raise(&mut self, i: usize) {
        if !self.vol.enabled[i] {
            self.notice.set("Enable this app in Software.");
            self.raise(7);
            return;
        }
        if i == 1 && (self.vol.files[self.doc].name.len == 0 || self.vol.files[self.doc].trash) {
            if let Some(j) =
                (1..=9).find_map(|n| self.vol.add(fmt(format_args!("Note{}.txt", n)).str(), ""))
            {
                clear_history();
                self.dirty_doc = false;
                self.writer_sel_all = false;
                self.doc = j;
                self.cursor = 0
            } else {
                self.notice.set("No free slot. Empty Trash first.");
                self.raise(7);
                return;
            }
        }
        self.mark_win_damage(i);
        let j = self.order.iter().position(|&n| n == i).unwrap();
        self.order[j..].rotate_left(1);
        let default_w = self.default_win_w();
        let win_h = self.win_h();
        let area_h = (self.h - BAR_H - DOCK_H - DOCK_MARGIN - win_h).max(24);
        let scaled = (self.effective_scale() != 100).then(|| self.scaled_bounds());
        let w = &mut self.windows[i];
        if w.desk == 2 && !w.minimized {
            w.w = default_w;
            w.h = win_h;
            w.maximized = false;
            let spread_x = (self.w - w.w - 40).max(1);
            let base_x = ((self.w - w.w) / 2 - 90).max(16);
            w.x = (base_x + (i as i32 * 43) % 181).clamp(12, spread_x + 28);
            let spread_y = (area_h - 12).max(1);
            w.y = (BAR_H + 14 + (i as i32 * 23) % spread_y).clamp(BAR_H + 10, BAR_H + area_h);
            if let Some(bounds) = scaled {
                (w.x, w.y, w.w, w.h) = bounds;
            }
            w.saved = (w.x, w.y, w.w, w.h);
            self.anim = if self.vol.reduced { 0 } else { ticks() + 8 }
        }
        w.minimized = false;
        w.desk = self.space;
        self.paint_blocked[i] = false;
        self.mark_win_damage(i);
        self.mark_dock_damage();
        self.needs_full_compose = true;
        crate::process::invalidate_gui(i);
        crate::process::invalidate_gui(4);
        log(APPS[i]);
        log("\n")
    }
    fn close(&mut self, i: usize) {
        if i < 11 {
            self.mark_win_damage(i);
            let w = &mut self.windows[i];
            w.desk = 2;
            w.minimized = false;
            w.maximized = false;
            self.paint_blocked[i] = false;
            if i == 8 {
                self.playing = false
            }
            self.mark_dock_damage();
            self.needs_full_compose = true;
            crate::process::invalidate_gui(4);
        }
    }
    fn minimize(&mut self, i: usize) {
        if i < 11 {
            self.mark_win_damage(i);
            let w = &mut self.windows[i];
            w.desk = 2;
            w.minimized = true;
            self.mark_dock_damage();
            self.needs_full_compose = true;
            crate::process::invalidate_gui(4);
        }
    }
    fn move_window_to_desk(&mut self, i: usize, target_desk: usize) {
        if i < 11 && target_desk < 2 {
            self.mark_win_damage(i);
            self.windows[i].desk = target_desk;
            self.mark_dock_damage();
            self.needs_full_compose = true;
            crate::process::invalidate_gui(i);
            crate::process::invalidate_gui(4);
            log("WIN_MOVE_DESK\n");
        }
    }
    fn maximized_bounds(&self) -> (i32, i32, i32, i32) {
        let top = self.sc(BAR_H).min(76) + 10;
        let bottom = self.dock_rect().1 - 10;
        (12, top, self.w - 24, (bottom - top).max(TITLE_H))
    }
    fn toggle_max(&mut self, i: usize) {
        if i >= 11 {
            return;
        }
        self.mark_win_damage(i);
        let bounds = self.maximized_bounds();
        let w = &mut self.windows[i];
        if w.maximized {
            let (sx, sy, sw, sh) = w.saved;
            w.x = sx;
            w.y = sy;
            w.w = sw;
            w.h = sh;
            w.maximized = false;
            log("WINDOW_RESTORED\n");
        } else {
            w.saved = (w.x, w.y, w.w, w.h);
            (w.x, w.y, w.w, w.h) = bounds;
            w.maximized = true;
            log("WINDOW_MAXIMIZED\n");
        }
        self.mark_win_damage(i);
        self.needs_full_compose = true;
        self.paint_blocked[i] = false;
        crate::process::invalidate_gui(i);
    }
    pub fn move_to(&mut self, i: usize, x: i32, y: i32) {
        self.anim = 0;
        if i < 11 {
            if self.windows[i].maximized {
                return;
            }
            self.mark_win_damage(i);
            let min_y = self.sc(BAR_H).min(76) + 2;
            let max_y = (self.dock_rect().1 - TITLE_H - 12).max(min_y);
            let w = &mut self.windows[i];
            w.x = x.clamp(0, (self.w - w.w).max(0));
            w.y = y.clamp(min_y, max_y);
            self.mark_win_damage(i);
            self.needs_full_compose = true;
        }
    }
    fn snap_app(&mut self, i: usize, n: u8) {
        if i < 11 {
            self.mark_win_damage(i);
            let bar = self.sc(BAR_H).min(76);
            let bottom = self.dock_rect().1;
            let half_w = ((self.w - 30) / 2).max(420).min(self.w - 20);
            let full_w = self.default_win_w().min(self.w - 20);
            let win_h = self.win_h().min((bottom - bar - 20).max(TITLE_H));
            let center_y = bar + (bottom - bar - win_h) / 2;
            let w = &mut self.windows[i];
            w.maximized = false;
            w.h = win_h;
            w.w = if n == 0 { full_w } else { half_w };
            w.x = match n {
                1 => 10,
                2 => self.w - half_w - 10,
                _ => (self.w - full_w) / 2,
            };
            w.y = center_y;
            self.mark_win_damage(i);
            self.needs_full_compose = true;
            crate::process::invalidate_gui(i);
            self.did_snap = true;
            self.maybe_log_resize_snap();
        }
    }
    fn snap(&mut self, n: u8) {
        let i = self.top();
        self.snap_app(i, n);
    }
    fn open(&mut self, i: usize) {
        self.open_in(i, 1);
    }
    fn open_default(&mut self, i: usize) {
        // Only associate PBM when both extension and contents match.
        // Malformed or unfinished images remain editable in Writer.
        let file = &self.vol.files[i];
        let image = file.name.str().rsplit_once('.')
            .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("pbm"))
            && self.vol.enabled[8]
            && crate::media::Bitmaps::parse(file.data.str()).is_some();
        self.open_in(i, if image { 8 } else { 1 });
    }
    fn open_in(&mut self, i: usize, app: usize) {
        if self.vol.files[i].trash || self.vol.files[i].name.len == 0 {
            return;
        }
        self.playing = false;
        self.frame = 0;
        if self.doc != i {
            clear_history();
            self.dirty_doc = false;
            self.writer_sel_all = false;
        }
        self.doc = i;
        self.cursor = self.vol.files[i].data.len;
        for view in [1, 8] {
            crate::process::invalidate_gui(view);
            self.mark_app_client_damage(view);
        }
        self.raise(app)
    }
    fn matches(&self) -> impl Iterator<Item = usize> + '_ {
        (0..19).filter(|&i| {
            let s = if i < 11 {
                APPS[i]
            } else {
                let f = &self.vol.files[i - 11];
                if f.trash || f.name.len == 0 {
                    return false;
                }
                let q = self.query.str();
                if !q.is_empty()
                    && f.data
                        .str()
                        .as_bytes()
                        .windows(q.len())
                        .any(|a| a.eq_ignore_ascii_case(q.as_bytes()))
                {
                    return true;
                }
                f.name.str()
            };
            let q = self.query.str();
            q.is_empty()
                || s.as_bytes()
                    .windows(q.len())
                    .any(|a| a.eq_ignore_ascii_case(q.as_bytes()))
        })
    }
    fn launch(&mut self, n: usize) {
        let found = self.matches().nth(n);
        if let Some(i) = found {
            self.close(10);
            if i < 11 {
                self.raise(i)
            } else {
                self.open_default(i - 11)
            }
        }
    }
    fn write_snapshot(
        &self,
        out: &mut crate::display_proto::GuiSnapshot,
        app_id: usize,
        event_kind: u8,
        event_a: i32,
        event_b: i32,
    ) {
        let win = self.windows[app_id];
        let win_h = self.win_height(app_id);
        let (surf_w, surf_h) = crate::process::clamp_gui_surface(win.w, (win_h - TITLE_H).max(1));
        out.magic = crate::display_proto::DISP_MAGIC;
        out.version = crate::display_proto::DISP_VERSION;
        out.app_id = app_id as u8;
        out.event_kind = event_kind;
        out.event_a = event_a;
        out.event_b = event_b;
        out.win_x = win.x;
        out.win_y = win.y;
        out.win_w = win.w;
        out.win_h = win_h;
        out.surf_w = surf_w;
        out.surf_h = surf_h;
        out.screen_w = self.w;
        out.screen_h = self.h;
        out.scale_pct = self.effective_scale() as u16;
        out.theme = self.vol.theme as u8;
        out.focused = u8::from(app_id == self.top());
        out.reduced = u8::from(self.vol.reduced);
        out.large = u8::from(self.vol.large);
        out.online = u8::from(self.vol.online);
        out.space = self.space as u8;
        out.smp_online = u8::from(crate::smp::online());
        out.store_status = match self.store.status() {
            "Local disk" => 1,
            "Save disabled" => 2,
            _ => 0,
        };
        out.packages = u8::from(self.packages);
        out.playing = u8::from(self.playing);
        out.sel = self.sel as u8;
        out.doc = self.doc as u8;
        out.dirty_doc = u8::from(self.dirty_doc);
        out.trash = u8::from(self.trash);
        out.mode = self.mode;
        out.choice = self.choice as u8;
        out.ui_scale = self.vol.ui_scale;
        out.mode_count = self.mode_count as u8;
        out.notice_count = if app_id == 7 { self.notice.len() as u8 } else { 0 };
        out.cursor = self.cursor as u16;
        out.pref_w = self.vol.pref_w;
        out.pref_h = self.vol.pref_h;
        out.ram_kib = (self.ram * 4) as u32;
        out.set_scroll = self.set_scroll;
        out.calc_size = crate::process::BINARIES[0].len() as u32;
        out.words_size = crate::process::BINARIES[1].len() as u32;
        out.ticks = ticks();
        out.frames = self.frames;
        out.packets = self.packets;
        out.frame = self.frame;

        out.net_attached = u8::from(crate::net::attached());
        out.net_dhcp_ok = u8::from(crate::net::dhcp_ok());
        out.net_prefix = crate::net::prefix_len();
        out.net_status_code = match crate::net::status() {
            "Virtio-Net Online" => 3,
            "DHCP Configured" => 2,
            "Virtio-Net Attached" => 1,
            _ => 0,
        };
        out.net_mac = crate::net::mac();
        out.net_ip = crate::net::ip().unwrap_or([0; 4]);
        out.net_gw = crate::net::gateway().unwrap_or([0; 4]);
        out.net_dns = crate::net::dns().unwrap_or([0; 4]);
        out.net_tx = crate::net::tx_packets();
        out.net_rx = crate::net::rx_packets();

        for idx in 0..2 {
            let (r, c, f) = crate::process::health(idx);
            out.proc_runs[idx] = r;
            out.proc_crashes[idx] = c;
            out.proc_fault[idx] = f;
        }
        for idx in 0..11 {
            let (r, c, f) = crate::process::gui_health(idx);
            out.gui_runs[idx] = r;
            out.gui_crashes[idx] = c;
            out.gui_fault[idx] = f;
            out.windows_desk[idx] = self.windows[idx].desk as u8;
            out.enabled[idx] = u8::from(self.vol.enabled[idx]);
        }
        for idx in 0..2 {
            out.installed[idx] = u8::from(self.vol.installed[idx]);
        }
        out.modes = self.modes;

        out.name = [0; 24];
        let nl = if app_id == 0 { self.name.len.min(24) } else { 0 };
        out.name_len = nl as u8;
        out.name[..nl].copy_from_slice(&self.name.str().as_bytes()[..nl]);
        out.query = [0; 24];
        let ql = if app_id == 10 { self.query.len.min(24) } else { 0 };
        out.query_len = ql as u8;
        out.query[..ql].copy_from_slice(&self.query.str().as_bytes()[..ql]);
        out.cmd = [0; 64];
        let cl = if app_id == 2 { self.cmd.len.min(64) } else { 0 };
        out.cmd_len = cl as u8;
        out.cmd[..cl].copy_from_slice(&self.cmd.str().as_bytes()[..cl]);
        out.output = [0; 512];
        let ol = if app_id == 2 { self.output.len.min(512) } else { 0 };
        out.output_len = ol as u16;
        out.output[..ol].copy_from_slice(&self.output.str().as_bytes()[..ol]);

        for k in 0..6 {
            out.notices[k] = [0; 64];
            let s = if app_id == 7 { self.notice.entry(k) } else { "" };
            let sl = s.len().min(64);
            out.notices[k][..sl].copy_from_slice(&s.as_bytes()[..sl]);
            out.notice_lens[k] = sl as u8;
        }

        let mut pack_scratch = [0u8; 2048];
        for (idx, f) in self.vol.files.iter().enumerate() {
            let dst = &mut out.files[idx];
            // The shared snapshot buffer is reused across synchronous calls.
            // Clear all fields, including lengths, when this view needs no file.
            let visible = match app_id {
                0 => true,
                1 | 8 => idx == self.doc && !f.trash,
                10 => !f.trash,
                _ => false,
            };
            if !visible {
                *dst = crate::display_proto::SnapFile::empty();
                continue;
            }
            dst.name = [0; 24];
            dst.data = [0; 2048];
            let fnl = f.name.len.min(24);
            dst.name[..fnl].copy_from_slice(&f.name.str().as_bytes()[..fnl]);
            dst.name_len = fnl as u8;
            let fdl = f.data.len.min(2048);
            dst.data[..fdl].copy_from_slice(&f.data.str().as_bytes()[..fdl]);
            dst.data_len = fdl as u16;
            dst.flags = (f.trash as u8) | ((f.locked as u8) << 1) | ((f.compressed as u8) << 2);
            dst.packed_len = if f.compressed {
                crate::codec::pack(&f.data.str().as_bytes()[..fdl], &mut pack_scratch) as u16
            } else {
                fdl as u16
            };
        }
        out.writer_sel_all = u8::from(self.writer_sel_all);
        out.last_damage_pct = self.last_damage_pct;
        out.dnd_kind = self.dnd_pending.0;
        out.dnd_src = self.dnd_pending.1;
        out.dnd_len = self.dnd_pending.2;
        out.dnd_data = self.dnd_pending.3;
    }
    fn dispatch_gui(&mut self, app_id: usize, event_kind: u8, event_a: i32, event_b: i32) {
        if app_id >= 11 {
            return;
        }
        self.paint_blocked[app_id] = false;
        let outcome = unsafe {
            let snap = &mut *(&raw mut KERNEL_SNAP);
            self.write_snapshot(snap, app_id, event_kind, event_a, event_b);
            crate::process::run_gui(app_id, snap)
        };
        match outcome {
            Ok(res) => {
                if res.clipboard_updated {
                    self.clipboard_had_set = true;
                    log("CLIPBOARD_SET\n");
                }
                if res.clipboard_requested && self.clipboard_had_set {
                    log("CLIPBOARD_OK\n");
                }
                for k in 0..res.damage_count {
                    let (dx, dy, dw, dh) = res.damages[k];
                    let win = self.windows[app_id];
                    if win.desk == self.space {
                        self.damage.add(
                            win.x + dx as i32,
                            win.y + TITLE_H + dy as i32,
                            dw as i32,
                            dh as i32,
                        );
                    }
                }
                for k in 0..res.intent_count {
                    if matches!(res.intents[k].kind, crate::display_proto::INTENT_WRITER_PASTE
                        | crate::display_proto::INTENT_FILE_PASTE) && !res.clipboard_requested
                    {
                        continue;
                    }
                    // Never clear a document on a failed, stale or partial copy.
                    if res.intents[k].kind == crate::display_proto::INTENT_WRITER_CUT
                        && (!res.clipboard_updated
                            || crate::process::clipboard_get().0
                                != self.vol.files[self.doc].data.str().as_bytes())
                    {
                        continue;
                    }
                    self.apply_intent(app_id, &res.intents[k]);
                }
            }
            Err(fault) => {
                self.notice.set(
                    fmt(format_args!(
                        "{} stopped ({}). Other windows unaffected.",
                        APPS[app_id],
                        crate::process::fault_label(fault)
                    ))
                    .str(),
                );
                self.raise(7);
                crate::process::invalidate_gui(7);
                if event_kind == crate::display_proto::EVENT_PAINT {
                    self.paint_blocked[app_id] = true;
                    self.redraw_pending = true;
                }
            }
        }
    }
    fn apply_intent(&mut self, app_id: usize, intent: &crate::process::GuiIntent) {
        use crate::display_proto::*;
        if !accepts_intent(app_id, intent.kind) {
            log("GUI_INTENT_DENIED\n");
            return;
        }
        match intent.kind {
            INTENT_WRITER_EDIT => {
                if self.vol.files[self.doc].locked {
                    self.notice.set("Read only. Press P in Files to unlock.");
                    self.raise(7);
                    crate::process::invalidate_gui(7);
                    return;
                }
                let op = intent.a as u8;
                let cur = (intent.b as usize).min(self.vol.files[self.doc].data.len);
                let ch = intent.data[0];
                if op == 1 && cur == 0 {
                    return;
                }
                if op > 2 {
                    return;
                }
                let prev_cursor = self.cursor;
                let prev_data = self.vol.files[self.doc].data;
                match crate::process::run_writer(prev_data.str(), cur, op, ch) {
                    Ok((nc, updated)) => {
                        push_undo(prev_cursor, &prev_data);
                        clear_redo();
                        self.cursor = nc;
                        self.vol.files[self.doc].data = updated;
                        self.dirty_doc = true;
                        self.writer_sel_all = false;
                        if op == 0 {
                            log("EDIT\n");
                        }
                        crate::process::invalidate_gui(1);
                        self.mark_app_client_damage(1);
                    }
                    Err(code) => {
                        self.notice.set(
                            fmt(format_args!(
                                "Writer stopped ({}). Document unchanged.",
                                crate::process::fault_label(code)
                            ))
                            .str(),
                        );
                        self.raise(7);
                        crate::process::invalidate_gui(7);
                    }
                }
            }
            INTENT_WRITER_SELECT_ALL => {
                self.writer_sel_all = intent.a != 0;
                crate::process::invalidate_gui(1);
                self.mark_app_client_damage(1);
            }
            INTENT_WRITER_CUT => {
                if self.vol.files[self.doc].locked {
                    self.notice.set("Read only. Press P in Files to unlock.");
                    self.raise(7);
                    crate::process::invalidate_gui(7);
                    return;
                }
                let prev_cursor = self.cursor;
                let prev_data = self.vol.files[self.doc].data;
                if prev_data.len > 0 {
                    push_undo(prev_cursor, &prev_data);
                    clear_redo();
                    self.vol.files[self.doc].data.len = 0;
                    self.cursor = 0;
                    self.dirty_doc = true;
                    self.writer_sel_all = false;
                    log("EDIT\n");
                    crate::process::invalidate_gui(1);
                    self.mark_app_client_damage(1);
                }
            }
            INTENT_WRITER_PASTE => {
                if self.vol.files[self.doc].locked {
                    self.notice.set("Read only. Press P in Files to unlock.");
                    self.raise(7);
                    crate::process::invalidate_gui(7);
                    return;
                }
                let (clip, _) = crate::process::clipboard_get();
                if clip.is_empty() {
                    return;
                }
                let used = if self.writer_sel_all { 0 } else { self.vol.files[self.doc].data.len };
                if clip.len() > 2048 - used || !clip.iter().all(|&b| b.is_ascii_graphic() || b == 32 || b == 10) {
                    self.notice.set("Paste needs printable text that fits in 2048 bytes.");
                    self.raise(7);
                    crate::process::invalidate_gui(7);
                    return;
                }
                let prev_cursor = self.cursor;
                let prev_data = self.vol.files[self.doc].data;
                push_undo(prev_cursor, &prev_data);
                clear_redo();
                if self.writer_sel_all {
                    self.vol.files[self.doc].data.len = 0;
                    self.cursor = 0;
                    self.writer_sel_all = false;
                }
                let mut cur = self.cursor.min(self.vol.files[self.doc].data.len);
                for &b in clip {
                    if self.vol.files[self.doc].data.len >= 2048 {
                        break;
                    }
                    if b.is_ascii_graphic() || b == 32 || b == 10 {
                        self.vol.files[self.doc].data.insert(cur, b);
                        cur += 1;
                    }
                }
                self.cursor = cur;
                self.dirty_doc = true;
                log("EDIT\n");
                crate::process::invalidate_gui(1);
                self.mark_app_client_damage(1);
            }
            INTENT_WRITER_UNDO => {
                if self.vol.files[self.doc].locked {
                    self.notice.set("Read only. Press P in Files to unlock.");
                    self.raise(7);
                    crate::process::invalidate_gui(7);
                    return;
                }
                let f = &mut self.vol.files[self.doc];
                if let Some((uc, udata)) = pop_undo() {
                    push_redo(self.cursor, &f.data);
                    self.cursor = uc.min(udata.len);
                    f.data = udata;
                    self.dirty_doc = true;
                    self.writer_sel_all = false;
                    log("UNDO\n");
                    crate::process::invalidate_gui(1);
                    self.mark_app_client_damage(1);
                }
            }
            INTENT_WRITER_REDO => {
                if self.vol.files[self.doc].locked {
                    self.notice.set("Read only. Press P in Files to unlock.");
                    self.raise(7);
                    crate::process::invalidate_gui(7);
                    return;
                }
                let f = &mut self.vol.files[self.doc];
                if let Some((rc, rdata)) = pop_redo() {
                    push_undo(self.cursor, &f.data);
                    self.cursor = rc.min(rdata.len);
                    f.data = rdata;
                    self.dirty_doc = true;
                    self.writer_sel_all = false;
                    log("REDO\n");
                    crate::process::invalidate_gui(1);
                    self.mark_app_client_damage(1);
                }
            }
            INTENT_WRITER_SAVE => {
                log("SAVE_KEY\n");
                self.save();
                if self.store.status() != "Local disk" {
                    self.notice.set("No disk save. Changes are in memory only.");
                    if self.windows[7].desk == self.space && self.top() != 7 {
                        self.needs_full_compose = true;
                    }
                    crate::process::invalidate_gui(7);
                    self.mark_app_client_damage(7);
                } else if !self.dirty_doc {
                    self.notice.set(
                        fmt(format_args!(
                            "Saved {} ({} B)",
                            self.vol.files[self.doc].name.str(),
                            self.vol.files[self.doc].data.len
                        ))
                        .str(),
                    );
                    if self.windows[7].desk == self.space && self.top() != 7 {
                        self.needs_full_compose = true;
                    }
                    crate::process::invalidate_gui(7);
                    self.mark_app_client_damage(7);
                }
                crate::process::invalidate_gui(1);
                self.mark_app_client_damage(1);
            }
            INTENT_WRITER_SET_CURSOR => {
                self.cursor = (intent.a as usize).min(self.vol.files[self.doc].data.len);
                self.writer_sel_all = false;
                crate::process::invalidate_gui(1);
                self.mark_app_client_damage(1);
            }
            INTENT_FILE_KEY => {
                self.apply_file_key(intent.a as u8);
                crate::process::invalidate_all_gui();
                self.mark_app_client_damage(0);
                self.mark_app_client_damage(1);
                self.mark_app_client_damage(10);
            }
            INTENT_FILE_SELECT => {
                self.apply_file_select(intent.a as usize);
                crate::process::invalidate_gui(0);
                self.mark_app_client_damage(0);
            }
            INTENT_FILE_NAME_EDIT => {
                let dlen = (intent.data_len as usize).min(24);
                self.apply_file_name_edit(intent.a as u8, &intent.data[..dlen]);
                crate::process::invalidate_gui(0);
                self.mark_app_client_damage(0);
            }
            INTENT_FILE_PASTE => {
                let (clip, _) = crate::process::clipboard_get();
                if let Ok(clip_str) = core::str::from_utf8(clip) {
                    if let Some(src_idx) = self.vol.find(clip_str).filter(|&i| !self.vol.files[i].trash) {
                        let data = self.vol.files[src_idx].data;
                        let mut cp_name = Text::<24>::empty();
                        cp_name.set(clip_str);
                        let _ = write!(cp_name, "_cp");
                        if !self.vol.valid(cp_name.str()) {
                            for n in 1..=9 {
                                cp_name.set(fmt(format_args!("Copy{}.txt", n)).str());
                                if self.vol.valid(cp_name.str()) {
                                    break;
                                }
                            }
                        }
                        if let Some(new_idx) = self.vol.add(cp_name.str(), data.str()) {
                            self.sel = new_idx;
                            log("FILE\n");
                        }
                    } else if !clip_str.is_empty() {
                        for n in 1..=9 {
                            let cname = fmt(format_args!("Clip{}.txt", n));
                            if self.vol.valid(cname.str()) {
                                let preview = &clip_str[..clip_str.len().min(2048)];
                                if let Some(new_idx) = self.vol.add(cname.str(), preview) {
                                    self.sel = new_idx;
                                    log("FILE\n");
                                }
                                break;
                            }
                        }
                    }
                }
                crate::process::invalidate_all_gui();
                self.mark_app_client_damage(0);
            }
            INTENT_TERMINAL_EXEC => {
                let dlen = (intent.data_len as usize).min(64);
                if let Ok(s) = core::str::from_utf8(&intent.data[..dlen]) {
                    self.cmd.set(s);
                }
                self.shell();
                crate::process::invalidate_all_gui();
                self.mark_app_client_damage(2);
            }
            INTENT_TERMINAL_CMD_EDIT => {
                let dlen = (intent.data_len as usize).min(64);
                if let Ok(s) = core::str::from_utf8(&intent.data[..dlen]) {
                    if s.bytes().all(|b| (32..127).contains(&b)) {
                        self.cmd.set(s);
                        crate::process::invalidate_gui(2);
                        self.mark_app_client_damage(2);
                    }
                }
            }
            INTENT_SETTINGS_ACTION => match intent.a {
                1 if intent.b <= 2 => {
                    self.vol.theme = intent.b as usize;
                    log("THEME\n");
                    crate::process::invalidate_all_gui();
                    self.damage.mark_full();
                    self.needs_full_compose = true;
                }
                2 => {
                    self.vol.reduced = !self.vol.reduced;
                    self.anim = 0;
                    crate::process::invalidate_all_gui();
                    self.mark_app_client_damage(3);
                }
                3 => {
                    self.vol.large = !self.vol.large;
                    crate::process::invalidate_all_gui();
                    self.mark_app_client_damage(3);
                }
                4 => {
                    self.set_scroll = (intent.b as i32).clamp(0, self.settings_scroll_max());
                    crate::process::invalidate_gui(3);
                    self.mark_app_client_damage(3);
                }
                5 if intent.b <= 4 => {
                    self.vol.ui_scale = intent.b as u8;
                    self.apply_scale();
                    self.set_scroll = self.set_scroll.min(self.settings_scroll_max());
                    log("SCALE\n");
                    crate::process::invalidate_all_gui();
                    self.damage.mark_full();
                    self.needs_full_compose = true;
                }
                6 => {
                    let col = intent.b as usize;
                    let n = self.mode_count.min(4) + 1;
                    if col < n {
                        let (mw, mh) = if col == 0 {
                            (0, 0)
                        } else {
                            self.modes[col - 1]
                        };
                        if self.store.save_display(mw, mh) {
                            self.vol.pref_w = mw;
                            self.vol.pref_h = mh;
                            log("RES\n");
                            crate::process::invalidate_gui(3);
                            self.mark_app_client_damage(3);
                        } else {
                            self.notice
                                .set("Resolution was not saved. Check storage in Files.");
                            self.raise(7);
                            crate::process::invalidate_gui(7);
                        }
                    }
                }
                _ => {}
            },
            INTENT_TASK_ACTION => {
                let target = intent.a as usize;
                if target < 10 {
                    if intent.b != 0 {
                        self.close(target);
                    } else {
                        self.raise(target);
                    }
                    crate::process::invalidate_gui(4);
                    self.mark_app_client_damage(4);
                }
            }
            INTENT_SOFTWARE_ACTION => match intent.a {
                1 => {
                    self.packages = !self.packages;
                    crate::process::invalidate_gui(5);
                    self.mark_app_client_damage(5);
                }
                2 if self.packages && (intent.b as usize) < 2 => {
                    self.package(intent.b as usize);
                    crate::process::invalidate_gui(5);
                    crate::process::invalidate_gui(6);
                    crate::process::invalidate_gui(7);
                    self.mark_app_client_damage(5);
                }
                3 if !self.packages => {
                    let row = intent.b as usize;
                    if row < 10 && row != 5 && row != 7 {
                        self.vol.enabled[row] = !self.vol.enabled[row];
                        if !self.vol.enabled[row] {
                            self.close(row);
                        }
                        crate::process::invalidate_gui(5);
                        crate::process::invalidate_gui(4);
                        self.mark_app_client_damage(5);
                    }
                }
                _ => {}
            },
            INTENT_MONITOR_REFRESH => {
                crate::process::invalidate_gui(6);
                self.mark_app_client_damage(6);
            }
            INTENT_ALERT_ACTION => match intent.a {
                1 => {
                    self.notice.clear();
                    crate::process::invalidate_gui(7);
                    self.mark_app_client_damage(7);
                }
                2 => {
                    self.notice.remove(intent.b as usize);
                    crate::process::invalidate_gui(7);
                    self.mark_app_client_damage(7);
                }
                _ => {}
            },
            INTENT_PLAYER_ACTION => {
                if let Some(m) = self.media() {
                    match intent.a {
                        1 if m.frames() > 1 => {
                            self.playing = !self.playing;
                            log("PLAYBACK\n");
                            crate::process::invalidate_gui(8);
                            self.mark_app_client_damage(8);
                        }
                        2 => {
                            self.frame = (intent.b as u64) % m.frames();
                            crate::process::invalidate_gui(8);
                            self.mark_app_client_damage(8);
                        }
                        _ => {}
                    }
                }
            }
            INTENT_NETWORK_ACTION => match intent.a {
                1 => {
                    self.vol.online = !self.vol.online;
                    crate::process::invalidate_all_gui();
                    self.mark_app_client_damage(9);
                }
                2 if self.vol.online => {
                    crate::net::submit();
                    crate::process::invalidate_gui(9);
                    self.mark_app_client_damage(9);
                }
                _ => {}
            },
            INTENT_SEARCH_ACTION => match intent.a {
                1 => {
                    let dlen = (intent.data_len as usize).min(24);
                    if let Ok(s) = core::str::from_utf8(&intent.data[..dlen]) {
                        if s.bytes().all(|b| (32..127).contains(&b)) {
                            self.query.set(s);
                        }
                    }
                    self.choice = intent.b as usize;
                    crate::process::invalidate_gui(10);
                    self.mark_app_client_damage(10);
                }
                2 => {
                    self.launch(intent.b as usize);
                    crate::process::invalidate_gui(10);
                }
                3 => {
                    self.choice = (intent.b as usize).min(18);
                    crate::process::invalidate_gui(10);
                    self.mark_app_client_damage(10);
                }
                _ => {}
            },
            INTENT_DND_OPEN_FILE => {
                let dlen = (intent.data_len as usize).min(24);
                if let Ok(name) = core::str::from_utf8(&intent.data[..dlen]) {
                    if let Some(idx) = self.vol.find(name).filter(|&i| !self.vol.files[i].trash) {
                        if app_id == 1 {
                            self.open(idx);
                            log("DND_OK\n");
                        } else if app_id == 8 {
                            self.open_in(idx, 8);
                            log("DND_OK\n");
                        } else if app_id == 2 {
                            self.raise(2);
                            log("DND_OK\n");
                        }
                    }
                }
            }
            INTENT_OPEN_APP => {
                let target = intent.a as usize;
                if target < 11 {
                    self.raise(target);
                }
            }
            INTENT_DESK_CLOSE_SELF => {
                self.close(app_id);
            }
            _ => {}
        }
    }
    fn ensure_valid_doc(&mut self) {
        if self.vol.files[self.doc].name.len == 0 || self.vol.files[self.doc].trash {
            // Switching documents implicitly must not carry edits into the
            // replacement file, even when the deleted slot is reused.
            clear_history();
            self.dirty_doc = false;
            self.playing = false;
            self.frame = 0;
            if let Some(j) = self
                .vol
                .files
                .iter()
                .position(|f| f.name.len > 0 && !f.trash)
            {
                self.doc = j;
                self.cursor = 0
            } else {
                self.close(1)
            }
            crate::process::invalidate_gui(1);
            crate::process::invalidate_gui(8);
        }
    }
    fn package(&mut self, i: usize) {
        let install = !self.vol.installed[i];
        if crate::process::set(i, install) {
            self.vol.installed[i] = install;
            self.notice.set(
                fmt(format_args!(
                    "{} {}",
                    crate::process::NAMES[i],
                    if install { "installed" } else { "removed" }
                ))
                .str(),
            );
        } else {
            self.notice.set("Could not load executable.")
        }
    }
    fn shell(&mut self) {
        let (op, arg) = self
            .cmd
            .str()
            .split_once(' ')
            .unwrap_or((self.cmd.str(), ""));
        let o = &mut self.output;
        o.len = 0;
        match op{
        "calc"=>{
            let r = crate::process::run(0,arg);
            if r.str().starts_with("Stopped:") { self.notice.set(r.str()); }
            o.set(r.str());
        },
        "wc"=>if let Some(i)=self.vol.find(arg).filter(|&i|!self.vol.files[i].trash){
            let r = crate::process::run(1,self.vol.files[i].data.str());
            if r.str().starts_with("Stopped:") { self.notice.set(r.str()); }
            o.set(r.str());
        }else{o.set("File unavailable")},
        "help"=>o.set("calc EXPR    wc NAME\nls    cat NAME    touch NAME    edit NAME\ncp SRC DST    mv SRC DST    trash NAME    restore NAME\nfind TEXT    stat NAME    echo TEXT    uptime    mem    ps    clear"),
        "cp"|"mv"|"trash"|"restore"=>{
            let result=self.vol.file_command(op,arg);
            o.set(result);
            if op=="trash" && result=="Moved to Trash" && self.vol.files[self.doc].trash {
                self.close(1);
                self.playing=false;
            }
        },
        "stat"=>if let Some(i)=self.vol.find(arg){
            let f=&self.vol.files[i];
            let _=write!(o,"{} bytes   {}   {}   {}", f.data.len,
                if f.locked {"read only"} else {"writable"},
                if f.compressed {"packed"} else {"plain"},
                if f.trash {"Trash"} else {"Files"});
        }else{o.set("File unavailable")},
        "find"=> {
            for f in &self.vol.files {
                if f.name.len>0 && !f.trash && (f.name.str().contains(arg) || f.data.str().contains(arg)) {
                    let _=writeln!(o,"{}",f.name.str());
                }
            }
            if o.len==0 {o.set("No matches")}
        },
        "ls"=>for f in &self.vol.files{if !f.trash && f.name.len>0{let _=writeln!(o,"{}",f.name.str());}},
        "echo"=>o.set(arg),
        "mem"=>{let _=write!(o,"{} KiB conventional at handoff",self.ram*4);},
        "uptime"=>{let _=write!(o,"{} ticks at 100 Hz",ticks());},
        "ps"=>for (i,w) in self.windows.iter().enumerate(){if w.desk<2{let _=writeln!(o,"{}  desk {}",APPS[i],w.desk+1);}},
        "touch"=>if self.vol.add(arg,"").is_none(){o.set("Invalid name, duplicate, or full.")},
        "cat"|"edit"=>if let Some(i)=self.vol.find(arg).filter(|&i|!self.vol.files[i].trash){
            if op=="cat"{o.set(self.vol.files[i].data.str())}else{self.open(i)}
        }else{o.set("File unavailable")},
        "clear"|""=>{},_=>o.set("Unknown command. Try help.")
    }

        self.cmd.len = 0;
        log("SHELL\n")
    }
    pub fn key(&mut self, c: u8) {
        match c {
            11 => {
                self.panel(2);
                return;
            }
            15 => {
                self.panel(3);
                return;
            }
            7 => {
                self.panel(1);
                return;
            }
            _ => {}
        }
        if self.panel != 0 {
            if (49..=57).contains(&c) {
                self.action((c - 49) as usize);
                return;
            }
            self.dismiss_panel();
            if c < 128 {
                return;
            }
        }

        let i = self.top();
        match c {
            128..=137 => self.raise((c - 128) as usize),
            138 => {
                self.space ^= 1;
                self.damage.mark_full();
                self.needs_full_compose = true;
                log("DESK\n")
            }
            139 => {
                self.choice = 0;
                self.query.len = 0;
                self.raise(10)
            }
            9 | 145 => {
                if let Some(n) = self
                    .order
                    .into_iter()
                    .find(|&n| self.windows[n].desk == self.space)
                {
                    if c == 145 {
                        log("ALT_TAB\n");
                    }
                    self.raise(n);
                }
            }
            12 => self.snap(1),
            18 => self.snap(2),
            21 => self.snap(0),
            27 if i != 0 || self.mode == 0 => self.close(i),
            _ if i < 11 => self.dispatch_gui(i, crate::display_proto::EVENT_KEY, c as i32, 0),
            _ => {}
        }
        self.ensure_valid_doc();
    }
    pub fn click(&mut self, x: i32, y: i32) {
        log("CLICK\n");
        self.drag_op = DragOp::None;
        if y < self.sc(BAR_H).min(76) {
            self.header_click(x);
            return;
        }
        if self.panel != 0 {
            self.panel_click(x, y);
            return;
        }
        let (dx, dy, dw, dh) = self.dock_rect();
        let (d_step, d_pad, _, _) = self.dock_metrics();
        if y >= dy && y < dy + dh && x >= dx + d_pad && x < dx + dw - d_pad {
            let i = ((x - (dx + d_pad)) / d_step) as usize;
            if i < 11 {
                self.key(if i == 10 { 139 } else { 128 + i as u8 });
                return;
            }
        }
        for i in self.order.into_iter().rev() {
            let w = self.windows[i];
            let wh = self.win_height(i);
            let (a, b) = (x - w.x, y - w.y);
            if w.desk != self.space || a < 0 || a >= w.w || !(0..wh).contains(&b) {
                continue;
            }
            self.raise(i);
            let cur_w = self.windows[i];
            let cur_wh = self.win_height(i);
            if !cur_w.maximized {
                if let Some(edge) = compositor::hit_resize_edge(a, b, cur_w.w, cur_wh, TITLE_H) {
                    self.drag_op = DragOp::Resize {
                        app: i,
                        edge,
                        start_x: x,
                        start_y: y,
                        orig: (cur_w.x, cur_w.y, cur_w.w, cur_wh),
                        changed: false,
                    };
                    break;
                }
            }
            if b < TITLE_H {
                let desk_tag = if cur_w.desk == 0 { "Desk 01" } else { "Desk 02" };
                let tag_w = Canvas::text_width_scaled(desk_tag, 0, self.effective_scale()) + 16;
                if (12..34).contains(&a) {
                    self.close(i)
                } else if (34..56).contains(&a) {
                    self.minimize(i)
                } else if (56..78).contains(&a) {
                    self.toggle_max(i)
                } else if a >= cur_w.w - tag_w - 16 && a < cur_w.w - 8 {
                    self.move_window_to_desk(i, cur_w.desk ^ 1);
                } else if !self.windows[i].maximized {
                    self.drag_op = DragOp::Move {
                        app: i,
                        off_x: a,
                        off_y: b,
                        preview: SnapPreview::None,
                    };
                }
            } else if i == 0 && self.mode == 0 && !self.trash {
                // Check if click starts on a visible Files row (supports both click and DnD).
                let sc = self.effective_scale() as i32;
                let s = |v: i32| (v * sc + 50) / 100;
                let foot_top = cur_wh - s(54);
                let insp_w = (cur_w.w * 34 / 100).clamp(s(216).min(cur_w.w / 2), s(360).min(cur_w.w / 2));
                let list_right = cur_w.w - insp_w - 28;
                let list_y0 = s(56) + s(31) + s(13);
                let row_step = s(36);
                if b >= list_y0 && b < foot_top - 10 && a > 16 && a < list_right {
                    let row = ((b - list_y0) / row_step) as usize;
                    if let Some((j, _)) = self
                        .vol
                        .files
                        .iter()
                        .enumerate()
                        .filter(|(_, f)| f.name.len > 0 && !f.trash)
                        .nth(row)
                    {
                        let was_selected = self.sel == j;
                        if !was_selected {
                            self.apply_file_select(j);
                            crate::process::invalidate_gui(0);
                            self.mark_app_client_damage(0);
                        }
                        self.drag_op = DragOp::DndPending {
                            src_app: 0,
                            file_idx: j,
                            start_x: x,
                            start_y: y,
                            was_selected,
                        };
                        break;
                    }
                }
                self.dispatch_gui(i, crate::display_proto::EVENT_CLICK, a, b);
            } else {
                self.dispatch_gui(i, crate::display_proto::EVENT_CLICK, a, b);
            }
            break;
        }
        self.ensure_valid_doc();
    }
    pub fn pointer_move(&mut self, mx: i32, my: i32) -> bool {
        let bar_h = self.sc(BAR_H).min(76);
        let dock_top = self.dock_rect().1;
        match self.drag_op {
            DragOp::None => false,
            DragOp::Move {
                app,
                off_x,
                off_y,
                preview: old_prev,
            } => {
                if let Some((px, py, pw, ph)) =
                    compositor::snap_preview_rect(old_prev, self.w, bar_h, dock_top)
                {
                    self.damage.add(px - 4, py - 4, pw + 8, ph + 8);
                }
                self.move_to(app, mx - off_x, my - off_y);
                let new_prev = compositor::snap_zone_at(mx, my, self.w, bar_h);
                if let Some((px, py, pw, ph)) =
                    compositor::snap_preview_rect(new_prev, self.w, bar_h, dock_top)
                {
                    self.damage.add(px - 4, py - 4, pw + 8, ph + 8);
                }
                self.drag_op = DragOp::Move {
                    app,
                    off_x,
                    off_y,
                    preview: new_prev,
                };
                self.needs_full_compose = true;
                true
            }
            DragOp::Resize {
                app,
                edge,
                start_x,
                start_y,
                orig,
                changed,
            } => {
                let min_y = bar_h + 2;
                let max_bottom = (dock_top - 4).max(min_y + compositor::MIN_WIN_H);
                let (nx, ny, nw, nh) = compositor::apply_resize(
                    orig,
                    edge,
                    mx - start_x,
                    my - start_y,
                    min_y,
                    max_bottom,
                    self.w,
                );
                let w = self.windows[app];
                let wh = self.win_height(app);
                if (nx, ny, nw, nh) != (w.x, w.y, w.w, wh) {
                    self.mark_win_damage(app);
                    let win = &mut self.windows[app];
                    win.x = nx;
                    win.y = ny;
                    win.w = nw;
                    win.h = nh;
                    win.maximized = false;
                    self.mark_win_damage(app);
                    self.needs_full_compose = true;
                    crate::process::invalidate_gui(app);
                    self.dispatch_gui(app, crate::display_proto::EVENT_WIN_GEOM, nw, nh);
                    self.drag_op = DragOp::Resize {
                        app,
                        edge,
                        start_x,
                        start_y,
                        orig,
                        changed: true,
                    };
                    return true;
                }
                let _ = changed;
                false
            }
            DragOp::DndPending {
                src_app,
                file_idx,
                start_x,
                start_y,
                ..
            } => {
                if (mx - start_x).abs() + (my - start_y).abs() >= 6 {
                    let f = &self.vol.files[file_idx];
                    let mut name = [0u8; 24];
                    let name_len = f.name.len.min(24);
                    name[..name_len].copy_from_slice(&f.name.str().as_bytes()[..name_len]);
                    self.damage.add(mx - 12, my - 12, 180, 44);
                    self.needs_full_compose = true;
                    self.drag_op = DragOp::DndActive {
                        src_app,
                        file_idx,
                        cur_x: mx,
                        cur_y: my,
                        name,
                        name_len,
                    };
                    true
                } else {
                    false
                }
            }
            DragOp::DndActive {
                src_app,
                file_idx,
                cur_x,
                cur_y,
                name,
                name_len,
            } => {
                self.damage.add(cur_x - 12, cur_y - 12, 180, 44);
                self.damage.add(mx - 12, my - 12, 180, 44);
                self.needs_full_compose = true;
                self.drag_op = DragOp::DndActive {
                    src_app,
                    file_idx,
                    cur_x: mx,
                    cur_y: my,
                    name,
                    name_len,
                };
                true
            }
        }
    }
    pub fn pointer_up(&mut self, mx: i32, my: i32) -> bool {
        let op = self.drag_op;
        self.drag_op = DragOp::None;
        let bar_h = self.sc(BAR_H).min(76);
        let dock_top = self.dock_rect().1;
        match op {
            DragOp::None => false,
            DragOp::Move { app, preview, .. } => {
                if preview != SnapPreview::None {
                    if let Some((px, py, pw, ph)) =
                        compositor::snap_preview_rect(preview, self.w, bar_h, dock_top)
                    {
                        self.damage.add(px - 4, py - 4, pw + 8, ph + 8);
                    }
                    match preview {
                        SnapPreview::Left => self.snap_app(app, 1),
                        SnapPreview::Right => self.snap_app(app, 2),
                        SnapPreview::Maximize => self.toggle_max(app),
                        SnapPreview::None => {}
                    }
                    log("WIN_SNAP\n");
                    true
                } else {
                    false
                }
            }
            DragOp::Resize { app, changed, .. } => {
                if changed {
                    log("WIN_RESIZE\n");
                    self.did_resize = true;
                    self.maybe_log_resize_snap();
                    crate::process::invalidate_gui(app);
                    self.mark_win_damage(app);
                    self.needs_full_compose = true;
                    true
                } else {
                    false
                }
            }
            DragOp::DndPending {
                file_idx,
                was_selected,
                ..
            } => {
                if was_selected && self.sel == file_idx {
                    self.apply_file_key(13);
                    crate::process::invalidate_all_gui();
                    self.needs_full_compose = true;
                    return true;
                }
                false
            }
            DragOp::DndActive {
                src_app,
                file_idx,
                cur_x,
                cur_y,
                name,
                name_len,
            } => {
                self.damage.add(cur_x - 12, cur_y - 12, 180, 44);
                self.damage.add(mx - 12, my - 12, 180, 44);
                self.needs_full_compose = true;
                for dst_app in self.order.into_iter().rev() {
                    if dst_app == src_app {
                        continue;
                    }
                    let w = self.windows[dst_app];
                    let wh = self.win_height(dst_app);
                    if w.desk == self.space
                        && mx >= w.x
                        && mx < w.x + w.w
                        && my >= w.y
                        && my < w.y + wh
                    {
                        if matches!(dst_app, 1 | 2 | 8) && file_idx < 8 {
                            let mut ddata = [0u8; 96];
                            let n = name_len.min(24);
                            ddata[..n].copy_from_slice(&name[..n]);
                            self.dnd_pending = (1, src_app as u8, n as u8, ddata);
                            self.dispatch_gui(
                                dst_app,
                                crate::display_proto::EVENT_DND,
                                mx - w.x,
                                my - w.y,
                            );
                            self.dnd_pending = (0, 0, 0, [0; 96]);
                            self.ensure_valid_doc();
                        }
                        break;
                    }
                }
                true
            }
        }
    }
    pub fn hover(&mut self, x: i32, y: i32) -> bool {
        let prev = self.hovered;
        let (dx, dy, dw, dh) = self.dock_rect();
        let (d_step, d_pad, _, _) = self.dock_metrics();
        self.hovered = if y >= dy && y < dy + dh && x >= dx + d_pad && x < dx + dw - d_pad {
            let i = ((x - (dx + d_pad)) / d_step) as usize;
            if i < 11 {
                i
            } else {
                11
            }
        } else {
            11
        };
        if prev != self.hovered {
            self.mark_dock_damage();
            self.needs_full_compose = true;
            true
        } else {
            false
        }
    }
    pub fn step(&mut self) -> bool {
        let t = ticks();
        let replies = crate::net::REPLIES
            .load(core::sync::atomic::Ordering::Acquire)
            .saturating_sub(1);
        let changed = replies != self.packets;
        self.packets = replies;
        let prev = self.last;
        self.last = t;
        let update = self.playing && t / 25 != prev / 25;
        if update {
            if let Some(m) = self.media() {
                self.frame = (self.frame + t / 25 - prev / 25) % m.frames()
            } else {
                self.playing = false
            }
        }
        let top_win = self.top();
        if changed {
            crate::process::invalidate_gui(9);
            if self.windows[9].desk == self.space {
                self.mark_app_client_damage(9);
                if top_win != 9 {
                    self.needs_full_compose = true;
                }
            }
        }
        let mon_tick = t / 100 != prev / 100 && self.windows[6].desk == self.space;
        if mon_tick {
            crate::process::invalidate_gui(6);
            self.mark_app_client_damage(6);
            if top_win != 6 {
                self.needs_full_compose = true;
            }
        }
        if update && self.windows[8].desk == self.space {
            crate::process::invalidate_gui(8);
            self.mark_app_client_damage(8);
            if top_win != 8 {
                self.needs_full_compose = true;
            }
        }
        if prev < self.anim {
            self.mark_win_damage(top_win);
            self.needs_full_compose = true;
        }
        changed
            || mon_tick
            || prev < self.anim
            || (update && self.windows[8].desk == self.space)
    }
    pub fn clock(&self, g: &mut Canvas) {
        g.scale_pct = self.effective_scale();
        let (cx, cy, cw, ch) = self.clock_rect();
        g.border_rect(cx, cy, cw, ch, 9, crate::palette::CHROME, 195, 0xffffff, 34);
        let t = ticks();
        let s = fmt(format_args!("{:02}:{:02}", t / 6000 % 100, t / 100 % 60));
        let tw = Canvas::text_width_scaled(s.str(), 0, g.scale_pct);
        g.text(cx + (cw - tw) / 2, cy + (ch - (18 * g.scale_pct as i32 / 100)).max(2) / 2, s.str(), 0, WHITE);
    }
    fn paint_client(&mut self, i: usize, g: &mut Canvas, x: i32, y: i32, w: i32, win_h: i32, bg: u32) {
        let client_h = (win_h - TITLE_H).max(1);
        if let Some((surf, sw, sh)) = crate::process::cached_gui_surface(i, w, client_h) {
            g.blit_client_surface(x, y, w, win_h, surf, sw, sh, bg);
        } else if !self.paint_blocked[i] {
            let res = unsafe {
                let snap = &mut *(&raw mut KERNEL_SNAP);
                self.write_snapshot(snap, i, crate::display_proto::EVENT_PAINT, 0, 0);
                crate::process::run_gui(i, snap)
            };
            match res {
                Ok(out) => {
                    for k in 0..out.damage_count {
                        let (dx, dy, dw, dh) = out.damages[k];
                        self.damage.add(x + dx as i32, y + TITLE_H + dy as i32, dw as i32, dh as i32);
                    }
                    if let Some(slot_idx) = out.surface_slot {
                        if let Some((surf, sw, sh)) = crate::process::surface_pixels(slot_idx) {
                            g.blit_client_surface(x, y, w, win_h, surf, sw, sh, bg);
                        }
                    }
                }
                Err(fault) => {
                    self.notice.set(
                        fmt(format_args!(
                            "{} stopped ({}). Other windows unaffected.",
                            APPS[i],
                            crate::process::fault_label(fault)
                        ))
                        .str(),
                    );
                    self.paint_blocked[i] = true;
                    if i != 7 {
                        self.raise(7);
                        crate::process::invalidate_gui(7);
                        self.redraw_pending = true;
                    }
                }
            }
        }
    }
    pub fn draw_damaged(&mut self, g: &mut Canvas) {
        let top_win = self.top();
        let can_fast = !self.needs_full_compose
            && !self.damage.is_full()
            && self.panel == 0
            && matches!(self.drag_op, DragOp::None)
            && self.anim <= ticks()
            && top_win < 11
            && !self.paint_blocked[top_win];
        if can_fast {
            g.scale_pct = self.effective_scale();
            self.frames += 1;
            let win = self.windows[top_win];
            let win_h = self.win_height(top_win);
            let dark = self.vol.theme == 1 || top_win == 2;
            let bg = if dark {
                if top_win == 2 { crate::palette::TERMINAL } else { crate::palette::WINDOW }
            } else {
                0xf7f9fe
            };
            self.paint_client(top_win, g, win.x, win.y, win.w, win_h, bg);
            return;
        }
        self.needs_full_compose = false;
        self.draw(g);
    }
    pub fn flush_damage(&mut self, canvas: &Canvas, screen: &mut Screen) -> u32 {
        let (pct, was_full) = self.damage.flush_to_screen(canvas, screen);
        if pct > 0 {
            self.last_damage_pct = pct.min(100) as u8;
            if !was_full && pct < 100 {
                log("DAMAGE_PCT ");
                log_usize(pct as usize);
                log("\n");
            }
        }
        pct
    }
    pub fn draw(&mut self, g: &mut Canvas) {
        g.scale_pct = self.effective_scale();
        let t = ticks();
        self.frames += 1;
        g.wall(self.vol.theme);
        self.chrome(g);
        let top_win = self.top();
        let dark_global = self.vol.theme == 1;
        for i in self.order {
            let win = self.windows[i];
            if win.desk != self.space {
                continue;
            }
            let win_h = self.win_height(i);
            let focused = i == top_win;
            let (x, y, w) = (
                win.x,
                win.y
                    + if focused {
                        self.anim.saturating_sub(t) as i32 * 2
                    } else {
                        0
                    },
                win.w,
            );
            let dark = dark_global || i == 2;
            let accent = self.theme_accent(dark);
            let (bg, c, sub, stroke, stroke_a) = if dark {
                (
                    if i == 2 { crate::palette::TERMINAL } else { crate::palette::WINDOW },
                    crate::palette::TEXT,
                    crate::palette::SECONDARY,
                    if focused { accent } else { 0xffffff },
                    if focused { 108 } else { 32 },
                )
            } else {
                (
                    0xf7f9fe,
                    0x172038,
                    0x5b6a88,
                    if focused { 0xffffff } else { 0x99a9c9 },
                    if focused { 195 } else { 70 },
                )
            };
            g.shadow(x, y, w, win_h, 18);
            ui::card(g, x, y, w, win_h, 18, bg, 256, stroke, stroke_a);
            // Titlebar surface band
            let title_bg = if dark { crate::palette::TITLE } else { 0xeef2fb };
            g.rect(x + 1, y + 1, w - 2, TITLE_H - 1, 17, title_bg, if focused { 245 } else { 180 });
            // Square off bottom corners of titlebar tint cleanly
            g.rect(x + 1, y + TITLE_H - 16, w - 2, 16, 0, title_bg, if focused { 245 } else { 180 });
            // Window controls (Close / Minimize / Maximize-Restore)
            let dots = if focused {
                [0xff5f57, 0xfebc2e, 0x28c840]
            } else {
                [0x67728b, 0x67728b, 0x67728b]
            };
            for j in 0..3 {
                g.rect(
                    x + 18 + 21 * j,
                    y + 18,
                    12,
                    12,
                    6,
                    dots[j as usize],
                    256,
                );
            }
            let title_w = Canvas::text_width_scaled(APPS[i], 1, g.scale_pct);
            g.text(
                x + (w - title_w) / 2,
                y + (TITLE_H - self.sc(24)).max(4) / 2,
                APPS[i],
                1,
                if focused { c } else { sub },
            );
            let desk_tag = if win.desk == 0 { "Desk 01" } else { "Desk 02" };
            let tag_w = Canvas::text_width_scaled(desk_tag, 0, g.scale_pct) + 16;
            let tag_h = self.sc(24).min(TITLE_H - 12);
            ui::badge(
                g,
                x + w - tag_w - 12,
                y + (TITLE_H - tag_h) / 2,
                tag_h,
                desk_tag,
                if dark { crate::palette::CARD } else { 0xe2e8f6 },
                220,
                sub,
                sub,
                28,
            );

            // Ring-3 GUI client rendering via SurfacePool + on-demand Paint fallback.
            self.paint_client(i, g, x, y, w, win_h, bg);
            ui::divider(g, x, y + TITLE_H, w, sub, if dark { 42 } else { 52 });
        }
        if let DragOp::Move { preview, .. } = self.drag_op {
            if let Some((px, py, pw, ph)) =
                compositor::snap_preview_rect(preview, self.w, self.sc(BAR_H).min(76), self.dock_rect().1)
            {
                g.border_rect(px, py, pw, ph, 16, 0x4b7ec9, 44, crate::palette::ACCENT, 210);
            }
        }
        // Floating centered glass dock
        let (dx, dy, dw, dh) = self.dock_rect();
        let (d_step, d_pad, d_icon, _) = self.dock_metrics();
        let d_rad = (dh / 3).clamp(14, 30);
        g.shadow(dx, dy, dw, dh, d_rad);
        g.glass(dx, dy, dw, dh, d_rad, crate::palette::CHROME, 174);
        for i in 0..11 {
            let slot_x = dx + d_pad + i as i32 * d_step;
            let ix = slot_x + (d_step - d_icon) / 2;
            let hovered = self.hovered == i;
            if hovered {
                g.border_rect(ix - 4, dy + 4, d_icon + 8, dh - 8, 16, 0xffffff, 26, 0xffffff, 48);
                let label = fmt(format_args!(
                    "F{}  {}",
                    if i == 10 { 12 } else { i + 1 },
                    APPS[i]
                ));
                let lw = Canvas::text_width_scaled(label.str(), 0, g.scale_pct) + 24;
                let tx = (ix + d_icon / 2 - lw / 2).clamp(8, self.w - lw - 8);
                let ty = dy - self.sc(40);
                g.shadow(tx, ty, lw, self.sc(30), 10);
                g.border_rect(tx, ty, lw, self.sc(30), 10, crate::palette::CHROME, 238, 0xffffff, 44);
                g.text(tx + 12, ty + 6, label.str(), 0, WHITE);
            }
            let iy = if hovered && !self.vol.reduced {
                dy + (dh - d_icon) / 2 - 4
            } else {
                dy + (dh - d_icon) / 2 - 1
            };
            g.icon_scaled(ix, iy, i, d_icon);
            if self.windows[i].desk == self.space {
                let active = i == top_win;
                let ind_w = if active { self.sc(14) } else { self.sc(6) };
                g.rect(
                    ix + (d_icon - ind_w) / 2,
                    dy + dh - 8,
                    ind_w,
                    4,
                    2,
                    if active { crate::palette::ACCENT } else { 0xd0d9ef },
                    256,
                );
            } else if self.windows[i].minimized {
                g.rect(ix + (d_icon - 4) / 2, dy + dh - 8, 4, 4, 2, 0xfebc2e, 220);
            }
        }
        self.draw_panel(g);
        if let DragOp::DndActive {
            cur_x,
            cur_y,
            name,
            name_len,
            ..
        } = self.drag_op
        {
            if let Ok(lbl) = core::str::from_utf8(&name[..name_len]) {
                let pw = (Canvas::text_width_scaled(lbl, 0, g.scale_pct) + 24).clamp(64, 176);
                let ph = self.sc(28);
                g.border_rect(cur_x + 8, cur_y + 8, pw, ph, 8, crate::palette::SELECTED, 235, crate::palette::ACCENT, 210);
                g.text(cur_x + 18, cur_y + 12, lbl, 0, WHITE);
            }
        }
    }
}
