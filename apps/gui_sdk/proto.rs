#![allow(dead_code)]

use super::services;

pub const DISP_MAGIC: u32 = 0x4C55_4D41;
pub const DISP_VERSION: u16 = 2;
pub const MAX_WIRE: usize = 128;
pub const HEADER_SIZE: usize = 16;

pub const OP_CREATE_SURFACE: u16 = 1;
pub const OP_COMMIT_DAMAGE: u16 = 2;
pub const OP_INPUT_KEY: u16 = 3;
pub const OP_INPUT_POINTER: u16 = 4;
pub const OP_WIN_CONTROL: u16 = 5;
pub const OP_CLOSE_SURFACE: u16 = 6;
pub const OP_APP_INTENT: u16 = 7;
pub const OP_CLIPBOARD_SET: u16 = 8;
pub const OP_CLIPBOARD_GET: u16 = 9;
pub const OP_WIN_GEOM: u16 = 10;
pub const OP_DND_EVENT: u16 = 11;

pub const EVENT_PAINT: u8 = 0;
pub const EVENT_KEY: u8 = 1;
pub const EVENT_CLICK: u8 = 2;
pub const EVENT_FAULT_PROBE: u8 = 3;
pub const EVENT_DND: u8 = 4;
pub const EVENT_WIN_GEOM: u8 = 5;

pub const INTENT_WRITER_EDIT: u8 = 1;
pub const INTENT_WRITER_UNDO: u8 = 2;
pub const INTENT_WRITER_REDO: u8 = 3;
pub const INTENT_WRITER_SAVE: u8 = 4;
pub const INTENT_WRITER_SET_CURSOR: u8 = 5;
pub const INTENT_FILE_KEY: u8 = 6;
pub const INTENT_FILE_SELECT: u8 = 7;
pub const INTENT_FILE_NAME_EDIT: u8 = 8;
pub const INTENT_TERMINAL_EXEC: u8 = 9;
pub const INTENT_TERMINAL_CMD_EDIT: u8 = 10;
pub const INTENT_SETTINGS_ACTION: u8 = 11;
pub const INTENT_TASK_ACTION: u8 = 12;
pub const INTENT_SOFTWARE_ACTION: u8 = 13;
pub const INTENT_ALERT_ACTION: u8 = 14;
pub const INTENT_PLAYER_ACTION: u8 = 15;
pub const INTENT_NETWORK_ACTION: u8 = 16;
pub const INTENT_SEARCH_ACTION: u8 = 17;
pub const INTENT_DESK_CLOSE_SELF: u8 = 18;
pub const INTENT_WRITER_PASTE: u8 = 19;
pub const INTENT_WRITER_CUT: u8 = 20;
pub const INTENT_WRITER_SELECT_ALL: u8 = 21;
pub const INTENT_FILE_PASTE: u8 = 22;
pub const INTENT_DND_OPEN_FILE: u8 = 23;
pub const INTENT_MONITOR_REFRESH: u8 = 24;
pub const INTENT_OPEN_APP: u8 = 25;

pub const CLIPBOARD_VA: usize = 0x1_00C0_0000;
pub const CLIPBOARD_OUT_VA: usize = 0x1_00C1_0000;
pub const CLIPBOARD_MAX: usize = 65536;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SnapFile {
    pub name: [u8; 24],
    pub data: [u8; 2048],
    pub name_len: u8,
    pub flags: u8,
    pub data_len: u16,
    pub packed_len: u16,
    pub display_row: u16,
}

