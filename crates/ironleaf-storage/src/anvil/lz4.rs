//! Region compression ID 4 uses the Java LZ4Block stream, not an LZ4 frame.
use super::{Error, MAX_BYTES, Result};

fn word(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

// XXH32, with the seed and 28-bit checksum used by Java block streams.
fn checksum(mut src: &[u8]) -> u32 {
    const P1: u32 = 0x9e3779b1;
    const P2: u32 = 0x85ebca77;
    const P3: u32 = 0xc2b2ae3d;
    const P4: u32 = 0x27d4eb2f;
    const P5: u32 = 0x165667b1;
    const SEED: u32 = 0x9747b28c;
    let n = src.len() as u32;
    let mut hash = if n < 16 {
        SEED.wrapping_add(P5)
    } else {
        let mut lanes = [
            SEED.wrapping_add(P1).wrapping_add(P2),
            SEED.wrapping_add(P2),
            SEED,
            SEED.wrapping_sub(P1),
        ];
        while src.len() >= 16 {
            for (lane, bytes) in lanes.iter_mut().zip(src[..16].as_chunks::<4>().0) {
                *lane = lane
                    .wrapping_add(word(bytes).wrapping_mul(P2))
                    .rotate_left(13)
                    .wrapping_mul(P1);
            }
            src = &src[16..];
        }
        lanes
            .into_iter()
            .zip([1, 7, 12, 18])
            .fold(0u32, |h, (lane, shift)| {
                h.wrapping_add(lane.rotate_left(shift))
            })
    };
    hash = hash.wrapping_add(n);
    while src.len() >= 4 {
        hash = hash
            .wrapping_add(word(src).wrapping_mul(P3))
            .rotate_left(17)
            .wrapping_mul(P4);
        src = &src[4..];
    }
    for &b in src {
        hash = hash
            .wrapping_add(u32::from(b).wrapping_mul(P5))
            .rotate_left(11)
            .wrapping_mul(P1);
    }
    hash = (hash ^ (hash >> 15)).wrapping_mul(P2);
    hash = (hash ^ (hash >> 13)).wrapping_mul(P3);
    (hash ^ (hash >> 16)) & 0x0fff_ffff
}

fn length(src: &mut &[u8], n: u8) -> Result<usize> {
    let mut len = usize::from(n);
    if n == 15 {
        loop {
            let (&extra, rest) = src.split_first().ok_or(Error::Compression)?;
            *src = rest;
            len += usize::from(extra);
            if len > MAX_BYTES {
                return Err(Error::Limit);
            }
            if extra != 255 {
                break;
            }
        }
    }
    Ok(len)
}

fn block(mut src: &[u8], out: &mut Vec<u8>, size: usize) -> Result<()> {
    let start = out.len();
    let end = start + size;
    while let Some((&token, rest)) = src.split_first() {
        src = rest;
        let n = length(&mut src, token >> 4)?;
        if n > end - out.len() || n > src.len() {
            return Err(Error::Compression);
        }
        out.extend_from_slice(&src[..n]);
        src = &src[n..];
        if src.is_empty() {
            break;
        }
        let offset = src.get(..2).ok_or(Error::Compression)?;
        let distance = usize::from(u16::from_le_bytes([offset[0], offset[1]]));
        src = &src[2..];
        let count = 4 + length(&mut src, token & 15)?;
        if distance == 0 || distance > out.len() - start || count > end - out.len() {
            return Err(Error::Compression);
        }
        for _ in 0..count {
            out.push(out[out.len() - distance])
        }
    }
    if out.len() != end {
        return Err(Error::Compression);
    }
    Ok(())
}

pub(super) fn decode(mut src: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        if src.len() < 21 || &src[..8] != b"LZ4Block" {
            return Err(Error::Compression);
        }
        let token = src[8];
        let n = word(&src[9..]) as usize;
        let size = word(&src[13..]) as usize;
        let expected = word(&src[17..]);
        src = &src[21..];
        if size == 0 && n == 0 && token >> 4 == 1 && expected == 0 && src.is_empty() {
            return Ok(out);
        }
        if size == 0
            || size > 1 << (10 + (token & 15))
            || size > MAX_BYTES - out.len()
            || n > src.len()
        {
            return Err(Error::Compression);
        }
        let start = out.len();
        match token >> 4 {
            1 if n == size => out.extend_from_slice(&src[..n]),
            2 => block(&src[..n], &mut out, size)?,
            _ => return Err(Error::Compression),
        }
        if checksum(&out[start..]) != expected {
            return Err(Error::Compression);
        }
        src = &src[n..];
    }
}

#[test]
fn java_blocks_validate_checksum_and_overlapping_matches() -> Result<()> {
    // Independently checked with XXH32 over "abc" and "abcd" * 50 + "12345678".
    let mut data = Vec::new();
    for (token, bytes, n, crc) in [
        (0x16, b"abc".as_slice(), 3u32, 0xd4cb222u32),
        (0x26, b"\x4fabcd\x04\x00\xb1\x8012345678", 208, 0xfba9ed3),
        (0x16, b"", 0, 0),
    ] {
        data.extend_from_slice(b"LZ4Block");
        data.push(token);
        data.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        data.extend_from_slice(&n.to_le_bytes());
        data.extend_from_slice(&crc.to_le_bytes());
        data.extend_from_slice(bytes);
    }
    assert_eq!(
        decode(&data)?,
        format!("abc{}12345678", "abcd".repeat(50)).as_bytes()
    );
    data[17] ^= 1;
    assert!(decode(&data).is_err());
    Ok(())
}
