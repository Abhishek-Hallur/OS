//! Isolated IPv4/TCP/UDP networking backed by `smoltcp` (`Loopback` in M1).
use crate::hal::log;
use core::sync::atomic::{AtomicU64, Ordering::*};
use smoltcp::wire::{Icmpv4Packet, Ipv4Packet};

pub static REQUEST: AtomicU64 = AtomicU64::new(0);
pub static DONE: AtomicU64 = AtomicU64::new(0);
pub static REPLIES: AtomicU64 = AtomicU64::new(0);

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

#[cfg(user_probe)]
pub fn smoltcp_tests() {
    extern crate alloc;
    use alloc::vec;
    use smoltcp::iface::{Config, Interface, SocketSet};
    use smoltcp::phy::{Loopback, Medium};
    use smoltcp::socket::{tcp, udp};
    use smoltcp::time::Instant;
    use smoltcp::wire::{EthernetAddress, IpAddress, IpCidr, IpEndpoint};

    let mut device = Loopback::new(Medium::Ethernet);
    let mac = EthernetAddress([0x02, 0x00, 0x00, 0x00, 0x00, 0x01]);
    let mut config = Config::new(mac.into());
    config.random_seed = 0x4c55_4d41_0000_0001;
    let mut iface = Interface::new(config, &mut device, Instant::from_millis(0));
    iface.update_ip_addrs(|addrs| {
        addrs.push(IpCidr::new(IpAddress::v4(127, 0, 0, 1), 8)).unwrap();
    });

    let mut sockets = SocketSet::new(vec![]);

    let server_rx = tcp::SocketBuffer::new(vec![0; 1024]);
    let server_tx = tcp::SocketBuffer::new(vec![0; 1024]);
    let mut server = tcp::Socket::new(server_rx, server_tx);
    server.listen(8080).unwrap();
    let server_handle = sockets.add(server);

    let client_rx = tcp::SocketBuffer::new(vec![0; 1024]);
    let client_tx = tcp::SocketBuffer::new(vec![0; 1024]);
    let client = tcp::Socket::new(client_rx, client_tx);
    let client_handle = sockets.add(client);
    {
        let client_sock = sockets.get_mut::<tcp::Socket>(client_handle);
        client_sock
            .connect(
                iface.context(),
                IpEndpoint::new(IpAddress::v4(127, 0, 0, 1), 8080),
                49152,
            )
            .unwrap();
    }

    let udp_rx = udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 4], vec![0; 256]);
    let udp_tx = udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 4], vec![0; 256]);
    let mut udp_srv = udp::Socket::new(udp_rx, udp_tx);
    udp_srv.bind(9000).unwrap();
    let udp_srv_handle = sockets.add(udp_srv);

    let udp_rx2 = udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 4], vec![0; 256]);
    let udp_tx2 = udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 4], vec![0; 256]);
    let mut udp_cli = udp::Socket::new(udp_rx2, udp_tx2);
    udp_cli.bind(9001).unwrap();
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
            client_sock.send_slice(b"luma-smoltcp").unwrap();
            sent_tcp = true;
        }
        let server_sock = sockets.get_mut::<tcp::Socket>(server_handle);
        if server_sock.can_recv() {
            let mut buf = [0u8; 32];
            let n = server_sock.recv_slice(&mut buf).unwrap();
            if &buf[..n] == b"luma-smoltcp" {
                got_tcp = true;
            }
        }

        if !sent_udp {
            let uc = sockets.get_mut::<udp::Socket>(udp_cli_handle);
            uc.send_slice(b"udp-ok", IpEndpoint::new(IpAddress::v4(127, 0, 0, 1), 9000))
                .unwrap();
            sent_udp = true;
        }
        let us = sockets.get_mut::<udp::Socket>(udp_srv_handle);
        if us.can_recv() {
            let (data, _) = us.recv().unwrap();
            if data == b"udp-ok" {
                got_udp = true;
            }
        }

        if got_tcp && got_udp {
            break;
        }
    }

    assert!(got_tcp && got_udp, "smoltcp loopback roundtrip failed");
    log("SMOLTCP_OK\n");
}
