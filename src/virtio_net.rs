//! QEMU legacy `virtio-net-pci` transport (BSP-only PIO, bounded DMA for `-m 96`).
use crate::hal::{log, out, read, Pool};
use core::{
    arch::{asm, x86_64::__cpuid},
    ptr::{read_volatile as rv, write_volatile as wv},
    sync::atomic::{fence, Ordering},
};
use smoltcp::phy::{self, DeviceCapabilities, Medium};
use smoltcp::time::Instant;

const PCI_VENDOR_VIRTIO: u32 = 0x1AF4;
const PCI_DEVICE_VIRTIO_NET: u32 = 0x1000;
const VIRTIO_NET_ID: u32 = (PCI_DEVICE_VIRTIO_NET << 16) | PCI_VENDOR_VIRTIO;

const VIRTIO_NET_F_MAC: u32 = 1 << 5;
const VIRTIO_NET_F_STATUS: u32 = 1 << 16;

const VIRTIO_STATUS_ACK: u8 = 1;
const VIRTIO_STATUS_DRIVER: u8 = 2;
const VIRTIO_STATUS_DRIVER_OK: u8 = 4;

const VRING_DESC_F_WRITE: u16 = 2;
const VRING_AVAIL_F_NO_INTERRUPT: u16 = 1;

const VIRTIO_NET_HDR_LEN: usize = 10;
const SLOTS: usize = 16;
const BUF_SIZE: usize = 2048;
const BUF_PAGES: usize = (SLOTS * BUF_SIZE) / 4096; // 8 pages = 32 KiB per ring

#[inline]
fn is_bsp() -> bool {
    (__cpuid(1).ebx >> 24) == 0
}

unsafe fn put32(p: u16, v: u32) {
    asm!("out dx,eax", in("dx") p, in("eax") v)
}
unsafe fn put16(p: u16, v: u16) {
    asm!("out dx,ax", in("dx") p, in("ax") v)
}
unsafe fn get32(p: u16) -> u32 {
    let v;
    asm!("in eax,dx", in("dx") p, out("eax") v);
    v
}
unsafe fn get16(p: u16) -> u16 {
    let v;
    asm!("in ax,dx", in("dx") p, out("ax") v);
    v
}

unsafe fn pci_read(dev: u32, offset: u32) -> u32 {
    put32(0xcf8, 0x8000_0000 | (dev << 11) | (offset & 0xfc));
    get32(0xcfc)
}

unsafe fn pci_write16(dev: u32, offset: u32, val: u16) {
    put32(0xcf8, 0x8000_0000 | (dev << 11) | (offset & 0xfc));
    put16(0xcfc + (offset & 2) as u16, val);
}

fn log_hex_byte(b: u8) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let buf = [HEX[(b >> 4) as usize], HEX[(b & 0xf) as usize]];
    if let Ok(s) = core::str::from_utf8(&buf) {
        log(s);
    }
}

#[derive(Clone, Copy)]
struct VirtQueue {
    queue: usize,
    used: usize,
    count: u16,
}

impl VirtQueue {
    unsafe fn setup(port: u16, q_index: u16, pool: &mut Pool) -> Option<Self> {
        put16(port + 14, q_index);
        let count = get16(port + 12);
        if !(SLOTS as u16..=256).contains(&count) || !count.is_power_of_two() {
            return None;
        }
        // Descriptor table + avail ring + 4 KiB-aligned used ring fits in 3 pages for count <= 256.
        let queue = pool.alloc(3)?;
        let used = queue + ((count as usize * 18 + 6 + 4095) & !4095);
        wv((queue + count as usize * 16) as *mut u16, VRING_AVAIL_F_NO_INTERRUPT);
        put32(port + 8, (queue >> 12) as u32);
        Some(Self { queue, used, count })
    }

    unsafe fn set_desc(&self, i: usize, addr: usize, len: u32, flags: u16, next: u16) {
        let p = (self.queue + 16 * i) as *mut u64;
        wv(p, addr as u64);
        wv(
            p.add(1),
            len as u64 | ((flags as u64) << 32) | ((next as u64) << 48),
        );
    }

    unsafe fn push_avail(&self, avail_idx: &mut u16, desc_id: u16) {
        let avail = (self.queue + 16 * self.count as usize) as *mut u16;
        wv(avail.add(2 + (*avail_idx % self.count) as usize), desc_id);
        fence(Ordering::SeqCst);
        *avail_idx = avail_idx.wrapping_add(1);
        wv(avail.add(1), *avail_idx);
        fence(Ordering::SeqCst);
    }
}

pub struct VirtioTxState {
    port: u16,
    tx: VirtQueue,
    tx_dma: usize,
    tx_last_used: u16,
    tx_avail_idx: u16,
    tx_in_flight: [bool; SLOTS],
    tx_packets: u64,
}

