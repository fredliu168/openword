//! RFC 1951 raw DEFLATE decoder (no external crates).
//!
//! DOCX packages are ZIP archives; WPS Writer (and Word) emit DEFLATE-compressed
//! parts. The reader therefore needs a raw inflate implementation. The writer
//! emits STORE (method 0) entries, which every OPC consumer accepts.

use crate::error::{Error, Result};

const MAX_BITS: usize = 15;

struct BitReader<'a> {
    data: &'a [u8],
    bitpos: usize,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, bitpos: 0 }
    }

    fn read_bit(&mut self) -> Result<u32> {
        let byte = self.bitpos >> 3;
        if byte >= self.data.len() {
            return Err(Error::Deflate("unexpected end of stream".into()));
        }
        let bit = (self.data[byte] >> (self.bitpos & 7)) & 1;
        self.bitpos += 1;
        Ok(bit as u32)
    }

    fn read_bits(&mut self, n: u32) -> Result<u32> {
        let mut v = 0u32;
        for i in 0..n {
            v |= self.read_bit()? << i;
        }
        Ok(v)
    }

    fn align_byte(&mut self) {
        self.bitpos = (self.bitpos + 7) & !7;
    }

    fn read_u16_aligned(&mut self) -> Result<u16> {
        let byte = self.bitpos >> 3;
        if byte + 2 > self.data.len() {
            return Err(Error::Deflate("truncated stored block".into()));
        }
        let v = u16::from_le_bytes([self.data[byte], self.data[byte + 1]]);
        self.bitpos += 16;
        Ok(v)
    }
}

/// Canonical Huffman decoder in the style of Mark Adler's `puff`.
struct Huffman {
    counts: [u16; MAX_BITS + 1],
    symbols: Vec<u16>,
}

impl Huffman {
    fn from_lengths(lengths: &[u8]) -> Result<Self> {
        let mut counts = [0u16; MAX_BITS + 1];
        for &len in lengths {
            if len as usize > MAX_BITS {
                return Err(Error::Deflate("code length exceeds 15".into()));
            }
            if len > 0 {
                counts[len as usize] += 1;
            }
        }
        let mut offsets = [0usize; MAX_BITS + 2];
        for len in 1..=MAX_BITS {
            offsets[len + 1] = offsets[len] + counts[len] as usize;
        }
        let mut symbols = vec![0u16; offsets[MAX_BITS + 1]];
        for (sym, &len) in lengths.iter().enumerate() {
            if len > 0 {
                let idx = offsets[len as usize];
                symbols[idx] = sym as u16;
                offsets[len as usize] += 1;
            }
        }
        Ok(Self { counts, symbols })
    }

