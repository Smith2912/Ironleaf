//! Original frame admission with an independently host-issued binding token.
use crate::{
    actor_intents::{IntentParseError, parse_actor_intent},
    bindings::BindingToken,
    bound_actor_intents::BoundActorIntentQueue,
};
use ironleaf_sim::QueueError;
use ironleaf_wire::{
    WireError,
    frame::{FrameLimits, decode_uncompressed},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoundActorFrameError {
    Wire(WireError),
    UnknownEnvelope,
    Intent(IntentParseError),
    Queue(QueueError),
}

/// Admits pending intent only. Token and expected revision never come from bytes.
/// Acknowledgement establishes no authentication or successful actor mutation.
/// Revocation/current actor custody are checked again at each dispatch.
pub fn enqueue_bound_actor_frame(
    input: &[u8],
    limits: FrameLimits,
    token: BindingToken,
    expected_revision: u64,
    queue: &mut BoundActorIntentQueue,
) -> Result<Option<usize>, BoundActorFrameError> {
    let Some(frame) = decode_uncompressed(input, limits).map_err(BoundActorFrameError::Wire)?
    else {
        return Ok(None);
    };
    if frame.id != 2 {
        return Err(BoundActorFrameError::UnknownEnvelope);
    }
    let intent = parse_actor_intent(frame.payload).map_err(BoundActorFrameError::Intent)?;
    queue
        .push(token, expected_revision, intent)
        .map_err(BoundActorFrameError::Queue)?;
    Ok(Some(frame.consumed))
}
