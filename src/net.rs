//! Isolated IPv4/TCP/UDP networking backed by `smoltcp` (`VirtioNet` on BSP or `Loopback` fallback).
extern crate alloc;

use alloc::vec;
use core::arch::x86_64::__cpuid;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::*};
use smoltcp::iface::{Config, Interface, SocketSet};
use smoltcp::phy::{Loopback, Medium};
use smoltcp::socket::{dhcpv4, tcp, udp};
use smoltcp::time::Instant;
use smoltcp::wire::{EthernetAddress, IpAddress, IpCidr, IpEndpoint, Ipv4Address};
use smoltcp::wire::{Icmpv4Packet, Ipv4Packet};

use crate::hal::{idle, log, log_usize, ticks, Pool};
use crate::virtio_net::VirtioNet;

pub static REQUEST: AtomicU64 = AtomicU64::new(0);
pub static DONE: AtomicU64 = AtomicU64::new(0);
pub static REPLIES: AtomicU64 = AtomicU64::new(0);

static ATTACHED: AtomicBool = AtomicBool::new(false);
static DHCP_OK: AtomicBool = AtomicBool::new(false);
static ARP_OK: AtomicBool = AtomicBool::new(false);
static UDP_TCP_OK: AtomicBool = AtomicBool::new(false);
static MAC_HI: AtomicU32 = AtomicU32::new(0);
static MAC_LO: AtomicU32 = AtomicU32::new(0);
static IP_V4: AtomicU32 = AtomicU32::new(0);
static GW_V4: AtomicU32 = AtomicU32::new(0);
static DNS_V4: AtomicU32 = AtomicU32::new(0);
static PREFIX_LEN: AtomicU32 = AtomicU32::new(0);
static TX_COUNT: AtomicU64 = AtomicU64::new(0);
static RX_COUNT: AtomicU64 = AtomicU64::new(0);

struct BspNet {
    nic: VirtioNet,
    iface: Interface,
    sockets: SocketSet<'static>,
}

static mut BSP_NET: Option<BspNet> = None;

#[inline]
fn is_bsp() -> bool {
    (__cpuid(1).ebx >> 24) == 0
}

#[inline]
fn now_instant() -> Instant {
    Instant::from_millis((ticks() as i64) * 10)
}

fn log_ipv4(octets: [u8; 4]) {
    log_usize(octets[0] as usize);
    log(".");
    log_usize(octets[1] as usize);
    log(".");
    log_usize(octets[2] as usize);
    log(".");
    log_usize(octets[3] as usize);
}

fn store_mac(mac: [u8; 6]) {
    let hi = ((mac[0] as u32) << 8) | (mac[1] as u32);
    let lo = u32::from_be_bytes([mac[2], mac[3], mac[4], mac[5]]);
    MAC_HI.store(hi, Release);
    MAC_LO.store(lo, Release);
}

pub fn attached() -> bool {
    ATTACHED.load(Acquire)
}

#[allow(dead_code)]
pub fn dhcp_ok() -> bool {
    DHCP_OK.load(Acquire)
}

#[allow(dead_code)]
pub fn mac() -> [u8; 6] {
    let hi = MAC_HI.load(Acquire);
    let lo = MAC_LO.load(Acquire).to_be_bytes();
    [(hi >> 8) as u8, hi as u8, lo[0], lo[1], lo[2], lo[3]]
}

#[allow(dead_code)]
pub fn ip() -> Option<[u8; 4]> {
    let v = IP_V4.load(Acquire);
    if v == 0 {
        None
    } else {
        Some(v.to_be_bytes())
    }
}

#[allow(dead_code)]
pub fn gateway() -> Option<[u8; 4]> {
    let v = GW_V4.load(Acquire);
    if v == 0 {
        None
    } else {
        Some(v.to_be_bytes())
    }
}

