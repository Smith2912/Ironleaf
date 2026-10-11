//! Explicit candidate play framing, never authority or phase progression.
use crate::play::{ClientboundPlay, PlayError, PlayLimits, ServerboundPlay};
use ironleaf_wire::{
    WireError,
    frame::{FrameLimits, decode_uncompressed, encode_uncompressed},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandidatePlayFrameError {
    Wire(WireError),
    Payload(PlayError),
}
#[derive(Debug, Clone, Copy)]
pub struct CandidateClientboundPlayFrame<'a> {
    pub consumed: usize,
    pub payload: ClientboundPlay<'a>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CandidateServerboundPlayFrame {
    pub consumed: usize,
    pub payload: ServerboundPlay,
}

/// Inspect only the first uncompressed frame under an explicit candidate table.
/// Incomplete/malformed input acknowledges no consumption and changes no owner.
pub fn decode_candidate_clientbound_play_frame(
    input: &[u8],
    frame: FrameLimits,
    limits: PlayLimits,
) -> Result<Option<CandidateClientboundPlayFrame<'_>>, CandidatePlayFrameError> {
    limits
        .validate()
        .map_err(CandidatePlayFrameError::Payload)?;
    let Some(packet) = decode_uncompressed(input, frame).map_err(CandidatePlayFrameError::Wire)?
    else {
        return Ok(None);
    };
    let payload = crate::play::decode_clientbound(packet.id, packet.payload, limits)
        .map_err(CandidatePlayFrameError::Payload)?;
    Ok(Some(CandidateClientboundPlayFrame {
        consumed: packet.consumed,
        payload,
    }))
}
pub fn decode_candidate_serverbound_play_frame(
    input: &[u8],
    frame: FrameLimits,
    limits: PlayLimits,
) -> Result<Option<CandidateServerboundPlayFrame>, CandidatePlayFrameError> {
    limits
        .validate()
        .map_err(CandidatePlayFrameError::Payload)?;
    let Some(packet) = decode_uncompressed(input, frame).map_err(CandidatePlayFrameError::Wire)?
    else {
        return Ok(None);
    };
    let payload = crate::play::decode_serverbound(packet.id, packet.payload, limits)
        .map_err(CandidatePlayFrameError::Payload)?;
    Ok(Some(CandidateServerboundPlayFrame {
        consumed: packet.consumed,
        payload,
    }))
}
/// Bounded payload staging followed by bounded frame allocation. At most both
/// buffers coexist; each obeys its independent cap. No stream/send token results.
pub fn encode_candidate_clientbound_play_frame(
    packet: &ClientboundPlay<'_>,
    frame: FrameLimits,
    limits: PlayLimits,
) -> Result<Vec<u8>, CandidatePlayFrameError> {
    let payload = crate::play::encode_clientbound(packet, limits)
        .map_err(CandidatePlayFrameError::Payload)?;
    encode_uncompressed(packet.id(), &payload, frame).map_err(CandidatePlayFrameError::Wire)
}
pub fn encode_candidate_serverbound_play_frame(
    packet: &ServerboundPlay,
    frame: FrameLimits,
    limits: PlayLimits,
) -> Result<Vec<u8>, CandidatePlayFrameError> {
    let payload = crate::play::encode_serverbound(packet, limits)
        .map_err(CandidatePlayFrameError::Payload)?;
    encode_uncompressed(packet.id(), &payload, frame).map_err(CandidatePlayFrameError::Wire)
}
const _: () = assert!(core::mem::size_of::<CandidateClientboundPlayFrame<'static>>() <= 328);
