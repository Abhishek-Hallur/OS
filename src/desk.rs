mod files;
mod panels;
mod ui;
use crate::{fs::*, gfx::*, hal::*};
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
// Window-local Settings geometry shared by painting, scrolling and hit testing.
struct SettingsRows {
    appearance: i32,
    access: i32,
    toggles: [i32; 2],
    services: i32,
    display: i32,
    scale: i32,
    resolution: i32,
    note: i32,
    height: i32,
    end: i32,
}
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
    pub drag: Option<(i32, i32)>,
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
            drag: None,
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
            (_, true) => 0x8bb4ff,
            _ => 0x3458c9,
        }
    }
    pub(super) fn sc(&self, v: i32) -> i32 {
        (v * self.effective_scale() as i32 + 50) / 100
    }
    fn settings_rows(&self) -> SettingsRows {
        let s = |v| self.sc(v);
        let appearance = (TITLE_H + 14 + s(30)).max(96);
        let access = appearance + s(106);
        let first = access + s(32) - 4;
        let services = access + s(116);
        let display = services + s(134);
        let scale = display + s(42);
        let resolution = scale + s(32) + s(12);
        let note = resolution + s(32) + s(12);
        SettingsRows {
            appearance, access, toggles: [first, first + s(38)], services, display,
            scale, resolution, note, height: s(32), end: note + s(30),
        }
    }
    fn settings_scroll_max(&self) -> i32 {
        (self.settings_rows().end + 12 - self.win_height(3)).max(0)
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
            self.dirty_doc = false;
        } else {
            self.notice
                .set("Save failed. Changes remain in memory only.");
            self.raise(7)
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
                self.doc = j;
                self.cursor = 0
            } else {
                self.notice.set("No free slot. Empty Trash first.");
                self.raise(7);
                return;
            }
        }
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
        log(APPS[i]);
        log("\n")
    }
    fn close(&mut self, i: usize) {
        if i < 11 {
            let w = &mut self.windows[i];
            w.desk = 2;
            w.minimized = false;
            w.maximized = false;
            if i == 8 {
                self.playing = false
            }
        }
    }
    fn minimize(&mut self, i: usize) {
        if i < 11 {
            let w = &mut self.windows[i];
            w.desk = 2;
            w.minimized = true;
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
    }
    pub fn move_to(&mut self, x: i32, y: i32) {
        self.anim = 0;
        let i = self.top();
        if i < 11 {
            if self.windows[i].maximized {
                return;
            }
            let min_y = self.sc(BAR_H).min(76) + 2;
            let max_y = (self.dock_rect().1 - TITLE_H - 12).max(min_y);
            let w = &mut self.windows[i];
            w.x = x.clamp(0, (self.w - w.w).max(0));
            w.y = y.clamp(min_y, max_y);
        }
    }
    fn snap(&mut self, n: u8) {
        let i = self.top();
        if i < 11 {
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
        }
    }
    fn open(&mut self, i: usize) {
        if self.vol.files[i].trash || self.vol.files[i].name.len == 0 {
            return;
        }
        self.playing = false;
        self.frame = 0;
        if self.doc != i {
            clear_history();
            self.dirty_doc = false;
        }
        self.doc = i;
        self.cursor = self.vol.files[i].data.len;
        self.raise(1)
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
                self.open(i - 11)
            }
        }
    }
    fn files(&mut self, c: u8) {
        if self.mode != 0 {
            if c == 27 {
                self.mode = 0;
                return;
            }
            if c != 13 {
                self.name.edit(c);
                return;
            }
            let s = self.name.str();
            if self.vol.valid(s) {
                if self.mode == b'r' {
                    self.vol.files[self.sel].name.set(s)
                } else {
                    let data = self.vol.files[self.sel].data;
                    if let Some(i) = self
                        .vol
                        .add(s, if self.mode == b'd' { data.str() } else { "" })
                    {
                        self.sel = i
                    } else {
                        self.notice.set("Volume full.");
                        self.mode = 0;
                        self.raise(7);
                        return;
                    }
                }
                self.mode = 0;
                log("FILE\n")
            } else {
                self.notice
                    .set("Choose a unique name without empty path parts.");
                self.raise(7)
            }
            return;
        }
        let f = &mut self.vol.files[self.sel];
        let valid = f.name.len > 0 && f.trash == self.trash;
        if valid && c == b'p' {
            f.locked = !f.locked;
            log("ATTR\n");
            return;
        }
        if valid && f.locked && (c == 144 || c == b'r' || c == b'c') {
            self.notice.set("Read only. Press P in Files to unlock.");
            self.raise(7);
            return;
        }
        match c {
            b'c' if valid && !self.trash => {
                f.compressed = !f.compressed;
                log("COMPRESSION\n")
            }
            b't' => {
                self.trash = !self.trash;
                self.sel = self
                    .vol
                    .files
                    .iter()
                    .position(|f| f.name.len > 0 && f.trash == self.trash)
                    .unwrap_or(0)
            }
            b'n' | b'd' | b'r' if !self.trash && (c == b'n' || valid) => {
                self.mode = c;
                self.name.len = 0
            }
            144 if valid => {
                if self.trash {
                    f.name.len = 0;
                    f.data.len = 0;
                    f.trash = false
                } else {
                    f.trash = true
                }
                if self.sel == self.doc {
                    self.close(1)
                }
            }
            13 if valid => {
                if self.trash {
                    f.trash = false
                } else {
                    self.open(self.sel)
                }
            }
            142 | 143 => {
                for _ in 0..8 {
                    self.sel = (self.sel + if c == 142 { 7 } else { 1 }) % 8;
                    let f = &self.vol.files[self.sel];
                    if f.name.len > 0 && f.trash == self.trash {
                        break;
                    }
                }
            }
            _ => {}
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
            self.panel = 0;
            if c < 128 {
                return;
            }
        }

        let i = self.top();
        match c {
            128..=137 => self.raise((c - 128) as usize),
            138 => {
                self.space ^= 1;
                log("DESK\n")
            }
            139 => {
                self.choice = 0;
                self.query.len = 0;
                self.raise(10)
            }
            9 => {
                if let Some(n) = self
                    .order
                    .into_iter()
                    .find(|&n| self.windows[n].desk == self.space)
                {
                    self.raise(n)
                }
            }
            12 => self.snap(1),
            18 => self.snap(2),
            21 => self.snap(0),
            27 if i != 0 || self.mode == 0 => self.close(i),
            _ => match i {
                0 => self.files(c),
                1 => {
                    let f = &mut self.vol.files[self.doc];
                    if f.locked && !matches!(c, 140 | 141 | 19) {
                        self.notice.set("Read only. Press P in Files to unlock.");
                        self.raise(7);
                        return;
                    }
                    let p = &mut self.cursor;
                    match c {
                        140 => *p = p.saturating_sub(1),
                        141 => *p = (*p + 1).min(f.data.len),
                        26 => {
                            if let Some((uc, udata)) = pop_undo() {
                                push_redo(*p, &f.data);
                                *p = uc.min(udata.len);
                                f.data = udata;
                                self.dirty_doc = true;
                                log("UNDO\n");
                            }
                        }
                        25 => {
                            if let Some((rc, rdata)) = pop_redo() {
                                push_undo(*p, &f.data);
                                *p = rc.min(rdata.len);
                                f.data = rdata;
                                self.dirty_doc = true;
                                log("REDO\n");
                            }
                        }
                        19 => {
                            log("SAVE_KEY\n");
                            self.save();
                            if !self.dirty_doc {
                                self.notice.set(
                                    fmt(format_args!(
                                        "Saved {} ({} B)",
                                        self.vol.files[self.doc].name.str(),
                                        self.vol.files[self.doc].data.len
                                    ))
                                    .str(),
                                );
                            }
                        }
                        8 | 144 | 13 | 32..=126 => {
                            let (op, ch) = match c {
                                8 if *p > 0 => (1, 0),
                                144 => (2, 0),
                                13 => (0, 10),
                                32..=126 => (0, c),
                                _ => return,
                            };
                            let prev_cursor = *p;
                            let prev_data = f.data;
                            match crate::process::run_writer(f.data.str(), *p, op, ch) {
                                Ok((nc, updated)) => {
                                    push_undo(prev_cursor, &prev_data);
                                    clear_redo();
                                    *p = nc;
                                    f.data = updated;
                                    self.dirty_doc = true;
                                    if op == 0 {
                                        log("EDIT\n");
                                    }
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
                                }
                            }
                        }
                        _ => {}
                    }
                }
                2 => {
                    if c == 13 {
                        self.shell()
                    } else {
                        self.cmd.edit(c)
                    }
                }
                3 => {
                    if c == 52 {
                        self.vol.reduced = !self.vol.reduced;
                        self.anim = 0
                    } else if c == 53 {
                        self.vol.large = !self.vol.large
                    } else if (49..=51).contains(&c) {
                        self.vol.theme = (c - 49) as usize;
                        log("THEME\n")
                    } else if c == 142 {
                        self.set_scroll = (self.set_scroll - 36).max(0);
                    } else if c == 143 {
                        self.set_scroll = (self.set_scroll + 36).min(self.settings_scroll_max());
                    }
                }
                5 => match c {
                    32 => self.packages = !self.packages,
                    49 | 50 if self.packages => self.package((c - 49) as usize),
                    _ => {}
                },
                7 => {
                    if c == 32 {
                        self.notice.clear()
                    } else if c == 13 {
                        self.notice.remove(0)
                    }
                }
                8 => {
                    if let Some(m) = self.media() {
                        match c {
                            32 if m.frames() > 1 => {
                                self.playing = !self.playing;
                                log("PLAYBACK\n")
                            }
                            140 => self.frame = self.frame.saturating_sub(1),
                            141 => self.frame = (self.frame + 1) % m.frames(),
                            _ => {}
                        }
                    }
                }
                9 => {
                    if c == 32 {
                        self.vol.online = !self.vol.online
                    } else if c == 13 && self.vol.online {
                        crate::net::submit();
                    }
                }
                10 => match c {
                    13 => self.launch(self.choice),
                    142 => self.choice = self.choice.saturating_sub(1),
                    143 => {
                        let count = self.matches().count();
                        self.choice = (self.choice + 1).min(count.saturating_sub(1))
                    }
                    _ => {
                        self.choice = 0;
                        self.query.edit(c)
                    }
                },
                _ => {}
            },
        }
        if self.vol.files[self.doc].name.len == 0 || self.vol.files[self.doc].trash {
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
        }
    }
    pub fn click(&mut self, x: i32, y: i32) {
        log("CLICK\n");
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
            if b < TITLE_H {
                if (12..34).contains(&a) {
                    self.close(i)
                } else if (34..56).contains(&a) {
                    self.minimize(i)
                } else if (56..78).contains(&a) {
                    self.toggle_max(i)
                } else if !self.windows[i].maximized {
                    self.drag = Some((a, b))
                }
            } else {
                let row = ((b - 94).max(0) / 36) as usize;
                match i {
                    0 => self.file_click(a, b, w.w, wh),
                    3 => {
                        let rows = self.settings_rows();
                        let scroll = self.set_scroll.min(self.settings_scroll_max());
                        let hit = |start: i32, height: i32| {
                            let top = start - scroll;
                            top >= TITLE_H && top + height <= wh - 12
                                && (top..top + height).contains(&b)
                        };
                        let column = |step: i32, gap: i32, count: usize| {
                            let offset = a - 20;
                            (offset >= 0 && offset < step * count as i32 && offset % step < step - gap)
                                .then(|| (offset / step) as usize)
                        };
                        if hit(rows.appearance, self.sc(92)) {
                            if let Some(col) = column((w.w - 64) / 3 + 12, 12, 3) {
                                self.key(49 + col as u8);
                            }
                        } else if let Some(j) = rows.toggles.iter().position(|&v| hit(v, rows.height)) {
                            if (20..w.w - 20).contains(&a) {
                                self.key(52 + j as u8);
                            }
                        } else if hit(rows.scale, rows.height) {
                            let Some(col) = column((w.w - 40) / 5, 6, 5) else { return };
                            self.vol.ui_scale = col as u8;
                            self.apply_scale();
                            self.set_scroll = scroll.min(self.settings_scroll_max());
                            log("SCALE\n");
                        } else if hit(rows.resolution, rows.height) {
                            let n = self.mode_count.min(4) + 1;
                            let Some(col) = column((w.w - 40) / n as i32, 6, n) else { return };
                            let (mw, mh) = if col == 0 { (0, 0) } else { self.modes[col - 1] };
                            if self.store.save_display(mw, mh) {
                                self.vol.pref_w = mw;
                                self.vol.pref_h = mh;
                                log("RES\n");
                            } else {
                                self.notice.set("Resolution was not saved. Check storage in Files.");
                                self.raise(7);
                            }
                        }
                    }
                    4 if b >= 94 && row < 10 => {
                        if a > w.w - 102 {
                            self.close(row)
                        } else {
                            self.raise(row)
                        }
                    }
                    5 if b < 94 => self.packages = !self.packages,
                    5 if self.packages => {
                        if row < 2 {
                            self.package(row)
                        }
                    }
                    5 if b >= 94 && row < 10 && row != 5 && row != 7 => {
                        self.vol.enabled[row] = !self.vol.enabled[row];
                        if !self.vol.enabled[row] {
                            self.close(row)
                        }
                    }
                    7 if b >= 98 => self.notice.remove(((b - 98) / 56) as usize),
                    8 => self.key(32),
                    9 => self.key(if b < 175 { 32 } else { 13 }),
                    10 if b >= 94 && row < 9 => self.launch(self.choice.saturating_sub(8) + row),
                    _ => {}
                }
            }
            break;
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
        prev != self.hovered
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
        changed
            || (t / 100 != prev / 100 && self.windows[6].desk == self.space)
            || prev < self.anim
            || (update && self.windows[8].desk == self.space)
    }
    pub fn clock(&self, g: &mut Canvas) {
        g.scale_pct = self.effective_scale();
        let (cx, cy, cw, ch) = self.clock_rect();
        g.border_rect(cx, cy, cw, ch, 9, 0x202a46, 195, 0xffffff, 34);
        let t = ticks();
        let s = fmt(format_args!("{:02}:{:02}", t / 6000 % 100, t / 100 % 60));
        let tw = Canvas::text_width_scaled(s.str(), 0, g.scale_pct);
        g.text(cx + (cw - tw) / 2, cy + (ch - (18 * g.scale_pct as i32 / 100)).max(2) / 2, s.str(), 0, WHITE);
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
                    if i == 2 { 0x101524 } else { 0x161c30 },
                    0xf2f5fc,
                    0x9ba9c6,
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
            let title_bg = if dark { 0x1d253d } else { 0xeef2fb };
            g.rect(x + 1, y + 1, w - 2, TITLE_H - 1, 17, title_bg, if focused { 245 } else { 180 });
            // Square off bottom corners of titlebar tint cleanly
            g.rect(x + 1, y + TITLE_H - 16, w - 2, 16, 0, title_bg, if focused { 245 } else { 180 });
            ui::divider(g, x, y + TITLE_H, w, sub, if dark { 42 } else { 52 });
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
                if dark { 0x28324f } else { 0xe2e8f6 },
                220,
                sub,
                sub,
                28,
            );

            let a = x + 24;
            let b = y + TITLE_H + 14;
            let row = |j: usize| y + TITLE_H + self.sc(52) + j as i32 * self.sc(36);
            let foot_y = y + win_h - self.sc(38);
            match i {
                0 => self.file_paint(g, x, y, w, win_h, c, sub, accent),
                1 | 2 => {
                    let f = &self.vol.files[self.doc];
                    let (s, pos) = if i == 1 {
                        (f.data.str(), self.cursor)
                    } else {
                        (self.output.str(), usize::MAX)
                    };
                    let header = if i == 1 {
                        f.name.str()
                    } else {
                        "Luma shell"
                    };
                    g.text(a, b, header, 1, accent);
                    let mut u = a;
                    let mut v = row(0);
                    let line_h = self.sc(21);
                    let bottom_limit = foot_y - self.sc(26);
                    let max_lines = ((bottom_limit - row(0)) / line_h).max(1);
                    let byte_adv = |b: u8, sc: usize| {
                        Canvas::text_width_scaled(
                            core::str::from_utf8(core::slice::from_ref(&b)).unwrap_or(" "),
                            0,
                            sc,
                        )
                    };
                    if i == 1 {
                        let mut col = a;
                        let mut lines = 0;
                        for ch in s.bytes().take(pos).chain([0]) {
                            if col > x + w - 44 {
                                col = a;
                                lines += 1
                            }
                            if ch == 10 {
                                col = a;
                                lines += 1
                            } else if ch != 0 {
                                col += byte_adv(ch, g.scale_pct)
                            }
                        }
                        v -= (lines - (max_lines - 1)).max(0) * line_h;
                    }
                    for (j, ch) in s.bytes().chain([0]).enumerate() {
                        if u > x + w - 44 {
                            u = a;
                            v += line_h
                        }
                        if v > bottom_limit {
                            break;
                        }
                        if v < row(0) {
                            if ch == 10 {
                                u = a;
                                v += line_h
                            } else if ch != 0 {
                                u += byte_adv(ch, g.scale_pct)
                            }
                            continue;
                        }
                        if j == pos {
                            g.rect(u, v, 2, self.sc(19), 1, accent, 256)
                        }
                        if ch == 10 {
                            u = a;
                            v += line_h
                        } else if ch != 0 {
                            u = g.text(u, v, &s[j..j + 1], 0, c)
                        }
                    }
                    ui::divider(g, x + 18, foot_y - 10, w - 36, sub, 40);
                    if i == 2 {
                        ui::card(g, x + 18, foot_y - 4, w - 36, 30, 8, 0x1a2238, 256, accent, 55);
                        g.text(
                            a + 4,
                            foot_y + 1,
                            fmt(format_args!("> {}_", self.cmd.str())).str(),
                            0,
                            0x6ee7c0,
                        );
                    } else {
                        let state = if self.dirty_doc { "Unsaved" } else { "Saved" };
                        let full = fmt(format_args!(
                            "{}  /  {}  /  {}/2048 B  /  cur {}  /  Ctrl+Z/Y/S",
                            state,
                            self.store.status(),
                            s.len(),
                            pos
                        ));
                        let max_w = (w - 48).max(80);
                        let foot_s = if Canvas::text_width_scaled(full.str(), 0, g.scale_pct) <= max_w {
                            full
                        } else {
                            let mid = fmt(format_args!(
                                "{}  /  {}/2048 B  /  cur {}  /  ^Z/^Y/^S",
                                state,
                                s.len(),
                                pos
                            ));
                            if Canvas::text_width_scaled(mid.str(), 0, g.scale_pct) <= max_w {
                                mid
                            } else {
                                fmt(format_args!("{}  /  {}/2048 B", state, s.len()))
                            }
                        };
                        g.text(
                            a,
                            foot_y + 2,
                            foot_s.str(),
                            0,
                            if self.dirty_doc { accent } else { sub },
                        );
                    }
                }
                3 => self.settings(g, x, y, w, win_h, c, sub, accent),
                5 if self.packages => {
                    g.text(
                        a,
                        b,
                        "Local packages     /     Space for desktop components",
                        0,
                        accent,
                    );
                    for j in 0..2 {
                        let ry = row(j);
                        let card_bg = if dark { 0x1f2842 } else { 0xedf1fa };
                        ui::card(g, x + 18, ry - 6, w - 36, 34, 10, card_bg, 256, sub, 28);
                        g.text(
                            a + 6,
                            ry,
                            if j == 0 {
                                "1    Calculator   (calc)"
                            } else {
                                "2    Word count   (wc)"
                            },
                            0,
                            c,
                        );
                        let sz = fmt(format_args!("{} B", crate::process::BINARIES[j].len()));
                        g.text(x + w - 180, ry, sz.str(), 0, sub);
                        let act = if self.vol.installed[j] {
                            "Remove"
                        } else {
                            "Install"
                        };
                        ui::button(
                            g,
                            x + w - 102,
                            ry - 2,
                            74,
                            26,
                            8,
                            act,
                            if self.vol.installed[j] { 0x3b2a3c } else { accent },
                            if self.vol.installed[j] { 190 } else { 245 },
                            WHITE,
                            sub,
                            24,
                        );
                    }
                    g.text(a, foot_y - 26, "Run installed commands in Terminal.", 0, sub);
                    g.text(a, foot_y, self.store.status(), 0, sub);
                }
                4 | 5 => {
                    g.text(
                        a,
                        b,
                        if i == 4 {
                            "Select to focus   /   End closes the window"
                        } else {
                            "Components   /   Click a row to toggle. Space for packages"
                        },
                        0,
                        sub,
                    );
                    for j in 0..10 {
                        let ry = row(j);
                        if ry + 24 > foot_y {
                            break;
                        }
                        let desk = self.windows[j].desk;
                        if j % 2 == 0 {
                            g.rect(x + 18, ry - 5, w - 36, 30, 8, sub, 16);
                        }
                        g.text(a, ry, APPS[j], 0, c);
                        let status = if i == 5 {
                            if j == 5 || j == 7 {
                                "Required"
                            } else if self.vol.enabled[j] {
                                "Enabled"
                            } else {
                                "Disabled"
                            }
                        } else {
                            ["Desk 01", "Desk 02", "Closed"][desk]
                        };
                        g.text(
                            a + 185,
                            ry,
                            status,
                            0,
                            if i == 5 && self.vol.enabled[j] { accent } else { sub },
                        );
                        if i == 4 && desk < 2 {
                            g.text(x + w - 76, ry, "End", 0, accent);
                        }
                    }
                }
                6 => {
                    let canvas_kib = (self.w as usize) * (self.h as usize) * 4 / 1024;
                    let stats = [
                        fmt(format_args!("Display resolution     {} x {}", self.w, self.h)),
                        fmt(format_args!(
                            "Conventional memory at boot     {} KiB",
                            self.ram * 4
                        )),
                        fmt(format_args!("Framebuffer canvas     {} KiB", canvas_kib)),
                        fmt(format_args!(
                            "Online CPUs     {}",
                            if crate::smp::online() { 2 } else { 1 }
                        )),
                        fmt(format_args!("PIT ticks     {}", t)),
                        fmt(format_args!("Compositions     {}", self.frames)),
                        fmt(format_args!(
                            "Open windows     {}",
                            self.windows.iter().filter(|w| w.desk < 2).count()
                        )),
                        {
                            let (cr, cc, cf) = crate::process::health(0);
                            let (wr, wc, wf) = crate::process::health(1);
                            fmt(format_args!(
                                "User procs     calc {}/{} ({})  wc {}/{} ({})",
                                cr,
                                cc,
                                crate::process::fault_label(cf),
                                wr,
                                wc,
                                crate::process::fault_label(wf)
                            ))
                        },
                    ];
                    g.text(a, b, "System telemetry", 1, accent);
                    for (j, s) in stats.iter().enumerate() {
                        let ry = row(j);
                        let card_bg = if dark { 0x1e2640 } else { 0xedf1fa };
                        g.border_rect(x + 18, ry - 5, w - 36, 30, 9, card_bg, 220, sub, 22);
                        g.text(a + 6, ry, s.str(), 0, c);
                    }
                }
                7 => self.notice.paint(g, x, y, w, win_h, c, sub),
                8 => {
                    if let Some(m) = self.media() {
                        g.text(a, b, self.vol.files[self.doc].name.str(), 1, c);
                        let stage_h = (foot_y - row(0) - 16).max(200);
                        g.border_rect(a, row(0), w - 48, stage_h, 14, 0x12192e, 256, sub, 40);
                        m.draw(g, x + w / 2, row(0) + stage_h / 2, self.frame);
                        let action = if m.frames() == 1 {
                            "Still image"
                        } else if self.playing {
                            "Space to pause"
                        } else {
                            "Space to play"
                        };
                        g.text(
                            a,
                            foot_y,
                            fmt(format_args!(
                                "{} of {}    /    {}",
                                self.frame % m.frames() + 1,
                                m.frames(),
                                action
                            ))
                            .str(),
                            0,
                            c,
                        );
                    } else {
                        g.text(a, b, "Open a bitmap in Writer, then return here", 1, c);
                        g.text(
                            a,
                            row(1),
                            "Supports plain PBM (P1) images up to 128 x 96.",
                            0,
                            sub,
                        );
                        g.text(
                            a,
                            row(2),
                            "Join frames of equal size for 4 fps playback.",
                            0,
                            sub,
                        );
                    }
                }
                9 => {
                    let up = self.vol.online;
                    let card_bg = if dark { 0x1e2640 } else { 0xedf1fa };
                    g.border_rect(x + 18, b + 8, w - 36, 56, 12, card_bg, 256, if up { 0x2ec49c } else { sub }, if up { 100 } else { 32 });
                    g.rect(a + 8, b + 29, 10, 10, 5, if up { 0x2ec49c } else { 0x8a95ad }, 256);
                    g.text(
                        a + 28,
                        b + 23,
                        if up {
                            "Loopback up   /   Space to disable"
                        } else {
                            "Loopback down   /   Space to enable"
                        },
                        1,
                        c,
                    );
                    g.border_rect(x + 18, b + 82, w - 36, 56, 12, card_bg, 256, sub, 28);
                    g.text(
                        a + 8,
                        b + 99,
                        fmt(format_args!(
                            "Enter   /   Echo 127.0.0.1      Replies {}",
                            self.packets
                        ))
                        .str(),
                        0,
                        accent,
                    );
                }
                _ => {
                    g.border_rect(
                        x + 18,
                        b - 4,
                        w - 36,
                        36,
                        10,
                        if dark { 0x1f2842 } else { 0xedf1fa },
                        256,
                        accent,
                        85,
                    );
                    g.text(
                        a + 4,
                        b + 3,
                        fmt(format_args!("Find   /   {}_", self.query.str())).str(),
                        1,
                        accent,
                    );
                    for (j, n) in self
                        .matches()
                        .skip(self.choice.saturating_sub(8))
                        .take(9)
                        .enumerate()
                    {
                        let ry = row(j);
                        if ry + 24 > y + win_h - 10 {
                            break;
                        }
                        if j == self.choice.min(8) {
                            g.border_rect(x + 18, ry - 5, w - 36, 32, 9, accent, 38, accent, 70)
                        }
                        g.text(
                            a + 4,
                            ry,
                            if n < 11 {
                                APPS[n]
                            } else {
                                self.vol.files[n - 11].name.str()
                            },
                            0,
                            c,
                        );
                    }
                }
            }
        }
        // Floating centered glass dock
        let (dx, dy, dw, dh) = self.dock_rect();
        let (d_step, d_pad, d_icon, _) = self.dock_metrics();
        let d_rad = (dh / 3).clamp(14, 30);
        g.shadow(dx, dy, dw, dh, d_rad);
        g.glass(dx, dy, dw, dh, d_rad, 0x141b30, 174);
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
                g.border_rect(tx, ty, lw, self.sc(30), 10, 0x12182b, 238, 0xffffff, 44);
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
                    if active { 0x90beff } else { 0xd0d9ef },
                    256,
                );
            } else if self.windows[i].minimized {
                g.rect(ix + (d_icon - 4) / 2, dy + dh - 8, 4, 4, 2, 0xfebc2e, 220);
            }
        }
        self.draw_panel(g);
    }
}
