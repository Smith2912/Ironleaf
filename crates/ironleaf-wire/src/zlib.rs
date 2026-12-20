//! Pure safe-Rust RFC 1950 (zlib) and RFC 1951 (deflate) codec.
use crate::WireError;

const WINDOW_SIZE: usize = 32_768;
const WINDOW_MASK: usize = WINDOW_SIZE - 1;
const HASH_SIZE: usize = 32_768;
const MIN_MATCH: usize = 3;
const MAX_MATCH: usize = 258;
const MAX_CHAIN: usize = 32;
const MAX_BITS: usize = 15;
const NONE: u32 = u32::MAX;

const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LENGTH_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
// Use the first covering code, including the encoder's existing choice at
// length 258. Computing this once preserves the exact stream on the wire.
const LENGTH_INDEX: [u8; MAX_MATCH + 1] = {
    let mut table = [0; MAX_MATCH + 1];
    let mut code = 0;
    let mut len = MIN_MATCH;
    while len <= MAX_MATCH {
        if len >= LENGTH_BASE[code] as usize + (1 << LENGTH_EXTRA[code]) {
            code += 1;
        }
        table[len] = code as u8;
        len += 1;
    }
    table
};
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

/// Computes the RFC 1950 Adler-32 checksum.
pub fn adler32(data: &[u8]) -> u32 {
    const MOD_ADLER: u32 = 65_521;
    let mut s1: u32 = 1;
    let mut s2: u32 = 0;
    for chunk in data.chunks(5552) {
        // Sixteen independent sums replace the per-byte dependency
        // chain. The first byte contributes to all sixteen prefix sums,
        // the last to just one. Keep the 5,552-byte u32 reduction bound.
        let (groups, tail) = chunk.as_chunks::<16>();
        let mut sums = [0_u32; 16];
        let mut prefixes = [0_u32; 16];
        for group in groups {
            for i in 0..16 {
                prefixes[i] += sums[i];
                sums[i] += u32::from(group[i]);
            }
        }
        s2 += groups.len() as u32 * 16 * s1;
        for i in 0..16 {
            s1 += sums[i];
            s2 += 16 * prefixes[i] + (16 - i as u32) * sums[i];
        }
        for &byte in tail {
            s1 += u32::from(byte);
            s2 += s1;
        }
        s1 %= MOD_ADLER;
        s2 %= MOD_ADLER;
    }
    (s2 << 16) | s1
}

#[inline]
fn hash3(b0: u8, b1: u8, b2: u8) -> usize {
    // Palette nibbles repeat at fixed bit positions. Mix all 24 input
    // bits before picking the bucket so unrelated prefixes share fewer
    // chains. The same byte comparisons still verify every match.
    let v = u32::from_le_bytes([b0, b1, b2, 0]);
    (v.wrapping_mul(0x9e37_79b1) >> (32 - HASH_SIZE.ilog2())) as usize
}

struct BitWriter {
    out: Vec<u8>,
    bit_buf: u64,
    bit_count: u8,
}

impl BitWriter {
    fn try_with_capacity(cap: usize) -> Result<Self, WireError> {
        let mut out = Vec::new();
        out.try_reserve(cap)
            .map_err(|_| WireError::AllocationFailed)?;
        Ok(Self {
            out,
            bit_buf: 0,
            bit_count: 0,
        })
    }

    #[inline]
    fn write_bits(&mut self, value: u32, count: u8) {
        let mask = if count == 32 {
            u32::MAX
        } else {
            (1_u32 << count) - 1
        };
        self.bit_buf |= u64::from(value & mask) << self.bit_count;
        self.bit_count += count;
        while self.bit_count >= 8 {
            self.out.push((self.bit_buf & 0xff) as u8);
            self.bit_buf >>= 8;
            self.bit_count -= 8;
        }
    }

    #[inline]
    fn write_huffman(&mut self, code_msb: u16, bits: u8) {
        let rev = u32::from(code_msb.reverse_bits() >> (16 - bits));
        self.write_bits(rev, bits);
    }

    fn flush_byte(&mut self) {
        if self.bit_count > 0 {
            self.out.push((self.bit_buf & 0xff) as u8);
            self.bit_buf = 0;
            self.bit_count = 0;
        }
    }
}

#[inline]
fn write_fixed_litlen(writer: &mut BitWriter, sym: u16) {
    match sym {
        0..=143 => writer.write_huffman(0x0030 + sym, 8),
        144..=255 => writer.write_huffman(0x0190 + (sym - 144), 9),
        256..=279 => writer.write_huffman(sym - 256, 7),
        280..=287 => writer.write_huffman(0x00c0 + (sym - 280), 8),
        _ => {}
    }
}

#[inline]
fn distance_index(distance: usize) -> usize {
    if distance <= 4 {
        return distance - 1;
    }
    // RFC 1951 divides each remaining power-of-two range in half.
    let offset = distance - 1;
    let exponent = offset.ilog2() as usize;
    2 * exponent + ((offset >> (exponent - 1)) & 1)
}

