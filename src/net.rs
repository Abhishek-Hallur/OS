//! Isolated IPv4 loopback. No access to host or external interfaces.
use crate::hal::log;
use core::sync::atomic::{AtomicU64, Ordering::*};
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
    if p[0] != 0x45
        || p[2..4] != [0, 36]
        || p[9] != 1
        || p[16..20] != [127, 0, 0, 1]
        || p[20..22] != [8, 0]
        || checksum(&p[..20]) != 0
        || checksum(&p[20..]) != 0
    {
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
        if reply[20] == 0 && checksum(&reply[20..]) == 0 && reply[28..] == seq.to_be_bytes() {
            REPLIES.fetch_add(1, Release);
            log("ECHO\n");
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
