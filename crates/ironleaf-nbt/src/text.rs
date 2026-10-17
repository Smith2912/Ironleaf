//! Original borrowed modified UTF-8 validation from public Java 25 format prose.
//! Compatibility mode models documented group acceptance, not tested Java behavior.

use ironleaf_wire::{WireError, primitive::Reader};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mutf8Limits {
    pub maximum_bytes: usize,
    pub maximum_utf16_units: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValidationMode {
    Canonical,
    DataInputCompatible,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mutf8Error {
    Wire(WireError),
    InputLimit,
    UnitLimit {
        offset: usize,
    },
    InvalidLead {
        offset: usize,
        byte: u8,
    },
    InvalidContinuation {
        offset: usize,
        byte: u8,
    },
    Truncated {
        offset: usize,
        expected_bytes: usize,
    },
    NonCanonical {
        offset: usize,
    },
}

/// Validated byte groups may contain unpaired UTF-16 code units.
#[derive(Debug, Clone, Copy)]
pub struct Mutf8View<'a> {
    bytes: &'a [u8],
    units: usize,
}

impl<'a> Mutf8View<'a> {
    pub fn bytes(&self) -> &'a [u8] {
        self.bytes
    }
    pub fn len_units(&self) -> usize {
        self.units
    }
    pub fn is_empty(&self) -> bool {
        self.units == 0
    }
    pub fn units(&self) -> Mutf8Units<'a> {
        Mutf8Units {
            remaining: self.bytes,
            units: self.units,
        }
    }
    pub fn scalars(&self) -> std::char::DecodeUtf16<Mutf8Units<'a>> {
        std::char::decode_utf16(self.units())
    }
    /// Compares decoded code units, without normalization or allocation.
    pub fn eq_units(&self, other: &Mutf8View<'_>) -> bool {
        self.units == other.units && self.units().eq(other.units())
    }
}

#[derive(Debug, Clone)]
pub struct Mutf8Units<'a> {
    remaining: &'a [u8],
    units: usize,
}

impl Iterator for Mutf8Units<'_> {
    type Item = u16;
    fn next(&mut self) -> Option<u16> {
        if self.units == 0 {
            return None;
        }
        // The private view constructor has already validated every group. The
        // permissive mode also accepts every group accepted by canonical mode.
        let (value, width) = group(self.remaining, 0, ValidationMode::DataInputCompatible).ok()?;
        self.remaining = &self.remaining[width..];
        self.units -= 1;
        Some(value)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.units, Some(self.units))
    }
}
impl ExactSizeIterator for Mutf8Units<'_> {}
impl std::iter::FusedIterator for Mutf8Units<'_> {}

fn group(input: &[u8], offset: usize, mode: ValidationMode) -> Result<(u16, usize), Mutf8Error> {
    let first = input[0]; // Called only for a nonempty remaining slice.
    let (width, mut value) = match first {
        0..=0x7f => (1, u16::from(first)),
        0xc0..=0xdf => (2, u16::from(first & 0x1f)),
        0xe0..=0xef => (3, u16::from(first & 0x0f)),
        _ => {
            return Err(Mutf8Error::InvalidLead {
                offset,
                byte: first,
            });
        }
    };
    if input.len() < width {
        return Err(Mutf8Error::Truncated {
            offset,
            expected_bytes: width,
        });
    }
    for (index, &byte) in input[..width].iter().enumerate().skip(1) {
        if !(0x80..=0xbf).contains(&byte) {
            return Err(Mutf8Error::InvalidContinuation {
                offset: offset + index,
                byte,
            });
        }
        // Accumulate six-bit digits. With at most three bytes this fits u16.
        value = value * 64 + u16::from(byte & 0x3f);
    }
    if mode == ValidationMode::Canonical {
        let noncanonical = match width {
            1 => value == 0,
            2 => value != 0 && value < 0x80,
            3 => value < 0x800,
            _ => false,
        };
        if noncanonical {
            return Err(Mutf8Error::NonCanonical { offset });
        }
    }
    Ok((value, width))
}

/// Validates the complete byte slice with no allocation or text replacement.
pub fn validate_mutf8(
    input: &[u8],
    limits: Mutf8Limits,
    mode: ValidationMode,
) -> Result<Mutf8View<'_>, Mutf8Error> {
    if input.len() > limits.maximum_bytes {
        return Err(Mutf8Error::InputLimit);
    }
    let mut offset = 0;
    let mut units = 0;
    while offset < input.len() {
        if units >= limits.maximum_utf16_units {
            return Err(Mutf8Error::UnitLimit { offset });
        }
        let (_, width) = group(&input[offset..], offset, mode)?;
        offset += width; // Proven within input length by group validation.
        units += 1; // At most input length and checked against the unit limit.
    }
    Ok(Mutf8View {
        bytes: input,
        units,
    })
}

/// Reads one u16-byte-prefixed field transactionally. The byte cap covers this
/// field's declared body, not all remaining transport input. Callers bound their
/// outer frame separately. Every error preserves the caller's reader position.
pub fn read_prefixed_mutf8<'a>(
    reader: &mut Reader<'a>,
    limits: Mutf8Limits,
    mode: ValidationMode,
) -> Result<Mutf8View<'a>, Mutf8Error> {
    let mut candidate = reader.clone();
    let length = usize::from(candidate.u16_be().map_err(Mutf8Error::Wire)?);
    if length > limits.maximum_bytes {
        return Err(Mutf8Error::InputLimit);
    }
    let body = candidate.take(length, length).map_err(Mutf8Error::Wire)?;
    let view = validate_mutf8(body, limits, mode)?;
    *reader = candidate;
    Ok(view)
}
