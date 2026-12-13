use super::{Error, MAX_BYTES, Result};
use crate::region_checkpoint::crc32_ieee;
use ironleaf_wire::zlib::{compress_zlib, decompress_deflate, decompress_zlib};

pub fn gzip(input: &[u8]) -> Result<Vec<u8>> {
    if input.len() > MAX_BYTES {
        return Err(Error::Limit);
    }
    let z = compress_zlib(input).map_err(|_| Error::Compression)?;
    let mut out = vec![31, 139, 8, 0, 0, 0, 0, 0, 0, 255];
    out.extend_from_slice(&z[2..z.len() - 4]);
    out.extend_from_slice(&crc32_ieee(input).to_le_bytes());
    out.extend_from_slice(&(input.len() as u32).to_le_bytes());
    Ok(out)
}

pub fn gunzip(input: &[u8]) -> Result<Vec<u8>> {
    if input.len() > super::MAX_FILE {
        return Err(Error::Limit);
    }
    if input.len() < 18 || input[..3] != [31, 139, 8] || input[3] & 0xe0 != 0 {
        return Err(Error::Compression);
    }
    let (body, tail) = input.split_at(input.len() - 8);
    let flags = body[3];
    let mut start = 10;
    if flags & 4 != 0 {
        let len = body.get(10..12).ok_or(Error::Compression)?;
        start += 2 + usize::from(u16::from_le_bytes([len[0], len[1]]));
    }
    for flag in [8, 16] {
        if flags & flag != 0 {
            start += 1 + body
                .get(start..)
                .and_then(|s| s.iter().position(|b| *b == 0))
                .ok_or(Error::Compression)?
        }
    }
    if flags & 2 != 0 {
        let crc = body.get(start..start + 2).ok_or(Error::Compression)?;
        if crc != (crc32_ieee(&body[..start]) as u16).to_le_bytes() {
            return Err(Error::Compression);
        }
        start += 2;
    }
    let data = decompress_deflate(body.get(start..).ok_or(Error::Compression)?, MAX_BYTES)
        .map_err(|_| Error::Compression)?;
    if crc32_ieee(&data).to_le_bytes() != tail[..4]
        || (data.len() as u32).to_le_bytes() != tail[4..]
    {
        return Err(Error::Compression);
    }
    Ok(data)
}
pub(super) fn inflate(id: u8, src: &[u8]) -> Result<Vec<u8>> {
    match id {
        1 => gunzip(src),
        2 => decompress_zlib(src, MAX_BYTES).map_err(|_| Error::Compression),
        3 if src.len() <= MAX_BYTES => Ok(src.to_vec()),
        4 => super::lz4::decode(src),
        _ => Err(Error::Compression),
    }
}