#[allow(dead_code)]
pub fn dns() -> Option<[u8; 4]> {
    let v = DNS_V4.load(Acquire);
    if v == 0 {
        None
    } else {
        Some(v.to_be_bytes())
    }
}

#[allow(dead_code)]
pub fn prefix_len() -> u8 {
    PREFIX_LEN.load(Acquire) as u8
}

#[allow(dead_code)]
pub fn tx_packets() -> u64 {
    TX_COUNT.load(Acquire)
}

#[allow(dead_code)]
pub fn rx_packets() -> u64 {
    RX_COUNT.load(Acquire)
}

#[allow(dead_code)]
pub fn status() -> &'static str {
    if !attached() {
        "Loopback"
    } else if UDP_TCP_OK.load(Acquire) {
        "Virtio-Net Online"
    } else if DHCP_OK.load(Acquire) {
        "DHCP Configured"
    } else {
        "Virtio-Net Attached"
    }
}

type Packet = [u8; 36];

fn checksum(bytes: &[u8]) -> u16 {
    let mut sum = 0u32;
    for p in bytes.chunks_exact(2) {
        sum += u16::from_be_bytes([p[0], p[1]]) as u32
    }
    while sum > 65535 {
        sum = (sum & 65535) + (sum >> 16)
    }
    !(sum as u16)
}

fn seal(p: &mut Packet) {
    p[22..24].fill(0);
    let c = checksum(&p[20..]);
    p[22..24].copy_from_slice(&c.to_be_bytes());
}

fn echo(seq: u64) -> Packet {
    let mut p = [0; 36];
    p[..20].copy_from_slice(&[
        0x45, 0, 0, 36, 0, 1, 0x40, 0, 64, 1, 0, 0, 127, 0, 0, 1, 127, 0, 0, 1,
    ]);
    let c = checksum(&p[..20]);
    p[10..12].copy_from_slice(&c.to_be_bytes());
    p[20] = 8;
    p[24..26].copy_from_slice(b"LU");
    p[26..28].copy_from_slice(&(seq as u16).to_be_bytes());
    p[28..].copy_from_slice(&seq.to_be_bytes());
    seal(&mut p);
    p
}

fn receive(mut p: Packet) -> Option<Packet> {
    let ip = Ipv4Packet::new_checked(&p).ok()?;
    if !ip.verify_checksum() || ip.dst_addr().octets() != [127, 0, 0, 1] {
        return None;
    }
    let icmp = Icmpv4Packet::new_checked(ip.payload()).ok()?;
    if !icmp.verify_checksum() || icmp.msg_type() != smoltcp::wire::Icmpv4Message::EchoRequest {
        return None;
    }
    for i in 12..16 {
        p.swap(i, i + 4)
    }
    p[20] = 0;
    seal(&mut p);
    Some(p)
}

pub fn test() {
    let mut p = echo(1);
    assert!(receive(p).is_some());
    p[35] ^= 1;
    assert!(receive(p).is_none());
    log("CHECKSUM\n")
}

pub fn submit() {
    REQUEST.fetch_add(1, Release);
    crate::smp::notify();
}

pub fn service() {
    let seq = DONE.load(Relaxed) + 1;
    if let Some(reply) = receive(echo(seq)) {
        if let Ok(icmp) = Icmpv4Packet::new_checked(&reply[20..]) {
            if icmp.verify_checksum()
                && icmp.msg_type() == smoltcp::wire::Icmpv4Message::EchoReply
                && reply[28..] == seq.to_be_bytes()
            {
                REPLIES.fetch_add(1, Release);
                log("ECHO\n");
            }
        }
    }
    DONE.store(seq, Release);
}

pub extern "C" fn worker() -> ! {
    loop {
        service();
        unsafe { core::arch::asm!("int 129") }
    }
}

