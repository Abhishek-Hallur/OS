//! Luma text encoding + standard RFC 1951 DEFLATE & RFC 1952 GZIP codecs.
#![allow(dead_code)]
extern crate alloc;
use alloc::{vec, vec::Vec};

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

pub fn crc32(data: &[u8]) -> u32 {
    let mut c = !0u32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = (c >> 1) ^ (0xedb88320 & 0u32.wrapping_sub(c & 1));
        }
    }
    !c
}

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
    131, 163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];
const CL_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

struct BitWriter {
    out: Vec<u8>,
    bit_buf: u32,
    bit_cnt: u8,
}

impl BitWriter {
    fn new(cap: usize) -> Self {
        Self {
            out: Vec::with_capacity(cap),
            bit_buf: 0,
            bit_cnt: 0,
        }
    }

    fn write_bits_lsb(&mut self, val: u32, n: u8) {
        self.bit_buf |= (val & ((1u32 << n) - 1)) << self.bit_cnt;
        self.bit_cnt += n;
        while self.bit_cnt >= 8 {
            self.out.push((self.bit_buf & 0xff) as u8);
            self.bit_buf >>= 8;
            self.bit_cnt -= 8;
        }
    }

    fn write_huff_msb(&mut self, code: u16, n: u8) {
        let mut rev = 0u32;
        for i in 0..n {
            if (code >> (n - 1 - i)) & 1 != 0 {
                rev |= 1u32 << i;
            }
        }
        self.write_bits_lsb(rev, n);
    }

    fn align_byte(&mut self) {
        if self.bit_cnt > 0 {
            self.out.push((self.bit_buf & 0xff) as u8);
            self.bit_buf = 0;
            self.bit_cnt = 0;
        }
    }

    fn write_fixed_lit(&mut self, sym: u16) {
        match sym {
            0..=143 => self.write_huff_msb(0x30 + sym, 8),
            144..=255 => self.write_huff_msb(0x190 + (sym - 144), 9),
            256..=279 => self.write_huff_msb(sym - 256, 7),
            280..=287 => self.write_huff_msb(0xC0 + (sym - 280), 8),
            _ => {}
        }
    }

    fn finish(mut self) -> Vec<u8> {
        self.align_byte();
        self.out
    }

    fn checkpoint(&self) -> (usize, u32, u8) {
        (self.out.len(), self.bit_buf, self.bit_cnt)
    }

    fn restore(&mut self, cp: (usize, u32, u8)) {
        self.out.truncate(cp.0);
        self.bit_buf = cp.1;
        self.bit_cnt = cp.2;
    }
}

fn find_len_code(len: usize) -> (u16, u8, u32) {
    for i in (0..29).rev() {
        if len >= LEN_BASE[i] as usize {
            return (257 + i as u16, LEN_EXTRA[i], (len - LEN_BASE[i] as usize) as u32);
        }
    }
    (257, 0, 0)
}

fn find_dist_code(dist: usize) -> (u16, u8, u32) {
    for i in (0..30).rev() {
        if dist >= DIST_BASE[i] as usize {
            return (i as u16, DIST_EXTRA[i], (dist - DIST_BASE[i] as usize) as u32);
        }
    }
    (0, 0, 0)
}

/// Compress `src` using standard RFC 1951 DEFLATE (Fixed Huffman + LZ77,
/// falling back to Stored blocks if a chunk expands).
pub fn deflate_compress(src: &[u8]) -> Vec<u8> {
    let mut bw = BitWriter::new(src.len() / 2 + 16);
    if src.is_empty() {
        compress_fixed_block_into(&mut bw, &[], true);
        return bw.finish();
    }
    const CHUNK: usize = 32768;
    let total_chunks = src.len().div_ceil(CHUNK);
    for (idx, chunk) in src.chunks(CHUNK).enumerate() {
        let is_final = idx + 1 == total_chunks;
        let cp = bw.checkpoint();
        compress_fixed_block_into(&mut bw, chunk, is_final);
        if bw.out.len() - cp.0 > chunk.len() + 5 {
            bw.restore(cp);
            bw.write_bits_lsb(is_final as u32, 1);
            bw.write_bits_lsb(0, 2); // BTYPE = 00 (Stored)
            bw.align_byte();
            let len = chunk.len() as u16;
            let nlen = !len;
            bw.out.extend_from_slice(&len.to_le_bytes());
            bw.out.extend_from_slice(&nlen.to_le_bytes());
            bw.out.extend_from_slice(chunk);
        }
    }
    bw.finish()
}

