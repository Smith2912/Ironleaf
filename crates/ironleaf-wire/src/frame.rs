use crate::{
    WireError,
    primitive::{decode_varint, encode_varint},
    zlib::{compress_chunk, compress_zlib, decompress_zlib},
};
use std::borrow::Cow;

/// Application policy, not a claimed Minecraft release limit.
#[derive(Debug, Clone, Copy)]
pub struct FrameLimits {
    pub maximum_body_bytes: usize,
    pub maximum_length_prefix_bytes: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Packet<'a> {
    pub id: i32,
    pub payload: &'a [u8],
    pub consumed: usize,
}

/// Decodes one uncompressed frame; trailing frames remain with the caller.
/// Incomplete transport input returns `Ok(None)` without allocation or mutation.
/// Callers must cap receive buffers before reading, independently of this parser.
pub fn decode_uncompressed(
    input: &[u8],
    limits: FrameLimits,
) -> Result<Option<Packet<'_>>, WireError> {
    let prefix_cap = limits.maximum_length_prefix_bytes.min(5);
    let (length, prefix) = match decode_varint(&input[..input.len().min(prefix_cap)]) {
        Ok(result) => result,
        Err(WireError::Incomplete) if input.len() < prefix_cap => return Ok(None),
        Err(WireError::Incomplete) => return Err(WireError::LimitExceeded),
        Err(error) => return Err(error),
    };
    let length = usize::try_from(length).map_err(|_| WireError::NegativeLength)?;
    if length == 0 {
        return Err(WireError::EmptyFrame);
    }
    if length > limits.maximum_body_bytes {
        return Err(WireError::LimitExceeded);
    }
    let end = prefix.checked_add(length).ok_or(WireError::LimitExceeded)?;
    let Some(body) = input.get(prefix..end) else {
        return Ok(None);
    };
    let (id, id_bytes) = decode_varint(body).map_err(|error| {
        if error == WireError::Incomplete {
            WireError::TruncatedPacketId
        } else {
            error
        }
    })?;
    if id < 0 {
        return Err(WireError::InvalidPacketId);
    }
    Ok(Some(Packet {
        id,
        payload: &body[id_bytes..],
        consumed: end,
    }))
}

/// Allocates only after checked lengths satisfy the caller's policy.
pub fn encode_uncompressed(
    id: i32,
    payload: &[u8],
    limits: FrameLimits,
) -> Result<Vec<u8>, WireError> {
    if id < 0 {
        return Err(WireError::InvalidPacketId);
    }
    let (id_bytes, id_size) = encode_varint(id);
    let body_size = id_size
        .checked_add(payload.len())
        .ok_or(WireError::LimitExceeded)?;
    if body_size > limits.maximum_body_bytes {
        return Err(WireError::LimitExceeded);
    }
    let signed_size = i32::try_from(body_size).map_err(|_| WireError::LimitExceeded)?;
    let (prefix, prefix_size) = encode_varint(signed_size);
    if prefix_size > limits.maximum_length_prefix_bytes.min(5) {
        return Err(WireError::LimitExceeded);
    }
    let total = prefix_size
        .checked_add(body_size)
        .ok_or(WireError::LimitExceeded)?;
    let mut output = Vec::new();
    output
        .try_reserve_exact(total)
        .map_err(|_| WireError::AllocationFailed)?;
    output.extend_from_slice(&prefix[..prefix_size]);
    output.extend_from_slice(&id_bytes[..id_size]);
    output.extend_from_slice(payload);
    Ok(output)
}

#[derive(Debug, PartialEq, Eq)]
pub struct CompressedPacket<'a> {
    pub id: i32,
    pub payload: Cow<'a, [u8]>,
    pub consumed: usize,
}

