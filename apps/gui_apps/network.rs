#![no_std]
#![no_main]

#[path = "../gui_sdk/mod.rs"]
mod sdk;

use sdk::gfx::{fmt, theme_accent, Surface, TITLE_H, WHITE};
use sdk::proto::*;
use sdk::{run_app, GuiApp};

#[derive(Default)]
struct NetworkApp;

impl GuiApp for NetworkApp {
    const APP_ID: u8 = 9;

    fn paint(&mut self, snap: &GuiSnapshot, g: &mut Surface) {
        let dark = snap.theme == 1;
        let accent = theme_accent(snap.theme, dark);
        let (c, sub) = if dark {
            (crate::sdk::palette::TEXT, crate::sdk::palette::SECONDARY)
        } else {
            (0x172038, 0x5b6a88)
        };
        let card_bg = if dark { crate::sdk::palette::CARD } else { 0xedf1fa };
        let w = snap.win_w;
        let win_h = snap.win_h;
        let sc = g.scale_pct as i32;
        let s = |v: i32| (v * sc + 50) / 100;
        let a = 24;
        let b = 14;
        let up = snap.online != 0;

        g.border_rect(
            18,
            b + 8,
            w - 36,
            s(56),
            12,
            card_bg,
            256,
            if up { 0x2ec49c } else { sub },
            if up { 100 } else { 32 },
        );
        g.rect(
            a + 8,
            b + s(29),
            10,
            10,
            5,
            if up { 0x2ec49c } else { 0x8a95ad },
            256,
        );
        g.text(
            a + 28,
            b + s(23),
            if up {
                "Loopback up   /   Space to disable"
            } else {
                "Loopback down   /   Space to enable"
            },
            1,
            c,
        );
        g.toggle(w - s(80), b + s(24), s(44), s(22), up, 0x2ec49c);

        g.border_rect(18, b + s(82), w - 36, s(56), 12, card_bg, 256, sub, 28);
        let rep = fmt::<96>(format_args!(
            "Enter   /   Echo 127.0.0.1      Replies {}",
            snap.packets
        ));
        g.text(a + 8, b + s(99), rep.str(), 0, accent);
        g.button(
            w - s(102),
            b + s(96),
            s(68),
            s(26),
            8,
            "Ping",
            accent,
            if up { 245 } else { 90 },
            WHITE,
            sub,
            24,
        );

        let nic_y = b + s(156);
        if nic_y + s(110) <= (win_h - TITLE_H) - 12 {
            let nic_status = match snap.net_status_code {
                3 => "Virtio-Net Online",
                2 => "DHCP Configured",
                1 => "Virtio-Net Attached",
                _ => "Loopback",
            };
            g.border_rect(18, nic_y, w - 36, s(108), 12, card_bg, 256, sub, 28);
            let l1 = fmt::<96>(format_args!("NIC Status   /   {}", nic_status));
            g.text(a + 8, nic_y + s(14), l1.str(), 1, c);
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
                g.text(a + 8, nic_y + s(46), g.fit(l2.str(), w - 58), 0, sub);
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
                g.text(a + 8, nic_y + s(72), g.fit(l3.str(), w - 58), 0, accent);
            } else {
                g.text(
                    a + 8,
                    nic_y + s(48),
                    "Virtio-Net device not attached (offline loopback active)",
                    0,
                    sub,
                );
            }
        }
    }

    fn on_key(&mut self, snap: &GuiSnapshot, sid: u32, code: u8, _mods: u8, ipc_h: usize) {
        if code == 32 {
            send_intent(ipc_h, sid, INTENT_NETWORK_ACTION, 1, 0, &[]);
        } else if code == 13 && snap.online != 0 {
            send_intent(ipc_h, sid, INTENT_NETWORK_ACTION, 2, 0, &[]);
        }
    }

    fn on_click(&mut self, snap: &GuiSnapshot, sid: u32, _a: i32, b: i32, ipc_h: usize) {
        let sc = snap.scale_pct.max(100) as i32;
        let s = |v: i32| (v * sc + 50) / 100;
        let split = TITLE_H + 14 + s(74);
        self.on_key(snap, sid, if b < split { 32 } else { 13 }, 0, ipc_h);
    }
}

#[no_mangle]
pub extern "C" fn app_entry() -> ! {
    let mut app = NetworkApp;
    run_app(&mut app)
}