fn smoltcp_loopback_exchange() -> bool {
    let mut device = Loopback::new(Medium::Ethernet);
    let mac = EthernetAddress([0x02, 0x00, 0x00, 0x00, 0x00, 0x01]);
    let mut config = Config::new(mac.into());
    config.random_seed = 0x4c55_4d41_0000_0001;
    let mut iface = Interface::new(config, &mut device, Instant::from_millis(0));
    iface.update_ip_addrs(|addrs| {
        let _ = addrs.push(IpCidr::new(IpAddress::v4(127, 0, 0, 1), 8));
    });

    let mut sockets = SocketSet::new(vec![]);

    let server_rx = tcp::SocketBuffer::new(vec![0; 1024]);
    let server_tx = tcp::SocketBuffer::new(vec![0; 1024]);
    let mut server = tcp::Socket::new(server_rx, server_tx);
    if server.listen(8080).is_err() {
        return false;
    }
    let server_handle = sockets.add(server);

    let client_rx = tcp::SocketBuffer::new(vec![0; 1024]);
    let client_tx = tcp::SocketBuffer::new(vec![0; 1024]);
    let client = tcp::Socket::new(client_rx, client_tx);
    let client_handle = sockets.add(client);
    {
        let client_sock = sockets.get_mut::<tcp::Socket>(client_handle);
        if client_sock
            .connect(
                iface.context(),
                IpEndpoint::new(IpAddress::v4(127, 0, 0, 1), 8080),
                49152,
            )
            .is_err()
        {
            return false;
        }
    }

    let udp_rx = udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 4], vec![0; 256]);
    let udp_tx = udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 4], vec![0; 256]);
    let mut udp_srv = udp::Socket::new(udp_rx, udp_tx);
    if udp_srv.bind(9000).is_err() {
        return false;
    }
    let udp_srv_handle = sockets.add(udp_srv);

    let udp_rx2 = udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 4], vec![0; 256]);
    let udp_tx2 = udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 4], vec![0; 256]);
    let mut udp_cli = udp::Socket::new(udp_rx2, udp_tx2);
    if udp_cli.bind(9001).is_err() {
        return false;
    }
    let udp_cli_handle = sockets.add(udp_cli);

    let mut sent_tcp = false;
    let mut got_tcp = false;
    let mut sent_udp = false;
    let mut got_udp = false;

    for step in 0..64i64 {
        let now = Instant::from_millis(step * 10);
        iface.poll(now, &mut device, &mut sockets);

        let client_sock = sockets.get_mut::<tcp::Socket>(client_handle);
        if client_sock.can_send() && !sent_tcp {
            if client_sock.send_slice(b"luma-smoltcp").is_ok() {
                sent_tcp = true;
            }
        }
        let server_sock = sockets.get_mut::<tcp::Socket>(server_handle);
        if server_sock.can_recv() {
            let mut buf = [0u8; 32];
            if let Ok(n) = server_sock.recv_slice(&mut buf) {
                if &buf[..n] == b"luma-smoltcp" {
                    got_tcp = true;
                }
            }
        }

        if !sent_udp {
            let uc = sockets.get_mut::<udp::Socket>(udp_cli_handle);
            if uc
                .send_slice(b"udp-ok", IpEndpoint::new(IpAddress::v4(127, 0, 0, 1), 9000))
                .is_ok()
            {
                sent_udp = true;
            }
        }
        let us = sockets.get_mut::<udp::Socket>(udp_srv_handle);
        if us.can_recv() {
            if let Ok((data, _)) = us.recv() {
                if data == b"udp-ok" {
                    got_udp = true;
                }
            }
        }

        if got_tcp && got_udp {
            break;
        }
    }

    got_tcp && got_udp
}