#[inline]
fn write_fixed_match(writer: &mut BitWriter, length: usize, distance: usize) {
    let len_idx = usize::from(LENGTH_INDEX[length]);
    write_fixed_litlen(writer, 257 + len_idx as u16);
    let len_extra = LENGTH_EXTRA[len_idx];
    if len_extra > 0 {
        writer.write_bits(
            (length - usize::from(LENGTH_BASE[len_idx])) as u32,
            len_extra,
        );
    }

    let dist_idx = distance_index(distance);
    writer.write_huffman(dist_idx as u16, 5);
    let dist_extra = DIST_EXTRA[dist_idx];
    if dist_extra > 0 {
        writer.write_bits(
            (distance - usize::from(DIST_BASE[dist_idx])) as u32,
            dist_extra,
        );
    }
}

// Each match fits in 31 bits including the 13 possible distance extras.
// Keep the encoder's first-covering length choice, including length 258.
const LENGTH_WORD: [(u32, u8); MAX_MATCH + 1] = {
    let mut entries = [(0, 0); MAX_MATCH + 1];
    let mut len = MIN_MATCH;
    while len <= MAX_MATCH {
        let i = LENGTH_INDEX[len] as usize;
        let symbol = i as u32 + 257;
        let (word, n) = if symbol <= 279 {
            (symbol - 256, 7)
        } else {
            (0xc0 + symbol - 280, 8)
        };
        let bits = word.reverse_bits() >> (32 - n);
        let extra = (len as u32 - LENGTH_BASE[i] as u32) << n;
        entries[len] = (bits | extra, n + LENGTH_EXTRA[i]);
        len += 1;
    }
    entries
};

#[inline]
fn write_packed_match(writer: &mut BitWriter, length: usize, distance: usize) {
    let (len, width) = LENGTH_WORD[length];
    let i = distance_index(distance);
    let code = (i as u32).reverse_bits() >> 27;
    let extra = distance as u32 - u32::from(DIST_BASE[i]);
    writer.write_bits(
        len | ((code | (extra << 5)) << width),
        width + 5 + DIST_EXTRA[i],
    );
}

// These equally sized windows may overlap. Count complete words first, then
// find the first unequal byte in the partial word or the short tail.
#[inline]
fn matching_prefix(a: &[u8], b: &[u8]) -> usize {
    let (left, tail_a) = a.as_chunks::<8>();
    let (right, tail_b) = b.as_chunks::<8>();
    for (i, (&x, &y)) in left.iter().zip(right).enumerate() {
        let diff = u64::from_le_bytes(x) ^ u64::from_le_bytes(y);
        if diff != 0 {
            return 8 * i + (diff.trailing_zeros() / 8) as usize;
        }
    }
    8 * left.len()
        + tail_a
            .iter()
            .zip(tail_b)
            .take_while(|(x, y)| x == y)
            .count()
}

trait History: Copy {
    const EMPTY: Self;
    fn store(pos: usize, previous: u32) -> Self;
    fn previous(self, pos: usize) -> u32;
}

impl History for u32 {
    const EMPTY: Self = NONE;
    fn store(_: usize, previous: u32) -> Self {
        previous
    }
    fn previous(self, _: usize) -> u32 {
        self
    }
}

impl History for u16 {
    const EMPTY: Self = 0;
    fn store(pos: usize, previous: u32) -> Self {
        (pos as u32).wrapping_sub(previous).min(u32::from(u16::MAX)) as u16
    }
    fn previous(self, pos: usize) -> u32 {
        (pos as u32).wrapping_sub(u32::from(self))
    }
}

#[inline]
fn insert_pos<H: History>(pos: usize, input: &[u8], head: &mut [u32], prev: &mut [H]) {
    if pos + 2 < input.len() {
        let h = hash3(input[pos], input[pos + 1], input[pos + 2]);
        prev[pos & WINDOW_MASK] = H::store(pos, head[h]);
        head[h] = pos as u32;
    }
}

fn encode_stored_zlib(input: &[u8], checksum: u32) -> Result<Vec<u8>, WireError> {
    let block_count = if input.is_empty() {
        1
    } else {
        input.len().div_ceil(65_535)
    };
    let total = 2_usize
        .checked_add(block_count.saturating_mul(5))
        .and_then(|v| v.checked_add(input.len()))
        .and_then(|v| v.checked_add(4))
        .ok_or(WireError::LimitExceeded)?;
    let mut out = Vec::new();
    out.try_reserve_exact(total)
        .map_err(|_| WireError::AllocationFailed)?;
    out.push(0x78);
    out.push(0x9c);
    if input.is_empty() {
        out.push(0x01);
        out.extend_from_slice(&0_u16.to_le_bytes());
        out.extend_from_slice(&(!0_u16).to_le_bytes());
    } else {
        let mut offset = 0;
        while offset < input.len() {
            let chunk_len = (input.len() - offset).min(65_535);
            let final_flag = u8::from(offset + chunk_len == input.len());
            out.push(final_flag);
            let len_u16 = chunk_len as u16;
            out.extend_from_slice(&len_u16.to_le_bytes());
            out.extend_from_slice(&(!len_u16).to_le_bytes());
            out.extend_from_slice(&input[offset..offset + chunk_len]);
            offset += chunk_len;
        }
    }
    out.extend_from_slice(&checksum.to_be_bytes());
    Ok(out)
}

