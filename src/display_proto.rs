//! Bounded zero-heap userspace window & display IPC protocol (v2).
//! Defines the wire format used to run the 11 independent ring-3 GUI apps
//! over `src/ipc.rs` channels (up to 128 bytes per message).
#![allow(dead_code)]

pub const DISP_MAGIC: u32 = 0x4C55_4D41; // "LUMA"
pub const DISP_VERSION: u16 = 2;
pub const MAX_WIRE: usize = 128;
const _: () = assert!(MAX_WIRE == crate::ipc::MAX_MSG_BYTES);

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

pub const MAX_INTENT_KIND: u8 = INTENT_OPEN_APP;

/// Use the kernel's dispatch identity, never a client-supplied app number.
pub fn accepts_intent(app: usize, kind: u8) -> bool {
    if app >= 11 {
        return false;
    }
    match kind {
        INTENT_WRITER_EDIT..=INTENT_WRITER_SET_CURSOR => app == 1,
        INTENT_WRITER_PASTE..=INTENT_WRITER_SELECT_ALL => app == 1,
        INTENT_FILE_KEY..=INTENT_FILE_NAME_EDIT => app == 0,
        INTENT_FILE_PASTE => app == 0,
        INTENT_TERMINAL_EXEC..=INTENT_TERMINAL_CMD_EDIT => app == 2,
        INTENT_SETTINGS_ACTION => app == 3,
        INTENT_TASK_ACTION => app == 4,
        INTENT_SOFTWARE_ACTION => app == 5,
        INTENT_MONITOR_REFRESH => app == 6,
        INTENT_ALERT_ACTION => app == 7,
        INTENT_PLAYER_ACTION => app == 8,
        INTENT_NETWORK_ACTION => app == 9,
        INTENT_SEARCH_ACTION => app == 10,
        INTENT_DESK_CLOSE_SELF | INTENT_OPEN_APP => true,
        INTENT_DND_OPEN_FILE => matches!(app, 1 | 2 | 8),
        _ => false,
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SnapFile {
    pub name: [u8; 24],
    pub data: [u8; 2048],
    pub name_len: u8,
    pub flags: u8, // bit 0: trash, bit 1: locked, bit 2: compressed
    pub data_len: u16,
    pub packed_len: u16,
    pub display_row: u16, // one based, zero for off-page or hidden entries
}

impl SnapFile {
    pub const fn empty() -> Self {
        Self {
            name: [0; 24],
            data: [0; 2048],
            name_len: 0,
            flags: 0,
            data_len: 0,
            packed_len: 0,
            display_row: 0,
        }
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
    pub fn as_bytes(&self) -> &[u8] {
        unsafe {
            core::slice::from_raw_parts(
                self as *const Self as *const u8,
                core::mem::size_of::<Self>(),
            )
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub magic: u32,
    pub version: u16,
    pub op: u16,
    pub surface_id: u32,
    pub payload_len: u32,
}

pub const HEADER_SIZE: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Msg {
    CreateSurface { width: u16, height: u16 },
    CommitDamage { x: u16, y: u16, w: u16, h: u16 },
    InputKey { code: u8, mods: u8 },
    InputPointer { x: u16, y: u16, buttons: u8 },
    WinControl { action: u8 }, // 1=close, 2=min, 3=max/restore, 4=focus
    CloseSurface,
    AppIntent { kind: u8, a: u32, b: u32, data_len: u8, data: [u8; 96] },
    ClipboardSet { kind: u8, len: u32, seq: u32 },
    ClipboardGet { kind: u8, seq: u32 },
    WinGeom { x: i16, y: i16, w: u16, h: u16, flags: u8 },
    DndEvent { kind: u8, src_app: u8, dst_app: u8, x: i16, y: i16, len: u8, data: [u8; 96] },
}

pub fn encode(surface_id: u32, msg: Msg, out: &mut [u8; MAX_WIRE]) -> Result<usize, &'static str> {
    let (op, plen): (u16, usize) = match msg {
        Msg::CreateSurface { width, height } => {
            if width == 0 || height == 0 || width > 4096 || height > 4096 {
                return Err("bad size");
            }
            out[HEADER_SIZE..HEADER_SIZE + 2].copy_from_slice(&width.to_le_bytes());
            out[HEADER_SIZE + 2..HEADER_SIZE + 4].copy_from_slice(&height.to_le_bytes());
            (OP_CREATE_SURFACE, 4)
        }
        Msg::CommitDamage { x, y, w, h } => {
            if w == 0 || h == 0 {
                return Err("empty damage");
            }
            out[HEADER_SIZE..HEADER_SIZE + 2].copy_from_slice(&x.to_le_bytes());
            out[HEADER_SIZE + 2..HEADER_SIZE + 4].copy_from_slice(&y.to_le_bytes());
            out[HEADER_SIZE + 4..HEADER_SIZE + 6].copy_from_slice(&w.to_le_bytes());
            out[HEADER_SIZE + 6..HEADER_SIZE + 8].copy_from_slice(&h.to_le_bytes());
            (OP_COMMIT_DAMAGE, 8)
        }
        Msg::InputKey { code, mods } => {
            out[HEADER_SIZE] = code;
            out[HEADER_SIZE + 1] = mods;
            (OP_INPUT_KEY, 2)
        }
        Msg::InputPointer { x, y, buttons } => {
            out[HEADER_SIZE..HEADER_SIZE + 2].copy_from_slice(&x.to_le_bytes());
            out[HEADER_SIZE + 2..HEADER_SIZE + 4].copy_from_slice(&y.to_le_bytes());
            out[HEADER_SIZE + 4] = buttons;
            (OP_INPUT_POINTER, 5)
        }
        Msg::WinControl { action } => {
            if !(1..=4).contains(&action) {
                return Err("bad action");
            }
            out[HEADER_SIZE] = action;
            (OP_WIN_CONTROL, 1)
        }
        Msg::CloseSurface => (OP_CLOSE_SURFACE, 0),
        Msg::AppIntent { kind, a, b, data_len, data } => {
            let dlen = data_len as usize;
            if kind == 0 || kind > MAX_INTENT_KIND || dlen > 96 {
                return Err("bad intent");
            }
            out[HEADER_SIZE] = kind;
            out[HEADER_SIZE + 1..HEADER_SIZE + 5].copy_from_slice(&a.to_le_bytes());
            out[HEADER_SIZE + 5..HEADER_SIZE + 9].copy_from_slice(&b.to_le_bytes());
            out[HEADER_SIZE + 9] = data_len;
            if dlen > 0 {
                out[HEADER_SIZE + 10..HEADER_SIZE + 10 + dlen].copy_from_slice(&data[..dlen]);
            }
            (OP_APP_INTENT, 10 + dlen)
        }
        Msg::ClipboardSet { kind, len, seq } => {
            if kind == 0 || len > 65536 {
                return Err("bad clipboard");
            }
            out[HEADER_SIZE] = kind;
            out[HEADER_SIZE + 1..HEADER_SIZE + 5].copy_from_slice(&len.to_le_bytes());
            out[HEADER_SIZE + 5..HEADER_SIZE + 9].copy_from_slice(&seq.to_le_bytes());
            (OP_CLIPBOARD_SET, 9)
        }
        Msg::ClipboardGet { kind, seq } => {
            if kind == 0 {
                return Err("bad clipboard");
            }
            out[HEADER_SIZE] = kind;
            out[HEADER_SIZE + 1..HEADER_SIZE + 5].copy_from_slice(&seq.to_le_bytes());
            (OP_CLIPBOARD_GET, 5)
        }
        Msg::WinGeom { x, y, w, h, flags } => {
            if w == 0 || h == 0 || w > 4096 || h > 4096 {
                return Err("bad size");
            }
            out[HEADER_SIZE..HEADER_SIZE + 2].copy_from_slice(&x.to_le_bytes());
            out[HEADER_SIZE + 2..HEADER_SIZE + 4].copy_from_slice(&y.to_le_bytes());
            out[HEADER_SIZE + 4..HEADER_SIZE + 6].copy_from_slice(&w.to_le_bytes());
            out[HEADER_SIZE + 6..HEADER_SIZE + 8].copy_from_slice(&h.to_le_bytes());
            out[HEADER_SIZE + 8] = flags;
            (OP_WIN_GEOM, 9)
        }
        Msg::DndEvent { kind, src_app, dst_app, x, y, len, data } => {
            let dlen = len as usize;
            if kind == 0 || dlen > 96 {
                return Err("bad dnd");
            }
            out[HEADER_SIZE] = kind;
            out[HEADER_SIZE + 1] = src_app;
            out[HEADER_SIZE + 2] = dst_app;
            out[HEADER_SIZE + 3..HEADER_SIZE + 5].copy_from_slice(&x.to_le_bytes());
            out[HEADER_SIZE + 5..HEADER_SIZE + 7].copy_from_slice(&y.to_le_bytes());
            out[HEADER_SIZE + 7] = len;
            if dlen > 0 {
                out[HEADER_SIZE + 8..HEADER_SIZE + 8 + dlen].copy_from_slice(&data[..dlen]);
            }
            (OP_DND_EVENT, 8 + dlen)
        }
    };
    out[0..4].copy_from_slice(&DISP_MAGIC.to_le_bytes());
    out[4..6].copy_from_slice(&DISP_VERSION.to_le_bytes());
    out[6..8].copy_from_slice(&op.to_le_bytes());
    out[8..12].copy_from_slice(&surface_id.to_le_bytes());
    out[12..16].copy_from_slice(&(plen as u32).to_le_bytes());
    Ok(HEADER_SIZE + plen)
}

pub fn decode(bytes: &[u8]) -> Result<(u32, Msg), &'static str> {
    if bytes.len() < HEADER_SIZE || bytes.len() > MAX_WIRE {
        return Err("bounds");
    }
    let magic = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let version = u16::from_le_bytes([bytes[4], bytes[5]]);
    let op = u16::from_le_bytes([bytes[6], bytes[7]]);
    let surface_id = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    let plen = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
    if magic != DISP_MAGIC || (version != 1 && version != DISP_VERSION) {
        return Err("bad header");
    }
    if HEADER_SIZE + plen != bytes.len() {
        return Err("length mismatch");
    }
    let p = &bytes[HEADER_SIZE..];
    let msg = match op {
        OP_CREATE_SURFACE if plen == 4 => {
            let width = u16::from_le_bytes([p[0], p[1]]);
            let height = u16::from_le_bytes([p[2], p[3]]);
            if width == 0 || height == 0 || width > 4096 || height > 4096 {
                return Err("bad size");
            }
            Msg::CreateSurface { width, height }
        }
        OP_COMMIT_DAMAGE if plen == 8 => {
            let x = u16::from_le_bytes([p[0], p[1]]);
            let y = u16::from_le_bytes([p[2], p[3]]);
            let w = u16::from_le_bytes([p[4], p[5]]);
            let h = u16::from_le_bytes([p[6], p[7]]);
            if w == 0 || h == 0 {
                return Err("empty damage");
            }
            Msg::CommitDamage { x, y, w, h }
        }
        OP_INPUT_KEY if plen == 2 => Msg::InputKey {
            code: p[0],
            mods: p[1],
        },
        OP_INPUT_POINTER if plen == 5 => Msg::InputPointer {
            x: u16::from_le_bytes([p[0], p[1]]),
            y: u16::from_le_bytes([p[2], p[3]]),
            buttons: p[4],
        },
        OP_WIN_CONTROL if plen == 1 && (1..=4).contains(&p[0]) => {
            Msg::WinControl { action: p[0] }
        }
        OP_CLOSE_SURFACE if plen == 0 => Msg::CloseSurface,
        OP_APP_INTENT if (10..=106).contains(&plen) => {
            let kind = p[0];
            let a = u32::from_le_bytes([p[1], p[2], p[3], p[4]]);
            let b = u32::from_le_bytes([p[5], p[6], p[7], p[8]]);
            let data_len = p[9];
            if kind == 0 || kind > MAX_INTENT_KIND || data_len as usize != plen - 10 {
                return Err("bad intent");
            }
            let mut data = [0u8; 96];
            if data_len > 0 {
                data[..data_len as usize].copy_from_slice(&p[10..10 + data_len as usize]);
            }
            Msg::AppIntent { kind, a, b, data_len, data }
        }
        OP_CLIPBOARD_SET if plen == 9 => {
            let kind = p[0];
            let len = u32::from_le_bytes([p[1], p[2], p[3], p[4]]);
            let seq = u32::from_le_bytes([p[5], p[6], p[7], p[8]]);
            if kind == 0 || len > 65536 {
                return Err("bad clipboard");
            }
            Msg::ClipboardSet { kind, len, seq }
        }
        OP_CLIPBOARD_GET if plen == 5 => {
            let kind = p[0];
            let seq = u32::from_le_bytes([p[1], p[2], p[3], p[4]]);
            if kind == 0 {
                return Err("bad clipboard");
            }
            Msg::ClipboardGet { kind, seq }
        }
        OP_WIN_GEOM if plen == 9 => {
            let x = i16::from_le_bytes([p[0], p[1]]);
            let y = i16::from_le_bytes([p[2], p[3]]);
            let w = u16::from_le_bytes([p[4], p[5]]);
            let h = u16::from_le_bytes([p[6], p[7]]);
            let flags = p[8];
            if w == 0 || h == 0 || w > 4096 || h > 4096 {
                return Err("bad size");
            }
            Msg::WinGeom { x, y, w, h, flags }
        }
        OP_DND_EVENT if (8..=104).contains(&plen) => {
            let kind = p[0];
            let src_app = p[1];
            let dst_app = p[2];
            let x = i16::from_le_bytes([p[3], p[4]]);
            let y = i16::from_le_bytes([p[5], p[6]]);
            let len = p[7];
            if kind == 0 || len as usize != plen - 8 {
                return Err("bad dnd");
            }
            let mut data = [0u8; 96];
            if len > 0 {
                data[..len as usize].copy_from_slice(&p[8..8 + len as usize]);
            }
            Msg::DndEvent { kind, src_app, dst_app, x, y, len, data }
        }
        _ => return Err("bad op"),
    };
    Ok((surface_id, msg))
}

#[cfg(user_probe)]
pub unsafe fn tests() {
    for kind in 1..INTENT_DESK_CLOSE_SELF {
        assert_eq!((0..11).filter(|&app| accepts_intent(app, kind)).count(), 1);
    }
    assert!(!accepts_intent(8, INTENT_WRITER_EDIT));
    assert!(!accepts_intent(10, INTENT_TERMINAL_EXEC));
    assert!(!accepts_intent(6, INTENT_ALERT_ACTION));
    assert!(accepts_intent(7, INTENT_ALERT_ACTION));
    assert!(accepts_intent(8, INTENT_PLAYER_ACTION));
    assert!(accepts_intent(9, INTENT_NETWORK_ACTION));
    assert!(!accepts_intent(11, INTENT_DESK_CLOSE_SELF));
    assert!(accepts_intent(10, INTENT_SEARCH_ACTION));
    assert!(accepts_intent(1, INTENT_WRITER_PASTE));
    assert!(!accepts_intent(2, INTENT_WRITER_PASTE));
    assert!(accepts_intent(0, INTENT_FILE_PASTE));
    assert!(accepts_intent(1, INTENT_DND_OPEN_FILE));
    assert!(accepts_intent(2, INTENT_DND_OPEN_FILE));
    assert!(accepts_intent(8, INTENT_DND_OPEN_FILE));
    assert!(!accepts_intent(3, INTENT_DND_OPEN_FILE));
    assert!(accepts_intent(6, INTENT_MONITOR_REFRESH));

    let mut wire = [0u8; MAX_WIRE];
    let mut dnd_data = [0u8; 96];
    dnd_data[..8].copy_from_slice(b"note.txt");
    let cases = [
        Msg::CreateSurface { width: 800, height: 600 },
        Msg::CommitDamage { x: 10, y: 20, w: 120, h: 40 },
        Msg::InputKey { code: b'a', mods: 1 },
        Msg::InputPointer { x: 400, y: 300, buttons: 1 },
        Msg::WinControl { action: 3 },
        Msg::CloseSurface,
        Msg::ClipboardSet { kind: 1, len: 128, seq: 3 },
        Msg::ClipboardGet { kind: 1, seq: 3 },
        Msg::WinGeom { x: 20, y: 48, w: 640, h: 420, flags: 1 },
        Msg::DndEvent { kind: 1, src_app: 0, dst_app: 1, x: 50, y: 80, len: 8, data: dnd_data },
    ];
    for (i, msg) in cases.iter().enumerate() {
        let n = encode(i as u32 + 1, *msg, &mut wire).unwrap();
        let (sid, decoded) = decode(&wire[..n]).unwrap();
        assert!(sid == i as u32 + 1 && decoded == *msg);
    }
    assert!(encode(1, Msg::CreateSurface { width: 0, height: 600 }, &mut wire) == Err("bad size"));
    assert!(encode(1, Msg::CommitDamage { x: 0, y: 0, w: 0, h: 10 }, &mut wire) == Err("empty damage"));
    assert!(encode(1, Msg::WinControl { action: 9 }, &mut wire) == Err("bad action"));
    assert!(encode(1, Msg::ClipboardSet { kind: 1, len: 70000, seq: 1 }, &mut wire) == Err("bad clipboard"));
    assert!(decode(&wire[..4]) == Err("bounds"));
    let n = encode(1, Msg::CloseSurface, &mut wire).unwrap();
    wire[0] ^= 0xff;
    assert!(decode(&wire[..n]) == Err("bad header"));

    let mut intent_data = [0u8; 96];
    intent_data[..4].copy_from_slice(b"test");
    let intent = Msg::AppIntent {
        kind: INTENT_TERMINAL_EXEC,
        a: 1,
        b: 2,
        data_len: 4,
        data: intent_data,
    };
    let n = encode(42, intent, &mut wire).unwrap();
    let (sid, dec) = decode(&wire[..n]).unwrap();
    assert!(sid == 42 && dec == intent);
    assert!(
        encode(
            1,
            Msg::AppIntent {
                kind: 0,
                a: 0,
                b: 0,
                data_len: 0,
                data: [0; 96]
            },
            &mut wire
        ) == Err("bad intent")
    );
    crate::hal::log("DISP_PROTO_OK\n");
}