/// Decodes one Minecraft Java compressed frame (`[PacketLength][DataLength][body]`);
/// `DataLength = 0` borrows uncompressed body directly, while `DataLength > 0`
/// decompresses bounded by both `DataLength` and `limits.maximum_body_bytes`.
pub fn decode_compressed(
    input: &[u8],
    threshold: usize,
    limits: FrameLimits,
) -> Result<Option<CompressedPacket<'_>>, WireError> {
    let prefix_cap = limits.maximum_length_prefix_bytes.min(5);
    let (length, prefix) = match decode_varint(&input[..input.len().min(prefix_cap)]) {
        Ok(result) => result,
        Err(WireError::Incomplete) if input.len() < prefix_cap => return Ok(None),
        Err(WireError::Incomplete) => return Err(WireError::LimitExceeded),
        Err(error) => return Err(error),
    };
    let length = usize::try_from(length).map_err(|_| WireError::NegativeLength)?;
    if length == 0 {
        return Err(WireError::EmptyFrame);
    }
    if length > limits.maximum_body_bytes {
        return Err(WireError::LimitExceeded);
    }
    let end = prefix.checked_add(length).ok_or(WireError::LimitExceeded)?;
    let Some(frame_body) = input.get(prefix..end) else {
        return Ok(None);
    };
    let (data_length, dl_bytes) = decode_varint(frame_body).map_err(|error| {
        if error == WireError::Incomplete {
            WireError::InvalidCompressedData
        } else {
            error
        }
    })?;
    let data_length = usize::try_from(data_length).map_err(|_| WireError::NegativeLength)?;
    let compressed_body = &frame_body[dl_bytes..];

    if data_length == 0 {
        let (id, id_bytes) = decode_varint(compressed_body).map_err(|error| {
            if error == WireError::Incomplete {
                WireError::TruncatedPacketId
            } else {
                error
            }
        })?;
        if id < 0 {
            return Err(WireError::InvalidPacketId);
        }
        return Ok(Some(CompressedPacket {
            id,
            payload: Cow::Borrowed(&compressed_body[id_bytes..]),
            consumed: end,
        }));
    }

    if data_length < threshold {
        return Err(WireError::InvalidCompressedData);
    }
    if data_length > limits.maximum_body_bytes {
        return Err(WireError::LimitExceeded);
    }
    let mut decompressed = decompress_zlib(compressed_body, data_length)?;
    if decompressed.len() != data_length {
        return Err(WireError::InvalidCompressedData);
    }
    let (id, id_bytes) = decode_varint(&decompressed).map_err(|error| {
        if error == WireError::Incomplete {
            WireError::TruncatedPacketId
        } else {
            error
        }
    })?;
    if id < 0 {
        return Err(WireError::InvalidPacketId);
    }
    decompressed.drain(..id_bytes);
    Ok(Some(CompressedPacket {
        id,
        payload: Cow::Owned(decompressed),
        consumed: end,
    }))
}

/// Encodes one Minecraft Java compressed frame (`[PacketLength][DataLength][body]`).
/// Uses `DataLength = 0` when `id + payload` is smaller than `threshold`, else zlib-compresses.
pub fn encode_compressed(
    id: i32,
    payload: &[u8],
    threshold: usize,
    limits: FrameLimits,
) -> Result<Vec<u8>, WireError> {
    encode_with(id, payload, threshold, limits, compress_zlib)
}

/// Use a shorter match search for streamed chunks. A marginally larger
/// frame must still fit the caller's byte and prefix limits. Retry the
/// regular encoder on that boundary before reporting a size error.
pub fn encode_chunk_compressed(
    id: i32,
    payload: &[u8],
    threshold: usize,
    limits: FrameLimits,
) -> Result<Vec<u8>, WireError> {
    match encode_with(id, payload, threshold, limits, compress_chunk) {
        Err(WireError::LimitExceeded) => encode_compressed(id, payload, threshold, limits),
        result => result,
    }
}