/// Compresses `input` into an RFC 1950 zlib stream using bounded LZ77 hash-chain
/// matching and RFC 1951 fixed Huffman encoding (with stored-block fallback).
pub fn compress_zlib(input: &[u8]) -> Result<Vec<u8>, WireError> {
    compress_trial::<0, u32>(input)
}

#[doc(hidden)]
pub fn compare_chunk_compression(input: &[u8], mode: usize) -> Result<Vec<u8>, WireError> {
    match mode {
        1 => compress_trial::<1, u32>(input),
        2 => compress_trial::<2, u32>(input),
        3 => compress_trial::<3, u32>(input),
        4 => compress_trial::<0, u16>(input),
        5 => compress_trial::<1, u16>(input),
        6 => compress_trial::<2, u16>(input),
        7 => compress_trial::<3, u16>(input),
        _ => compress_zlib(input),
    }
}

fn compress_trial<const MODE: u8, H: History>(input: &[u8]) -> Result<Vec<u8>, WireError> {
    if input.len() >= u32::MAX as usize {
        return Err(WireError::LimitExceeded);
    }
    let checksum = adler32(input);
    let mut writer = BitWriter::try_with_capacity(input.len().min(65_536) + 16)?;
    writer.out.push(0x78);
    writer.out.push(0x9c);
    // BFINAL = 1, BTYPE = 01 (fixed Huffman) -> LSB-first bits 0b011
    writer.write_bits(0b011, 3);

    if input.len() < MIN_MATCH {
        for &byte in input {
            write_fixed_litlen(&mut writer, u16::from(byte));
        }
    } else {
        let mut head = Vec::new();
        head.try_reserve_exact(HASH_SIZE)
            .map_err(|_| WireError::AllocationFailed)?;
        head.resize(HASH_SIZE, NONE);

        let prev_len = input.len().min(WINDOW_SIZE);
        let mut prev = Vec::new();
        prev.try_reserve_exact(prev_len)
            .map_err(|_| WireError::AllocationFailed)?;
        prev.resize(prev_len, H::EMPTY);

        let mut pos = 0_usize;
        while pos < input.len() {
            if pos + 2 >= input.len() {
                write_fixed_litlen(&mut writer, u16::from(input[pos]));
                pos += 1;
                continue;
            }
            let h = hash3(input[pos], input[pos + 1], input[pos + 2]);
            let mut cand = head[h];
            prev[pos & WINDOW_MASK] = H::store(pos, cand);
            head[h] = pos as u32;

            let max_len = (input.len() - pos).min(MAX_MATCH);
            let target = &input[pos..pos + max_len];
            let mut best_len = 0_usize;
            let mut best_dist = 0_usize;
            let mut steps = 0_usize;

            while cand != NONE && steps < MAX_CHAIN {
                let cand_usize = cand as usize;
                let dist = pos - cand_usize;
                if dist == 0 || dist > WINDOW_SIZE {
                    break;
                }
                // A full match ends the search immediately, so best_len is
                // strictly inside both slices whenever the loop continues.
                let source = &input[cand_usize..cand_usize + max_len];
                let possible = if MODE & 2 != 0 && best_len >= 3 {
                    let start = best_len - 3;
                    source[start..=best_len] == target[start..=best_len]
                } else {
                    source[best_len] == target[best_len] && source[0] == target[0]
                };
                if possible {
                    let m = matching_prefix(source, target);
                    if m >= MIN_MATCH && m > best_len {
                        best_len = m;
                        best_dist = dist;
                        if best_len == max_len {
                            break;
                        }
                    }
                }
                // The current position reused this ring slot. Its previous
                // link now points to the same candidate at the window edge.
                if dist == WINDOW_SIZE {
                    break;
                }
                cand = prev[cand_usize & WINDOW_MASK].previous(cand_usize);
                steps += 1;
            }

            if best_len >= MIN_MATCH {
                if MODE & 1 != 0 {
                    write_packed_match(&mut writer, best_len, best_dist);
                } else {
                    write_fixed_match(&mut writer, best_len, best_dist);
                }
                if best_len <= 16 {
                    for k in (pos + 1)..(pos + best_len) {
                        insert_pos(k, input, &mut head, &mut prev);
                    }
                } else {
                    insert_pos(pos + 1, input, &mut head, &mut prev);
                    if best_len >= 3 {
                        insert_pos(pos + best_len - 2, input, &mut head, &mut prev);
                        insert_pos(pos + best_len - 1, input, &mut head, &mut prev);
                    }
                }
                pos += best_len;
            } else {
                write_fixed_litlen(&mut writer, u16::from(input[pos]));
                pos += 1;
            }
        }
    }

    write_fixed_litlen(&mut writer, 256);
    writer.flush_byte();

    let stored_block_count = if input.is_empty() {
        1
    } else {
        input.len().div_ceil(65_535)
    };
    let stored_total = 2_usize
        .saturating_add(stored_block_count.saturating_mul(5))
        .saturating_add(input.len())
        .saturating_add(4);
    if writer.out.len().saturating_add(4) > stored_total {
        return encode_stored_zlib(input, checksum);
    }

    writer.out.extend_from_slice(&checksum.to_be_bytes());
    Ok(writer.out)
}

