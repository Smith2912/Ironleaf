//! Original finite CB49/SB00 scalar codecs and relative transform from relayed
//! facts. No pending-ID custody, movement, reach, dimension or login authority.
//! Canonical IDs and unknown-flag refusal are original fail-closed policy.
use ironleaf_wire::{
    WireError,
    primitive::{decode_varint, encode_varint},
};

pub const MAXIMUM_PAYLOAD_BYTES: usize = 80;
pub const CORRECTION_ID: i32 = 0x49;
pub const ACCEPT_ID: i32 = 0;
#[derive(Debug, Clone, Copy)]
pub struct TeleportLimits {
    pub maximum_payload_bytes: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TeleportError {
    InvalidLimits,
    PayloadLimit,
    NegativeId,
    Flags,
    NonFinite,
    NonCanonical,
    TrailingPayload,
    Wire(WireError),
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TeleportState {
    pub position: [f64; 3],
    pub delta: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TeleportCorrection {
    pub id: i32,
    pub state: TeleportState,
    pub flags: i32,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TeleportAccept {
    pub id: i32,
    pub position: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
}
/// Inline complete payload. The unused initialized tail is never exposed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeleportPayload {
    bytes: [u8; MAXIMUM_PAYLOAD_BYTES],
    length: usize,
}
impl TeleportPayload {
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
}
fn policy(limits: TeleportLimits, bytes: usize) -> Result<(), TeleportError> {
    if !(1..=MAXIMUM_PAYLOAD_BYTES).contains(&limits.maximum_payload_bytes) {
        return Err(TeleportError::InvalidLimits);
    }
    if bytes > limits.maximum_payload_bytes {
        return Err(TeleportError::PayloadLimit);
    }
    Ok(())
}
fn identity(id: i32) -> Result<(), TeleportError> {
    if id < 0 {
        return Err(TeleportError::NegativeId);
    }
    Ok(())
}
fn flags(value: i32) -> Result<(), TeleportError> {
    if value & !0x1ff != 0 {
        return Err(TeleportError::Flags);
    }
    Ok(())
}
fn finite(position: [f64; 3], yaw: f32, pitch: f32) -> Result<(), TeleportError> {
    if position.iter().any(|value| !value.is_finite()) || !yaw.is_finite() || !pitch.is_finite() {
        return Err(TeleportError::NonFinite);
    }
    Ok(())
}
fn state(value: TeleportState) -> Result<(), TeleportError> {
    finite(value.position, value.yaw, value.pitch)?;
    if value.delta.iter().any(|value| !value.is_finite()) {
        return Err(TeleportError::NonFinite);
    }
    Ok(())
}
impl TeleportPayload {
    fn start(id: i32) -> Self {
        let mut output = Self {
            bytes: [0; MAXIMUM_PAYLOAD_BYTES],
            length: 0,
        };
        let (bytes, len) = encode_varint(id);
        output.append(&bytes[..len]);
        output
    }
    fn append(&mut self, bytes: &[u8]) {
        let end = self.length + bytes.len();
        self.bytes[self.length..end].copy_from_slice(bytes);
        self.length = end;
    }
    fn position(&mut self, values: [f64; 3]) {
        for value in values {
            self.append(&value.to_be_bytes());
        }
    }
}
pub fn encode_correction(
    value: TeleportCorrection,
    limits: TeleportLimits,
) -> Result<TeleportPayload, TeleportError> {
    policy(limits, 0)?;
    identity(value.id)?;
    flags(value.flags)?;
    state(value.state)?;
    policy(limits, encode_varint(value.id).1 + 60)?;
    let mut output = TeleportPayload::start(value.id);
    output.position(value.state.position);
    output.position(value.state.delta);
    output.append(&value.state.yaw.to_be_bytes());
    output.append(&value.state.pitch.to_be_bytes());
    output.append(&value.flags.to_be_bytes());
    Ok(output)
}
pub fn encode_accept(
    value: TeleportAccept,
    limits: TeleportLimits,
) -> Result<TeleportPayload, TeleportError> {
    policy(limits, 0)?;
    identity(value.id)?;
    finite(value.position, value.yaw, value.pitch)?;
    policy(limits, encode_varint(value.id).1 + 32)?;
    let mut output = TeleportPayload::start(value.id);
    output.position(value.position);
    output.append(&value.yaw.to_be_bytes());
    output.append(&value.pitch.to_be_bytes());
    Ok(output)
}
struct Reader<'a> {
    bytes: &'a [u8],
    offset: usize,
}
impl<'a> Reader<'a> {
    fn id(&mut self) -> Result<i32, TeleportError> {
        let (id, count) = decode_varint(&self.bytes[self.offset..]).map_err(TeleportError::Wire)?;
        let (canonical, len) = encode_varint(id);
        if len != count || self.bytes[self.offset..self.offset + count] != canonical[..len] {
            return Err(TeleportError::NonCanonical);
        }
        self.offset += count;
        identity(id)?;
        Ok(id)
    }
    fn array<const N: usize>(&mut self) -> Result<[u8; N], TeleportError> {
        let end = self.offset + N;
        let bytes = self
            .bytes
            .get(self.offset..end)
            .ok_or(TeleportError::Wire(WireError::Incomplete))?;
        let mut array = [0; N];
        array.copy_from_slice(bytes);
        self.offset = end;
        Ok(array)
    }
    fn position(&mut self) -> Result<[f64; 3], TeleportError> {
        Ok([
            f64::from_be_bytes(self.array()?),
            f64::from_be_bytes(self.array()?),
            f64::from_be_bytes(self.array()?),
        ])
    }
    fn angle(&mut self) -> Result<f32, TeleportError> {
        Ok(f32::from_be_bytes(self.array()?))
    }
    fn finish(self) -> Result<(), TeleportError> {
        if self.offset != self.bytes.len() {
            return Err(TeleportError::TrailingPayload);
        }
        Ok(())
    }
}
pub fn decode_correction(
    bytes: &[u8],
    limits: TeleportLimits,
) -> Result<TeleportCorrection, TeleportError> {
    policy(limits, bytes.len())?;
    let mut reader = Reader { bytes, offset: 0 };
    let value = TeleportCorrection {
        id: reader.id()?,
        state: TeleportState {
            position: reader.position()?,
            delta: reader.position()?,
            yaw: reader.angle()?,
            pitch: reader.angle()?,
        },
        flags: i32::from_be_bytes(reader.array()?),
    };
    reader.finish()?;
    flags(value.flags)?;
    state(value.state)?;
    Ok(value)
}
pub fn decode_accept(
    bytes: &[u8],
    limits: TeleportLimits,
) -> Result<TeleportAccept, TeleportError> {
    policy(limits, bytes.len())?;
    let mut reader = Reader { bytes, offset: 0 };
    let value = TeleportAccept {
        id: reader.id()?,
        position: reader.position()?,
        yaw: reader.angle()?,
        pitch: reader.angle()?,
    };
    reader.finish()?;
    finite(value.position, value.yaw, value.pitch)?;
    Ok(value)
}
/// Relative position1/2/4, yaw8, pitch16 and delta32/64/128 add source
/// components. Pitch clamps -90..90; yaw never wraps. Flag256 rotates source
/// delta X(source pitch-result pitch), then Y(source yaw-result yaw), before
/// selected delta additions. Unselected components use packet values verbatim.
/// Trigonometry is this original f64 implementation, not bit-identical stock math.
pub fn apply_relative(
    source: TeleportState,
    correction: TeleportCorrection,
) -> Result<TeleportState, TeleportError> {
    identity(correction.id)?;
    flags(correction.flags)?;
    state(source)?;
    state(correction.state)?;
    let mut output = correction.state;
    if correction.flags & 8 != 0 {
        output.yaw += source.yaw;
    }
    if correction.flags & 16 != 0 {
        output.pitch += source.pitch;
    }
    // Overflow is rejected before pitch clamping could conceal it.
    state(output)?;
    output.pitch = output.pitch.clamp(-90.0, 90.0);
    let mut delta = source.delta;
    // Ignored source deltas do not affect the result when no delta is relative.
    if correction.flags & 0x100 != 0 && correction.flags & 0xe0 != 0 {
        let pitch = source.pitch - output.pitch;
        let yaw = source.yaw - output.yaw;
        if !pitch.is_finite() || !yaw.is_finite() {
            return Err(TeleportError::NonFinite);
        }
        let (sin, cos) = f64::from(pitch).to_radians().sin_cos();
        delta = [
            delta[0],
            delta[1] * cos + delta[2] * sin,
            delta[2] * cos - delta[1] * sin,
        ];
        let (sin, cos) = f64::from(yaw).to_radians().sin_cos();
        delta = [
            delta[0] * cos + delta[2] * sin,
            delta[1],
            delta[2] * cos - delta[0] * sin,
        ];
    }
    for (index, component) in delta.iter().copied().enumerate() {
        if correction.flags & (1 << index) != 0 {
            output.position[index] += source.position[index];
        }
        if correction.flags & (32 << index) != 0 {
            output.delta[index] += component;
        }
    }
    state(output)?;
    Ok(output)
}
const _: () = assert!(core::mem::size_of::<TeleportPayload>() <= 88);
