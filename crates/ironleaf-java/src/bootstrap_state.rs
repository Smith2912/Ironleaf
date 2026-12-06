//! Original fixed scalar codecs from the finite parent protocol777 fact relay.
//! Canonical VarInts, unknown high-flag refusal and nonnegative finite scalar
//! limits are original strict policy; the relayed source ignores high flag bits
//! and does not impose these float limits. This codec preserves accepted bits;
//! no defaults, cross-field flag relation, bootstrap order or authority follows.
use ironleaf_wire::{
    WireError,
    primitive::{Reader, decode_varint, encode_varint},
};
pub const MAXIMUM_PAYLOAD_BYTES: usize = 16;
#[derive(Debug, Clone, Copy)]
pub struct BootstrapStateLimits {
    pub maximum_payload_bytes: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootstrapStateError {
    InvalidLimits,
    PayloadLimit,
    UnknownPacketId(i32),
    Flags,
    Scalar,
    NegativeInteger,
    NonCanonical,
    TrailingPayload,
    Wire(WireError),
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BootstrapState {
    Abilities {
        flags: u8,
        fly_speed: f32,
        walk_speed: f32,
    },
    CacheCenter {
        x: i32,
        z: i32,
    },
    CacheRadius(i32),
    Health {
        health: f32,
        food: i32,
        saturation: f32,
    },
    ForgetChunk {
        x: i32,
        z: i32,
    },
}
impl BootstrapState {
    pub fn id(&self) -> i32 {
        match self {
            Self::Abilities { .. } => 0x41,
            Self::CacheCenter { .. } => 0x60,
            Self::CacheRadius(_) => 0x61,
            Self::Health { .. } => 0x6a,
            Self::ForgetChunk { .. } => 0x26,
        }
    }
}
/// Complete payload excluding packet ID/framing. No uninitialized tail or heap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BootstrapStatePayload {
    bytes: [u8; MAXIMUM_PAYLOAD_BYTES],
    length: usize,
}
impl BootstrapStatePayload {
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
    fn append(&mut self, bytes: &[u8]) {
        let end = self.length + bytes.len();
        self.bytes[self.length..end].copy_from_slice(bytes);
        self.length = end;
    }
    fn integer(&mut self, value: i32) {
        let (bytes, length) = encode_varint(value);
        self.append(&bytes[..length]);
    }
}
fn policy(limits: BootstrapStateLimits, length: usize) -> Result<(), BootstrapStateError> {
    if !(1..=MAXIMUM_PAYLOAD_BYTES).contains(&limits.maximum_payload_bytes) {
        return Err(BootstrapStateError::InvalidLimits);
    }
    if length > limits.maximum_payload_bytes {
        return Err(BootstrapStateError::PayloadLimit);
    }
    Ok(())
}
fn scalar(value: f32) -> Result<(), BootstrapStateError> {
    if !value.is_finite() || value < 0.0 {
        Err(BootstrapStateError::Scalar)
    } else {
        Ok(())
    }
}
fn nonnegative(value: i32) -> Result<(), BootstrapStateError> {
    if value < 0 {
        Err(BootstrapStateError::NegativeInteger)
    } else {
        Ok(())
    }
}
fn validate(value: &BootstrapState) -> Result<usize, BootstrapStateError> {
    Ok(match *value {
        BootstrapState::Abilities {
            flags,
            fly_speed,
            walk_speed,
        } => {
            if flags & 0xf0 != 0 {
                return Err(BootstrapStateError::Flags);
            }
            scalar(fly_speed)?;
            scalar(walk_speed)?;
            9
        }
        BootstrapState::CacheCenter { x, z } => encode_varint(x).1 + encode_varint(z).1,
        BootstrapState::CacheRadius(radius) => {
            nonnegative(radius)?;
            encode_varint(radius).1
        }
        BootstrapState::Health {
            health,
            food,
            saturation,
        } => {
            scalar(health)?;
            nonnegative(food)?;
            scalar(saturation)?;
            8 + encode_varint(food).1
        }
        BootstrapState::ForgetChunk { .. } => 8,
    })
}
pub fn encode_state(
    value: &BootstrapState,
    limits: BootstrapStateLimits,
) -> Result<BootstrapStatePayload, BootstrapStateError> {
    policy(limits, 0)?;
    let length = validate(value)?;
    policy(limits, length)?;
    let mut output = BootstrapStatePayload {
        bytes: [0; MAXIMUM_PAYLOAD_BYTES],
        length: 0,
    };
    match *value {
        BootstrapState::Abilities {
            flags,
            fly_speed,
            walk_speed,
        } => {
            output.append(&[flags]);
            output.append(&fly_speed.to_be_bytes());
            output.append(&walk_speed.to_be_bytes());
        }
        BootstrapState::CacheCenter { x, z } => {
            output.integer(x);
            output.integer(z);
        }
        BootstrapState::CacheRadius(radius) => output.integer(radius),
        BootstrapState::Health {
            health,
            food,
            saturation,
        } => {
            output.append(&health.to_be_bytes());
            output.integer(food);
            output.append(&saturation.to_be_bytes());
        }
        BootstrapState::ForgetChunk { x, z } => {
            let packed = ((z as u32 as u64) << 32) | (x as u32 as u64);
            output.append(&packed.to_be_bytes());
        }
    }
    Ok(output)
}
fn integer(reader: &mut Reader<'_>) -> Result<i32, BootstrapStateError> {
    let raw = reader.remaining();
    let (value, length) = decode_varint(raw).map_err(BootstrapStateError::Wire)?;
    let (canonical, count) = encode_varint(value);
    if count != length || raw[..length] != canonical[..count] {
        return Err(BootstrapStateError::NonCanonical);
    }
    reader.take(length, 5).map_err(BootstrapStateError::Wire)?;
    Ok(value)
}
fn float(reader: &mut Reader<'_>) -> Result<f32, BootstrapStateError> {
    let raw = reader.take(4, 4).map_err(BootstrapStateError::Wire)?;
    Ok(f32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]))
}
pub fn decode_state(
    id: i32,
    payload: &[u8],
    limits: BootstrapStateLimits,
) -> Result<BootstrapState, BootstrapStateError> {
    policy(limits, payload.len())?;
    let mut reader = Reader::new(payload);
    let value = match id {
        0x41 => BootstrapState::Abilities {
            flags: reader.take(1, 1).map_err(BootstrapStateError::Wire)?[0],
            fly_speed: float(&mut reader)?,
            walk_speed: float(&mut reader)?,
        },
        0x60 => BootstrapState::CacheCenter {
            x: integer(&mut reader)?,
            z: integer(&mut reader)?,
        },
        0x61 => BootstrapState::CacheRadius(integer(&mut reader)?),
        0x6a => BootstrapState::Health {
            health: float(&mut reader)?,
            food: integer(&mut reader)?,
            saturation: float(&mut reader)?,
        },
        0x26 => {
            let raw = reader.take(8, 8).map_err(BootstrapStateError::Wire)?;
            let packed = u64::from_be_bytes([
                raw[0], raw[1], raw[2], raw[3], raw[4], raw[5], raw[6], raw[7],
            ]);
            BootstrapState::ForgetChunk {
                x: (packed & 0xFFFF_FFFF) as u32 as i32,
                z: (packed >> 32) as u32 as i32,
            }
        }
        _ => return Err(BootstrapStateError::UnknownPacketId(id)),
    };
    if !reader.remaining().is_empty() {
        return Err(BootstrapStateError::TrailingPayload);
    }
    validate(&value)?;
    Ok(value)
}