impl VirtioTxState {
    fn reclaim(&mut self) {
        assert!(is_bsp());
        unsafe {
            let used_idx = rv((self.tx.used + 2) as *const u16);
            while self.tx_last_used != used_idx {
                fence(Ordering::Acquire);
                let slot_off = (self.tx_last_used % self.tx.count) as usize;
                let elem = (self.tx.used + 4 + slot_off * 8) as *const u32;
                let desc_id = rv(elem) as usize;
                if desc_id < SLOTS {
                    self.tx_in_flight[desc_id] = false;
                }
                self.tx_last_used = self.tx_last_used.wrapping_add(1);
            }
        }
    }

    fn alloc_slot(&mut self) -> Option<usize> {
        self.reclaim();
        self.tx_in_flight.iter().position(|&busy| !busy)
    }
}

pub struct VirtioNet {
    port: u16,
    mac: [u8; 6],
    rx: VirtQueue,
    rx_dma: usize,
    rx_last_used: u16,
    rx_avail_idx: u16,
    rx_staging: [u8; BUF_SIZE],
    rx_packets: u64,
    arp_seen_ip: Option<[u8; 4]>,
    tx_state: VirtioTxState,
}

impl VirtioNet {
    /// Scan PCI bus 0 (`dev 0..32`, `fn 0`) for legacy `virtio-net-pci` (`0x1AF4:0x1000`).
    /// Must only be called on BSP (`CPU 0`).
    pub unsafe fn attach(pool: &mut Pool) -> Option<Self> {
        assert!(is_bsp(), "VirtioNet PIO is BSP-only");
        for dev in 0u32..32 {
            if pci_read(dev, 0) != VIRTIO_NET_ID {
                continue;
            }
            let bar = pci_read(dev, 16);
            if bar & 1 == 0 || bar > 65535 {
                continue;
            }
            let port = (bar & !3) as u16;
            if port < 0x1000 || port > 0xffc0 {
                continue;
            }
            let cmd = pci_read(dev, 4);
            pci_write16(dev, 4, cmd as u16 | 5);

            out(port + 18, 0);
            if read(port + 18) != 0 {
                continue;
            }
            out(port + 18, VIRTIO_STATUS_ACK);
            out(port + 18, VIRTIO_STATUS_ACK | VIRTIO_STATUS_DRIVER);

            // Negotiate MAC + STATUS only; keep legacy 10-byte VirtioNetHdr (no MRG_RXBUF/VERSION_1).
            let host_features = get32(port);
            let guest_features = host_features & (VIRTIO_NET_F_MAC | VIRTIO_NET_F_STATUS);
            put32(port + 4, guest_features);

            let rx = VirtQueue::setup(port, 0, pool)?;
            let tx = VirtQueue::setup(port, 1, pool)?;
            let rx_dma = pool.alloc(BUF_PAGES)?;
            let tx_dma = pool.alloc(BUF_PAGES)?;

            let mut rx_avail_idx = 0u16;
            for i in 0..SLOTS {
                let buf_addr = rx_dma + i * BUF_SIZE;
                rx.set_desc(i, buf_addr, BUF_SIZE as u32, VRING_DESC_F_WRITE, 0);
                rx.push_avail(&mut rx_avail_idx, i as u16);
            }

            out(
                port + 18,
                VIRTIO_STATUS_ACK | VIRTIO_STATUS_DRIVER | VIRTIO_STATUS_DRIVER_OK,
            );
            put16(port + 16, 0);

            let mut mac = [0u8; 6];
            for (i, byte) in mac.iter_mut().enumerate() {
                *byte = read(port + 20 + i as u16);
            }
            if mac == [0; 6] || (mac[0] & 1) != 0 {
                continue;
            }

            log("VIRTIO_NET mac=");
            for (i, &b) in mac.iter().enumerate() {
                if i > 0 {
                    log(":");
                }
                log_hex_byte(b);
            }
            log("\n");

            return Some(Self {
                port,
                mac,
                rx,
                rx_dma,
                rx_last_used: 0,
                rx_avail_idx,
                rx_staging: [0u8; BUF_SIZE],
                rx_packets: 0,
                arp_seen_ip: None,
                tx_state: VirtioTxState {
                    port,
                    tx,
                    tx_dma,
                    tx_last_used: 0,
                    tx_avail_idx: 0,
                    tx_in_flight: [false; SLOTS],
                    tx_packets: 0,
                },
            });
        }
        None
    }

    pub fn mac(&self) -> [u8; 6] {
        self.mac
    }

    pub fn rx_packets(&self) -> u64 {
        self.rx_packets
    }

    pub fn tx_packets(&self) -> u64 {
        self.tx_state.tx_packets
    }

    pub fn arp_seen(&self, ip: [u8; 4]) -> bool {
        self.arp_seen_ip == Some(ip)
    }

    pub fn clear_arp_seen(&mut self) {
        self.arp_seen_ip = None;
    }

    #[allow(dead_code)]
    pub fn irq_ack(&self) {
        assert!(is_bsp());
        unsafe {
            let _ = read(self.port + 19);
        }
    }
}

pub struct VirtioRxToken<'a>(&'a [u8]);

impl<'a> phy::RxToken for VirtioRxToken<'a> {
    fn consume<R, F>(self, f: F) -> R
    where
        F: FnOnce(&[u8]) -> R,
    {
        f(self.0)
    }
}