fn compress_fixed_block_into(bw: &mut BitWriter, block: &[u8], is_final: bool) {
    bw.write_bits_lsb(is_final as u32, 1);
    bw.write_bits_lsb(1, 2); // BTYPE = 01 (Fixed Huffman)

    let mut head = [u16::MAX; 4096];
    let mut prev = vec![u16::MAX; block.len().max(1)];
    let mut i = 0usize;
    while i < block.len() {
        let mut best_len = 0usize;
        let mut best_dist = 0usize;
        if i + 2 < block.len() {
            let h = (((block[i] as usize) << 4)
                ^ ((block[i + 1] as usize) << 2)
                ^ (block[i + 2] as usize))
                & 4095;
            let mut cur = head[h];
            prev[i] = cur;
            head[h] = i as u16;
            let mut steps = 0usize;
            while cur != u16::MAX && steps < 16 {
                let j = cur as usize;
                let dist = i - j;
                if dist == 0 || dist > 32768 {
                    break;
                }
                let max_l = (block.len() - i).min(258);
                if max_l > best_len
                    && block[j] == block[i]
                    && block[j + 1] == block[i + 1]
                    && block[j + 2] == block[i + 2]
                {
                    let mut l = 3;
                    while l < max_l && block[j + l] == block[i + l] {
                        l += 1;
                    }
                    if l > best_len {
                        best_len = l;
                        best_dist = dist;
                        if l == 258 {
                            break;
                        }
                    }
                }
                cur = prev[j];
                steps += 1;
            }
        }
        if best_len >= 3 {
            let (lsym, lextra, lval) = find_len_code(best_len);
            bw.write_fixed_lit(lsym);
            if lextra > 0 {
                bw.write_bits_lsb(lval, lextra);
            }
            let (dsym, dextra, dval) = find_dist_code(best_dist);
            bw.write_huff_msb(dsym, 5);
            if dextra > 0 {
                bw.write_bits_lsb(dval, dextra);
            }
            for k in 1..best_len {
                let pos = i + k;
                if pos + 2 < block.len() {
                    let h = (((block[pos] as usize) << 4)
                        ^ ((block[pos + 1] as usize) << 2)
                        ^ (block[pos + 2] as usize))
                        & 4095;
                    prev[pos] = head[h];
                    head[h] = pos as u16;
                }
            }
            i += best_len;
        } else {
            bw.write_fixed_lit(block[i] as u16);
            i += 1;
        }
    }
    bw.write_fixed_lit(256);
}

struct BitReader<'a> {
    src: &'a [u8],
    pos: usize,
    bit_buf: u32,
    bit_cnt: u8,
}

impl<'a> BitReader<'a> {
    fn new(src: &'a [u8]) -> Self {
        Self {
            src,
            pos: 0,
            bit_buf: 0,
            bit_cnt: 0,
        }
    }

    fn ensure(&mut self, n: u8) -> bool {
        while self.bit_cnt < n {
            if self.pos >= self.src.len() {
                return false;
            }
            self.bit_buf |= (self.src[self.pos] as u32) << self.bit_cnt;
            self.pos += 1;
            self.bit_cnt += 8;
        }
        true
    }

    fn read_bits(&mut self, n: u8) -> Option<u32> {
        if n == 0 {
            return Some(0);
        }
        if !self.ensure(n) {
            return None;
        }
        let v = self.bit_buf & ((1u32 << n) - 1);
        self.bit_buf >>= n;
        self.bit_cnt -= n;
        Some(v)
    }

    fn read_bit(&mut self) -> Option<u32> {
        self.read_bits(1)
    }

    fn align_byte(&mut self) {
        let drop = self.bit_cnt & 7;
        self.bit_buf >>= drop;
        self.bit_cnt -= drop;
        // Return unread whole bytes back to pos? No, bit_cnt is multiple of 8 <= 24.
        let back = (self.bit_cnt / 8) as usize;
        self.pos -= back;
        self.bit_buf = 0;
        self.bit_cnt = 0;
    }

    fn read_u16_aligned(&mut self) -> Option<u16> {
        if self.pos + 2 > self.src.len() {
            return None;
        }
        let v = u16::from_le_bytes([self.src[self.pos], self.src[self.pos + 1]]);
        self.pos += 2;
        Some(v)
    }
}