struct BitReader<'a> {
    input: &'a [u8],
    byte_pos: usize,
    bit_buf: u32,
    bit_count: u8,
}

impl<'a> BitReader<'a> {
    fn new(input: &'a [u8], start: usize) -> Self {
        Self {
            input,
            byte_pos: start,
            bit_buf: 0,
            bit_count: 0,
        }
    }

    #[inline]
    fn ensure_bits(&mut self, count: u8) -> Result<(), WireError> {
        while self.bit_count < count {
            let byte = *self
                .input
                .get(self.byte_pos)
                .ok_or(WireError::InvalidCompressedData)?;
            self.byte_pos += 1;
            self.bit_buf |= u32::from(byte) << self.bit_count;
            self.bit_count += 8;
        }
        Ok(())
    }

    #[inline]
    fn read_bit(&mut self) -> Result<u8, WireError> {
        self.ensure_bits(1)?;
        let bit = (self.bit_buf & 1) as u8;
        self.bit_buf >>= 1;
        self.bit_count -= 1;
        Ok(bit)
    }

    #[inline]
    fn read_bits(&mut self, count: u8) -> Result<u32, WireError> {
        if count == 0 {
            return Ok(0);
        }
        self.ensure_bits(count)?;
        let mask = (1_u32 << count) - 1;
        let val = self.bit_buf & mask;
        self.bit_buf >>= count;
        self.bit_count -= count;
        Ok(val)
    }

    fn align_to_byte(&mut self) {
        let drop_bits = self.bit_count % 8;
        self.bit_buf >>= drop_bits;
        self.bit_count -= drop_bits;
    }

    fn read_aligned_u16_le(&mut self) -> Result<u16, WireError> {
        self.align_to_byte();
        let low = self.read_bits(8)?;
        let high = self.read_bits(8)?;
        Ok(((high << 8) | low) as u16)
    }

    fn read_aligned_bytes(&mut self, len: usize) -> Result<&'a [u8], WireError> {
        self.align_to_byte();
        let buffered_bytes = usize::from(self.bit_count / 8);
        self.byte_pos -= buffered_bytes;
        self.bit_buf = 0;
        self.bit_count = 0;
        let end = self
            .byte_pos
            .checked_add(len)
            .ok_or(WireError::InvalidCompressedData)?;
        let slice = self
            .input
            .get(self.byte_pos..end)
            .ok_or(WireError::InvalidCompressedData)?;
        self.byte_pos = end;
        Ok(slice)
    }

    fn finish_byte_pos(&mut self) -> usize {
        self.align_to_byte();
        let buffered_bytes = usize::from(self.bit_count / 8);
        self.byte_pos -= buffered_bytes;
        self.bit_buf = 0;
        self.bit_count = 0;
        self.byte_pos
    }
}

struct HuffmanTree {
    counts: [u16; MAX_BITS + 1],
    symbols: Vec<u16>,
}

impl HuffmanTree {
    fn from_lengths(lengths: &[u8]) -> Result<Self, WireError> {
        let mut counts = [0_u16; MAX_BITS + 1];
        for &len in lengths {
            let l = usize::from(len);
            if l > MAX_BITS {
                return Err(WireError::InvalidCompressedData);
            }
            if l > 0 {
                counts[l] = counts[l]
                    .checked_add(1)
                    .ok_or(WireError::InvalidCompressedData)?;
            }
        }
        let total_nonzero: usize = counts.iter().skip(1).map(|&c| usize::from(c)).sum();
        if total_nonzero == 0 {
            return Ok(Self {
                counts,
                symbols: Vec::new(),
            });
        }
        let mut left: i32 = 1;
        for &count in counts.iter().skip(1) {
            left <<= 1;
            left -= i32::from(count);
            if left < 0 {
                return Err(WireError::InvalidCompressedData);
            }
        }
        let mut offsets = [0_u16; MAX_BITS + 1];
        let mut running = 0_u16;
        for len in 1..=MAX_BITS {
            offsets[len] = running;
            running += counts[len];
        }
        let mut symbols = Vec::new();
        symbols
            .try_reserve_exact(total_nonzero)
            .map_err(|_| WireError::AllocationFailed)?;
        symbols.resize(total_nonzero, 0);
        for (sym, &len) in lengths.iter().enumerate() {
            let l = usize::from(len);
            if l > 0 {
                let idx = usize::from(offsets[l]);
                offsets[l] += 1;
                symbols[idx] = sym as u16;
            }
        }
        Ok(Self { counts, symbols })
    }

