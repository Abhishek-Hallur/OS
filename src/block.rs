//! QEMU-only virtio PCI legacy block transport. Slot 6, one outstanding
//! request, permanent DMA pages. The guest never issues writes to unmarked disks.
use crate::hal::{log, out, read, Pool};
use core::{
    arch::asm,
    ptr::{read_volatile as rv, write_volatile as wv},
    sync::atomic::{fence, Ordering},
};
unsafe fn put32(p: u16, v: u32) {
    asm!("out dx,eax",in("dx")p,in("eax")v)
}
unsafe fn put16(p: u16, v: u16) {
    asm!("out dx,ax",in("dx")p,in("ax")v)
}
unsafe fn get32(p: u16) -> u32 {
    let v;
    asm!("in eax,dx",in("dx")p,out("eax")v);
    v
}
unsafe fn get16(p: u16) -> u16 {
    let v;
    asm!("in ax,dx",in("dx")p,out("ax")v);
    v
}
unsafe fn pci(offset: u32) -> u32 {
    put32(0xcf8, 0x80003000 | offset);
    get32(0xcfc)
}
pub struct Disk {
    port: u16,
    queue: usize,
    used: usize,
    count: u16,
    idx: u16,
    dma: usize,
    online: bool,
}
impl Disk {
    pub unsafe fn attach(pool: &mut Pool) -> Option<Self> {
        if pci(0) != 0x10011af4 {
            return None;
        }
        let bar = pci(16);
        if bar & 1 == 0 || bar > 65535 {
            return None;
        }
        let port = (bar & !3) as u16;
        if port < 0x1000 || port > 0xffc0 {
            return None;
        }
        let cmd = pci(4);
        put16(0xcfc, cmd as u16 | 5);
        out(port + 18, 0);
        if read(port + 18) != 0 {
            return None;
        }
        out(port + 18, 1);
        out(port + 18, 3);
        let flags = get32(port);
        if flags & 512 == 0 || flags & 32 != 0 {
            return None;
        }
        put32(port + 4, 512); // VIRTIO_BLK_F_FLUSH
        put16(port + 14, 0);
        let count = get16(port + 12);
        if !(8..=256).contains(&count) || !count.is_power_of_two() {
            return None;
        }
        let queue = pool.alloc(3)?;
        let used = queue + ((count as usize * 18 + 6 + 4095) & !4095);
        wv((queue + count as usize * 16) as *mut u16, 1);
        put32(port + 8, (queue >> 12) as u32);
        out(port + 18, 7);
        let mut d = Self {
            port,
            queue,
            used,
            count,
            idx: 0,
            dma: pool.alloc(7)?,
            online: true,
        };
        if get32(port + 20) != 2048 || get32(port + 24) != 0 {
            return None;
        }
        let mut id = [0u8; 20];
        if !d.request(8, 0, &mut id) || !id.starts_with(b"LUMA_LOCAL_V1\0") {
            return None;
        }
        let mut mark = [0u8; 512];
        if !d.request(0, 0, &mut mark) || !mark.starts_with(b"LUMA-VM-VOLUME-01\0") {
            return None;
        }
        log("VIRTIO_BLK\n");
        Some(d)
    }
    unsafe fn desc(&self, i: usize, addr: usize, len: u32, flags: u16, next: u16) {
        let p = (self.queue + 16 * i) as *mut u64;
        wv(p, addr as u64);
        wv(
            p.add(1),
            len as u64 | ((flags as u64) << 32) | ((next as u64) << 48),
        );
    }
    unsafe fn request(&mut self, op: u32, sector: u64, buf: &mut [u8]) -> bool {
        if !self.online || buf.len() > 24576 {
            return false;
        }
        let header = self.dma as *mut u64;
        let status = (self.dma + 16) as *mut u8;
        let data = (self.dma + 4096) as *mut u8;
        wv(header, op as u64);
        wv(header.add(1), sector);
        wv(status, 255);
        if op == 1 {
            core::ptr::copy_nonoverlapping(buf.as_ptr(), data, buf.len())
        }
        self.desc(0, self.dma, 16, 1, if op == 4 { 2 } else { 1 });
        self.desc(
            1,
            data as usize,
            buf.len() as u32,
            if op == 1 { 1 } else { 3 },
            2,
        );
        self.desc(2, status as usize, 1, 2, 0);
        let avail = (self.queue + 16 * self.count as usize) as *mut u16;
        wv(avail.add(2 + (self.idx % self.count) as usize), 0);
        fence(Ordering::SeqCst);
        self.idx = self.idx.wrapping_add(1);
        wv(avail.add(1), self.idx);
        fence(Ordering::SeqCst);
        put16(self.port + 16, 0);
        for _ in 0..2_000_000 {
            if rv((self.used + 2) as *const u16) == self.idx {
                fence(Ordering::SeqCst);
                let _ = read(self.port + 19);
                if rv(status) != 0 {
                    self.online = false;
                    return false;
                }
                if op == 0 || op == 8 {
                    core::ptr::copy_nonoverlapping(data, buf.as_mut_ptr(), buf.len())
                }
                return true;
            }
            core::hint::spin_loop()
        }
        self.online = false;
        log("IO_TIMEOUT\n");
        false
    }
    pub fn transfer(&mut self, sector: u64, buf: &mut [u8], write: bool) -> bool {
        if sector < 8 || sector > 128 || buf.len() % 512 != 0 {
            return false;
        }
        unsafe {
            self.request(write as u32, sector, buf) && (!write || self.request(4, 0, &mut []))
        }
    }
}
