use crate::WireError;

pub const VARINT_BYTES: usize = 5;
const GROUP_BITS: usize = 7;
const CONTINUATION: u8 = 0x80;
const GROUP_MASK: u8 = 0x7f;

/// Independent application caps, not a verified Minecraft release policy.
/// The encoded length counts UTF-8 bytes; the text cap counts UTF-16 code units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StringLimits {
    pub maximum_bytes: usize,
    pub maximum_utf16_units: usize,
}

/// Decodes one signed, non-ZigZag VarInt without consuming caller state.
/// Rejects overflow bits; this strict policy is not verified against Java 26.3.
pub fn decode_varint(input: &[u8]) -> Result<(i32, usize), WireError> {
    let mut bits = 0_u32;
    for index in 0..VARINT_BYTES {
        let byte = *input.get(index).ok_or(WireError::Incomplete)?;
        if index == VARINT_BYTES - 1 {
            if byte & CONTINUATION != 0 {
                return Err(WireError::VarIntTooLong);
            }
            if byte & 0x70 != 0 {
                return Err(WireError::VarIntOverflow);
            }
        }
        bits |= u32::from(byte & GROUP_MASK) << (index * GROUP_BITS);
        if byte & CONTINUATION == 0 {
            return Ok((bits as i32, index + 1));
        }
    }
    Err(WireError::VarIntTooLong)
}

/// Encodes into a fixed stack buffer and returns the occupied byte count.
pub fn encode_varint(value: i32) -> ([u8; VARINT_BYTES], usize) {
    let mut bytes = [0; VARINT_BYTES];
    let mut bits = value as u32;
    let mut count = 0;
    loop {
        let group = (bits & u32::from(GROUP_MASK)) as u8;
        bits >>= GROUP_BITS;
        bytes[count] = group | if bits == 0 { 0 } else { CONTINUATION };
        count += 1;
        if bits == 0 {
            return (bytes, count);
        }
    }
}

/// Reads fixed-width big-endian fields from a bounded borrowed slice.
#[derive(Clone)]
pub struct Reader<'a> {
    remaining: &'a [u8],
}

impl<'a> Reader<'a> {
    pub fn new(input: &'a [u8]) -> Self {
        Self { remaining: input }
    }

    /// Failure leaves the reader unchanged. No allocation occurs.
    pub fn take(&mut self, length: usize, maximum: usize) -> Result<&'a [u8], WireError> {
        if length > maximum {
            return Err(WireError::LimitExceeded);
        }
        let result = self.remaining.get(..length).ok_or(WireError::Incomplete)?;
        self.remaining = &self.remaining[length..];
        Ok(result)
    }

    pub fn varint(&mut self) -> Result<i32, WireError> {
        let (value, consumed) = decode_varint(self.remaining)?;
        self.remaining = &self.remaining[consumed..];
        Ok(value)
    }

    /// Reads a VarInt byte-length followed by strict UTF-8, borrowing the input.
    /// All failures leave the reader unchanged, including a consumed prefix.
    /// No allocation occurs. Supplementary characters count as two UTF-16 units;
    /// no normalization, replacement decoding, or release-specific limits apply.
    pub fn string_utf8(&mut self, limits: StringLimits) -> Result<&'a str, WireError> {
        let mut candidate = self.clone();
        let length = usize::try_from(candidate.varint()?).map_err(|_| WireError::NegativeLength)?;
        let bytes = candidate.take(length, limits.maximum_bytes)?;
        let text = core::str::from_utf8(bytes).map_err(|_| WireError::InvalidUtf8)?;
        // Consume only as many units as necessary to establish acceptance or
        // rejection; subtracting avoids an overflowing total-unit sum.
        let mut available = limits.maximum_utf16_units;
        for character in text.chars() {
            available = available
                .checked_sub(character.len_utf16())
                .ok_or(WireError::LimitExceeded)?;
        }
        self.remaining = candidate.remaining;
        Ok(text)
    }

    pub fn u16_be(&mut self) -> Result<u16, WireError> {
        let bytes = self.take(2, 2)?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    pub fn i64_be(&mut self) -> Result<i64, WireError> {
        let bytes = self.take(8, 8)?;
        let mut array = [0; 8];
        array.copy_from_slice(bytes);
        Ok(i64::from_be_bytes(array))
    }

    pub fn remaining(&self) -> &'a [u8] {
        self.remaining
    }

    pub fn i32_be(&mut self) -> Result<i32, WireError> {
        let bytes = self.take(4, 4)?;
        Ok(i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }
}
