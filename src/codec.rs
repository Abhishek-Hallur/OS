//! Luma text encoding. ASCII literals are unchanged. A high-bit byte and
//! one distance byte represent a 3..130 byte match in the previous 255 bytes.
pub fn pack(src: &[u8], dst: &mut [u8; 2048]) -> usize {
    let (mut i, mut out) = (0, 0);
    let mut recent = [usize::MAX; 256];
    while i < src.len() {
        let mut n = 0;
        let mut distance = 0;
        if i + 2 < src.len() {
            let key = (src[i] ^ src[i + 1].rotate_left(3) ^ src[i + 2].rotate_left(5)) as usize;
            let j = recent[key];
            recent[key] = i;
            if j < i && i - j <= 255 {
                distance = i - j;
                while i + n < src.len() && n < 130 && src[i + n] == src[j + n] {
                    n += 1
                }
            }
        }
        if n >= 3 {
            dst[out] = 128 + (n - 3) as u8;
            dst[out + 1] = distance as u8;
            i += n;
            out += 2
        } else {
            dst[out] = src[i];
            i += 1;
            out += 1
        }
    }
    out
}
pub fn expand(src: &[u8], dst: &mut [u8; 2048]) -> Option<usize> {
    let mut bytes = src.iter();
    let mut pos = 0;
    while let Some(&b) = bytes.next() {
        if b < 128 {
            *dst.get_mut(pos)? = b;
            pos += 1
        } else {
            let n = (b as usize & 127) + 3;
            let dist = *bytes.next()? as usize;
            if dist == 0 || dist > pos || n > 2048 - pos {
                return None;
            }
            for _ in 0..n {
                dst[pos] = dst[pos - dist];
                pos += 1
            }
        }
    }
    Some(pos)
}
#[cfg(user_probe)]
pub fn tests() {
    let mut raw = [0; 2048];
    let mut encoded = [0; 2048];
    let mut decoded = [0; 2048];
    for size in [0, 1, 2, 3, 17, 127, 255, 512, 2048] {
        for period in [1, 3, 19, 97] {
            for i in 0..size {
                raw[i] = 32 + (i % period) as u8 % 94
            }
            let n = pack(&raw[..size], &mut encoded);
            assert!(
                n <= size
                    && expand(&encoded[..n], &mut decoded) == Some(size)
                    && decoded[..size] == raw[..size]
            );
        }
    }
    for invalid in [&[255u8][..], &[128, 0], &[129, 4]] {
        assert!(expand(invalid, &mut decoded).is_none())
    }
    // Property checks over varying entropy and repeated patterns.
    let mut seed = 12345u32;
    for k in 0..512 {
        let n = k * 4 + 3;
        for b in &mut raw[..n] {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            *b = 32 + ((seed >> 24) as u8) % (1 + k as u8 % 94);
        }
        let m = pack(&raw[..n], &mut encoded);
        assert!(
            m <= n && expand(&encoded[..m], &mut decoded) == Some(n) && raw[..n] == decoded[..n]
        );
    }
    crate::hal::log("ROUNDTRIPS_512\n");
    crate::hal::log("CODEC_OK\n")
}
