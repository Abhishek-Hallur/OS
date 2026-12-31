use crate::{fs::*, gfx::*, hal::*};
use core::fmt::Write;
const APPS: [&str; 11] = [
    "Files", "Writer", "Terminal", "Settings", "Tasks", "Software", "Monitor", "Alerts", "Player",
    "Network", "Search",
];
#[derive(Clone, Copy)]
struct Window {
    x: i32,
    y: i32,
    w: i32,
    desk: usize,
}
pub struct Desk {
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
    trash: bool,
    mode: u8,
    name: Text<24>,
    query: Text<24>,
    cmd: Text<48>,
    output: Text<512>,
    notice: Text<64>,

    packages: bool,
    playing: bool,
    frame: u64,

    packets: u64,
}
impl Desk {
    pub fn new(ram: usize, mut store: crate::storage::Storage) -> Self {
        let mut vol = Volume::new();
        store.mount(&mut vol);
        for i in 0..2 {
            assert!(crate::process::set(i, vol.installed[i]))
        }
        let mut s = Self {
            windows: [Window {
                x: 84,
                y: 135,
                w: 624,
                desk: 2,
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
            trash: false,
            mode: 0,
            name: Text::empty(),
            query: Text::empty(),
            cmd: Text::empty(),
            output: Text::empty(),
            notice: Text::empty(),

            packages: true,
            playing: false,
            frame: 0,

            packets: 0,
        };
        if s.vol.enabled[0] {
            s.windows[0].desk = 0;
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
    pub fn save(&mut self) {
        if !self.store.sync(&self.vol) {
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
        let w = &mut self.windows[i];
        if w.desk == 2 {
            w.x = 108 + (i as i32 * 53) % 255;
            w.y = 85 + (i as i32 * 37) % 142;
            self.anim = ticks() + 9
        }
        w.desk = self.space;
        log(APPS[i]);
        log("\n")
    }
    fn close(&mut self, i: usize) {
        if i < 11 {
            self.windows[i].desk = 2;
            if i == 8 {
                self.playing = false
            }
        }
    }
    pub fn move_to(&mut self, x: i32, y: i32) {
        let i = self.top();
        if i < 11 {
            let w = &mut self.windows[i];
            w.x = x.clamp(0, 1024 - w.w);
            w.y = y.clamp(40, 234)
        }
    }
    fn snap(&mut self, n: u8) {
        let i = self.top();
        if i < 11 {
            let w = &mut self.windows[i];
            w.w = if n == 0 { 624 } else { 496 };
            w.x = match n {
                1 => 10,
                2 => 518,
                _ => 200,
            };
            w.y = 114
        }
    }
    fn open(&mut self, i: usize) {
        if self.vol.files[i].trash || self.vol.files[i].name.len == 0 {
            return;
        }
        self.playing = false;
        self.frame = 0;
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
        "calc"=>o.set(crate::process::run(0,arg).str()),
        "wc"=>if let Some(i)=self.vol.find(arg).filter(|&i|!self.vol.files[i].trash){o.set(crate::process::run(1,self.vol.files[i].data.str()).str())}else{o.set("File unavailable")},
        "help"=>o.set("calc EXPR    wc NAME\nls    cat NAME    touch NAME    edit NAME\necho TEXT    uptime    mem    ps    clear"),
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
        let i = self.top();
        match c {
            128..=137 => self.raise((c - 128) as usize),
            138 => {
                self.space ^= 1;
                log("DESK\n")
            }
            139 => {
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
                    if f.locked && !matches!(c, 140 | 141) {
                        self.notice.set("Read only. Press P in Files to unlock.");
                        self.raise(7);
                        return;
                    }
                    let p = &mut self.cursor;
                    match c {
                        140 => *p = p.saturating_sub(1),
                        141 => *p = (*p + 1).min(f.data.len),
                        8 if *p > 0 => {
                            *p -= 1;
                            f.data.remove(*p)
                        }
                        144 => f.data.remove(*p),
                        13 | 32..=126 if f.data.len < 2048 => {
                            f.data.insert(*p, if c == 13 { 10 } else { c });
                            *p += 1;
                            log("EDIT\n")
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
                    if (49..=51).contains(&c) {
                        self.vol.theme = (c - 49) as usize;
                        log("THEME\n")
                    }
                }
                5 => match c {
                    32 => self.packages = !self.packages,
                    49 | 50 if self.packages => self.package((c - 49) as usize),
                    _ => {}
                },
                7 => self.notice.len = 0,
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
                10 => {
                    if c == 13 {
                        self.launch(0)
                    } else {
                        self.query.edit(c)
                    }
                }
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
        if y < 38 {
            match x {
                15..=200 => self.key(138),
                760..=875 => self.key(139),
                890..=946 => self.raise(7),
                _ => {}
            }
            return;
        }
        if (683..742).contains(&y) && (192..830).contains(&x) {
            let i = ((x - 192) / 58) as usize;
            self.key(if i == 10 { 139 } else { 128 + i as u8 });
            return;
        }
        for i in self.order.into_iter().rev() {
            let w = self.windows[i];
            let (a, b) = (x - w.x, y - w.y);
            if w.desk != self.space || a < 0 || a >= w.w || !(0..444).contains(&b) {
                continue;
            }
            self.raise(i);
            if b < 51 {
                if a < 34 {
                    self.close(i)
                } else if a < 55 {
                    self.snap(1)
                } else if a < 78 {
                    self.snap(2)
                } else {
                    self.drag = Some((a, b))
                }
            } else {
                let row = ((b - 94).max(0) / 35) as usize;
                match i {
                    0 if self.mode != 0 => {}
                    0 if b < 94 && a < 120 => self.key(b't'),
                    0 if b < 94 && a < 235 && !self.trash => self.key(b'n'),
                    0 if b < 94 => {}
                    0 if b < 374 => {
                        let j = self
                            .vol
                            .files
                            .iter()
                            .enumerate()
                            .filter(|(_, f)| f.name.len > 0 && f.trash == self.trash)
                            .nth(row)
                            .map(|(j, _)| j);
                        if let Some(j) = j {
                            if self.sel == j {
                                self.key(13)
                            } else {
                                self.sel = j
                            }
                        }
                    }
                    3 if b >= 94 && row < 3 => self.key(49 + row as u8),
                    4 if b >= 94 && row < 10 => {
                        if a > w.w - 98 {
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
                    7 => self.notice.len = 0,
                    8 => self.key(32),
                    9 => self.key(if b < 165 { 32 } else { 13 }),
                    10 if b >= 94 && row < 9 => self.launch(row),
                    _ => {}
                }
            }
            break;
        }
    }
    pub fn hover(&mut self, x: i32, y: i32) -> bool {
        let prev = self.hovered;
        self.hovered = if (683..742).contains(&y) && (192..830).contains(&x) {
            ((x - 192) / 58) as usize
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
        g.rect(949, 3, 72, 32, 10, 0x1a2548, 256);
        let t = ticks();
        g.text(
            955,
            9,
            fmt(format_args!("{:02}:{:02}", t / 6000 % 100, t / 100 % 60)).str(),
            0,
            WHITE,
        );
    }
    pub fn draw(&mut self, g: &mut Canvas) {
        let t = ticks();
        self.frames += 1;
        g.wall(self.vol.theme);
        g.rect(0, 0, 1024, 38, 0, 0x0c142d, 145);
        for j in 0..3 {
            g.rect(22 + j * 6, 17 - j * 4, 4, 10 + j * 4, 2, WHITE, 256)
        }
        g.text(51, 7, "Luma", 1, WHITE);
        g.text(
            124,
            9,
            if self.space == 0 {
                "Desk 01"
            } else {
                "Desk 02"
            },
            0,
            WHITE,
        );
        g.text(771, 9, "Search   F12", 0, WHITE);
        g.text(900, 9, "Alerts", 0, WHITE);
        self.clock(g);
        for i in self.order {
            let win = self.windows[i];
            if win.desk != self.space {
                continue;
            }
            let (x, y, w) = (
                win.x,
                win.y
                    + if i == self.top() {
                        self.anim.saturating_sub(t) as i32 * 2
                    } else {
                        0
                    },
                win.w,
            );
            let dark = self.vol.theme == 1 || i == 2;
            let (bg, c, sub, accent) = if dark {
                (0x171c31, WHITE, 0xb1bed8, 0x90caff)
            } else {
                (0xf8f9fe, 0x1c2540, 0x576584, 0x3358c7)
            };
            for k in (1..8).rev() {
                g.paint(
                    x - k * 2,
                    y - k + 4,
                    w + k * 4,
                    444 + k * 3,
                    18 + k,
                    0x090c29,
                    15,
                    true,
                )
            }
            g.rect(x, y, w, 444, 18, bg, 256);
            for j in 0..3 {
                g.rect(
                    x + 19 + 21 * j,
                    y + 20,
                    12,
                    12,
                    6,
                    [0xfb6963, 0xffbc44, 0x42c78c][j as usize],
                    256,
                )
            }
            g.text(x + w / 2 - 31, y + 13, APPS[i], 1, c);
            g.rect(x, y + 50, w, 1, 0, sub, 45);
            let a = x + 25;
            let b = y + 62;
            let row = |j: usize| y + 101 + j as i32 * 35;
            match i {
                0 => {
                    g.text(
                        a,
                        b,
                        if self.trash { "< Home" } else { "Trash   T" },
                        0,
                        accent,
                    );
                    if !self.trash {
                        g.text(a + 110, b, "+ New file", 0, accent);
                    }
                    g.text(x + w - 128, b, self.store.status(), 0, sub);
                    for (k, (j, f)) in self
                        .vol
                        .files
                        .iter()
                        .enumerate()
                        .filter(|(_, f)| f.name.len > 0 && f.trash == self.trash)
                        .enumerate()
                    {
                        let v = row(k);
                        if j == self.sel {
                            g.rect(x + 13, v - 7, w - 26, 34, 8, accent, 35)
                        }
                        g.rect(
                            a,
                            v + 1,
                            14,
                            18,
                            3,
                            ACC[if j % 2 == 0 { 0 } else { 3 }],
                            256,
                        );
                        for l in 0..3 {
                            g.rect(a + 3, v + 5 + l * 4, 8, 1, 0, WHITE, 200)
                        }
                        g.text(a + 29, v, f.name.str(), 0, c);
                        g.text(
                            x + w - 220,
                            v,
                            if f.locked {
                                "Read only"
                            } else if f.compressed {
                                "Compressed"
                            } else if f.name.str().ends_with(".md") {
                                "Markdown"
                            } else {
                                "Plain text"
                            },
                            0,
                            sub,
                        );
                        g.text(
                            x + w - 100,
                            v,
                            fmt(format_args!(
                                "{} B",
                                if f.compressed {
                                    crate::codec::pack(f.data.str().as_bytes(), &mut [0; 2048])
                                } else {
                                    f.data.len
                                }
                            ))
                            .str(),
                            0,
                            sub,
                        );
                    }
                    g.rect(a, y + 378, w - 50, 1, 0, sub, 44);
                    if self.mode == 0 {
                        g.text(
                            a,
                            y + 399,
                            if self.trash {
                                "Enter   Restore      Del   Erase"
                            } else {
                                "R  Move    D  Copy    C  Pack    P  Lock    Del  Trash"
                            },
                            0,
                            sub,
                        );
                    } else {
                        g.text(
                            a,
                            y + 399,
                            fmt(format_args!("Unique name   /   {}_", self.name.str())).str(),
                            0,
                            accent,
                        );
                    }
                }
                1 | 2 => {
                    let f = &self.vol.files[self.doc];
                    let (s, pos) = if i == 1 {
                        (f.data.str(), self.cursor)
                    } else {
                        (self.output.str(), usize::MAX)
                    };
                    g.text(
                        a,
                        b,
                        if i == 1 {
                            f.name.str()
                        } else {
                            "Session shell"
                        },
                        1,
                        accent,
                    );
                    let mut u = a;
                    let mut v = row(0);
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
                                col += advance(ch)
                            }
                        }
                        v -= (lines - 12).max(0) * 21;
                    }
                    for (j, ch) in s.bytes().chain([0]).enumerate() {
                        if u > x + w - 44 {
                            u = a;
                            v += 21
                        }
                        if v > y + 375 {
                            break;
                        }
                        if v < row(0) {
                            if ch == 10 {
                                u = a;
                                v += 21
                            } else if ch != 0 {
                                u += advance(ch)
                            }
                            continue;
                        }
                        if j == pos {
                            g.rect(u, v, 2, 19, 0, accent, 256)
                        }
                        if ch == 10 {
                            u = a;
                            v += 21
                        } else if ch != 0 {
                            u = g.text(u, v, &s[j..j + 1], 0, c)
                        }
                    }
                    if i == 2 {
                        g.text(
                            a,
                            y + 399,
                            fmt(format_args!("> {}_", self.cmd.str())).str(),
                            0,
                            0x70ebc1,
                        );
                    } else {
                        g.text(
                            a,
                            y + 399,
                            fmt(format_args!(
                                "{}   /   {} of 2048 bytes   /   cursor {}",
                                self.store.status(),
                                s.len(),
                                pos
                            ))
                            .str(),
                            0,
                            sub,
                        );
                    }
                }
                3 => {
                    g.text(a, b, "Appearance", 1, c);
                    for (j, label) in ["01    Alpine dusk", "02    Midnight", "03    Lagoon"]
                        .iter()
                        .enumerate()
                    {
                        g.rect(
                            a,
                            row(j) - 2,
                            32,
                            23,
                            6,
                            [0xe48b94, 0x383c68, 0x329a9d][j],
                            256,
                        );
                        g.text(a + 50, row(j), label, 0, c);
                        if self.vol.theme == j {
                            g.text(x + w - 105, row(j), "Active", 0, accent);
                        }
                    }
                }
                5 if self.packages => {
                    g.text(
                        a,
                        b,
                        "Local packages     /     Space for desktop components",
                        0,
                        accent,
                    );
                    for j in 0..2 {
                        g.text(
                            a,
                            row(j),
                            if j == 0 {
                                "1    Calculator   (calc)"
                            } else {
                                "2    Word count   (wc)"
                            },
                            1,
                            c,
                        );
                        g.text(
                            a + 235,
                            row(j),
                            fmt(format_args!("{} B", crate::process::BINARIES[j].len())).str(),
                            0,
                            sub,
                        );
                        g.text(
                            x + w - 106,
                            row(j),
                            if self.vol.installed[j] {
                                "Remove"
                            } else {
                                "Install"
                            },
                            0,
                            accent,
                        );
                    }
                    g.text(a, row(5), "Run installed commands in Terminal.", 0, sub);
                    g.text(a, row(6), self.store.status(), 0, sub);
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
                        let desk = self.windows[j].desk;
                        g.text(a, row(j), APPS[j], 0, c);
                        g.text(
                            a + 180,
                            row(j),
                            if i == 5 {
                                if j == 5 || j == 7 {
                                    "Required"
                                } else if self.vol.enabled[j] {
                                    "Enabled"
                                } else {
                                    "Disabled"
                                }
                            } else {
                                ["Desk 01", "Desk 02", "Closed"][desk]
                            },
                            0,
                            sub,
                        );
                        if i == 4 && desk < 2 {
                            g.text(x + w - 80, row(j), "End", 0, accent);
                        }
                    }
                }
                6 => {
                    for (j, s) in [
                        fmt(format_args!(
                            "Conventional memory at boot     {} KiB",
                            self.ram * 4
                        )),
                        fmt(format_args!("Framebuffer canvas     {} KiB", 3072)),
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
                    ]
                    .iter()
                    .enumerate()
                    {
                        g.text(a, row(j), s.str(), 1, c);
                    }
                }
                7 => {
                    g.text(a, b, "Click to dismiss", 0, sub);
                    g.text(
                        a,
                        row(0),
                        if self.notice.len == 0 {
                            "All clear"
                        } else {
                            self.notice.str()
                        },
                        0,
                        c,
                    );
                }
                8 => {
                    if let Some(m) = self.media() {
                        g.text(a, b, self.vol.files[self.doc].name.str(), 1, c);
                        g.rect(a, row(0), w - 50, 260, 12, 0x182143, 256);
                        m.draw(g, x + w / 2, row(0) + 130, self.frame);
                        let action = if m.frames() == 1 {
                            "Still image"
                        } else if self.playing {
                            "Space to pause"
                        } else {
                            "Space to play"
                        };
                        g.text(
                            a,
                            y + 395,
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
                    g.text(
                        a,
                        b,
                        if self.vol.online {
                            "Loopback up   /   Space to disable"
                        } else {
                            "Loopback down   /   Space to enable"
                        },
                        1,
                        c,
                    );
                    g.text(
                        a,
                        row(3),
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
                    g.text(
                        a,
                        b,
                        fmt(format_args!("Find   /   {}_", self.query.str())).str(),
                        1,
                        accent,
                    );
                    for (j, n) in self.matches().take(9).enumerate() {
                        g.text(
                            a,
                            row(j),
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
        g.rect(181, 673, 660, 80, 25, 0xdbe5ff, 72);
        for i in 0..11 {
            let x = 198 + i as i32 * 58;
            if self.hovered == i {
                g.rect(x - 38, 631, 125, 34, 10, 0x141c31, 242);
                g.text(
                    x - 25,
                    638,
                    fmt(format_args!(
                        "F{}   {}",
                        if i == 10 { 12 } else { i + 1 },
                        APPS[i]
                    ))
                    .str(),
                    0,
                    WHITE,
                );
            }
            g.icon(x, if self.hovered == i { 683 } else { 688 }, i);
            if self.windows[i].desk == self.space {
                g.rect(x + 20, 739, 6, 6, 3, WHITE, 256)
            }
        }
    }
}
