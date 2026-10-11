//! Finite-value adapters for M44's candidate position layouts only.
//! Acceptance is a correlation claim, never movement or authentication authority.
//! No relative-flag interpretation, rounding, reach or release-policy claim.
use crate::play::{
    ClientboundPlay, PlayError, PlayLimits, PositionCorrection, ServerboundPlay,
    decode_serverbound, encode_clientbound,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PositionAcceptance {
    pub teleport_id: i32,
    pub position: [f64; 3],
    pub rotation: [f32; 2],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PositionUpdate {
    pub teleport_id: i32,
    pub position: [f64; 3],
    pub delta: [f64; 3],
    pub rotation: [f32; 2],
    /// Opaque caller-supplied bits; this adapter establishes no flag semantics.
    pub flags: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionPositionError {
    Play(PlayError),
    UnexpectedPacketId(i32),
    NonFinitePosition,
    NonFiniteDelta,
    NonFiniteRotation,
}

/// Allocation-free strict decoding of the candidate SB00 acceptance payload.
/// Finite values are an original admission policy, not a verified release rule.
/// Signed teleport IDs and finite scalar bits are preserved without interpretation.
pub fn decode_position_acceptance(
    id: i32,
    payload: &[u8],
    limits: PlayLimits,
) -> Result<PositionAcceptance, ActionPositionError> {
    // Only the relayed acceptance role is supported. Other play packets must
    // follow their own typed paths; no packet is promoted to an actor intent.
    if id != 0 {
        return Err(ActionPositionError::UnexpectedPacketId(id));
    }
    let ServerboundPlay::AcceptPosition(value) =
        decode_serverbound(id, payload, limits).map_err(ActionPositionError::Play)?
    else {
        return Err(ActionPositionError::UnexpectedPacketId(id));
    };
    let position = value.position_bits.map(f64::from_bits);
    let rotation = value.rotation_bits.map(f32::from_bits);
    if !position.iter().all(|value| value.is_finite()) {
        return Err(ActionPositionError::NonFinitePosition);
    }
    if !rotation.iter().all(|value| value.is_finite()) {
        return Err(ActionPositionError::NonFiniteRotation);
    }
    Ok(PositionAcceptance {
        teleport_id: value.teleport_id,
        position,
        rotation,
    })
}

/// Encodes only the candidate CB49 correction payload, excluding packet/frame ID.
/// Full finite preflight precedes the existing codec's fallible reservation.
/// This does not select flags, compute a correction or establish send authority.
pub fn encode_position_update(
    value: &PositionUpdate,
    limits: PlayLimits,
) -> Result<Vec<u8>, ActionPositionError> {
    if !value.position.iter().all(|value| value.is_finite()) {
        return Err(ActionPositionError::NonFinitePosition);
    }
    if !value.delta.iter().all(|value| value.is_finite()) {
        return Err(ActionPositionError::NonFiniteDelta);
    }
    if !value.rotation.iter().all(|value| value.is_finite()) {
        return Err(ActionPositionError::NonFiniteRotation);
    }
    encode_clientbound(
        &ClientboundPlay::Position(PositionCorrection {
            teleport_id: value.teleport_id,
            position_bits: value.position.map(f64::to_bits),
            delta_bits: value.delta.map(f64::to_bits),
            rotation_bits: value.rotation.map(f32::to_bits),
            flags: value.flags,
        }),
        limits,
    )
    .map_err(ActionPositionError::Play)
}

const _: () = assert!(core::mem::size_of::<PositionAcceptance>() <= 48);
const _: () = assert!(core::mem::size_of::<PositionUpdate>() <= 80);
