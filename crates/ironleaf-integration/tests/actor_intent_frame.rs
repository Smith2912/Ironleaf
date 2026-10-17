//! Authored original frame/binding fixture source only, never executed.
use ironleaf_integration::{
    ActorIntentFrameError,
    actor_intents::{ActorIntent, ActorIntentLimits, ActorIntentQueue, IntentParseError},
    actors::{ActorLimits, ActorState, Actors},
    enqueue_internal_actor_intent_frame,
};
use ironleaf_model::BlockPos;
use ironleaf_sim::{QueueError, inventory::Inventory, movement::MotionDelta};
use ironleaf_wire::{WireError, frame::FrameLimits};

const LIMITS: FrameLimits = FrameLimits {
    maximum_body_bytes: 64,
    maximum_length_prefix_bytes: 3,
};
// body14 = original ID2 + kind0 + delta(1,0,0). No actor/revision bytes.
const FRAME: [u8; 15] = [14, 2, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0];
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn incoming() -> Result<ActorState, String> {
    Ok(ActorState {
        position: BlockPos { x: 0, y: 0, z: 0 },
        inventory: Inventory::new(0, 0, 1).map_err(show)?,
    })
}

#[test]
fn exact_frame_admission_uses_only_the_explicit_host_actor_binding() -> Result<(), String> {
    let mut actors = Actors::new(ActorLimits {
        maximum_actors: 2,
        maximum_inventory_slots: 0,
        maximum_stack_count: 1,
    })
    .map_err(show)?;
    let first = actors.admit(incoming()?).map_err(show)?;
    let second = actors.admit(incoming()?).map_err(show)?;
    let mut queue = ActorIntentQueue::new(ActorIntentLimits {
        maximum_intents: 2,
        maximum_intents_per_step: 2,
    })
    .map_err(show)?;
    let both = [FRAME.as_slice(), FRAME.as_slice()].concat();
    assert_eq!(
        enqueue_internal_actor_intent_frame(&both, LIMITS, first, 7, &mut queue),
        Ok(Some(FRAME.len()))
    );
    assert_eq!(queue.commands()[0].handle, first);
    assert_eq!(queue.commands()[0].expected_revision, 7);
    assert_eq!(
        queue.commands()[0].intent,
        ActorIntent::Move(MotionDelta { x: 1, y: 0, z: 0 })
    );
    assert_eq!(
        enqueue_internal_actor_intent_frame(&both[FRAME.len()..], LIMITS, second, 0, &mut queue),
        Ok(Some(FRAME.len()))
    );
    assert_eq!(queue.commands()[1].handle, second);
    assert_eq!(queue.len(), 2);
    assert_eq!(queue.step(), 0);
    assert_eq!(actors.view(first).map_err(show)?.revision, 0);
    assert_eq!(actors.view(second).map_err(show)?.revision, 0);
    Ok(())
}

#[test]
fn incomplete_invalid_and_backpressured_frames_preserve_all_pending_intent() -> Result<(), String> {
    let mut actors = Actors::new(ActorLimits {
        maximum_actors: 1,
        maximum_inventory_slots: 0,
        maximum_stack_count: 1,
    })
    .map_err(show)?;
    let handle = actors.admit(incoming()?).map_err(show)?;
    let mut queue = ActorIntentQueue::new(ActorIntentLimits {
        maximum_intents: 1,
        maximum_intents_per_step: 1,
    })
    .map_err(show)?;
    assert_eq!(
        enqueue_internal_actor_intent_frame(&FRAME[..7], LIMITS, handle, 0, &mut queue),
        Ok(None)
    );
    assert_eq!(
        enqueue_internal_actor_intent_frame(&[1, 3], LIMITS, handle, 0, &mut queue),
        Err(ActorIntentFrameError::UnknownInternalCommand)
    );
    assert_eq!(
        enqueue_internal_actor_intent_frame(&[1, 2], LIMITS, handle, 0, &mut queue),
        Err(ActorIntentFrameError::Intent(IntentParseError::Wire(
            WireError::Incomplete
        )))
    );
    let mut trailing = FRAME.to_vec();
    trailing[0] = 15;
    trailing.push(99);
    assert_eq!(
        enqueue_internal_actor_intent_frame(&trailing, LIMITS, handle, 0, &mut queue),
        Err(ActorIntentFrameError::Intent(
            IntentParseError::TrailingPayload
        ))
    );
    assert!(queue.is_empty());
    assert_eq!(
        enqueue_internal_actor_intent_frame(&FRAME, LIMITS, handle, 0, &mut queue),
        Ok(Some(15))
    );
    let before = queue.commands().to_vec();
    assert_eq!(
        enqueue_internal_actor_intent_frame(&FRAME, LIMITS, handle, 0, &mut queue),
        Err(ActorIntentFrameError::Queue(QueueError::Full {
            maximum: 1
        }))
    );
    assert_eq!(queue.commands(), before);
    assert_eq!(queue.step(), 0);
    assert_eq!(actors.view(handle).map_err(show)?.revision, 0);
    Ok(())
}
