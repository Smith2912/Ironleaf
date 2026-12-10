//! Fixed candidate gameplay layouts from the finite M62 parent relay.
//! Canonical VarInts, finite scalars, hit unit bounds and enum ranges are original
//! admission policies. Packed positions remain opaque; no actor or send authority.
use ironleaf_wire::{
    WireError,
    primitive::{Reader, encode_varint},
};

pub const MAXIMUM_PAYLOAD_BYTES: usize = 64;
#[derive(Debug, Clone, Copy)]
pub struct GameplayLimits {
    pub maximum_payload_bytes: usize,
}
impl GameplayLimits {
    pub const fn default_bounds() -> Self {
        Self {
            maximum_payload_bytes: MAXIMUM_PAYLOAD_BYTES,
        }
    }

    fn validate(self) -> Result<(), GameplayError> {
        if !(1..=MAXIMUM_PAYLOAD_BYTES).contains(&self.maximum_payload_bytes) {
            return Err(GameplayError::InvalidLimits);
        }
        Ok(())
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameplayError {
    InvalidLimits,
    PayloadLimit,
    UnknownPacketId(i32),
    Wire(WireError),
    NonCanonicalVarInt,
    TrailingPayload,
    InvalidFlags(u8),
    NonFinitePosition,
    NonFiniteRotation,
    InvalidAction(i32),
    InvalidFace(i32),
    InvalidHand(i32),
    InvalidSequence(i32),
    InvalidSlot(i16),
    InvalidBoolean(u8),
    NonFiniteHit,
    HitOutsideUnit,
    InvalidStateId(i32),
}
impl From<WireError> for GameplayError {
    fn from(value: WireError) -> Self {
        Self::Wire(value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Movement {
    pub position: Option<[f64; 3]>,
    pub rotation: Option<[f32; 2]>,
    pub flags: u8,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerAction {
    pub action: u8,
    pub packed_position: i64,
    pub face: u8,
    pub sequence: i32,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UseItemOn {
    pub hand: u8,
    pub packed_position: i64,
    pub face: u8,
    pub relative_hit: [f32; 3],
    pub inside: bool,
    pub world_border_hit: bool,
    pub sequence: i32,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UseItem {
    pub hand: u8,
    pub sequence: i32,
    pub rotation: [f32; 2],
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ServerboundGameplay {
    Move(Movement),
    Action(PlayerAction),
    UseItemOn(UseItemOn),
    UseItem(UseItem),
    SelectedSlot(i16),
}
impl ServerboundGameplay {
    pub fn id(&self) -> i32 {
        match self {
            Self::Move(v) => match (v.position.is_some(), v.rotation.is_some()) {
                (true, false) => 0x1e,
                (true, true) => 0x1f,
                (false, true) => 0x20,
                (false, false) => 0x21,
            },
            Self::Action(_) => 0x29,
            Self::UseItemOn(_) => 0x42,
            Self::UseItem(_) => 0x43,
            Self::SelectedSlot(_) => 0x36,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientboundGameplay {
    Acknowledgement(i32),
    BlockUpdate { packed_position: i64, state_id: i32 },
}
impl ClientboundGameplay {
    pub fn id(&self) -> i32 {
        match self {
            Self::Acknowledgement(_) => 0x04,
            Self::BlockUpdate { .. } => 0x08,
        }
    }
}

/// Owned fixed output, excluding packet ID and framing. No heap allocation or
/// partial output escapes a failed encoder. Tail bytes are initialized, private.
pub struct GameplayPayload {
    bytes: [u8; MAXIMUM_PAYLOAD_BYTES],
    length: usize,
}
impl GameplayPayload {
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
}
impl core::fmt::Debug for GameplayPayload {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("GameplayPayload")
            .field("length", &self.length)
            .finish_non_exhaustive()
    }
}
fn fixed<const N: usize>(reader: &mut Reader<'_>) -> Result<[u8; N], GameplayError> {
    let mut bytes = [0; N];
    bytes.copy_from_slice(reader.take(N, N)?);
    Ok(bytes)
}
fn varint(reader: &mut Reader<'_>) -> Result<i32, GameplayError> {
    let start = reader.remaining();
    let value = reader.varint()?;
    let used = start.len() - reader.remaining().len();
    let (canonical, length) = encode_varint(value);
    if used != length || start[..used] != canonical[..length] {
        return Err(GameplayError::NonCanonicalVarInt);
    }
    Ok(value)
}
fn boolean(reader: &mut Reader<'_>) -> Result<bool, GameplayError> {
    match fixed::<1>(reader)?[0] {
        0 => Ok(false),
        1 => Ok(true),
        v => Err(GameplayError::InvalidBoolean(v)),
    }
}
fn header(payload: &[u8], limits: GameplayLimits) -> Result<Reader<'_>, GameplayError> {
    limits.validate()?;
    if payload.len() > limits.maximum_payload_bytes {
        return Err(GameplayError::PayloadLimit);
    }
    Ok(Reader::new(payload))
}
fn exact(reader: &Reader<'_>) -> Result<(), GameplayError> {
    if reader.remaining().is_empty() {
        Ok(())
    } else {
        Err(GameplayError::TrailingPayload)
    }
}
fn sequence(value: i32) -> Result<(), GameplayError> {
    if value < 0 {
        Err(GameplayError::InvalidSequence(value))
    } else {
        Ok(())
    }
}
fn face(value: u8) -> Result<(), GameplayError> {
    if value > 5 {
        Err(GameplayError::InvalidFace(i32::from(value)))
    } else {
        Ok(())
    }
}
fn validate_serverbound(value: &ServerboundGameplay) -> Result<(), GameplayError> {
    match value {
        ServerboundGameplay::Move(v) => {
            if v.flags > 3 {
                return Err(GameplayError::InvalidFlags(v.flags));
            }
            if v.position.is_some_and(|p| p.iter().any(|v| !v.is_finite())) {
                return Err(GameplayError::NonFinitePosition);
            }
            if v.rotation.is_some_and(|p| p.iter().any(|v| !v.is_finite())) {
                return Err(GameplayError::NonFiniteRotation);
            }
        }
        ServerboundGameplay::Action(v) => {
            if v.action > 8 {
                return Err(GameplayError::InvalidAction(i32::from(v.action)));
            }
            face(v.face)?;
            sequence(v.sequence)?;
        }
        ServerboundGameplay::UseItemOn(v) => {
            if v.hand > 1 {
                return Err(GameplayError::InvalidHand(i32::from(v.hand)));
            }
            face(v.face)?;
            if v.relative_hit.iter().any(|v| !v.is_finite()) {
                return Err(GameplayError::NonFiniteHit);
            }
            if v.relative_hit
                .iter()
                .any(|v| (f64::from(*v) - 0.5).abs() >= 1.0000001)
            {
                return Err(GameplayError::HitOutsideUnit);
            }
            sequence(v.sequence)?;
        }
        ServerboundGameplay::UseItem(v) => {
            if v.hand > 1 {
                return Err(GameplayError::InvalidHand(i32::from(v.hand)));
            }
            sequence(v.sequence)?;
            if v.rotation.iter().any(|v| !v.is_finite()) {
                return Err(GameplayError::NonFiniteRotation);
            }
        }
        ServerboundGameplay::SelectedSlot(v) => {
            if !(0..=8).contains(v) {
                return Err(GameplayError::InvalidSlot(*v));
            }
        }
    }
    Ok(())
}
fn validate_clientbound(value: &ClientboundGameplay) -> Result<(), GameplayError> {
    match *value {
        ClientboundGameplay::Acknowledgement(v) => sequence(v),
        ClientboundGameplay::BlockUpdate { state_id, .. } => {
            if state_id < 0 {
                Err(GameplayError::InvalidStateId(state_id))
            } else {
                Ok(())
            }
        }
    }
}
pub fn decode_serverbound(
    id: i32,
    payload: &[u8],
    limits: GameplayLimits,
) -> Result<ServerboundGameplay, GameplayError> {
    let mut reader = header(payload, limits)?;
    let value = match id {
        0x1e..=0x21 => {
            let position = if id == 0x1e || id == 0x1f {
                Some([
                    f64::from_bits(u64::from_be_bytes(fixed(&mut reader)?)),
                    f64::from_bits(u64::from_be_bytes(fixed(&mut reader)?)),
                    f64::from_bits(u64::from_be_bytes(fixed(&mut reader)?)),
                ])
            } else {
                None
            };
            let rotation = if id == 0x1f || id == 0x20 {
                Some([
                    f32::from_bits(u32::from_be_bytes(fixed(&mut reader)?)),
                    f32::from_bits(u32::from_be_bytes(fixed(&mut reader)?)),
                ])
            } else {
                None
            };
            ServerboundGameplay::Move(Movement {
                position,
                rotation,
                flags: fixed::<1>(&mut reader)?[0],
            })
        }
        0x29 => {
            let action = varint(&mut reader)?;
            if !(0..=8).contains(&action) {
                return Err(GameplayError::InvalidAction(action));
            }
            ServerboundGameplay::Action(PlayerAction {
                action: action as u8,
                packed_position: reader.i64_be()?,
                face: fixed::<1>(&mut reader)?[0],
                sequence: varint(&mut reader)?,
            })
        }
        0x42 => {
            let hand = varint(&mut reader)?;
            if !(0..=1).contains(&hand) {
                return Err(GameplayError::InvalidHand(hand));
            }
            let packed_position = reader.i64_be()?;
            let side = varint(&mut reader)?;
            if !(0..=5).contains(&side) {
                return Err(GameplayError::InvalidFace(side));
            }
            ServerboundGameplay::UseItemOn(UseItemOn {
                hand: hand as u8,
                packed_position,
                face: side as u8,
                relative_hit: [
                    f32::from_bits(u32::from_be_bytes(fixed(&mut reader)?)),
                    f32::from_bits(u32::from_be_bytes(fixed(&mut reader)?)),
                    f32::from_bits(u32::from_be_bytes(fixed(&mut reader)?)),
                ],
                inside: boolean(&mut reader)?,
                world_border_hit: boolean(&mut reader)?,
                sequence: varint(&mut reader)?,
            })
        }
        0x43 => {
            let hand = varint(&mut reader)?;
            if !(0..=1).contains(&hand) {
                return Err(GameplayError::InvalidHand(hand));
            }
            ServerboundGameplay::UseItem(UseItem {
                hand: hand as u8,
                sequence: varint(&mut reader)?,
                rotation: [
                    f32::from_bits(u32::from_be_bytes(fixed(&mut reader)?)),
                    f32::from_bits(u32::from_be_bytes(fixed(&mut reader)?)),
                ],
            })
        }
        0x36 => ServerboundGameplay::SelectedSlot(i16::from_be_bytes(fixed(&mut reader)?)),
        _ => return Err(GameplayError::UnknownPacketId(id)),
    };
    exact(&reader)?;
    validate_serverbound(&value)?;
    Ok(value)
}
pub fn decode_clientbound(
    id: i32,
    payload: &[u8],
    limits: GameplayLimits,
) -> Result<ClientboundGameplay, GameplayError> {
    let mut reader = header(payload, limits)?;
    let value = match id {
        0x04 => ClientboundGameplay::Acknowledgement(varint(&mut reader)?),
        0x08 => ClientboundGameplay::BlockUpdate {
            packed_position: reader.i64_be()?,
            state_id: varint(&mut reader)?,
        },
        _ => return Err(GameplayError::UnknownPacketId(id)),
    };
    exact(&reader)?;
    validate_clientbound(&value)?;
    Ok(value)
}
struct Writer {
    payload: GameplayPayload,
    maximum: usize,
}
impl Writer {
    fn new(limits: GameplayLimits) -> Result<Self, GameplayError> {
        limits.validate()?;
        Ok(Self {
            payload: GameplayPayload {
                bytes: [0; MAXIMUM_PAYLOAD_BYTES],
                length: 0,
            },
            maximum: limits.maximum_payload_bytes,
        })
    }
    fn bytes(&mut self, value: &[u8]) -> Result<(), GameplayError> {
        if value.len() > self.maximum - self.payload.length {
            return Err(GameplayError::PayloadLimit);
        }
        let end = self.payload.length + value.len();
        self.payload.bytes[self.payload.length..end].copy_from_slice(value);
        self.payload.length = end;
        Ok(())
    }
    fn varint(&mut self, value: i32) -> Result<(), GameplayError> {
        let (bytes, length) = encode_varint(value);
        self.bytes(&bytes[..length])
    }
}
pub fn encode_serverbound(
    value: &ServerboundGameplay,
    limits: GameplayLimits,
) -> Result<GameplayPayload, GameplayError> {
    let mut writer = Writer::new(limits)?;
    validate_serverbound(value)?;
    match value {
        ServerboundGameplay::Move(v) => {
            if let Some(position) = v.position {
                for scalar in position {
                    writer.bytes(&scalar.to_bits().to_be_bytes())?;
                }
            }
            if let Some(rotation) = v.rotation {
                for scalar in rotation {
                    writer.bytes(&scalar.to_bits().to_be_bytes())?;
                }
            }
            writer.bytes(&[v.flags])?;
        }
        ServerboundGameplay::Action(v) => {
            writer.varint(i32::from(v.action))?;
            writer.bytes(&v.packed_position.to_be_bytes())?;
            writer.bytes(&[v.face])?;
            writer.varint(v.sequence)?;
        }
        ServerboundGameplay::UseItemOn(v) => {
            writer.varint(i32::from(v.hand))?;
            writer.bytes(&v.packed_position.to_be_bytes())?;
            writer.varint(i32::from(v.face))?;
            for scalar in v.relative_hit {
                writer.bytes(&scalar.to_bits().to_be_bytes())?;
            }
            writer.bytes(&[u8::from(v.inside), u8::from(v.world_border_hit)])?;
            writer.varint(v.sequence)?;
        }
        ServerboundGameplay::UseItem(v) => {
            writer.varint(i32::from(v.hand))?;
            writer.varint(v.sequence)?;
            for scalar in v.rotation {
                writer.bytes(&scalar.to_bits().to_be_bytes())?;
            }
        }
        ServerboundGameplay::SelectedSlot(v) => writer.bytes(&v.to_be_bytes())?,
    }
    Ok(writer.payload)
}
pub fn encode_clientbound(
    value: &ClientboundGameplay,
    limits: GameplayLimits,
) -> Result<GameplayPayload, GameplayError> {
    let mut writer = Writer::new(limits)?;
    validate_clientbound(value)?;
    match value {
        ClientboundGameplay::Acknowledgement(v) => writer.varint(*v)?,
        ClientboundGameplay::BlockUpdate {
            packed_position,
            state_id,
        } => {
            writer.bytes(&packed_position.to_be_bytes())?;
            writer.varint(*state_id)?;
        }
    }
    Ok(writer.payload)
}
const _: () = assert!(core::mem::size_of::<GameplayPayload>() <= 80);