fn encode_with(
    id: i32,
    payload: &[u8],
    threshold: usize,
    limits: FrameLimits,
    compress: impl FnOnce(&[u8]) -> Result<Vec<u8>, WireError>,
) -> Result<Vec<u8>, WireError> {
    if id < 0 {
        return Err(WireError::InvalidPacketId);
    }
    if threshold > i32::MAX as usize {
        return Err(WireError::LimitExceeded);
    }
    let (id_bytes, id_size) = encode_varint(id);
    let uncompressed_size = id_size
        .checked_add(payload.len())
        .ok_or(WireError::LimitExceeded)?;
    if uncompressed_size > limits.maximum_body_bytes {
        return Err(WireError::LimitExceeded);
    }

    if uncompressed_size < threshold {
        let body_size = 1_usize
            .checked_add(uncompressed_size)
            .ok_or(WireError::LimitExceeded)?;
        if body_size > limits.maximum_body_bytes {
            return Err(WireError::LimitExceeded);
        }
        let signed_size = i32::try_from(body_size).map_err(|_| WireError::LimitExceeded)?;
        let (prefix, prefix_size) = encode_varint(signed_size);
        if prefix_size > limits.maximum_length_prefix_bytes.min(5) {
            return Err(WireError::LimitExceeded);
        }
        let total = prefix_size
            .checked_add(body_size)
            .ok_or(WireError::LimitExceeded)?;
        let mut output = Vec::new();
        output
            .try_reserve_exact(total)
            .map_err(|_| WireError::AllocationFailed)?;
        output.extend_from_slice(&prefix[..prefix_size]);
        output.push(0);
        output.extend_from_slice(&id_bytes[..id_size]);
        output.extend_from_slice(payload);
        return Ok(output);
    }

    let mut raw = Vec::new();
    raw.try_reserve_exact(uncompressed_size)
        .map_err(|_| WireError::AllocationFailed)?;
    raw.extend_from_slice(&id_bytes[..id_size]);
    raw.extend_from_slice(payload);
    let compressed = compress(&raw)?;

    let signed_uncompressed =
        i32::try_from(uncompressed_size).map_err(|_| WireError::LimitExceeded)?;
    let (data_len_bytes, data_len_size) = encode_varint(signed_uncompressed);
    let body_size = data_len_size
        .checked_add(compressed.len())
        .ok_or(WireError::LimitExceeded)?;
    if body_size > limits.maximum_body_bytes {
        return Err(WireError::LimitExceeded);
    }
    let signed_size = i32::try_from(body_size).map_err(|_| WireError::LimitExceeded)?;
    let (prefix, prefix_size) = encode_varint(signed_size);
    if prefix_size > limits.maximum_length_prefix_bytes.min(5) {
        return Err(WireError::LimitExceeded);
    }
    let total = prefix_size
        .checked_add(body_size)
        .ok_or(WireError::LimitExceeded)?;
    let mut output = Vec::new();
    output
        .try_reserve_exact(total)
        .map_err(|_| WireError::AllocationFailed)?;
    output.extend_from_slice(&prefix[..prefix_size]);
    output.extend_from_slice(&data_len_bytes[..data_len_size]);
    output.extend_from_slice(&compressed);
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMITS: FrameLimits = FrameLimits {
        maximum_body_bytes: 16_384,
        maximum_length_prefix_bytes: 5,
    };

    #[test]
    fn compressed_framing_below_and_above_threshold_roundtrips() -> Result<(), WireError> {
        let small = encode_compressed(0x03, &[], 256, LIMITS)?;
        assert_eq!(small, [2, 0, 3]);
        for cut in 0..small.len() {
            assert_eq!(decode_compressed(&small[..cut], 256, LIMITS)?, None);
        }
        let decoded_small = decode_compressed(&small, 256, LIMITS)?.ok_or(WireError::Incomplete)?;
        assert_eq!(decoded_small.id, 3);
        assert_eq!(decoded_small.payload.as_ref(), &[]);
        assert_eq!(decoded_small.consumed, 3);
        assert!(matches!(decoded_small.payload, Cow::Borrowed(_)));

        let large_payload = vec![0xab; 1024];
        let large = encode_compressed(0x2e, &large_payload, 256, LIMITS)?;
        assert!(large.len() < 128);
        for cut in 0..large.len() {
            assert_eq!(decode_compressed(&large[..cut], 256, LIMITS)?, None);
        }
        let decoded_large = decode_compressed(&large, 256, LIMITS)?.ok_or(WireError::Incomplete)?;
        assert_eq!(decoded_large.id, 0x2e);
        assert_eq!(decoded_large.payload.as_ref(), large_payload.as_slice());
        assert_eq!(decoded_large.consumed, large.len());
        assert!(matches!(decoded_large.payload, Cow::Owned(_)));
        Ok(())
    }

    #[test]
    fn chunk_framing_respects_thresholds_and_limits() -> Result<(), WireError> {
        assert_eq!(encode_chunk_compressed(3, &[], 256, LIMITS)?, [2, 0, 3]);
        let payload: Vec<_> = (0..16_383).map(|i| (i % 31) as u8).collect();
        let frame = encode_chunk_compressed(0x2e, &payload, 256, LIMITS)?;
        let decoded = decode_compressed(&frame, 256, LIMITS)?.ok_or(WireError::Incomplete)?;
        assert_eq!(decoded.id, 0x2e);
        assert_eq!(decoded.payload.as_ref(), payload);
        assert_eq!(decoded.consumed, frame.len());
        for limits in [
            FrameLimits {
                maximum_body_bytes: payload.len(),
                ..LIMITS
            },
            FrameLimits {
                maximum_length_prefix_bytes: 0,
                ..LIMITS
            },
        ] {
            assert!(matches!(
                encode_chunk_compressed(0x2e, &payload, 256, limits),
                Err(WireError::LimitExceeded)
            ));
        }
        Ok(())
    }

    #[test]
    fn compressed_framing_handles_coalesced_frames_and_rejects_malformed() -> Result<(), WireError>
    {
        let first = encode_compressed(1, &[0x11, 0x22], 256, LIMITS)?;
        let second_payload = vec![0x55; 512];
        let second = encode_compressed(0x2e, &second_payload, 256, LIMITS)?;
        let mut combined = first.clone();
        combined.extend_from_slice(&second);

        let a = decode_compressed(&combined, 256, LIMITS)?.ok_or(WireError::Incomplete)?;
        assert_eq!(
            (a.id, a.payload.as_ref(), a.consumed),
            (1, &[0x11, 0x22][..], first.len())
        );
        let b = decode_compressed(&combined[a.consumed..], 256, LIMITS)?
            .ok_or(WireError::Incomplete)?;
        assert_eq!(
            (b.id, b.payload.as_ref(), b.consumed),
            (0x2e, second_payload.as_slice(), second.len())
        );

        // DataLength > 0 but below threshold must fail closed.
        let mut below_threshold = Vec::new();
        let compressed_tiny = compress_zlib(&[0x03, 0x01])?;
        below_threshold.push((1 + compressed_tiny.len()) as u8);
        below_threshold.push(2); // DataLength = 2 < 256
        below_threshold.extend_from_slice(&compressed_tiny);
        assert_eq!(
            decode_compressed(&below_threshold, 256, LIMITS),
            Err(WireError::InvalidCompressedData)
        );

        // Claimed DataLength > maximum_body_bytes must fail closed before decompression.
        assert_eq!(
            decode_compressed(&[3, 0x80, 0x80, 0x02, 0x78, 0x9c], 256, LIMITS),
            Err(WireError::LimitExceeded)
        );
        // DataLength != actual decompressed length must fail closed.
        let compressed_300 = compress_zlib(&vec![0xaa; 300])?;
        let mut mismatch = Vec::new();
        let (dl, dl_len) = encode_varint(301);
        let (pl, pl_len) = encode_varint((dl_len + compressed_300.len()) as i32);
        mismatch.extend_from_slice(&pl[..pl_len]);
        mismatch.extend_from_slice(&dl[..dl_len]);
        mismatch.extend_from_slice(&compressed_300);
        assert_eq!(
            decode_compressed(&mismatch, 256, LIMITS),
            Err(WireError::InvalidCompressedData)
        );
        Ok(())
    }
}
