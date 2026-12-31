//! Read-only FAT12 root import. One sector per cluster, ASCII 8.3 text only.
use crate::fs::{Text, Volume};
fn le16(d: &[u8], p: usize) -> Option<usize> {
    Some(u16::from_le_bytes(d.get(p..p + 2)?.try_into().ok()?) as usize)
}
pub fn import(d: &[u8], v: &mut Volume) -> Option<()> {
    if d.get(510..512)? != [85, 170]
        || le16(d, 11)? != 512
        || d[13] != 1
        || le16(d, 19)? * 512 != d.len()
    {
        return None;
    }
    let fat = 512 * le16(d, 14)?;
    let size = 512 * le16(d, 22)?;
    let table = d.get(fat..fat + size)?;
    let root = fat + size * d[16] as usize;
    let stop = root + le16(d, 17)? * 32;
    let data = (stop + 511) & !511;
    for e in d.get(root..stop)?.chunks_exact(32) {
        if e[0] == 0 {
            break;
        }
        if e[0] == 229 || e[11] & 0x18 != 0 {
            continue;
        }
        let mut name = Text::<24>::empty();
        for (i, &b) in e[..11].iter().enumerate() {
            if b == 32 {
                continue;
            }
            if i == 8 {
                name.edit(b'.')
            }
            name.edit(if i == 0 { b } else { b.to_ascii_lowercase() })
        }
        let len = u32::from_le_bytes(e[28..32].try_into().ok()?) as usize;
        if len > 2048 {
            return None;
        }
        let mut cluster = le16(e, 26)?;
        let mut buf = [0u8; 2048];
        for part in buf[..len].chunks_mut(512) {
            if !(2..0xff0).contains(&cluster) {
                return None;
            }
            let offset = data + (cluster - 2) * 512;
            part.copy_from_slice(d.get(offset..offset + part.len())?);
            let pair = le16(table, cluster * 3 / 2)?;
            cluster = if cluster & 1 == 0 {
                pair & 4095
            } else {
                pair >> 4
            };
        }
        if len > 0 && cluster < 0xff8 {
            return None;
        }
        v.add(name.str(), core::str::from_utf8(&buf[..len]).ok()?)?;
    }
    Some(())
}
