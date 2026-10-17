//! Original canonical modified UTF-8 writer into caller-owned buffers.
use crate::text::Mutf8Limits;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextWriteError {
    UnitLimit,
    ByteLimit,
    SizeOverflow,
    OutputCapacity { required: usize, available: usize },
    PrefixLength,
}

fn width(unit: u16) -> usize {
    match unit {
        1..=0x7f => 1,
        0..=0x7ff => 2,
        _ => 3,
    }
}

/// Computes canonical body bytes; prefix bytes are not included in byte policy.
pub fn encoded_length(units: &[u16], limits: Mutf8Limits) -> Result<usize, TextWriteError> {
    if units.len() > limits.maximum_utf16_units {
        return Err(TextWriteError::UnitLimit);
    }
    let mut length: usize = 0;
    for &unit in units {
        length = length
            .checked_add(width(unit))
            .ok_or(TextWriteError::SizeOverflow)?;
        if length > limits.maximum_bytes {
            return Err(TextWriteError::ByteLimit);
        }
    }
    Ok(length)
}

// Only called after exact length/capacity preflight. Code units are base-64
// digits with byte-family prefixes; no scalar interpretation is performed.
fn emit(units: &[u16], output: &mut [u8]) {
    let mut cursor = 0;
    for &unit in units {
        let length = width(unit);
        if length == 1 {
            output[cursor] = unit as u8;
        } else {
            let value = usize::from(unit);
            let mut divisor = if length == 2 { 64 } else { 4096 };
            let family = if length == 2 { 0xc0 } else { 0xe0 };
            output[cursor] = family + (value / divisor) as u8;
            for index in 1..length {
                divisor /= 64;
                output[cursor + index] = 0x80 + ((value / divisor) % 64) as u8;
            }
        }
        cursor += length;
    }
}

/// Every returned error preserves the full output buffer. Success preserves its
/// unused tail and the input units. No allocation or scalar conversion occurs.
pub fn encode_mutf8(
    units: &[u16],
    limits: Mutf8Limits,
    output: &mut [u8],
) -> Result<usize, TextWriteError> {
    let length = encoded_length(units, limits)?;
    if output.len() < length {
        return Err(TextWriteError::OutputCapacity {
            required: length,
            available: output.len(),
        });
    }
    emit(units, &mut output[..length]);
    Ok(length)
}

/// Writes a u16 big-endian body length and canonical body. Prefix representation,
/// checked total length and output capacity are validated before any mutation.
pub fn encode_prefixed_mutf8(
    units: &[u16],
    limits: Mutf8Limits,
    output: &mut [u8],
) -> Result<usize, TextWriteError> {
    let length = encoded_length(units, limits)?;
    let prefix = u16::try_from(length).map_err(|_| TextWriteError::PrefixLength)?;
    let total = length.checked_add(2).ok_or(TextWriteError::SizeOverflow)?;
    if output.len() < total {
        return Err(TextWriteError::OutputCapacity {
            required: total,
            available: output.len(),
        });
    }
    output[..2].copy_from_slice(&prefix.to_be_bytes());
    emit(units, &mut output[2..total]);
    Ok(total)
}