    #[inline]
    fn decode(&self, reader: &mut BitReader<'_>) -> Result<u16, WireError> {
        if self.symbols.is_empty() {
            return Err(WireError::InvalidCompressedData);
        }
        let mut code: i32 = 0;
        let mut first: i32 = 0;
        let mut index: i32 = 0;
        for &count_u16 in self.counts.iter().skip(1) {
            code |= i32::from(reader.read_bit()?);
            let count = i32::from(count_u16);
            if code - count < first {
                let sym_idx = usize::try_from(index + (code - first))
                    .map_err(|_| WireError::InvalidCompressedData)?;
                return self
                    .symbols
                    .get(sym_idx)
                    .copied()
                    .ok_or(WireError::InvalidCompressedData);
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        Err(WireError::InvalidCompressedData)
    }
}

fn fixed_trees() -> Result<(HuffmanTree, HuffmanTree), WireError> {
    let mut lit_lengths = [0_u8; 288];
    lit_lengths[..144].fill(8);
    lit_lengths[144..256].fill(9);
    lit_lengths[256..280].fill(7);
    lit_lengths[280..288].fill(8);
    let dist_lengths = [5_u8; 32];
    Ok((
        HuffmanTree::from_lengths(&lit_lengths)?,
        HuffmanTree::from_lengths(&dist_lengths)?,
    ))
}

fn dynamic_trees(reader: &mut BitReader<'_>) -> Result<(HuffmanTree, HuffmanTree), WireError> {
    let hlit = usize::try_from(reader.read_bits(5)?).unwrap_or(0) + 257;
    let hdist = usize::try_from(reader.read_bits(5)?).unwrap_or(0) + 1;
    let hclen = usize::try_from(reader.read_bits(4)?).unwrap_or(0) + 4;
    if hlit > 286 || hdist > 32 || hclen > 19 {
        return Err(WireError::InvalidCompressedData);
    }
    let mut cl_lengths = [0_u8; 19];
    for &idx in CL_ORDER.iter().take(hclen) {
        cl_lengths[idx] = reader.read_bits(3)? as u8;
    }
    let cl_tree = HuffmanTree::from_lengths(&cl_lengths)?;
    let total = hlit + hdist;
    let mut lengths = [0_u8; 286 + 32];
    let mut index = 0_usize;
    while index < total {
        let sym = cl_tree.decode(reader)?;
        match sym {
            0..=15 => {
                lengths[index] = sym as u8;
                index += 1;
            }
            16 => {
                if index == 0 {
                    return Err(WireError::InvalidCompressedData);
                }
                let prev = lengths[index - 1];
                let repeat = usize::try_from(reader.read_bits(2)?).unwrap_or(0) + 3;
                if index + repeat > total {
                    return Err(WireError::InvalidCompressedData);
                }
                lengths[index..index + repeat].fill(prev);
                index += repeat;
            }
            17 => {
                let repeat = usize::try_from(reader.read_bits(3)?).unwrap_or(0) + 3;
                if index + repeat > total {
                    return Err(WireError::InvalidCompressedData);
                }
                lengths[index..index + repeat].fill(0);
                index += repeat;
            }
            18 => {
                let repeat = usize::try_from(reader.read_bits(7)?).unwrap_or(0) + 11;
                if index + repeat > total {
                    return Err(WireError::InvalidCompressedData);
                }
                lengths[index..index + repeat].fill(0);
                index += repeat;
            }
            _ => return Err(WireError::InvalidCompressedData),
        }
    }
    if lengths[256] == 0 {
        return Err(WireError::InvalidCompressedData);
    }
    Ok((
        HuffmanTree::from_lengths(&lengths[..hlit])?,
        HuffmanTree::from_lengths(&lengths[hlit..hlit + hdist])?,
    ))
}

fn inflate_block(
    reader: &mut BitReader<'_>,
    lit_tree: &HuffmanTree,
    dist_tree: &HuffmanTree,
    out: &mut Vec<u8>,
    max_output: usize,
) -> Result<(), WireError> {
    loop {
        let sym = lit_tree.decode(reader)?;
        match sym {
            0..=255 => {
                if out.len() >= max_output {
                    return Err(WireError::LimitExceeded);
                }
                out.push(sym as u8);
            }
            256 => return Ok(()),
            257..=285 => {
                let len_idx = usize::from(sym - 257);
                let extra_len = reader.read_bits(LENGTH_EXTRA[len_idx])? as usize;
                let length = usize::from(LENGTH_BASE[len_idx]) + extra_len;

                let dist_sym = dist_tree.decode(reader)?;
                if dist_sym >= 30 {
                    return Err(WireError::InvalidCompressedData);
                }
                let dist_idx = usize::from(dist_sym);
                let extra_dist = reader.read_bits(DIST_EXTRA[dist_idx])? as usize;
                let distance = usize::from(DIST_BASE[dist_idx]) + extra_dist;

                if distance == 0 || distance > out.len() {
                    return Err(WireError::InvalidCompressedData);
                }
                let new_len = out
                    .len()
                    .checked_add(length)
                    .ok_or(WireError::LimitExceeded)?;
                if new_len > max_output {
                    return Err(WireError::LimitExceeded);
                }
                for _ in 0..length {
                    let b = out[out.len() - distance];
                    out.push(b);
                }
            }
            _ => return Err(WireError::InvalidCompressedData),
        }
    }
}

/// Decompresses a full RFC 1950 zlib stream (supporting stored, fixed Huffman,
/// and dynamic Huffman RFC 1951 blocks), enforcing `max_output` and verifying Adler-32.
pub fn decompress_zlib(input: &[u8], max_output: usize) -> Result<Vec<u8>, WireError> {
    if input.len() < 6 {
        return Err(WireError::InvalidCompressedData);
    }
    let cmf = input[0];
    let flg = input[1];
    if (cmf & 0x0f) != 8 || (cmf >> 4) > 7 {
        return Err(WireError::InvalidCompressedData);
    }
    if ((u16::from(cmf) << 8) | u16::from(flg)) % 31 != 0 {
        return Err(WireError::InvalidCompressedData);
    }
    if (flg & 0x20) != 0 {
        return Err(WireError::InvalidCompressedData);
    }

    let body_end = input.len() - 4;
    let out = decompress_deflate(&input[2..body_end], max_output)?;
    let expected_adler = u32::from_be_bytes([
        input[body_end],
        input[body_end + 1],
        input[body_end + 2],
        input[body_end + 3],
    ]);
    if adler32(&out) != expected_adler {
        return Err(WireError::InvalidCompressedData);
    }
    Ok(out)
}

/// Inflate exactly one raw RFC 1951 stream, for use inside checked containers.
pub fn decompress_deflate(input: &[u8], max_output: usize) -> Result<Vec<u8>, WireError> {
    let mut reader = BitReader::new(input, 0);
    let mut out = Vec::new();
    let initial_cap = max_output.min(input.len().saturating_mul(4)).min(65_536);
    out.try_reserve(initial_cap)
        .map_err(|_| WireError::AllocationFailed)?;

    loop {
        let bfinal = reader.read_bit()?;
        let btype = reader.read_bits(2)?;
        match btype {
            0 => {
                let len = reader.read_aligned_u16_le()?;
                let nlen = reader.read_aligned_u16_le()?;
                if len ^ nlen != 0xffff {
                    return Err(WireError::InvalidCompressedData);
                }
                let len_usize = usize::from(len);
                let new_len = out
                    .len()
                    .checked_add(len_usize)
                    .ok_or(WireError::LimitExceeded)?;
                if new_len > max_output {
                    return Err(WireError::LimitExceeded);
                }
                let slice = reader.read_aligned_bytes(len_usize)?;
                out.extend_from_slice(slice);
            }
            1 => {
                let (lit_tree, dist_tree) = fixed_trees()?;
                inflate_block(&mut reader, &lit_tree, &dist_tree, &mut out, max_output)?;
            }
            2 => {
                let (lit_tree, dist_tree) = dynamic_trees(&mut reader)?;
                inflate_block(&mut reader, &lit_tree, &dist_tree, &mut out, max_output)?;
            }
            _ => return Err(WireError::InvalidCompressedData),
        }
        if bfinal == 1 {
            break;
        }
    }

    let end_pos = reader.finish_byte_pos();
    if end_pos != input.len() {
        return Err(WireError::InvalidCompressedData);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_match_codes_agree_with_every_length_and_distance_range() {
        let first_code = |value: usize, bases: &[u16], bits: &[u8]| {
            bases.iter().zip(bits).position(|(&base, &width)| {
                let start = usize::from(base);
                (start..start + (1 << width)).contains(&value)
            })
        };
        for (len, &code) in LENGTH_INDEX.iter().enumerate().skip(MIN_MATCH) {
            assert_eq!(
                Some(usize::from(code)),
                first_code(len, &LENGTH_BASE, &LENGTH_EXTRA)
            );
        }
        for dist in 1..=WINDOW_SIZE {
            assert_eq!(
                Some(distance_index(dist)),
                first_code(dist, &DIST_BASE, &DIST_EXTRA)
            );
        }
    }

    #[test]
    fn overlapping_matches_stop_at_the_first_different_byte() {
        for distance in [1, 2, 3, 7, 8, 9, 16, 32] {
            let mut data = [0_u8; MAX_MATCH + 32];
            for (i, byte) in data.iter_mut().enumerate() {
                *byte = (i % distance) as u8;
            }
            for length in [3, 7, 8, 9, 15, 16, 17, 255, 256, 257, MAX_MATCH] {
                let prefix = |bytes: &[u8]| {
                    matching_prefix(&bytes[..length], &bytes[distance..distance + length])
                };
                assert_eq!(prefix(&data), length);
                for different in 0..length {
                    data[distance + different] ^= 0x80;
                    assert_eq!(prefix(&data), different);
                    data[distance + different] ^= 0x80;
                }
            }
        }
    }

    #[test]
    fn adler_lanes_match_byte_order_at_reduction_edges() {
        for data in [
            vec![255; 131_072],
            (0..131_072).map(|i| (i * 47) as u8).collect(),
        ] {
            for len in [0, 1, 15, 16, 17, 5551, 5552, 5553, 11_104, 65_535, 131_072] {
                let (mut a, mut b) = (1_u32, 0_u32);
                for &v in &data[..len] {
                    a = (a + u32::from(v)) % 65_521;
                    b = (b + a) % 65_521;
                }
                assert_eq!(adler32(&data[..len]), (b << 16) | a);
            }
        }
    }

    #[test]
    fn known_rfc1950_hello_vector_and_adler32() -> Result<(), WireError> {
        let hello = b"Hello";
        assert_eq!(adler32(hello), 0x058c_01f5);
        assert_eq!(adler32(b""), 0x0000_0001);
        assert_eq!(adler32(b"Wikipedia"), 0x11e6_0398);

        let compressed = compress_zlib(hello)?;
        assert!(compressed.starts_with(&[0x78, 0x9c]));
        assert_eq!(
            compressed,
            [
                0x78, 0x9c, 0xf3, 0x48, 0xcd, 0xc9, 0xc9, 0x07, 0x00, 0x05, 0x8c, 0x01, 0xf5
            ]
        );
        assert_eq!(decompress_zlib(&compressed, 64)?, hello);
        Ok(())
    }

    #[test]
    fn roundtrips_across_empty_small_mixed_and_incompressible_inputs() -> Result<(), WireError> {
        let mut mixed = Vec::new();
        for i in 0..4096_u32 {
            mixed.push((i % 29) as u8);
            if i % 16 == 0 {
                mixed.extend_from_slice(b"minecraft:plains_chunk_section_");
            }
        }
        let mut pseudo_random = Vec::with_capacity(4096);
        let mut state = 0x1234_5678_9abc_def0_u64;
        for _ in 0..4096 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            pseudo_random.push((state >> 24) as u8);
        }

        for input in [
            b"".as_slice(),
            b"a",
            b"ab",
            b"abc",
            b"The quick brown fox jumps over the lazy dog",
            &[0_u8; 8192],
            &mixed,
            &pseudo_random,
        ] {
            let compressed = compress_zlib(input)?;
            assert_eq!(compressed[0], 0x78);
            assert!(compressed[1] == 0x01 || compressed[1] == 0x9c);
            let len = compressed.len();
            let trailer = u32::from_be_bytes([
                compressed[len - 4],
                compressed[len - 3],
                compressed[len - 2],
                compressed[len - 1],
            ]);
            assert_eq!(trailer, adler32(input));
            let decompressed = decompress_zlib(&compressed, input.len())?;
            assert_eq!(decompressed, input);
        }
        Ok(())
    }

    #[test]
    fn realistic_62kb_chunk_compresses_within_4kb() -> Result<(), WireError> {
        // ~9 KB paletted section data + ~53 KB 0xff light arrays (~62 KB total).
        let mut chunk = Vec::with_capacity(62 * 1024);
        for section in 0..24_u8 {
            // Non-empty block count + paletted container header + repeated palette indices.
            chunk.extend_from_slice(&[0x10, 0x00, 0x04, 0x03, 0x00, 0x01, 0x02]);
            for j in 0..370_u16 {
                let word = u64::from(section & 1) * 0x1111_1111_1111_1111
                    + u64::from((j % 3) as u8) * 0x0001_0001_0001_0001;
                chunk.extend_from_slice(&word.to_be_bytes());
            }
        }
        // Pad to 9 KB section payload, then append 53 KB of 0xff light data.
        chunk.resize(9 * 1024, 0x00);
        chunk.resize(62 * 1024, 0xff);
        assert_eq!(chunk.len(), 62 * 1024);

        let compressed = compress_zlib(&chunk)?;
        assert!(
            compressed.len() <= 4096,
            "62 KB realistic chunk compressed to {} bytes (> 4096)",
            compressed.len()
        );
        let roundtrip = decompress_zlib(&compressed, chunk.len())?;
        assert_eq!(roundtrip, chunk);
        Ok(())
    }

    #[test]
    fn inflate_supports_stored_and_dynamic_huffman_blocks() -> Result<(), WireError> {
        // Stored block with header 0x78 0x01 for b"Hello".
        let stored = encode_stored_zlib(b"Hello", adler32(b"Hello"))?;
        assert_eq!(decompress_zlib(&stored, 16)?, b"Hello");

        // Build a valid RFC 1951 dynamic Huffman block for b"abababab" (8 bytes, BTYPE=10):
        // Alphabet: lit 'a'(97)=1 bit code 0, lit 'b'(98)=2 bits code 10, EOB(256)=2 bits code 11.
        // HLIT = 257 -> hlit_bits = 0; HDIST = 1 -> hdist_bits = 0 (dist unused -> len 0).
        // Code-length alphabet uses only symbols 0, 1, 2, 18:
        // CL_ORDER[0..19]: [16,17,18,0,8,7,9,6,10,5,11,4,12,3,13,2,14,1,15]
        // Assign CL lengths: 0->2 bits(00), 1->2 bits(01), 2->2 bits(10), 18->2 bits(11).
        // HCLEN = 18 - 4? Index of 1 and 2 in CL_ORDER: 1 is at idx 17, 2 is at idx 15 -> hclen=18 (hclen_bits=14).
        let mut w = BitWriter::try_with_capacity(64)?;
        w.out.push(0x78);
        w.out.push(0x01); // valid 0x78 0x01 header
        w.write_bits(0b101, 3); // BFINAL=1, BTYPE=10 (dynamic)
        w.write_bits(0, 5); // HLIT = 257
        w.write_bits(0, 5); // HDIST = 1
        w.write_bits(14, 4); // HCLEN = 18
        // CL lengths in CL_ORDER: 16:0, 17:0, 18:2, 0:2, 8..13:0, 2:2, 14:0, 1:2
        for &sym in CL_ORDER.iter().take(18) {
            let len = match sym {
                0 | 1 | 2 | 18 => 2,
                _ => 0,
            };
            w.write_bits(len, 3);
        }
        // Encode 257 litlen lengths + 1 dist length = 258 lengths:
        // 0..97 = 97 zeros (sym 18 with extra 97-11=86 -> 7 bits)
        w.write_huffman(0b11, 2); // cl sym 18
        w.write_bits(86, 7);
        // 97 ('a') = len 1 -> cl sym 1 (code 01)
        w.write_huffman(0b01, 2);
        // 98 ('b') = len 2 -> cl sym 2 (code 10)
        w.write_huffman(0b10, 2);
        // 99..256 = 157 zeros -> 138 zeros (sym 18, extra 127) + 19 zeros (sym 18, extra 8)
        w.write_huffman(0b11, 2);
        w.write_bits(127, 7);
        w.write_huffman(0b11, 2);
        w.write_bits(8, 7);
        // 256 (EOB) = len 2 -> cl sym 2 (code 10)
        w.write_huffman(0b10, 2);
        // dist 0 = len 0 -> cl sym 0 (code 00)
        w.write_huffman(0b00, 2);
        // Data: "abababab" -> 'a'(0), 'b'(10) x4 + EOB(11)
        for _ in 0..4 {
            w.write_huffman(0b0, 1);
            w.write_huffman(0b10, 2);
        }
        w.write_huffman(0b11, 2);
        w.flush_byte();
        w.out.extend_from_slice(&adler32(b"abababab").to_be_bytes());
        assert_eq!(decompress_zlib(&w.out, 32)?, b"abababab");
        Ok(())
    }

    #[test]
    fn inflate_fails_closed_on_limit_and_corrupt_streams() -> Result<(), WireError> {
        let compressed = compress_zlib(&[b'x'; 512])?;
        assert_eq!(
            decompress_zlib(&compressed, 511),
            Err(WireError::LimitExceeded)
        );
        assert_eq!(decompress_zlib(&compressed, 512)?.len(), 512);

        // Truncated streams.
        for cut in 0..compressed.len() {
            assert!(decompress_zlib(&compressed[..cut], 1024).is_err());
        }

        // Bad header / FDICT / bad FCHECK / bad CMF.
        assert_eq!(
            decompress_zlib(&[0x78, 0x9d, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01], 16),
            Err(WireError::InvalidCompressedData)
        );
        assert_eq!(
            decompress_zlib(&[0x79, 0x9b, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01], 16),
            Err(WireError::InvalidCompressedData)
        );
        // FDICT=1 with valid FCHECK (0x78, 0xbb: (0x78bb % 31) == 0).
        assert_eq!(
            decompress_zlib(&[0x78, 0xbb, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01], 16),
            Err(WireError::InvalidCompressedData)
        );

        // Corrupt Adler-32.
        let mut bad_adler = compressed.clone();
        let last = bad_adler.len() - 1;
        bad_adler[last] ^= 1;
        assert_eq!(
            decompress_zlib(&bad_adler, 1024),
            Err(WireError::InvalidCompressedData)
        );

        // Trailing byte after stream.
        let mut trailing = compressed;
        trailing.push(0);
        assert_eq!(
            decompress_zlib(&trailing, 1024),
            Err(WireError::InvalidCompressedData)
        );

        // Reserved BTYPE=11.
        assert_eq!(
            decompress_zlib(&[0x78, 0x9c, 0x07, 0x00, 0x00, 0x00, 0x01], 16),
            Err(WireError::InvalidCompressedData)
        );

        // Bad stored NLEN.
        assert_eq!(
            decompress_zlib(
                &[
                    0x78, 0x9c, 0x01, 0x01, 0x00, 0x00, 0x00, 0x41, 0x00, 0x42, 0x00, 0x42
                ],
                16
            ),
            Err(WireError::InvalidCompressedData)
        );
        Ok(())
    }
}
