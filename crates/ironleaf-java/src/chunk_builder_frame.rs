//! Pure typed outer construction connected to bounded candidate framing.
use crate::{
    chunk_builder::{ChunkInput, encode_chunk_outer},
    play::PlayLimits,
    play_frame::CandidatePlayFrameError,
};
use ironleaf_wire::frame::{FrameLimits, encode_uncompressed};

/// Validate all typed outer fields before constructing one CB2e candidate frame.
/// Independently capped payload/frame buffers may coexist. Opaque sections
/// establish no game chunk semantics, phase permission or transport ownership.
pub fn encode_candidate_chunk_outer_frame(
    input: &ChunkInput<'_>,
    frame: FrameLimits,
    limits: PlayLimits,
) -> Result<Vec<u8>, CandidatePlayFrameError> {
    let payload = encode_chunk_outer(input, limits).map_err(CandidatePlayFrameError::Payload)?;
    encode_uncompressed(0x2e, &payload, frame).map_err(CandidatePlayFrameError::Wire)
}
