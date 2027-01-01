use crate::gfx::{fmt, FmtBuf, Surface, ACC, WHITE};
use crate::proto::*;

pub const TITLE_H: i32 = 48;

fn app_name(i: usize) -> &'static str {
    match i {
        0 => "Files",
        1 => "Writer",
        2 => "Terminal",
        3 => "Settings",
        4 => "Tasks",
        5 => "Software",
        6 => "Monitor",
        7 => "Alerts",
        8 => "Player",
        9 => "Network",
        _ => "Search",
    }
}

fn fault_label(code: u8) -> &'static str {
    match code {
        0 => "ok",
        2 => "invalid instruction",
        3 => "protection fault",
        4 => "memory fault",
        5 => "timeout",
        _ => "stopped",
    }
}

fn theme_accent(theme: u8, dark: bool) -> u32 {
    match (theme, dark) {
        (2, false) => 0x1c7c85,
        (2, true) => 0x5dd4c7,
        (_, true) => 0x8bb4ff,
        _ => 0x3458c9,
    }
}

pub fn client_bg(app_id: u8, theme: u8) -> u32 {
    let dark = theme == 1 || app_id == 2;
    if dark {
        if app_id == 2 {
            0x101524
        } else {
            0x161c30
        }
    } else {
        0xf7f9fe
    }
}

fn fit<'a>(g: &Surface, s: &'a str, max: i32) -> &'a str {
    let mut width = 0;
    for (i, b) in s.bytes().enumerate() {
        width += g.glyph_entry(0, b).advance as i32;
        if width > max {
            return &s[..i];
        }
    }
    s
}

struct Bitmaps {
    width: usize,
    height: usize,
    count: usize,
    pixels: [u8; 2048],
}

impl Bitmaps {
    fn parse(s: &str) -> Option<Self> {
        let mut words = s.lines().flat_map(|line| {
            line.split('#')
                .next()
                .unwrap_or("")
                .split_ascii_whitespace()
        });
        let mut result = Self {
            width: 0,
            height: 0,
            count: 0,
            pixels: [0; 2048],
        };
        let mut i = 0;
        while let Some(tag) = words.next() {
            if tag != "P1" && tag != "p1" {
                return None;
            }
            let w = words.next()?.parse::<usize>().ok()?;
            let h = words.next()?.parse::<usize>().ok()?;
            if !(1..=128).contains(&w) || !(1..=96).contains(&h) {
                return None;
            }
            if i != 0 && (w != result.width || h != result.height) {
                return None;
            }
            result.width = w;
            result.height = h;
            let end = i + w * h;
            while i < end {
                for b in words.next()?.bytes() {
                    if i == end || !matches!(b, 48 | 49) {
                        return None;
                    }
                    *result.pixels.get_mut(i)? = b - 48;
                    i += 1;
                }
            }
            result.count += 1;
        }
        if result.count == 0 {
            None
        } else {
            Some(result)
        }
    }

    fn frames(&self) -> u64 {
        self.count as u64
    }

    fn paint(&self, g: &mut Surface, x: i32, y: i32, n: u64, max_w: usize, max_h: usize) {
        let zoom = (max_w / self.width).min(max_h / self.height) as i32;
        let x = x - self.width as i32 * zoom / 2;
        let y = y - self.height as i32 * zoom / 2;
        let first = (n % self.frames()) as usize * self.width * self.height;
        for i in 0..self.width * self.height {
            let color = if self.pixels[first + i] == 0 {
                0xf4f6ff
            } else {
                0x101521
            };
            g.rect(
                x + (i % self.width) as i32 * zoom,
                y + (i / self.width) as i32 * zoom,
                zoom,
                zoom,
                0,
                color,
                256,
            );
        }
    }
}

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

fn settings_rows(scale_pct: usize) -> SettingsRows {
    let sc = scale_pct.max(100) as i32;
    let s = |v: i32| (v * sc + 50) / 100;
    let appearance = (TITLE_H + 14 + s(30)).max(96);
    let access = appearance + s(106);
    let first = access + s(32) - 4;
    let services = access + s(116);
    let display = services + s(134);
    let scale = display + s(42);
    let resolution = scale + s(32) + s(12);
    let note = resolution + s(32) + s(12);
    SettingsRows {
        appearance,
        access,
        toggles: [first, first + s(38)],
        services,
        display,
        scale,
        resolution,
        note,
        height: s(32),
        end: note + s(30),
    }
}

fn settings_scroll_max(snap: &GuiSnapshot) -> i32 {
    (settings_rows(snap.scale_pct as usize).end + 12 - snap.win_h).max(0)
}

fn visible_file_nth(snap: &GuiSnapshot, row: usize) -> Option<usize> {
    let want_trash = snap.trash != 0;
    snap.files
        .iter()
        .enumerate()
        .filter(|(_, f)| f.name_len > 0 && f.trash() == want_trash)
        .nth(row)
        .map(|(j, _)| j)
}

fn match_at(snap: &GuiSnapshot, i: usize) -> bool {
    let q = snap.query_str();
    if i < 11 {
        let name = app_name(i);
        q.is_empty()
            || name
                .as_bytes()
                .windows(q.len())
                .any(|a| a.eq_ignore_ascii_case(q.as_bytes()))
    } else {
        let f = &snap.files[i - 11];
        if f.trash() || f.name_len == 0 {
            return false;
        }
        if !q.is_empty()
            && f.data_str()
                .as_bytes()
                .windows(q.len())
                .any(|a| a.eq_ignore_ascii_case(q.as_bytes()))
        {
            return true;
        }
        q.is_empty()
            || f.name_str()
                .as_bytes()
                .windows(q.len())
                .any(|a| a.eq_ignore_ascii_case(q.as_bytes()))
    }
}

fn matches_count(snap: &GuiSnapshot) -> usize {
    (0..19).filter(|&i| match_at(snap, i)).count()
}

fn matches_nth(snap: &GuiSnapshot, idx: usize) -> Option<usize> {
    (0..19).filter(|&i| match_at(snap, i)).nth(idx)
}