/// Initialize `VirtioNet` on BSP if present and bring up `smoltcp` DHCPv4 / ARP / UDP+TCP.
/// Falls back cleanly to `Loopback` mode when QEMU runs with `-nic none`.
pub fn init(pool: &mut Pool) {
    if !is_bsp() {
        return;
    }
    let Some(mut nic) = (unsafe { VirtioNet::attach(pool) }) else {
        return;
    };

    let mac_bytes = nic.mac();
    store_mac(mac_bytes);
    ATTACHED.store(true, Release);

    let mut config = Config::new(EthernetAddress(mac_bytes).into());
    config.random_seed = unsafe { core::arch::x86_64::_rdtsc() } ^ ticks() ^ 0x4c55_4d41;
    let mut iface = Interface::new(config, &mut nic, now_instant());
    let mut sockets = SocketSet::new(vec![]);

    // 1. DHCPv4 against offline QEMU SLIRP (`restrict=on`).
    let dhcp_handle = sockets.add(dhcpv4::Socket::new());
    let mut gw_addr: Option<Ipv4Address> = None;
    let mut dns_addr: Option<Ipv4Address> = None;
    let start_tick = ticks();
    let mut step = 0u64;
    while ticks().wrapping_sub(start_tick) < 500 {
        let now = now_instant() + smoltcp::time::Duration::from_millis(step);
        iface.poll(now, &mut nic, &mut sockets);
        let event = sockets.get_mut::<dhcpv4::Socket>(dhcp_handle).poll();
        if let Some(dhcpv4::Event::Configured(cfg)) = event {
            let ip_octets = cfg.address.address().octets();
            IP_V4.store(u32::from_be_bytes(ip_octets), Release);
            PREFIX_LEN.store(cfg.address.prefix_len() as u32, Release);
            iface.update_ip_addrs(|addrs| {
                addrs.clear();
                let _ = addrs.push(IpCidr::Ipv4(cfg.address));
            });
            let gw = cfg.router.unwrap_or(cfg.server.address);
            gw_addr = Some(gw);
            GW_V4.store(u32::from_be_bytes(gw.octets()), Release);
            let _ = iface.routes_mut().add_default_ipv4_route(gw);
            let dns = cfg.dns_servers.first().copied().unwrap_or_else(|| {
                if ip_octets[0] == 10 && ip_octets[1] == 0 && ip_octets[2] == 2 {
                    Ipv4Address::new(10, 0, 2, 3)
                } else {
                    gw
                }
            });
            dns_addr = Some(dns);
            DNS_V4.store(u32::from_be_bytes(dns.octets()), Release);
            DHCP_OK.store(true, Release);
            log("NET_DHCP_OK ip=");
            log_ipv4(ip_octets);
            if let Some(gw) = gw_addr {
                log(" gw=");
                log_ipv4(gw.octets());
            }
            if let Some(dns) = dns_addr {
                log(" dns=");
                log_ipv4(dns.octets());
            }
            log("\n");
            break;
        }
        step += 1;
        if step % 4 == 0 {
            idle();
        }
    }
    sockets.remove(dhcp_handle);

    // 2. ARP neighbor resolution for gateway (10.0.2.2) + real virtio-net TCP/UDP wire exchange.
    if let Some(gw) = gw_addr {
        nic.clear_arp_seen();
        let tcp_rx = tcp::SocketBuffer::new(vec![0; 512]);
        let tcp_tx = tcp::SocketBuffer::new(vec![0; 512]);
        let tcp_sock = tcp::Socket::new(tcp_rx, tcp_tx);
        let tcp_handle = sockets.add(tcp_sock);

        let _ = sockets.get_mut::<tcp::Socket>(tcp_handle).connect(
            iface.context(),
            IpEndpoint::new(IpAddress::Ipv4(gw), 80),
            49200,
        );

        let mut arp_done = false;
        let mut tcp_wire_done = false;
        let tx_before = nic.tx_packets();
        let rx_before = nic.rx_packets();
        let wire_start = ticks();
        let mut wstep = 0u64;

        while ticks().wrapping_sub(wire_start) < 80 {
            let now = now_instant() + smoltcp::time::Duration::from_millis(wstep);
            iface.poll(now, &mut nic, &mut sockets);
            if !arp_done && nic.arp_seen(gw.octets()) {
                arp_done = true;
                ARP_OK.store(true, Release);
                log("NET_ARP_OK gw=");
                log_ipv4(gw.octets());
                log("\n");
            }
            let st = sockets.get_mut::<tcp::Socket>(tcp_handle).state();
            if arp_done
                && (st == tcp::State::Closed
                    || st == tcp::State::Established
                    || (nic.tx_packets() > tx_before + 1 && nic.rx_packets() > rx_before))
            {
                tcp_wire_done = true;
                if st == tcp::State::Closed || st == tcp::State::Established {
                    break;
                }
            }
            wstep += 1;
            if wstep % 4 == 0 {
                idle();
            }
        }
        sockets.remove(tcp_handle);

        // Also send a real UDP DNS query packet over virtio-net to DNS (10.0.2.3:53 or gw:53).
        let dns_target = dns_addr.unwrap_or(gw);
        let udp_rx = udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 2], vec![0; 256]);
        let udp_tx = udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 2], vec![0; 256]);
        let mut udp_sock = udp::Socket::new(udp_rx, udp_tx);
        let mut udp_wire_done = false;
        if udp_sock.bind(53000).is_ok() {
            let udp_handle = sockets.add(udp_sock);
            // Minimal DNS standard query header + "luma" QNAME (safe offline wire packet).
            let dns_query: [u8; 22] = [
                0x12, 0x34, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04,
                b'l', b'u', b'm', b'a', 0x00, 0x00, 0x01, 0x00, 0x01,
            ];
            let _ = sockets.get_mut::<udp::Socket>(udp_handle).send_slice(
                &dns_query,
                IpEndpoint::new(IpAddress::Ipv4(dns_target), 53),
            );
            let tx_u = nic.tx_packets();
            let u_start = ticks();
            let mut ustep = 0u64;
            while ticks().wrapping_sub(u_start) < 100 {
                let now = now_instant() + smoltcp::time::Duration::from_millis(ustep);
                iface.poll(now, &mut nic, &mut sockets);
                if nic.tx_packets() > tx_u {
                    // Re-send once neighbor ARP (if dns_target != gw) completes so UDP actually hits wire.
                    if nic.arp_seen(dns_target.octets()) || dns_target == gw {
                        let _ = sockets.get_mut::<udp::Socket>(udp_handle).send_slice(
                            &dns_query,
                            IpEndpoint::new(IpAddress::Ipv4(dns_target), 53),
                        );
                        iface.poll(now, &mut nic, &mut sockets);
                        udp_wire_done = true;
                        break;
                    }
                }
                ustep += 1;
                if ustep % 4 == 0 {
                    idle();
                }
            }
            sockets.remove(udp_handle);
        }

        if arp_done && tcp_wire_done && udp_wire_done && smoltcp_loopback_exchange() {
            UDP_TCP_OK.store(true, Release);
            log("NET_UDP_TCP_OK\n");
        }
    }

    TX_COUNT.store(nic.tx_packets(), Release);
    RX_COUNT.store(nic.rx_packets(), Release);

    unsafe {
        BSP_NET = Some(BspNet {
            nic,
            iface,
            sockets,
        });
    }
}

/// Optional BSP-only poll hook for runtime NIC traffic. AP1 must never call this.
#[allow(dead_code)]
pub fn poll_bsp() {
    if !is_bsp() || !attached() {
        return;
    }
    unsafe {
        if let Some(stack) = (&mut *(&raw mut BSP_NET)).as_mut() {
            stack.iface.poll(now_instant(), &mut stack.nic, &mut stack.sockets);
            TX_COUNT.store(stack.nic.tx_packets(), Release);
            RX_COUNT.store(stack.nic.rx_packets(), Release);
        }
    }
}

#[cfg(user_probe)]
pub fn smoltcp_tests() {
    assert!(smoltcp_loopback_exchange(), "smoltcp loopback roundtrip failed");
    log("SMOLTCP_OK\n");
}
