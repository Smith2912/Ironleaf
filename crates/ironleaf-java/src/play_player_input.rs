//! Protocol777 advisory Player Input notification. No movement/gameplay authority.
//! Format facts and stricter local reserved-bit policy: docs/PLAY_PLAYER_INPUT.md.

pub const PACKET_ID: i32 = 0x2b;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerInputError {
    PayloadLength,
    ReservedBit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerInput {
    pub flags: u8,
}
/// Validate exactly one byte carrying seven known flags.
/// Opposite directions are permitted. No key state is retained or acted upon.
pub fn decode(payload: &[u8]) -> Result<PlayerInput, PlayerInputError> {
    let [flags] = payload else {
        return Err(PlayerInputError::PayloadLength);
    };
    // The pinned encoder uses bits0..6; refusing bit7 is stricter local policy.
    if flags & 0x80 != 0 {
        return Err(PlayerInputError::ReservedBit);
    }
    Ok(PlayerInput { flags: *flags })
}
/// Compatibility route for callers that only validate advisory input.
pub fn discard_notification(payload: &[u8]) -> Result<(), PlayerInputError> {
    decode(payload).map(|_| ())
}
