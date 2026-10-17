//! Authored pure frame/binding scenarios, compiled and never executed.
use ironleaf_integration::{
    actor_intents::ActorIntentLimits,
    actors::{ActorLimits, ActorState, Actors},
    bindings::{BindingLimits, Bindings, HostPlayerKey},
    bound_actor_frame::{BoundActorFrameError, enqueue_bound_actor_frame},
    bound_actor_intents::BoundActorIntentQueue,
};
use ironleaf_model::BlockPos;
use ironleaf_sim::{QueueError, inventory::Inventory};
use ironleaf_wire::frame::FrameLimits;
const FRAME: [u8; 15] = [14, 2, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0];
const CAPS: FrameLimits = FrameLimits {
    maximum_body_bytes: 64,
    maximum_length_prefix_bytes: 3,
};
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}

#[test]
fn same_payload_uses_only_host_issued_token_and_one_frame_ack() -> Result<(), String> {
    let mut actors = Actors::new(ActorLimits {
        maximum_actors: 2,
        maximum_inventory_slots: 0,
        maximum_stack_count: 1,
    })
    .map_err(show)?;
    let mut registry = Bindings::new(BindingLimits {
        maximum_bindings: 2,
    })
    .map_err(show)?;
    let mut tokens = Vec::new();
    for key in [1, 2] {
        let actor = actors
            .admit(ActorState {
                position: BlockPos { x: 0, y: 0, z: 0 },
                inventory: Inventory::new(0, 0, 1).map_err(show)?,
            })
            .map_err(show)?;
        tokens.push(
            registry
                .grant(&actors, HostPlayerKey([key; 16]), actor)
                .map_err(show)?,
        );
    }
    let mut queue = BoundActorIntentQueue::new(ActorIntentLimits {
        maximum_intents: 2,
        maximum_intents_per_step: 2,
    })
    .map_err(show)?;
    let input = [FRAME.as_slice(), FRAME.as_slice()].concat();
    assert_eq!(
        enqueue_bound_actor_frame(&input, CAPS, tokens[0], 7, &mut queue),
        Ok(Some(15))
    );
    assert_eq!(
        enqueue_bound_actor_frame(&input[15..], CAPS, tokens[1], 0, &mut queue),
        Ok(Some(15))
    );
    assert_eq!(queue.commands()[0].token, tokens[0]);
    assert_eq!(queue.commands()[0].expected_revision, 7);
    assert_eq!(queue.commands()[1].token, tokens[1]);
    assert_eq!(queue.commands()[0].intent, queue.commands()[1].intent);
    registry.revoke(tokens[0]).map_err(show)?;
    assert!(
        registry
            .resolve(queue.commands()[0].token, &actors)
            .is_err()
    );
    assert_eq!(queue.len(), 2);
    Ok(())
}

#[test]
fn invalid_partial_and_full_input_never_acknowledges_or_changes_queue() -> Result<(), String> {
    let mut actors = Actors::new(ActorLimits {
        maximum_actors: 1,
        maximum_inventory_slots: 0,
        maximum_stack_count: 1,
    })
    .map_err(show)?;
    let actor = actors
        .admit(ActorState {
            position: BlockPos { x: 0, y: 0, z: 0 },
            inventory: Inventory::new(0, 0, 1).map_err(show)?,
        })
        .map_err(show)?;
    let mut registry = Bindings::new(BindingLimits {
        maximum_bindings: 1,
    })
    .map_err(show)?;
    let token = registry
        .grant(&actors, HostPlayerKey([1; 16]), actor)
        .map_err(show)?;
    let mut queue = BoundActorIntentQueue::new(ActorIntentLimits {
        maximum_intents: 1,
        maximum_intents_per_step: 1,
    })
    .map_err(show)?;
    assert_eq!(
        enqueue_bound_actor_frame(&FRAME[..14], CAPS, token, 0, &mut queue),
        Ok(None)
    );
    let mut unknown = FRAME;
    unknown[1] = 3;
    assert_eq!(
        enqueue_bound_actor_frame(&unknown, CAPS, token, 0, &mut queue),
        Err(BoundActorFrameError::UnknownEnvelope)
    );
    let mut invalid = FRAME;
    invalid[2] = 2;
    assert!(matches!(
        enqueue_bound_actor_frame(&invalid, CAPS, token, 0, &mut queue),
        Err(BoundActorFrameError::Intent(_))
    ));
    assert!(queue.is_empty());
    assert_eq!(
        enqueue_bound_actor_frame(&FRAME, CAPS, token, 0, &mut queue),
        Ok(Some(15))
    );
    let before = queue.commands().to_vec();
    assert_eq!(
        enqueue_bound_actor_frame(&FRAME, CAPS, token, 0, &mut queue),
        Err(BoundActorFrameError::Queue(QueueError::Full { maximum: 1 }))
    );
    assert_eq!(queue.commands(), before);
    assert_eq!(actors.view(actor).map_err(show)?.revision, 0);
    Ok(())
}