impl SnapFile {
    pub fn name_str(&self) -> &str {
        let n = (self.name_len as usize).min(24);
        core::str::from_utf8(&self.name[..n]).unwrap_or("")
    }
    pub fn data_str(&self) -> &str {
        let n = (self.data_len as usize).min(2048);
        core::str::from_utf8(&self.data[..n]).unwrap_or("")
    }
    pub fn trash(&self) -> bool {
        self.flags & 1 != 0
    }
    pub fn locked(&self) -> bool {
        self.flags & 2 != 0
    }
    pub fn compressed(&self) -> bool {
        self.flags & 4 != 0
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GuiSnapshot {
    pub magic: u32,
    pub version: u16,
    pub app_id: u8,
    pub event_kind: u8,
    pub event_a: i32,
    pub event_b: i32,
    pub win_x: i32,
    pub win_y: i32,
    pub win_w: i32,
    pub win_h: i32,
    pub surf_w: i32,
    pub surf_h: i32,
    pub screen_w: i32,
    pub screen_h: i32,
    pub scale_pct: u16,
    pub theme: u8,
    pub focused: u8,
    pub reduced: u8,
    pub large: u8,
    pub online: u8,
    pub space: u8,
    pub smp_online: u8,
    pub store_status: u8,
    pub packages: u8,
    pub playing: u8,
    pub sel: u8,
    pub doc: u8,
    pub dirty_doc: u8,
    pub trash: u8,
    pub mode: u8,
    pub choice: u8,
    pub ui_scale: u8,
    pub mode_count: u8,
    pub name_len: u8,
    pub query_len: u8,
    pub cmd_len: u8,
    pub notice_count: u8,
    pub cursor: u16,
    pub output_len: u16,
    pub pref_w: u16,
    pub pref_h: u16,
    pub ram_kib: u32,
    pub set_scroll: i32,
    pub calc_size: u32,
    pub words_size: u32,
    pub ticks: u64,
    pub frames: u64,
    pub packets: u64,
    pub frame: u64,
    pub net_attached: u8,
    pub net_dhcp_ok: u8,
    pub net_prefix: u8,
    pub net_status_code: u8,
    pub net_mac: [u8; 6],
    pub net_ip: [u8; 4],
    pub net_gw: [u8; 4],
    pub net_dns: [u8; 4],
    pub _net_pad: [u8; 2],
    pub net_tx: u64,
    pub net_rx: u64,
    pub proc_runs: [u32; 2],
    pub proc_crashes: [u32; 2],
    pub proc_fault: [u8; 2],
    pub _hp1: [u8; 2],
    pub gui_runs: [u32; 11],
    pub gui_crashes: [u32; 11],
    pub gui_fault: [u8; 11],
    pub _hp2: u8,
    pub windows_desk: [u8; 11],
    pub enabled: [u8; 11],
    pub installed: [u8; 2],
    pub modes: [(u16, u16); 16],
    pub name: [u8; 24],
    pub query: [u8; 24],
    pub cmd: [u8; 64],
    pub output: [u8; 512],
    pub notices: [[u8; 64]; 6],
    pub notice_lens: [u8; 6],
    pub _npad: [u8; 2],
    pub files: [SnapFile; 8],
    pub clip_seq: u32,
    pub clip_len: u32,
    pub vmm_used: u32,
    pub vmm_total: u32,
    pub writer_sel_all: u8,
    pub last_damage_pct: u8,
    pub dnd_kind: u8,
    pub dnd_src: u8,
    pub dnd_len: u8,
    pub file_sort: u8,
    pub file_page: u8,
    pub file_pages: u8,
    pub dnd_data: [u8; 96],
}

const _: () = assert!(core::mem::size_of::<GuiSnapshot>() <= 32768);

impl GuiSnapshot {
    pub fn name_str(&self) -> &str {
        let n = (self.name_len as usize).min(24);
        core::str::from_utf8(&self.name[..n]).unwrap_or("")
    }
    pub fn query_str(&self) -> &str {
        let n = (self.query_len as usize).min(24);
        core::str::from_utf8(&self.query[..n]).unwrap_or("")
    }
    pub fn cmd_str(&self) -> &str {
        let n = (self.cmd_len as usize).min(64);
        core::str::from_utf8(&self.cmd[..n]).unwrap_or("")
    }
    pub fn output_str(&self) -> &str {
        let n = (self.output_len as usize).min(512);
        core::str::from_utf8(&self.output[..n]).unwrap_or("")
    }
    pub fn notice_str(&self, i: usize) -> &str {
        if i >= (self.notice_count as usize).min(6) {
            return "";
        }
        let n = (self.notice_lens[i] as usize).min(64);
        core::str::from_utf8(&self.notices[i][..n]).unwrap_or("")
    }
    pub fn store_status_str(&self) -> &'static str {
        match self.store_status {
            1 => "Local disk",
            2 => "Save disabled",
            _ => "RAM only",
        }
    }
    pub fn dnd_slice(&self) -> &[u8] {
        let n = (self.dnd_len as usize).min(96);
        &self.dnd_data[..n]
    }
}

pub fn read_clipboard(snap: &GuiSnapshot) -> &[u8] {
    let n = (snap.clip_len as usize).min(CLIPBOARD_MAX);
    if n == 0 {
        return &[];
    }
    unsafe { core::slice::from_raw_parts(CLIPBOARD_VA as *const u8, n) }
}

pub fn write_clipboard(ipc_h: usize, sid: u32, snap: &GuiSnapshot, data: &[u8]) -> bool {
    if data.len() > CLIPBOARD_MAX {
        return false;
    }
    let n = data.len();
    if n > 0 {
        unsafe {
            core::ptr::copy_nonoverlapping(data.as_ptr(), CLIPBOARD_OUT_VA as *mut u8, n);
        }
    }
    send_clipboard_set(ipc_h, sid, 1, n as u32, snap.clip_seq.wrapping_add(1))
}

#[derive(Clone, Copy)]
pub enum WireMsg {
    InputKey { code: u8, mods: u8 },
    InputPointer { x: u16, y: u16, buttons: u8 },
    WinGeom { x: i16, y: i16, w: u16, h: u16, flags: u8 },
    DndEvent { kind: u8, src_app: u8, dst_app: u8, x: i16, y: i16, len: u8, data: [u8; 96] },
    ClipboardGet { kind: u8, seq: u32 },
    CloseSurface,
}

pub fn decode_msg(bytes: &[u8]) -> Option<WireMsg> {
    if bytes.len() < HEADER_SIZE || bytes.len() > MAX_WIRE {
        return None;
    }
    let magic = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let version = u16::from_le_bytes([bytes[4], bytes[5]]);
    let op = u16::from_le_bytes([bytes[6], bytes[7]]);
    let plen = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
    if magic != DISP_MAGIC || (version != 1 && version != DISP_VERSION) || HEADER_SIZE + plen != bytes.len() {
        return None;
    }
    let p = &bytes[HEADER_SIZE..];
    match op {
        OP_INPUT_KEY if plen == 2 => Some(WireMsg::InputKey { code: p[0], mods: p[1] }),
        OP_INPUT_POINTER if plen == 5 => Some(WireMsg::InputPointer {
            x: u16::from_le_bytes([p[0], p[1]]),
            y: u16::from_le_bytes([p[2], p[3]]),
            buttons: p[4],
        }),
        OP_WIN_GEOM if plen == 9 => Some(WireMsg::WinGeom {
            x: i16::from_le_bytes([p[0], p[1]]),
            y: i16::from_le_bytes([p[2], p[3]]),
            w: u16::from_le_bytes([p[4], p[5]]),
            h: u16::from_le_bytes([p[6], p[7]]),
            flags: p[8],
        }),
        OP_DND_EVENT if (8..=104).contains(&plen) => {
            let len = p[7];
            if len as usize != plen - 8 {
                return None;
            }
            let mut data = [0u8; 96];
            if len > 0 {
                data[..len as usize].copy_from_slice(&p[8..8 + len as usize]);
            }
            Some(WireMsg::DndEvent {
                kind: p[0],
                src_app: p[1],
                dst_app: p[2],
                x: i16::from_le_bytes([p[3], p[4]]),
                y: i16::from_le_bytes([p[5], p[6]]),
                len,
                data,
            })
        }
        OP_CLIPBOARD_GET if plen == 5 => Some(WireMsg::ClipboardGet {
            kind: p[0],
            seq: u32::from_le_bytes([p[1], p[2], p[3], p[4]]),
        }),
        OP_CLOSE_SURFACE if plen == 0 => Some(WireMsg::CloseSurface),
        _ => None,
    }
}

fn write_hdr(out: &mut [u8; MAX_WIRE], op: u16, sid: u32, plen: usize) {
    out[0..4].copy_from_slice(&DISP_MAGIC.to_le_bytes());
    out[4..6].copy_from_slice(&DISP_VERSION.to_le_bytes());
    out[6..8].copy_from_slice(&op.to_le_bytes());
    out[8..12].copy_from_slice(&sid.to_le_bytes());
    out[12..16].copy_from_slice(&(plen as u32).to_le_bytes());
}

pub fn send_create_surface(ipc_h: usize, sid: u32, width: u16, height: u16) -> bool {
    let mut out = [0u8; MAX_WIRE];
    write_hdr(&mut out, OP_CREATE_SURFACE, sid, 4);
    out[HEADER_SIZE..HEADER_SIZE + 2].copy_from_slice(&width.to_le_bytes());
    out[HEADER_SIZE + 2..HEADER_SIZE + 4].copy_from_slice(&height.to_le_bytes());
    services::ipc_send(ipc_h, &out[..HEADER_SIZE + 4], 0).is_ok()
}

pub fn send_commit_damage(ipc_h: usize, sid: u32, x: u16, y: u16, w: u16, h: u16) -> bool {
    let mut out = [0u8; MAX_WIRE];
    write_hdr(&mut out, OP_COMMIT_DAMAGE, sid, 8);
    out[HEADER_SIZE..HEADER_SIZE + 2].copy_from_slice(&x.to_le_bytes());
    out[HEADER_SIZE + 2..HEADER_SIZE + 4].copy_from_slice(&y.to_le_bytes());
    out[HEADER_SIZE + 4..HEADER_SIZE + 6].copy_from_slice(&w.to_le_bytes());
    out[HEADER_SIZE + 6..HEADER_SIZE + 8].copy_from_slice(&h.to_le_bytes());
    services::ipc_send(ipc_h, &out[..HEADER_SIZE + 8], 0).is_ok()
}

pub fn send_intent(ipc_h: usize, sid: u32, kind: u8, a: u32, b: u32, data: &[u8]) -> bool {
    let dlen = data.len().min(96);
    let mut out = [0u8; MAX_WIRE];
    write_hdr(&mut out, OP_APP_INTENT, sid, 10 + dlen);
    out[HEADER_SIZE] = kind;
    out[HEADER_SIZE + 1..HEADER_SIZE + 5].copy_from_slice(&a.to_le_bytes());
    out[HEADER_SIZE + 5..HEADER_SIZE + 9].copy_from_slice(&b.to_le_bytes());
    out[HEADER_SIZE + 9] = dlen as u8;
    if dlen > 0 {
        out[HEADER_SIZE + 10..HEADER_SIZE + 10 + dlen].copy_from_slice(&data[..dlen]);
    }
    services::ipc_send(ipc_h, &out[..HEADER_SIZE + 10 + dlen], 0).is_ok()
}

pub fn send_clipboard_set(ipc_h: usize, sid: u32, kind: u8, len: u32, seq: u32) -> bool {
    let mut out = [0u8; MAX_WIRE];
    write_hdr(&mut out, OP_CLIPBOARD_SET, sid, 9);
    out[HEADER_SIZE] = kind;
    out[HEADER_SIZE + 1..HEADER_SIZE + 5].copy_from_slice(&len.to_le_bytes());
    out[HEADER_SIZE + 5..HEADER_SIZE + 9].copy_from_slice(&seq.to_le_bytes());
    services::ipc_send(ipc_h, &out[..HEADER_SIZE + 9], 0).is_ok()
}

pub fn send_clipboard_get(ipc_h: usize, sid: u32, kind: u8, seq: u32) -> bool {
    let mut out = [0u8; MAX_WIRE];
    write_hdr(&mut out, OP_CLIPBOARD_GET, sid, 5);
    out[HEADER_SIZE] = kind;
    out[HEADER_SIZE + 1..HEADER_SIZE + 5].copy_from_slice(&seq.to_le_bytes());
    services::ipc_send(ipc_h, &out[..HEADER_SIZE + 5], 0).is_ok()
}
