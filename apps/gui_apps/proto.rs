#![allow(dead_code)]

use crate::services;

pub const DISP_MAGIC: u32 = 0x4C55_4D41;
pub const DISP_VERSION: u16 = 1;
pub const MAX_WIRE: usize = 128;
pub const HEADER_SIZE: usize = 16;

pub const OP_CREATE_SURFACE: u16 = 1;
pub const OP_COMMIT_DAMAGE: u16 = 2;
pub const OP_CLOSE_SURFACE: u16 = 6;
pub const OP_APP_INTENT: u16 = 7;

pub const EVENT_PAINT: u8 = 0;
pub const EVENT_KEY: u8 = 1;
pub const EVENT_CLICK: u8 = 2;
pub const EVENT_FAULT_PROBE: u8 = 3;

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

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SnapFile {
    pub name: [u8; 24],
    pub data: [u8; 2048],
    pub name_len: u8,
    pub flags: u8,
    pub data_len: u16,
    pub packed_len: u16,
    pub _pad: u16,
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
