//! Original frame admission; host authority is supplied separately from bytes.
use crate::{
    actor_intents::{IntentParseError, parse_actor_intent},
    bindings::BindingToken,
    body_actor_intents::BodyActorIntentQueue,
    bound_actor_intents::BoundIntent,
};
use ironleaf_sim::QueueError;
use ironleaf_wire::{
    WireError,
    frame::{FrameLimits, decode_uncompressed},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyActorFrameError {
    Wire(WireError),
    UnknownEnvelope,
    Intent(IntentParseError),
    Queue(QueueError),
}

/// Acknowledges only successful pending admission of the first complete frame.
/// Neither payload bytes nor acknowledgement establish identity or permission.
pub fn enqueue_body_actor_frame(
    input: &[u8],
    limits: FrameLimits,
    token: BindingToken,
    expected_revision: u64,
    queue: &mut BodyActorIntentQueue,
) -> Result<Option<usize>, BodyActorFrameError> {
    let Some(frame) = decode_uncompressed(input, limits).map_err(BodyActorFrameError::Wire)? else {
        return Ok(None);
    };
    if frame.id != 2 {
        return Err(BodyActorFrameError::UnknownEnvelope);
    }
    let intent = parse_actor_intent(frame.payload).map_err(BodyActorFrameError::Intent)?;
    queue
        .push(BoundIntent {
            token,
            expected_revision,
            intent,
        })
        .map_err(BodyActorFrameError::Queue)?;
    Ok(Some(frame.consumed))
}