pub fn paint_app(snap: &GuiSnapshot, g: &mut Surface) {
    let i = snap.app_id as usize;
    let dark = snap.theme == 1 || i == 2;
    let accent = theme_accent(snap.theme, dark);
    let (c, sub) = if dark {
        (0xf2f5fc, 0x9ba9c6)
    } else {
        (0x172038, 0x5b6a88)
    };
    let w = snap.win_w;
    let win_h = snap.win_h;
    let sc = g.scale_pct as i32;
    let s = |v: i32| (v * sc + 50) / 100;
    let a = 24;
    let b = 14;
    let row = |j: usize| s(52) + j as i32 * s(36);
    let foot_y = (win_h - TITLE_H) - s(38);

    match i {
        0 => paint_files(snap, g, 0, -TITLE_H, w, win_h, c, sub, accent),
        1 | 2 => {
            let f = &snap.files[(snap.doc as usize).min(7)];
            let (text_s, pos) = if i == 1 {
                (f.data_str(), snap.cursor as usize)
            } else {
                (snap.output_str(), usize::MAX)
            };
            let header = if i == 1 { f.name_str() } else { "Luma shell" };
            g.text(a, b, header, 1, accent);
            let mut u = a;
            let mut v = row(0);
            let line_h = s(21);
            let bottom_limit = foot_y - s(26);
            let max_lines = ((bottom_limit - row(0)) / line_h).max(1);
            if i == 1 {
                let mut col = a;
                let mut lines = 0;
                for ch in text_s.bytes().take(pos).chain([0]) {
                    if col > w - 44 {
                        col = a;
                        lines += 1;
                    }
                    if ch == 10 {
                        col = a;
                        lines += 1;
                    } else if ch != 0 {
                        col += g.glyph_entry(0, ch).advance as i32;
                    }
                }
                v -= (lines - (max_lines - 1)).max(0) * line_h;
            }
            for (j, ch) in text_s.bytes().chain([0]).enumerate() {
                if u > w - 44 {
                    u = a;
                    v += line_h;
                }
                if v > bottom_limit {
                    break;
                }
                if v < row(0) {
                    if ch == 10 {
                        u = a;
                        v += line_h;
                    } else if ch != 0 {
                        u += g.glyph_entry(0, ch).advance as i32;
                    }
                    continue;
                }
                if j == pos {
                    g.rect(u, v, 2, s(19), 1, accent, 256);
                }
                if ch == 10 {
                    u = a;
                    v += line_h;
                } else if ch != 0 {
                    u = g.text(u, v, &text_s[j..j + 1], 0, c);
                }
            }
            g.divider(18, foot_y - 10, w - 36, sub, 40);
            if i == 2 {
                g.card(18, foot_y - 4, w - 36, 30, 8, 0x1a2238, 256, accent, 55);
                let line = fmt::<96>(format_args!("> {}_", snap.cmd_str()));
                g.text(a + 4, foot_y + 1, line.str(), 0, 0x6ee7c0);
            } else {
                let state = if snap.dirty_doc != 0 {
                    "Unsaved"
                } else {
                    "Saved"
                };
                let full = fmt::<96>(format_args!(
                    "{}  /  {}  /  {}/2048 B  /  cur {}  /  Ctrl+Z/Y/S",
                    state,
                    snap.store_status_str(),
                    text_s.len(),
                    pos
                ));
                let max_w = (w - 48).max(80);
                let foot_s = if g.text_width(full.str(), 0) <= max_w {
                    full
                } else {
                    let mid = fmt::<96>(format_args!(
                        "{}  /  {}/2048 B  /  cur {}  /  ^Z/^Y/^S",
                        state,
                        text_s.len(),
                        pos
                    ));
                    if g.text_width(mid.str(), 0) <= max_w {
                        mid
                    } else {
                        fmt::<96>(format_args!("{}  /  {}/2048 B", state, text_s.len()))
                    }
                };
                g.text(
                    a,
                    foot_y + 2,
                    foot_s.str(),
                    0,
                    if snap.dirty_doc != 0 { accent } else { sub },
                );
            }
        }
        3 => paint_settings(snap, g, 0, -TITLE_H, w, win_h, c, sub, accent),
        5 if snap.packages != 0 => {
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
                g.card(18, ry - 6, w - 36, 34, 10, card_bg, 256, sub, 28);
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
                let bin_sz = if j == 0 {
                    snap.calc_size
                } else {
                    snap.words_size
                };
                let sz = fmt::<32>(format_args!("{} B", bin_sz));
                g.text(w - 180, ry, sz.str(), 0, sub);
                let inst = snap.installed[j] != 0;
                let act = if inst { "Remove" } else { "Install" };
                g.button(
                    w - 102,
                    ry - 2,
                    74,
                    26,
                    8,
                    act,
                    if inst { 0x3b2a3c } else { accent },
                    if inst { 190 } else { 245 },
                    WHITE,
                    sub,
                    24,
                );
            }
            g.text(a, foot_y - 26, "Run installed commands in Terminal.", 0, sub);
            g.text(a, foot_y, snap.store_status_str(), 0, sub);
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
                let desk = snap.windows_desk[j] as usize;
                if j % 2 == 0 {
                    g.rect(18, ry - 5, w - 36, 30, 8, sub, 16);
                }
                g.text(a, ry, app_name(j), 0, c);
                let status = if i == 5 {
                    if j == 5 || j == 7 {
                        "Required"
                    } else if snap.enabled[j] != 0 {
                        "Enabled"
                    } else {
                        "Disabled"
                    }
                } else {
                    match desk {
                        0 => "Desk 01",
                        1 => "Desk 02",
                        _ => "Closed",
                    }
                };
                g.text(
                    a + 185,
                    ry,
                    status,
                    0,
                    if i == 5 && snap.enabled[j] != 0 {
                        accent
                    } else {
                        sub
                    },
                );
                if i == 4 && desk < 2 {
                    g.text(w - 76, ry, "End", 0, accent);
                }
            }
        }
        6 => {
            let canvas_kib = (snap.screen_w as usize) * (snap.screen_h as usize) * 4 / 1024;
            let open_cnt = snap.windows_desk.iter().filter(|&&d| d < 2).count();
            let gui_runs: u32 = snap.gui_runs.iter().sum();
            let gui_crashes: u32 = snap.gui_crashes.iter().sum();
            let stats: [FmtBuf<96>; 9] = [
                fmt(format_args!(
                    "Display resolution     {} x {}",
                    snap.screen_w, snap.screen_h
                )),
                fmt(format_args!(
                    "Conventional memory at boot     {} KiB",
                    snap.ram_kib
                )),
                fmt(format_args!("Framebuffer canvas     {} KiB", canvas_kib)),
                fmt(format_args!(
                    "Online CPUs     {}",
                    if snap.smp_online != 0 { 2 } else { 1 }
                )),
                fmt(format_args!("PIT ticks     {}", snap.ticks)),
                fmt(format_args!("Compositions     {}", snap.frames)),
                fmt(format_args!("Open windows     {}", open_cnt)),
                fmt(format_args!(
                    "User procs     calc {}/{} ({})  wc {}/{} ({})",
                    snap.proc_runs[0],
                    snap.proc_crashes[0],
                    fault_label(snap.proc_fault[0]),
                    snap.proc_runs[1],
                    snap.proc_crashes[1],
                    fault_label(snap.proc_fault[1])
                )),
                fmt(format_args!(
                    "Ring-3 GUI     runs {}  crashes {}",
                    gui_runs, gui_crashes
                )),
            ];
            g.text(a, b, "System telemetry", 1, accent);
            for (j, st) in stats.iter().enumerate() {
                let ry = row(j);
                if ry + 25 > (win_h - TITLE_H) - 10 {
                    break;
                }
                let card_bg = if dark { 0x1e2640 } else { 0xedf1fa };
                g.border_rect(18, ry - 5, w - 36, 30, 9, card_bg, 220, sub, 22);
                g.text(a + 6, ry, st.str(), 0, c);
            }
        }
        7 => {
            let label = if snap.notice_count == 0 {
                "No notifications"
            } else {
                "Click to dismiss   /   Space clears all"
            };
            g.text(24, 14, label, 0, sub);
            let client_h = win_h - TITLE_H;
            let count = (snap.notice_count as usize).min(6);
            for k in 0..count {
                let v = 98 - TITLE_H + k as i32 * 56;
                if v + 48 > client_h - 14 {
                    break;
                }
                let blue = 0x3b66e8u32;
                g.card(18, v, w - 36, 48, 12, blue, 26, blue, 52);
                g.rect(34, v + 20, 8, 8, 4, blue, 256);
                let ns = snap.notice_str(k);
                let max_chars = ((w - 96) / 7).max(20) as usize;
                g.text(52, v + 14, &ns[..ns.len().min(max_chars)], 0, c);
            }
        }
        8 => {
            let f = &snap.files[(snap.doc as usize).min(7)];
            let parsed = if !f.trash() && f.name_len > 0 {
                Bitmaps::parse(f.data_str())
            } else {
                None
            };
            if let Some(m) = parsed {
                g.text(a, b, f.name_str(), 1, c);
                let stage_h = (foot_y - row(0) - 16).max(200);
                g.border_rect(a, row(0), w - 48, stage_h, 14, 0x12192e, 256, sub, 40);
                m.paint(g, w / 2, row(0) + stage_h / 2, snap.frame, 432, 240);
                let action = if m.frames() == 1 {
                    "Still image"
                } else if snap.playing != 0 {
                    "Space to pause"
                } else {
                    "Space to play"
                };
                let status = fmt::<96>(format_args!(
                    "{} of {}    /    {}",
                    snap.frame % m.frames() + 1,
                    m.frames(),
                    action
                ));
                g.text(a, foot_y, status.str(), 0, c);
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
            let up = snap.online != 0;
            let card_bg = if dark { 0x1e2640 } else { 0xedf1fa };
            g.border_rect(
                18,
                b + 8,
                w - 36,
                56,
                12,
                card_bg,
                256,
                if up { 0x2ec49c } else { sub },
                if up { 100 } else { 32 },
            );
            g.rect(
                a + 8,
                b + 29,
                10,
                10,
                5,
                if up { 0x2ec49c } else { 0x8a95ad },
                256,
            );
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
            g.border_rect(18, b + 82, w - 36, 56, 12, card_bg, 256, sub, 28);
            let rep = fmt::<96>(format_args!(
                "Enter   /   Echo 127.0.0.1      Replies {}",
                snap.packets
            ));
            g.text(a + 8, b + 99, rep.str(), 0, accent);

            // Virtio-Net / smoltcp status card
            let nic_y = b + 156;
            if nic_y + 110 <= (win_h - TITLE_H) - 12 {
                let nic_status = match snap.net_status_code {
                    3 => "Virtio-Net Online",
                    2 => "DHCP Configured",
                    1 => "Virtio-Net Attached",
                    _ => "Loopback",
                };
                g.border_rect(18, nic_y, w - 36, 108, 12, card_bg, 256, sub, 28);
                let l1 = fmt::<96>(format_args!("NIC Status   /   {}", nic_status));
                g.text(a + 8, nic_y + 14, l1.str(), 1, c);
                if snap.net_attached != 0 {
                    let l2 = fmt::<96>(format_args!(
                        "MAC {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}   /   TX {}   RX {}",
                        snap.net_mac[0],
                        snap.net_mac[1],
                        snap.net_mac[2],
                        snap.net_mac[3],
                        snap.net_mac[4],
                        snap.net_mac[5],
                        snap.net_tx,
                        snap.net_rx
                    ));
                    g.text(a + 8, nic_y + 46, l2.str(), 0, sub);
                    let l3 = fmt::<96>(format_args!(
                        "IP {}.{}.{}.{}/{}   GW {}.{}.{}.{}   DNS {}.{}.{}.{}",
                        snap.net_ip[0],
                        snap.net_ip[1],
                        snap.net_ip[2],
                        snap.net_ip[3],
                        snap.net_prefix,
                        snap.net_gw[0],
                        snap.net_gw[1],
                        snap.net_gw[2],
                        snap.net_gw[3],
                        snap.net_dns[0],
                        snap.net_dns[1],
                        snap.net_dns[2],
                        snap.net_dns[3],
                    ));
                    g.text(a + 8, nic_y + 72, l3.str(), 0, accent);
                } else {
                    g.text(
                        a + 8,
                        nic_y + 48,
                        "Virtio-Net device not attached (offline loopback active)",
                        0,
                        sub,
                    );
                }
            }
        }
        _ => {
            g.border_rect(
                18,
                b - 4,
                w - 36,
                36,
                10,
                if dark { 0x1f2842 } else { 0xedf1fa },
                256,
                accent,
                85,
            );
            let qline = fmt::<96>(format_args!("Find   /   {}_", snap.query_str()));
            g.text(a + 4, b + 3, qline.str(), 1, accent);
            let skip_n = (snap.choice as usize).saturating_sub(8);
            let mut idx = 0usize;
            for j in 0..9 {
                let Some(n) = matches_nth(snap, skip_n + j) else {
                    break;
                };
                let ry = row(j);
                if ry + 24 > (win_h - TITLE_H) - 10 {
                    break;
                }
                if idx == (snap.choice as usize).min(8) {
                    g.border_rect(18, ry - 5, w - 36, 32, 9, accent, 38, accent, 70);
                }
                let lbl = if n < 11 {
                    app_name(n)
                } else {
                    snap.files[n - 11].name_str()
                };
                g.text(a + 4, ry, lbl, 0, c);
                idx += 1;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_files(
    snap: &GuiSnapshot,
    g: &mut Surface,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    c: u32,
    sub: u32,
    accent: u32,
) {
    let sc = g.scale_pct as i32;
    let s = |v: i32| (v * sc + 50) / 100;
    let dark = snap.theme == 1;
    let soft = if dark { 0x222c47 } else { 0xe9eef9 };
    let card = if dark { 0x1a2238 } else { 0xfefeff };
    let active = if dark { 0x2f4884 } else { 0xdbe7ff };
    let foot_h = s(54);
    let foot_top = y + h - foot_h;
    let insp_w = (w * 34 / 100).clamp(s(216).min(w / 2), s(360).min(w / 2));
    let list_w = (w - insp_w - 44).max(120);
    let want_trash = snap.trash != 0;

    let bar_y = y + s(56);
    let btn_h = s(31);
    let trash_lbl = if want_trash { "< Home" } else { "Trash  T" };
    let trash_w = g.text_width(trash_lbl, 0) + s(24);
    g.button(x + 16, bar_y, trash_w, btn_h, 9, trash_lbl, soft, 256, accent, sub, 30);
    let new_x = x + 16 + trash_w + 8;
    let new_lbl = "+  New file";
    let new_w = g.text_width(new_lbl, 0) + s(24);
    if !want_trash {
        g.button(new_x, bar_y, new_w, btn_h, 9, new_lbl, 0x3864e6, 256, WHITE, 0x8fb4ff, 95);
    }
    let used_count = snap.files.iter().filter(|f| f.name_len > 0).count();
    let slot_info = fmt::<64>(format_args!(
        "{}  /  {} of 8",
        snap.store_status_str(),
        used_count
    ));
    let sw = g.text_width(slot_info.str(), 0);
    let min_slot_x = if want_trash { new_x } else { new_x + new_w + 10 };
    if x + w - sw - 20 >= min_slot_x {
        g.text(
            x + w - sw - 20,
            bar_y + (btn_h - s(18)) / 2,
            slot_info.str(),
            0,
            sub,
        );
    }

    let list_y0 = bar_y + btn_h + s(13);
    let row_step = s(36);
    let row_h = s(32);
    let mut k = 0i32;
    for (j, f) in snap.files.iter().enumerate() {
        if f.name_len == 0 || f.trash() != want_trash {
            continue;
        }
        let v = list_y0 + row_step * k;
        k += 1;
        if v + row_h > foot_top - 10 {
            break;
        }
        if j == snap.sel as usize {
            g.border_rect(x + 16, v, list_w, row_h, 10, active, 256, accent, 85);
        } else if (k - 1) % 2 == 0 {
            g.rect(x + 16, v, list_w, row_h, 9, soft, 70);
        }
        let col = if f.locked() {
            3
        } else if f.compressed() {
            4
        } else {
            0
        };
        let ic_w = s(14).min(row_h - 8);
        let ic_h = s(18).min(row_h - 6);
        g.rect(x + 26, v + (row_h - ic_h) / 2, ic_w, ic_h, 3, ACC[col], 256);
        let n = if f.compressed() {
            f.packed_len as usize
        } else {
            f.data_len as usize
        };
        let btxt = fmt::<32>(format_args!("{} B", n));
        let bw = g.text_width(btxt.str(), 0);
        let name_x = x + 32 + ic_w;
        let name_max = (list_w - (name_x - (x + 16)) - bw - 20).max(20);
        g.text(
            name_x,
            v + (row_h - s(18)) / 2,
            fit(g, f.name_str(), name_max),
            0,
            c,
        );
        g.text(x + 16 + list_w - bw - 12, v + (row_h - s(18)) / 2, btxt.str(), 0, sub);
    }
    if k == 0 {
        g.text(
            x + 24,
            list_y0 + 18,
            if want_trash {
                "Trash is empty"
            } else {
                "Choose New file to begin"
            },
            0,
            sub,
        );
    }

    let px = x + w - insp_w - 16;
    let py = list_y0;
    let ph = (foot_top - py - 14).max(160);
    let f = &snap.files[(snap.sel as usize).min(7)];
    let selected = f.name_len > 0 && f.trash() == want_trash;
    g.border_rect(px, py, insp_w, ph, 14, soft, 256, sub, 38);
    if selected {
        let meta_h = s(96).min(ph / 2);
        let preview_h = (ph - meta_h - 14).max(60);
        g.border_rect(px + 12, py + 12, insp_w - 24, preview_h, 10, card, 256, sub, 24);
        if let Some(image) = Bitmaps::parse(f.data_str()) {
            image.paint(
                g,
                px + insp_w / 2,
                py + 12 + preview_h / 2,
                0,
                (insp_w - 44).max(0) as usize,
                (preview_h - 20).max(0) as usize,
            );
        } else {
            let mut j = 0;
            let max_w = (insp_w - 48).max(40);
            let line_h = s(22);
            let max_lines = ((preview_h - 24) / line_h).max(1);
            for line in f.data_str().lines() {
                if j >= max_lines {
                    break;
                }
                let mut rest = line;
                loop {
                    if j >= max_lines {
                        break;
                    }
                    let mut part = fit(g, rest, max_w);
                    let mut next_start = part.len();
                    if part.len() < rest.len() {
                        if let Some(sp) = part.bytes().rposition(|b| b == b' ') {
                            if sp > 0 {
                                part = &rest[..sp];
                                next_start = sp + 1;
                            }
                        }
                    }
                    g.text(
                        px + 22,
                        py + 20 + j * line_h,
                        part,
                        0,
                        if j == 0 { accent } else { c },
                    );
                    j += 1;
                    if next_start >= rest.len() {
                        break;
                    }
                    rest = rest[next_start..].trim_start_matches(' ');
                    if rest.is_empty() {
                        break;
                    }
                }
            }
            if f.data_len == 0 {
                g.text(px + 22, py + 24, "Empty document", 0, sub);
            }
        }
        let meta_y = py + preview_h + 18;
        if meta_y + s(20) <= py + ph - 4 {
            g.text(px + 14, meta_y, fit(g, f.name_str(), insp_w - 28), 0, c);
        }
        if meta_y + s(44) <= py + ph - 4 {
            g.text(
                px + 14,
                meta_y + s(24),
                fit(
                    g,
                    if f.locked() {
                        "Read only"
                    } else if f.compressed() {
                        "Compressed text"
                    } else {
                        "Editable document"
                    },
                    insp_w - 28,
                ),
                0,
                sub,
            );
        }
        if meta_y + s(68) <= py + ph - 4 {
            let stats = fmt::<48>(format_args!(
                "{} words  /  {} B",
                f.data_str().split_ascii_whitespace().count(),
                f.data_len
            ));
            g.text(px + 14, meta_y + s(48), fit(g, stats.str(), insp_w - 28), 0, sub);
        }
    } else {
        g.text(px + 22, py + 28, fit(g, "Select a file", insp_w - 36), 0, sub);
    }

    g.divider(x + 16, foot_top - 8, w - 32, sub, 42);
    let ab_h = s(34).min(foot_h - 10);
    if snap.mode != 0 {
        let label = match snap.mode {
            b'd' => "Copy to",
            b'r' => "Move to",
            _ => "New file",
        };
        g.text(x + 20, foot_top + (ab_h - s(18)) / 2, label, 0, sub);
        let field_x = x + 28 + g.text_width(label, 0);
        let apply_w = s(86);
        g.card(
            field_x,
            foot_top + 2,
            (x + w - apply_w - 24 - field_x).max(60),
            ab_h,
            9,
            card,
            256,
            accent,
            80,
        );
        let nf = fmt::<40>(format_args!("{}_", snap.name_str()));
        g.text(field_x + 10, foot_top + (ab_h - s(18)) / 2, nf.str(), 0, c);
        g.button(
            x + w - apply_w - 16,
            foot_top + 2,
            apply_w,
            ab_h,
            10,
            "Apply",
            0x3864e6,
            256,
            WHITE,
            0x8fb4ff,
            95,
        );
    } else if selected {
        let labels = [
            if want_trash { "Restore" } else { "Open" },
            "Move",
            "Copy",
            if f.compressed() { "Unpack" } else { "Pack" },
            if f.locked() { "Unlock" } else { "Lock" },
            if want_trash { "Erase" } else { "Trash" },
        ];
        let step = (w - 32) / 6;
        for (j, label) in labels.iter().enumerate() {
            if want_trash && matches!(j, 1..=3) {
                continue;
            }
            let u = x + 16 + step * j as i32;
            let bw = step - 6;
            let danger = j == 5;
            g.button(
                u,
                foot_top + 2,
                bw,
                ab_h,
                10,
                label,
                if danger && dark {
                    0x3a2029
                } else if danger {
                    0xfbe9ec
                } else {
                    soft
                },
                256,
                if danger {
                    if dark { 0xff9ea3 } else { 0xb53143 }
                } else {
                    accent
                },
                if danger { 0xd96b78 } else { sub },
                if danger { 70 } else { 28 },
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_settings(
    snap: &GuiSnapshot,
    g: &mut Surface,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    c: u32,
    sub: u32,
    accent: u32,
) {
    let dark = snap.theme == 1;
    let card = if dark { 0x1f2842 } else { 0xedf1fa };
    let top = y + TITLE_H;
    let bot = y + h - 12;
    let rows = settings_rows(snap.scale_pct as usize);
    let scroll = snap.set_scroll.min(settings_scroll_max(snap));
    let oy = y - scroll;
    let sc = g.scale_pct as i32;
    let s = |v: i32| (v * sc + 50) / 100;
    let visible = |vy: i32, vh: i32| vy >= top && vy + vh <= bot;
    const BLUE: u32 = 0x3b66e8;

    if visible(oy + TITLE_H + 14, s(24)) {
        g.text(x + 24, oy + TITLE_H + 14, "Appearance", 2, c);
    }
    let card_w = (w - 64) / 3;
    if visible(oy + rows.appearance, s(92)) {
        for (i, label) in ["Daylight", "Night", "Lagoon"].iter().enumerate() {
            let a = x + 20 + (card_w + 12) * i as i32;
            let v = oy + rows.appearance;
            let active = snap.theme as usize == i;
            g.border_rect(
                a,
                v,
                card_w,
                s(92),
                14,
                if active { accent } else { card },
                if active { 34 } else { 256 },
                if active { accent } else { sub },
                if active { 140 } else { 30 },
            );
            g.rect(
                a + 14,
                v + 16,
                card_w - 28,
                s(32),
                8,
                [0x4c6ef5, 0x28294a, 0x2a8c8f][i],
                256,
            );
            let lt = fmt::<32>(format_args!("{}   {}", i + 1, label));
            g.text(a + 14, v + s(58), lt.str(), 0, c);
            if active {
                g.text(a + card_w - s(62), v + s(58), "Active", 0, accent);
            }
        }
    }
    let ay = oy + rows.access;
    if visible(ay, s(22)) {
        g.text(x + 24, ay, "Accessibility", 1, c);
    }
    for (j, (label, on)) in [
        ("4    Reduce motion", snap.reduced != 0),
        ("5    Large pointer", snap.large != 0),
    ]
    .iter()
    .enumerate()
    {
        let v = oy + rows.toggles[j] + 4;
        if visible(v - 4, s(32)) {
            g.card(x + 20, v - 4, w - 40, s(32), 9, card, 200, sub, 24);
            g.text(x + 32, v + s(2), label, 0, c);
            let tx = x + w - s(76);
            g.toggle(tx, v, s(44), s(22), *on, BLUE);
        }
    }
    let sy = oy + rows.services;
    if visible(sy, 2) {
        g.divider(x + 24, sy, w - 48, sub, 48);
    }
    if visible(sy + s(10), s(22)) {
        g.text(x + 24, sy + s(10), "System services", 1, c);
    }
    let val_x = x + s(240).min(w / 2);
    for (j, (label, value)) in [
        ("Storage", snap.store_status_str()),
        (
            "Network",
            if snap.online != 0 {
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
        let v = sy + s(40) + j as i32 * s(30);
        if visible(v, s(22)) {
            g.text(x + 26, v, label, 0, sub);
            g.text(val_x, v, value, 0, c);
        }
    }
    let dy = oy + rows.display;
    if visible(dy, 2) {
        g.divider(x + 24, dy, w - 48, sub, 48);
    }
    if visible(dy + s(10), s(24)) {
        let dl = fmt::<64>(format_args!(
            "Display   {}x{}   (Scale {}%)",
            snap.screen_w, snap.screen_h, snap.scale_pct
        ));
        g.text(x + 24, dy + s(10), dl.str(), 1, c);
    }
    let bh = rows.height;
    let r1 = oy + rows.scale;
    if visible(r1, bh) {
        let labels = ["Auto", "100%", "125%", "150%", "200%"];
        let step = (w - 40) / 5;
        for (k, label) in labels.iter().enumerate() {
            let bx = x + 20 + step * k as i32;
            let picked = snap.ui_scale as usize == k;
            g.button(
                bx,
                r1,
                step - 6,
                bh,
                8,
                label,
                if picked { BLUE } else { card },
                256,
                if picked { WHITE } else { c },
                if picked { 0x8fb4ff } else { sub },
                if picked { 130 } else { 30 },
            );
        }
    }
    let r2 = oy + rows.resolution;
    if visible(r2, bh) {
        let count = (snap.mode_count as usize).min(4) + 1;
        let step = (w - 40) / count as i32;
        for k in 0..count {
            let bx = x + 20 + step * k as i32;
            let (mw, mh) = if k == 0 { (0, 0) } else { snap.modes[k - 1] };
            let picked = snap.pref_w == mw && snap.pref_h == mh;
            let txt = if k == 0 {
                fmt::<24>(format_args!("Auto"))
            } else {
                fmt::<24>(format_args!("{}x{}", mw, mh))
            };
            g.button(
                bx,
                r2,
                step - 6,
                bh,
                8,
                txt.str(),
                if picked { BLUE } else { card },
                256,
                if picked { WHITE } else { c },
                if picked { 0x8fb4ff } else { sub },
                if picked { 130 } else { 30 },
            );
        }
    }
    let note_y = oy + rows.note;
    if visible(note_y, s(22)) {
        g.text(
            x + 24,
            note_y,
            "Saved resolution applies on restart (UEFI GOP). Up/Down scrolls.",
            0,
            sub,
        );
    }
    let content_h = rows.end - TITLE_H;
    let view_h = (bot - top).max(1);
    if content_h > view_h {
        let track_h = view_h - 16;
        let thumb_h = (track_h * view_h / content_h).max(28);
        let max_s = (content_h - view_h).max(1);
        let thumb_y = top + 8 + (track_h - thumb_h) * scroll / max_s;
        g.rect(x + w - 10, top + 8, 4, track_h, 2, sub, 30);
        g.rect(x + w - 10, thumb_y, 4, thumb_h, 2, accent, 165);
    }
}

pub fn handle_key(snap: &GuiSnapshot, sid: u32, code: u8, ipc_h: usize) {
    match snap.app_id {
        0 => {
            send_intent(ipc_h, sid, INTENT_FILE_KEY, code as u32, 0, &[]);
        }
        1 => {
            let f = &snap.files[(snap.doc as usize).min(7)];
            let p = snap.cursor as usize;
            match code {
                140 => {
                    send_intent(
                        ipc_h,
                        sid,
                        INTENT_WRITER_SET_CURSOR,
                        p.saturating_sub(1) as u32,
                        0,
                        &[],
                    );
                }
                141 => {
                    send_intent(
                        ipc_h,
                        sid,
                        INTENT_WRITER_SET_CURSOR,
                        (p + 1).min(f.data_len as usize) as u32,
                        0,
                        &[],
                    );
                }
                26 => {
                    send_intent(ipc_h, sid, INTENT_WRITER_UNDO, 0, 0, &[]);
                }
                25 => {
                    send_intent(ipc_h, sid, INTENT_WRITER_REDO, 0, 0, &[]);
                }
                19 => {
                    send_intent(ipc_h, sid, INTENT_WRITER_SAVE, 0, 0, &[]);
                }
                8 | 144 | 13 | 32..=126 => {
                    let (op, ch) = match code {
                        8 if p > 0 || f.locked() => (1u32, 0u8),
                        144 => (2u32, 0u8),
                        13 => (0u32, 10u8),
                        32..=126 => (0u32, code),
                        _ => return,
                    };
                    send_intent(ipc_h, sid, INTENT_WRITER_EDIT, op, p as u32, &[ch]);
                }
                _ => {}
            }
        }
        2 => {
            if code == 13 {
                send_intent(
                    ipc_h,
                    sid,
                    INTENT_TERMINAL_EXEC,
                    1,
                    0,
                    snap.cmd_str().as_bytes(),
                );
            } else if code == 8 {
                let n = (snap.cmd_len as usize).min(64);
                if n > 0 {
                    send_intent(
                        ipc_h,
                        sid,
                        INTENT_TERMINAL_CMD_EDIT,
                        0,
                        0,
                        &snap.cmd[..n - 1],
                    );
                }
            } else if (32..127).contains(&code) {
                let n = (snap.cmd_len as usize).min(64);
                if n < 64 {
                    let mut buf = [0u8; 64];
                    buf[..n].copy_from_slice(&snap.cmd[..n]);
                    buf[n] = code;
                    send_intent(ipc_h, sid, INTENT_TERMINAL_CMD_EDIT, 0, 0, &buf[..n + 1]);
                }
            }
        }
        3 => {
            if code == 52 {
                send_intent(ipc_h, sid, INTENT_SETTINGS_ACTION, 2, 0, &[]);
            } else if code == 53 {
                send_intent(ipc_h, sid, INTENT_SETTINGS_ACTION, 3, 0, &[]);
            } else if (49..=51).contains(&code) {
                send_intent(
                    ipc_h,
                    sid,
                    INTENT_SETTINGS_ACTION,
                    1,
                    (code - 49) as u32,
                    &[],
                );
            } else if code == 142 {
                let next = (snap.set_scroll - 36).max(0);
                send_intent(ipc_h, sid, INTENT_SETTINGS_ACTION, 4, next as u32, &[]);
            } else if code == 143 {
                let next = (snap.set_scroll + 36).min(settings_scroll_max(snap));
                send_intent(ipc_h, sid, INTENT_SETTINGS_ACTION, 4, next as u32, &[]);
            }
        }
        5 => match code {
            32 => {
                send_intent(ipc_h, sid, INTENT_SOFTWARE_ACTION, 1, 0, &[]);
            }
            49 | 50 if snap.packages != 0 => {
                send_intent(
                    ipc_h,
                    sid,
                    INTENT_SOFTWARE_ACTION,
                    2,
                    (code - 49) as u32,
                    &[],
                );
            }
            _ => {}
        },
        7 => {
            if code == 32 {
                send_intent(ipc_h, sid, INTENT_ALERT_ACTION, 1, 0, &[]);
            } else if code == 13 {
                send_intent(ipc_h, sid, INTENT_ALERT_ACTION, 2, 0, &[]);
            }
        }
        8 => {
            let f = &snap.files[(snap.doc as usize).min(7)];
            if !f.trash() && f.name_len > 0 {
                if let Some(m) = Bitmaps::parse(f.data_str()) {
                    match code {
                        32 if m.frames() > 1 => {
                            send_intent(ipc_h, sid, INTENT_PLAYER_ACTION, 1, 0, &[]);
                        }
                        140 => {
                            let nf = snap.frame.saturating_sub(1);
                            send_intent(ipc_h, sid, INTENT_PLAYER_ACTION, 2, nf as u32, &[]);
                        }
                        141 => {
                            let nf = (snap.frame + 1) % m.frames();
                            send_intent(ipc_h, sid, INTENT_PLAYER_ACTION, 2, nf as u32, &[]);
                        }
                        _ => {}
                    }
                }
            }
        }
        9 => {
            if code == 32 {
                send_intent(ipc_h, sid, INTENT_NETWORK_ACTION, 1, 0, &[]);
            } else if code == 13 && snap.online != 0 {
                send_intent(ipc_h, sid, INTENT_NETWORK_ACTION, 2, 0, &[]);
            }
        }
        10 => match code {
            13 => {
                send_intent(
                    ipc_h,
                    sid,
                    INTENT_SEARCH_ACTION,
                    2,
                    snap.choice as u32,
                    &[],
                );
            }
            142 => {
                send_intent(
                    ipc_h,
                    sid,
                    INTENT_SEARCH_ACTION,
                    3,
                    (snap.choice as u32).saturating_sub(1),
                    &[],
                );
            }
            143 => {
                let count = matches_count(snap);
                let next = (snap.choice as usize + 1).min(count.saturating_sub(1));
                send_intent(ipc_h, sid, INTENT_SEARCH_ACTION, 3, next as u32, &[]);
            }
            8 => {
                let n = (snap.query_len as usize).min(24);
                let new_len = n.saturating_sub(1);
                send_intent(
                    ipc_h,
                    sid,
                    INTENT_SEARCH_ACTION,
                    1,
                    0,
                    &snap.query[..new_len],
                );
            }
            32..=126 => {
                let n = (snap.query_len as usize).min(24);
                if n < 24 {
                    let mut buf = [0u8; 24];
                    buf[..n].copy_from_slice(&snap.query[..n]);
                    buf[n] = code;
                    send_intent(ipc_h, sid, INTENT_SEARCH_ACTION, 1, 0, &buf[..n + 1]);
                } else {
                    send_intent(ipc_h, sid, INTENT_SEARCH_ACTION, 1, 0, &snap.query[..n]);
                }
            }
            _ => {}
        },
        _ => {}
    }
}

pub fn handle_click(snap: &GuiSnapshot, sid: u32, a: i32, b: i32, ipc_h: usize) {
    let w = snap.win_w;
    let wh = snap.win_h;
    let row = ((b - 94).max(0) / 36) as usize;
    match snap.app_id {
        0 => {
            let sc = snap.scale_pct.max(100) as i32;
            let s = |v: i32| (v * sc + 50) / 100;
            let foot_h = s(54);
            let foot_top = wh - foot_h;
            if snap.mode != 0 {
                if b >= foot_top && a > w - s(106) {
                    send_intent(ipc_h, sid, INTENT_FILE_KEY, 13, 0, &[]);
                }
                return;
            }
            let insp_w = (w * 34 / 100).clamp(s(216).min(w / 2), s(360).min(w / 2));
            let list_right = w - insp_w - 28;
            let bar_y0 = s(56);
            let bar_y1 = bar_y0 + s(34);
            let list_y0 = bar_y1 + s(10);
            let row_step = s(36);
            let want_trash = snap.trash != 0;
            if (bar_y0..bar_y1).contains(&b) {
                let trash_w = s(92);
                let new_x = 16 + trash_w + 8;
                let new_w = s(108);
                if a >= 16 && a < 16 + trash_w {
                    send_intent(ipc_h, sid, INTENT_FILE_KEY, b't' as u32, 0, &[]);
                } else if !want_trash && a >= new_x && a < new_x + new_w {
                    send_intent(ipc_h, sid, INTENT_FILE_KEY, b'n' as u32, 0, &[]);
                }
            } else if b >= list_y0 && b < foot_top - 10 && a > 16 && a < list_right {
                let r = ((b - list_y0) / row_step) as usize;
                if let Some(j) = visible_file_nth(snap, r) {
                    if snap.sel as usize == j {
                        send_intent(ipc_h, sid, INTENT_FILE_KEY, 13, 0, &[]);
                    } else {
                        send_intent(ipc_h, sid, INTENT_FILE_SELECT, j as u32, 0, &[]);
                    }
                }
            } else if b >= foot_top && b < foot_top + s(38) && a >= 16 && a < w - 16 {
                let n = ((a - 16) / ((w - 32) / 6)) as usize;
                let actions = [13u8, b'r', b'd', b'c', b'p', 144];
                if let Some(&key) = actions.get(n) {
                    if !want_trash || matches!(n, 0 | 4 | 5) {
                        send_intent(ipc_h, sid, INTENT_FILE_KEY, key as u32, 0, &[]);
                    }
                }
            }
        }
        3 => {
            let sc = snap.scale_pct.max(100) as i32;
            let s = |v: i32| (v * sc + 50) / 100;
            let rows = settings_rows(snap.scale_pct as usize);
            let scroll = snap.set_scroll.min(settings_scroll_max(snap));
            let hit = |start: i32, height: i32| {
                let top = start - scroll;
                top >= TITLE_H && top + height <= wh - 12 && (top..top + height).contains(&b)
            };
            let column = |step: i32, gap: i32, count: usize| {
                let offset = a - 20;
                (offset >= 0 && offset < step * count as i32 && offset % step < step - gap)
                    .then(|| (offset / step) as usize)
            };
            if hit(rows.appearance, s(92)) {
                if let Some(col) = column((w - 64) / 3 + 12, 12, 3) {
                    send_intent(ipc_h, sid, INTENT_SETTINGS_ACTION, 1, col as u32, &[]);
                }
            } else if let Some(j) = rows.toggles.iter().position(|&v| hit(v, rows.height)) {
                if (20..w - 20).contains(&a) {
                    send_intent(ipc_h, sid, INTENT_SETTINGS_ACTION, 2 + j as u32, 0, &[]);
                }
            } else if hit(rows.scale, rows.height) {
                if let Some(col) = column((w - 40) / 5, 6, 5) {
                    send_intent(ipc_h, sid, INTENT_SETTINGS_ACTION, 5, col as u32, &[]);
                }
            } else if hit(rows.resolution, rows.height) {
                let n = (snap.mode_count as usize).min(4) + 1;
                if let Some(col) = column((w - 40) / n as i32, 6, n) {
                    let (mw, mh) = if col == 0 { (0, 0) } else { snap.modes[col - 1] };
                    let mut d = [0u8; 4];
                    d[0..2].copy_from_slice(&mw.to_le_bytes());
                    d[2..4].copy_from_slice(&mh.to_le_bytes());
                    send_intent(ipc_h, sid, INTENT_SETTINGS_ACTION, 6, col as u32, &d);
                }
            }
        }
        4 if b >= 94 && row < 10 => {
            send_intent(
                ipc_h,
                sid,
                INTENT_TASK_ACTION,
                row as u32,
                u32::from(a > w - 102),
                &[],
            );
        }
        5 if b < 94 => {
            send_intent(ipc_h, sid, INTENT_SOFTWARE_ACTION, 1, 0, &[]);
        }
        5 if snap.packages != 0 => {
            if row < 2 {
                send_intent(ipc_h, sid, INTENT_SOFTWARE_ACTION, 2, row as u32, &[]);
            }
        }
        5 if b >= 94 && row < 10 && row != 5 && row != 7 => {
            send_intent(ipc_h, sid, INTENT_SOFTWARE_ACTION, 3, row as u32, &[]);
        }
        7 if b >= 98 => {
            send_intent(
                ipc_h,
                sid,
                INTENT_ALERT_ACTION,
                2,
                ((b - 98) / 56) as u32,
                &[],
            );
        }
        8 => handle_key(snap, sid, 32, ipc_h),
        9 => handle_key(snap, sid, if b < 175 { 32 } else { 13 }, ipc_h),
        10 if b >= 94 && row < 9 => {
            let target = (snap.choice as usize).saturating_sub(8) + row;
            send_intent(ipc_h, sid, INTENT_SEARCH_ACTION, 2, target as u32, &[]);
        }
        _ => {}
    }
}