pub struct VirtioTxToken<'a> {
    tx: &'a mut VirtioTxState,
    slot: usize,
}

impl<'a> phy::TxToken for VirtioTxToken<'a> {
    fn consume<R, F>(self, len: usize, f: F) -> R
    where
        F: FnOnce(&mut [u8]) -> R,
    {
        assert!(is_bsp());
        assert!(len <= BUF_SIZE - VIRTIO_NET_HDR_LEN);
        let buf_addr = self.tx.tx_dma + self.slot * BUF_SIZE;
        let result = unsafe {
            let hdr = core::slice::from_raw_parts_mut(buf_addr as *mut u8, VIRTIO_NET_HDR_LEN);
            hdr.fill(0);
            let payload = core::slice::from_raw_parts_mut(
                (buf_addr + VIRTIO_NET_HDR_LEN) as *mut u8,
                len,
            );
            let r = f(payload);
            self.tx.tx_in_flight[self.slot] = true;
            self.tx
                .tx
                .set_desc(self.slot, buf_addr, (VIRTIO_NET_HDR_LEN + len) as u32, 0, 0);
            self.tx
                .tx
                .push_avail(&mut self.tx.tx_avail_idx, self.slot as u16);
            put16(self.tx.port + 16, 1);
            self.tx.tx_packets = self.tx.tx_packets.wrapping_add(1);
            r
        };
        result
    }
}

impl phy::Device for VirtioNet {
    type RxToken<'a> = VirtioRxToken<'a> where Self: 'a;
    type TxToken<'a> = VirtioTxToken<'a> where Self: 'a;

    fn receive(&mut self, _timestamp: Instant) -> Option<(Self::RxToken<'_>, Self::TxToken<'_>)> {
        assert!(is_bsp());
        let tx_slot = self.tx_state.alloc_slot()?;
        unsafe {
            let used_idx = rv((self.rx.used + 2) as *const u16);
            if self.rx_last_used == used_idx {
                return None;
            }
            fence(Ordering::Acquire);
            let ring_slot = (self.rx_last_used % self.rx.count) as usize;
            let elem = (self.rx.used + 4 + ring_slot * 8) as *const u32;
            let desc_id = rv(elem) as usize;
            let total_len = rv(elem.add(1)) as usize;
            self.rx_last_used = self.rx_last_used.wrapping_add(1);
            let _ = read(self.port + 19);

            if desc_id >= SLOTS || total_len <= VIRTIO_NET_HDR_LEN {
                if desc_id < SLOTS {
                    let buf_addr = self.rx_dma + desc_id * BUF_SIZE;
                    self.rx
                        .set_desc(desc_id, buf_addr, BUF_SIZE as u32, VRING_DESC_F_WRITE, 0);
                    self.rx.push_avail(&mut self.rx_avail_idx, desc_id as u16);
                    put16(self.port + 16, 0);
                }
                return None;
            }

            let frame_len = (total_len - VIRTIO_NET_HDR_LEN).min(BUF_SIZE - VIRTIO_NET_HDR_LEN);
            let buf_addr = self.rx_dma + desc_id * BUF_SIZE;
            core::ptr::copy_nonoverlapping(
                (buf_addr + VIRTIO_NET_HDR_LEN) as *const u8,
                self.rx_staging.as_mut_ptr(),
                frame_len,
            );

            // Re-post the RX buffer immediately before returning the staging slice.
            self.rx
                .set_desc(desc_id, buf_addr, BUF_SIZE as u32, VRING_DESC_F_WRITE, 0);
            self.rx.push_avail(&mut self.rx_avail_idx, desc_id as u16);
            put16(self.port + 16, 0);
            self.rx_packets = self.rx_packets.wrapping_add(1);

            // Detect ARP reply packets (EtherType 0x0806, Opcode 2) for gateway tracking.
            if frame_len >= 42
                && self.rx_staging[12] == 0x08
                && self.rx_staging[13] == 0x06
                && self.rx_staging[20] == 0x00
                && self.rx_staging[21] == 0x02
            {
                let sender = [
                    self.rx_staging[28],
                    self.rx_staging[29],
                    self.rx_staging[30],
                    self.rx_staging[31],
                ];
                self.arp_seen_ip = Some(sender);
            }

            Some((
                VirtioRxToken(&self.rx_staging[..frame_len]),
                VirtioTxToken {
                    tx: &mut self.tx_state,
                    slot: tx_slot,
                },
            ))
        }
    }

    fn transmit(&mut self, _timestamp: Instant) -> Option<Self::TxToken<'_>> {
        assert!(is_bsp());
        let slot = self.tx_state.alloc_slot()?;
        Some(VirtioTxToken {
            tx: &mut self.tx_state,
            slot,
        })
    }

    fn capabilities(&self) -> DeviceCapabilities {
        let mut caps = DeviceCapabilities::default();
        caps.max_transmission_unit = 1500;
        caps.max_burst_size = Some(1);
        caps.medium = Medium::Ethernet;
        caps
    }
}