    fn decode(&self, br: &mut BitReader<'_>) -> Result<u16> {
        let mut code = 0i32;
        let mut first = 0i32;
        let mut index = 0i32;
        for len in 1..=MAX_BITS {
            code |= br.read_bit()? as i32;
            let count = self.counts[len] as i32;
            if code - first < count {
                let pos = (index + (code - first)) as usize;
                return self
                    .symbols
                    .get(pos)
                    .copied()
                    .ok_or_else(|| Error::Deflate("invalid huffman code".into()));
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err(Error::Deflate("invalid huffman code length".into()))
    }
}

const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LENGTH_EXTRA: [u8; 29] = [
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
const CODE_LEN_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

fn fixed_trees() -> Result<(Huffman, Huffman)> {
    let mut lit = vec![0u8; 288];
    for (i, l) in lit.iter_mut().enumerate() {
        *l = match i {
            0..=143 => 8,
            144..=255 => 9,
            256..=279 => 7,
            _ => 8,
        };
    }
    let dist = vec![5u8; 32];
    Ok((Huffman::from_lengths(&lit)?, Huffman::from_lengths(&dist)?))
}

fn dynamic_trees(br: &mut BitReader<'_>) -> Result<(Huffman, Huffman)> {
    let hlit = br.read_bits(5)? as usize + 257;
    let hdist = br.read_bits(5)? as usize + 1;
    let hclen = br.read_bits(4)? as usize + 4;
    if hlit > 286 || hdist > 30 {
        return Err(Error::Deflate("dynamic table too large".into()));
    }
    let mut cl_lengths = [0u8; 19];
    for &idx in CODE_LEN_ORDER.iter().take(hclen) {
        cl_lengths[idx] = br.read_bits(3)? as u8;
    }
    let cl_tree = Huffman::from_lengths(&cl_lengths)?;
    let total = hlit + hdist;
    let mut lengths = Vec::with_capacity(total);
    while lengths.len() < total {
        let sym = cl_tree.decode(br)?;
        match sym {
            0..=15 => lengths.push(sym as u8),
            16 => {
                let prev = *lengths
                    .last()
                    .ok_or_else(|| Error::Deflate("repeat with no previous length".into()))?;
                let n = 3 + br.read_bits(2)? as usize;
                if lengths.len() + n > total {
                    return Err(Error::Deflate("code length repeat overflow".into()));
                }
                lengths.extend(std::iter::repeat(prev).take(n));
            }
            17 => {
                let n = 3 + br.read_bits(3)? as usize;
                if lengths.len() + n > total {
                    return Err(Error::Deflate("zero repeat overflow".into()));
                }
                lengths.extend(std::iter::repeat(0u8).take(n));
            }
            18 => {
                let n = 11 + br.read_bits(7)? as usize;
                if lengths.len() + n > total {
                    return Err(Error::Deflate("long zero repeat overflow".into()));
                }
                lengths.extend(std::iter::repeat(0u8).take(n));
            }
            _ => return Err(Error::Deflate("bad code length symbol".into())),
        }
    }
    let lit = Huffman::from_lengths(&lengths[..hlit])?;
    let dist = Huffman::from_lengths(&lengths[hlit..])?;
    Ok((lit, dist))
}

fn inflate_block(
    br: &mut BitReader<'_>,
    lit: &Huffman,
    dist: &Huffman,
    out: &mut Vec<u8>,
    limit: usize,
) -> Result<()> {
    loop {
        let sym = lit.decode(br)? as usize;
        if sym < 256 {
            if out.len() >= limit {
                return Err(Error::Deflate("output limit exceeded".into()));
            }
            out.push(sym as u8);
        } else if sym == 256 {
            return Ok(());
        } else {
            let li = sym - 257;
            if li >= LENGTH_BASE.len() {
                return Err(Error::Deflate("invalid length code".into()));
            }
            let len = LENGTH_BASE[li] as usize + br.read_bits(LENGTH_EXTRA[li] as u32)? as usize;
            let di = dist.decode(br)? as usize;
            if di >= DIST_BASE.len() {
                return Err(Error::Deflate("invalid distance code".into()));
            }
            let distance =
                DIST_BASE[di] as usize + br.read_bits(DIST_EXTRA[di] as u32)? as usize;
            if distance == 0 || distance > out.len() {
                return Err(Error::Deflate(format!(
                    "distance points before output start (distance={distance}, out_len={})",
                    out.len()
                )));
            }
            if out.len() + len > limit {
                return Err(Error::Deflate("output limit exceeded".into()));
            }
            for _ in 0..len {
                let b = out[out.len() - distance];
                out.push(b);
            }
        }
    }
}

/// Decompress a raw DEFLATE stream (as stored inside ZIP method 8).
pub fn inflate_raw(data: &[u8], limit: usize) -> Result<Vec<u8>> {
    let mut br = BitReader::new(data);
    let mut out = Vec::new();
    loop {
        let bfinal = br.read_bits(1)?;
        let btype = br.read_bits(2)?;
        match btype {
            0 => {
                br.align_byte();
                let len = br.read_u16_aligned()? as usize;
                let nlen = br.read_u16_aligned()?;
                if len != (!nlen & 0xFFFF) as usize {
                    return Err(Error::Deflate("stored block length check failed".into()));
                }
                if out.len() + len > limit {
                    return Err(Error::Deflate("output limit exceeded".into()));
                }
                let byte = br.bitpos >> 3;
                if byte + len > data.len() {
                    return Err(Error::Deflate("truncated stored block".into()));
                }
                out.extend_from_slice(&data[byte..byte + len]);
                br.bitpos += len * 8;
            }
            1 => {
                let (lit, dist) = fixed_trees()?;
                inflate_block(&mut br, &lit, &dist, &mut out, limit)?;
            }
            2 => {
                let (lit, dist) = dynamic_trees(&mut br)?;
                inflate_block(&mut br, &lit, &dist, &mut out, limit)?;
            }
            _ => return Err(Error::Deflate("reserved block type 3".into())),
        }
        if bfinal == 1 {
            break;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inflate_fixed_block_from_python_zlib() {
        // zlib.compressobj(level=6, wbits=-15) over the text below.
        let data: &[u8] = &[
            0xcb, 0x48, 0xcd, 0xc9, 0xc9, 0x57, 0xc8, 0x40, 0x90, 0x00,
        ];
        let out = inflate_raw(data, 1024).unwrap();
        assert_eq!(out, b"hello hello hello");
    }

    #[test]
    fn inflate_long_repetitive_fixed_block() {
        // zlib.compressobj(level=9, wbits=-15) over the pangram repeated 20x;
        // first byte 0x0b => BFINAL=1, BTYPE=01 (fixed Huffman) with matches.
        // Dynamic-Huffman (BTYPE=10) streams emitted by WPS itself are covered by
        // the `wps_authored_reference_is_parsed_faithfully` integration test.
        let data: &[u8] = &[
            0x0b, 0xc9, 0x48, 0x55, 0x28, 0x2c, 0xcd, 0x4c, 0xce, 0x56, 0x48, 0x2a, 0xca, 0x2f,
            0xcf, 0x53, 0x48, 0xcb, 0xaf, 0x50, 0xc8, 0x2a, 0xcd, 0x2d, 0x28, 0x56, 0xc8, 0x2f,
            0x4b, 0x2d, 0x52, 0x28, 0x01, 0x4a, 0xe7, 0x24, 0x56, 0x55, 0x2a, 0xa4, 0xe4, 0xa7, 0xeb, 0x29, 0x84,
            0x8c, 0x2a, 0x1e, 0x55, 0x3c, 0xaa, 0x98, 0xda, 0x8a, 0x01,
        ];
        let want = b"The quick brown fox jumps over the lazy dog. ".repeat(20);
        assert_eq!(inflate_raw(data, 4096).unwrap(), want);
    }

    #[test]
    fn stored_block() {
        // BFINAL=1, BTYPE=00, pad to byte, LEN=3, NLEN=~3, "abc"
        let data = [0x01, 0x03, 0x00, 0xFC, 0xFF, b'a', b'b', b'c'];
        assert_eq!(inflate_raw(&data, 16).unwrap(), b"abc");
    }
}