struct HuffTree {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl HuffTree {
    fn from_lengths(lengths: &[u8]) -> Option<Self> {
        let mut counts = [0u16; 16];
        for &l in lengths {
            if l as usize > 15 {
                return None;
            }
            counts[l as usize] += 1;
        }
        if counts[0] as usize == lengths.len() {
            // Allow empty distance tree if unused, otherwise valid.
            return Some(Self {
                counts,
                symbols: vec![0; lengths.len()],
            });
        }
        let mut left = 1i32;
        for len in 1..=15 {
            left <<= 1;
            left -= counts[len] as i32;
            if left < 0 {
                return None;
            }
        }
        let mut offs = [0u16; 16];
        for len in 1..15 {
            offs[len + 1] = offs[len] + counts[len];
        }
        let mut symbols = vec![0u16; lengths.len()];
        for (sym, &l) in lengths.iter().enumerate() {
            if l != 0 {
                let idx = offs[l as usize] as usize;
                offs[l as usize] += 1;
                symbols[idx] = sym as u16;
            }
        }
        Some(Self { counts, symbols })
    }

    fn decode(&self, br: &mut BitReader<'_>) -> Option<u16> {
        let mut code = 0i32;
        let mut first = 0i32;
        let mut index = 0i32;
        for len in 1..=15 {
            code |= br.read_bit()? as i32;
            let count = self.counts[len] as i32;
            if code - count < first {
                let pos = (index + (code - first)) as usize;
                return self.symbols.get(pos).copied();
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        None
    }
}

fn fixed_trees() -> (HuffTree, HuffTree) {
    let mut lit_len = [0u8; 288];
    for s in 0..=143 {
        lit_len[s] = 8;
    }
    for s in 144..=255 {
        lit_len[s] = 9;
    }
    for s in 256..=279 {
        lit_len[s] = 7;
    }
    for s in 280..=287 {
        lit_len[s] = 8;
    }
    let dist_len = [5u8; 32];
    (
        HuffTree::from_lengths(&lit_len).unwrap(),
        HuffTree::from_lengths(&dist_len).unwrap(),
    )
}

/// Decompress a standard RFC 1951 DEFLATE stream (Stored, Fixed, and Dynamic Huffman).
pub fn deflate_decompress(src: &[u8]) -> Option<Vec<u8>> {
    const MAX_OUT: usize = 16 * 1024 * 1024;
    let mut br = BitReader::new(src);
    let mut out = Vec::new();
    let (fixed_lit, fixed_dist) = fixed_trees();

    loop {
        let bfinal = br.read_bit()?;
        let btype = br.read_bits(2)?;
        match btype {
            0 => {
                // Stored block
                br.align_byte();
                let len = br.read_u16_aligned()? as usize;
                let nlen = br.read_u16_aligned()?;
                if (len as u16) != !nlen {
                    return None;
                }
                if br.pos + len > br.src.len() || out.len() + len > MAX_OUT {
                    return None;
                }
                out.extend_from_slice(&br.src[br.pos..br.pos + len]);
                br.pos += len;
            }
            1 | 2 => {
                let (dyn_lit, dyn_dist);
                let (lit_tree, dist_tree) = if btype == 1 {
                    (&fixed_lit, &fixed_dist)
                } else {
                    let hlit = br.read_bits(5)? as usize + 257;
                    let hdist = br.read_bits(5)? as usize + 1;
                    let hclen = br.read_bits(4)? as usize + 4;
                    if hlit > 286 || hdist > 30 {
                        return None;
                    }
                    let mut cl_lens = [0u8; 19];
                    for i in 0..hclen {
                        cl_lens[CL_ORDER[i]] = br.read_bits(3)? as u8;
                    }
                    let cl_tree = HuffTree::from_lengths(&cl_lens)?;
                    let total = hlit + hdist;
                    let mut lens = Vec::with_capacity(total);
                    while lens.len() < total {
                        let sym = cl_tree.decode(&mut br)?;
                        match sym {
                            0..=15 => lens.push(sym as u8),
                            16 => {
                                let prev = *lens.last()?;
                                let rep = br.read_bits(2)? as usize + 3;
                                if lens.len() + rep > total {
                                    return None;
                                }
                                lens.resize(lens.len() + rep, prev);
                            }
                            17 => {
                                let rep = br.read_bits(3)? as usize + 3;
                                if lens.len() + rep > total {
                                    return None;
                                }
                                lens.resize(lens.len() + rep, 0);
                            }
                            18 => {
                                let rep = br.read_bits(7)? as usize + 11;
                                if lens.len() + rep > total {
                                    return None;
                                }
                                lens.resize(lens.len() + rep, 0);
                            }
                            _ => return None,
                        }
                    }
                    if lens[256] == 0 {
                        return None;
                    }
                    dyn_lit = HuffTree::from_lengths(&lens[..hlit])?;
                    dyn_dist = HuffTree::from_lengths(&lens[hlit..])?;
                    (&dyn_lit, &dyn_dist)
                };

                loop {
                    let sym = lit_tree.decode(&mut br)?;
                    match sym {
                        0..=255 => {
                            if out.len() >= MAX_OUT {
                                return None;
                            }
                            out.push(sym as u8);
                        }
                        256 => break,
                        257..=285 => {
                            let idx = (sym - 257) as usize;
                            let length = LEN_BASE[idx] as usize + br.read_bits(LEN_EXTRA[idx])? as usize;
                            let dsym = dist_tree.decode(&mut br)? as usize;
                            if dsym >= 30 {
                                return None;
                            }
                            let dist = DIST_BASE[dsym] as usize + br.read_bits(DIST_EXTRA[dsym])? as usize;
                            if dist == 0 || dist > out.len() || out.len() + length > MAX_OUT {
                                return None;
                            }
                            for _ in 0..length {
                                let b = out[out.len() - dist];
                                out.push(b);
                            }
                        }
                        _ => return None,
                    }
                }
            }
            _ => return None,
        }
        if bfinal != 0 {
            break;
        }
    }
    Some(out)
}

/// Wrap DEFLATE-compressed payload in a standard RFC 1952 GZIP container.
pub fn gzip_compress(src: &[u8]) -> Vec<u8> {
    let deflate = deflate_compress(src);
    let mut out = Vec::with_capacity(10 + deflate.len() + 8);
    out.extend_from_slice(&[0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3]);
    out.extend_from_slice(&deflate);
    out.extend_from_slice(&crc32(src).to_le_bytes());
    out.extend_from_slice(&(src.len() as u32).to_le_bytes());
    out
}

/// Decompress a standard RFC 1952 GZIP stream and verify CRC32 & ISIZE.
pub fn gzip_decompress(src: &[u8]) -> Option<Vec<u8>> {
    if src.len() < 18 || src[0] != 0x1f || src[1] != 0x8b || src[2] != 8 {
        return None;
    }
    let flg = src[3];
    let mut pos = 10usize;
    if flg & 0x04 != 0 {
        let xlen = u16::from_le_bytes([*src.get(pos)?, *src.get(pos + 1)?]) as usize;
        pos += 2 + xlen;
    }
    if flg & 0x08 != 0 {
        while *src.get(pos)? != 0 {
            pos += 1;
        }
        pos += 1;
    }
    if flg & 0x10 != 0 {
        while *src.get(pos)? != 0 {
            pos += 1;
        }
        pos += 1;
    }
    if flg & 0x02 != 0 {
        pos += 2;
    }
    if pos + 8 > src.len() {
        return None;
    }
    let deflate_end = src.len() - 8;
    let data = deflate_decompress(&src[pos..deflate_end])?;
    let expected_crc = u32::from_le_bytes(src[deflate_end..deflate_end + 4].try_into().ok()?);
    let expected_len = u32::from_le_bytes(src[deflate_end + 4..deflate_end + 8].try_into().ok()?);
    if crc32(&data) != expected_crc || (data.len() as u32) != expected_len {
        return None;
    }
    Some(data)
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
    // RFC 1951 DEFLATE & RFC 1952 GZIP checks (empty, repetitive, multi-block, corrupt).
    assert_eq!(deflate_decompress(&deflate_compress(b"")).as_deref(), Some(&b""[..]));
    let mut big = Vec::with_capacity(40000);
    for i in 0..40000 {
        big.push(b"LumaFS-DEFLATE-check-"[i % 21]);
    }
    let gz = gzip_compress(&big);
    assert!(gz.len() < big.len() / 2);
    assert_eq!(gzip_decompress(&gz).as_deref(), Some(big.as_slice()));
    let mut bad_gz = gz.clone();
    bad_gz[12] ^= 0xff;
    assert!(gzip_decompress(&bad_gz).is_none());
    crate::hal::log("ROUNDTRIPS_512\n");
    crate::hal::log("CODEC_OK\n")
}
