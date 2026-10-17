use crate::{
    WireError,
    primitive::{decode_varint, encode_varint},
};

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
