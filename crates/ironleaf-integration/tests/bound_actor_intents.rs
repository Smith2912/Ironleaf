//! Independent host binding FIFO fixtures; source only, never executed.
use ironleaf_integration::{
    actor_intents::{
        ActorIntent, ActorIntentLimits, ActorIntentOutcome, ActorMotionPolicy, IntentDispatchError,
        IntentWorkCredits, parse_actor_intent,
    },
    actors::{ActorError, ActorLimits, ActorState, Actors},
    bindings::{BindingError, BindingLimits, Bindings, HostPlayerKey},
    bound_actor_intents::{BoundActorIntentQueue, BoundIntentError},
    generation::generate_session_chunk,
    session::{SessionLimits, WorldSession},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos, WorldError};
use ironleaf_sim::{
    QueueError,
    inventory::{Inventory, ItemId, Stack},
    movement::{MotionDelta, MotionError, MotionLimits},
};
use ironleaf_storage::{
    RecordLimits,
    actors::ActorRecordLimits,
    host::{HostStore, StoredActors},
};
use ironleaf_world::generation::{GenerationLimits, GenerationSpec};
use std::{
    fs, io,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};
const AIR: BlockPos = BlockPos { x: 0, y: 1, z: 0 };
const KEY: HostPlayerKey = HostPlayerKey([7; 16]);
const OWNER: ActorLimits = ActorLimits {
    maximum_actors: 1,
    maximum_inventory_slots: 2,
    maximum_stack_count: 10,
};
const POLICY: ActorMotionPolicy = ActorMotionPolicy {
    limits: MotionLimits {
        maximum_distance_cells: 1,
        maximum_queries: 2,
    },
    solid_state: BlockState(1),
};
const MOVE: ActorIntent = ActorIntent::Move(MotionDelta { x: 0, y: -1, z: 0 });
const TRANSFER: ActorIntent = ActorIntent::Transfer {
    source: 0,
    destination: 1,
    count: 2,
};
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn owner() -> Result<Actors, String> {
    Actors::new(OWNER).map_err(show)
}
fn bindings() -> Result<Bindings, String> {
    Bindings::new(BindingLimits {
        maximum_bindings: 1,
    })
    .map_err(show)
}
fn state() -> Result<ActorState, String> {
    let mut inventory = Inventory::new(2, 2, 10).map_err(show)?;
    inventory
        .set_slot(0, Some(Stack::new(ItemId(7), 6).map_err(show)?))
        .map_err(show)?;
    Ok(ActorState {
        position: AIR,
        inventory,
    })
}
fn queue(cap: usize, per_step: usize) -> Result<BoundActorIntentQueue, String> {
    BoundActorIntentQueue::new(ActorIntentLimits {
        maximum_intents: cap,
        maximum_intents_per_step: per_step,
    })
    .map_err(show)
}
struct FixtureRoot(PathBuf);
impl FixtureRoot {
    fn new() -> Result<Self, String> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(show)?
            .as_nanos();
        for attempt in 0..32 {
            let path = std::env::temp_dir().join(format!(
                "ironleaf-bound-intents-m22-{}-{stamp}-{attempt}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(show(error)),
            }
        }
        Err("fixture acquisition bound exhausted".into())
    }
}
impl Drop for FixtureRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn session(root: &FixtureRoot) -> Result<WorldSession, String> {
    WorldSession::new(
        HostStore::open(
            &root.0,
            RecordLimits {
                maximum_bytes: 65536,
                maximum_entries: 512,
            },
        )
        .map_err(show)?,
        SessionLimits {
            maximum_resident_chunks: 2,
            maximum_entries_per_chunk: 256,
            maximum_total_entries: 512,
            maximum_commands_per_step: 8,
        },
    )
    .map_err(show)
}

#[test]
fn revoked_after_enqueue_is_resolved_at_dispatch_and_charged_without_actor_effects()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = session(&root)?;
    let mut actors = owner()?;
    let handle = actors.admit(state()?).map_err(show)?;
    let mut registry = bindings()?;
    let token = registry.grant(&actors, KEY, handle).map_err(show)?;
    let mut pending = queue(1, 1)?;
    pending.push(token, 0, MOVE).map_err(show)?;
    registry.revoke(token).map_err(show)?;
    let before = actors.view(handle).map_err(show)?.inventory.clone();
    let mut credits = IntentWorkCredits {
        operations: 1,
        queries: 2,
    };
    let results = pending
        .advance(&mut actors, &session, &registry, POLICY, &mut credits)
        .map_err(show)?;
    assert!(matches!(
        &results[0].result,
        Err(BoundIntentError::Binding(BindingError::InvalidHandle))
    ));
    assert_eq!(results[0].token, token);
    assert_eq!((results[0].step, results[0].index), (1, 0));
    assert_eq!(actors.view(handle).map_err(show)?.revision, 0);
    assert_eq!(*actors.view(handle).map_err(show)?.inventory, before);
    assert_eq!(actors.change_revision(), 1);
    assert_eq!(
        credits,
        IntentWorkCredits {
            operations: 0,
            queries: 0
        }
    );
    assert!(pending.is_empty());
    Ok(())
}

#[test]
fn reconnect_issues_new_token_and_old_queued_request_cannot_use_new_grant() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = session(&root)?;
    let mut actors = owner()?;
    let handle = actors.admit(state()?).map_err(show)?;
    let mut registry = bindings()?;
    let old = registry.grant(&actors, KEY, handle).map_err(show)?;
    let mut pending = queue(2, 2)?;
    pending.push(old, 0, TRANSFER).map_err(show)?;
    registry.disconnect(KEY).map_err(show)?;
    let new = registry.grant(&actors, KEY, handle).map_err(show)?;
    assert_ne!(old, new);
    pending.push(new, 0, TRANSFER).map_err(show)?;
    let mut credits = IntentWorkCredits {
        operations: 2,
        queries: 0,
    };
    let results = pending
        .advance(&mut actors, &session, &registry, POLICY, &mut credits)
        .map_err(show)?;
    assert!(matches!(
        &results[0].result,
        Err(BoundIntentError::Binding(BindingError::InvalidHandle))
    ));
    assert!(results[1].result.is_ok());
    assert_eq!(actors.view(handle).map_err(show)?.revision, 1);
    assert_eq!(registry.lookup(KEY), Some(new));
    Ok(())
}

#[test]
fn foreign_registry_and_restored_actor_owner_cannot_resolve_live_grants() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = session(&root)?;
    let mut original = owner()?;
    let handle = original.admit(state()?).map_err(show)?;
    let mut registry = bindings()?;
    let token = registry.grant(&original, KEY, handle).map_err(show)?;
    let mut foreign = bindings()?;
    let other_token = foreign.grant(&original, KEY, handle).map_err(show)?;
    let record_limits = ActorRecordLimits {
        maximum_bytes: 1024,
        maximum_actors: 1,
        maximum_slots_per_actor: 2,
        maximum_total_slots: 2,
    };
    let prepared = original.prepare_checkpoint(record_limits).map_err(show)?;
    let stored = StoredActors {
        generation: 1,
        record: prepared.record().clone(),
    };
    let mut restored = Actors::from_stored(&stored, OWNER, record_limits).map_err(show)?;
    let fresh = restored.handle_at_slot(0).ok_or("missing fresh handle")?;
    let mut pending = queue(2, 2)?;
    pending.push(other_token, 0, TRANSFER).map_err(show)?;
    pending.push(token, 0, MOVE).map_err(show)?;
    let mut credits = IntentWorkCredits {
        operations: 2,
        queries: 2,
    };
    let results = pending
        .advance(&mut restored, &session, &registry, POLICY, &mut credits)
        .map_err(show)?;
    assert!(matches!(
        &results[0].result,
        Err(BoundIntentError::Binding(BindingError::InvalidHandle))
    ));
    assert!(matches!(
        &results[1].result,
        Err(BoundIntentError::Binding(BindingError::Actor(
            ActorError::InvalidHandle
        )))
    ));
    assert_eq!(restored.view(fresh).map_err(show)?.revision, 0);
    assert_eq!(restored.change_revision(), 0);
    assert!(!restored.is_dirty());
    assert_eq!(registry.lookup(KEY), Some(token));
    Ok(())
}

#[test]
fn generated_collision_and_parsed_trusted_transfer_follow_live_revision_order() -> Result<(), String>
{
    let root = FixtureRoot::new()?;
    let mut session = session(&root)?;
    let position = ChunkPos { x: 0, z: 0 };
    generate_session_chunk(
        &mut session,
        GenerationSpec {
            position,
            seed: 0,
            minimum_y: 0,
            maximum_y: 1,
            default_state: BlockState(0),
            fill_state: BlockState(1),
        },
        GenerationLimits {
            maximum_samples: 256,
            maximum_draws: 256,
            maximum_entries: 256,
        },
    )
    .map_err(show)?;
    let world_token = session.prepare_checkpoint(position).map_err(show)?;
    let mut actors = owner()?;
    let handle = actors.admit(state()?).map_err(show)?;
    let mut registry = bindings()?;
    let token = registry.grant(&actors, KEY, handle).map_err(show)?;
    let mut pending = queue(3, 3)?;
    pending
        .push(
            token,
            0,
            parse_actor_intent(&[0, 0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0])
                .map_err(show)?,
        )
        .map_err(show)?;
    pending
        .push(
            token,
            1,
            parse_actor_intent(&[1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 2]).map_err(show)?,
        )
        .map_err(show)?;
    pending.push(token, 1, TRANSFER).map_err(show)?;
    let mut credits = IntentWorkCredits {
        operations: 3,
        queries: 2,
    };
    let results = pending
        .advance(&mut actors, &session, &registry, POLICY, &mut credits)
        .map_err(show)?;
    assert!(
        matches!(&results[0].result, Ok(ActorIntentOutcome::Moved(report)) if report.revision == 1 && report.motion.blocked_axes == [false, true, false])
    );
    assert!(
        matches!(&results[1].result, Ok(ActorIntentOutcome::Transferred(report)) if report.revision == 2)
    );
    assert!(matches!(
        &results[2].result,
        Err(BoundIntentError::Actor(ActorError::RevisionMismatch {
            expected: 1,
            actual: 2
        }))
    ));
    assert_eq!(actors.view(handle).map_err(show)?.position, AIR);
    assert_eq!(actors.change_revision(), 3);
    assert_eq!(
        actors.view(handle).map_err(show)?.inventory.slots()[0]
            .ok_or("missing source")?
            .count(),
        4
    );
    assert_eq!(
        actors.view(handle).map_err(show)?.inventory.slots()[1]
            .ok_or("missing destination")?
            .count(),
        2
    );
    assert_eq!(session.step(), 0);
    assert_eq!(
        session
            .prepare_checkpoint(position)
            .map_err(show)?
            .revision(),
        world_token.revision()
    );
    assert_eq!(registry.resolve(token, &actors).map_err(show)?, handle);
    Ok(())
}

#[test]
fn whole_credit_cap_and_arithmetic_rejections_preserve_pending_bindings_and_owner()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = session(&root)?;
    let mut actors = owner()?;
    let handle = actors.admit(state()?).map_err(show)?;
    let mut registry = bindings()?;
    let token = registry.grant(&actors, KEY, handle).map_err(show)?;
    let mut pending = queue(2, 2)?;
    pending.push(token, 0, MOVE).map_err(show)?;
    pending.push(token, 0, MOVE).map_err(show)?;
    let commands = pending.commands().to_vec();
    for mut credits in [
        IntentWorkCredits {
            operations: 1,
            queries: 4,
        },
        IntentWorkCredits {
            operations: 2,
            queries: 3,
        },
    ] {
        let before = credits;
        assert!(matches!(
            pending.advance(&mut actors, &session, &registry, POLICY, &mut credits),
            Err(IntentDispatchError::WorkLimit)
        ));
        assert_eq!(credits, before);
        assert_eq!(pending.commands(), commands);
        assert_eq!(pending.step(), 0);
    }
    let huge = ActorMotionPolicy {
        limits: MotionLimits {
            maximum_queries: usize::MAX,
            ..POLICY.limits
        },
        ..POLICY
    };
    let mut credits = IntentWorkCredits {
        operations: usize::MAX,
        queries: usize::MAX,
    };
    let before = credits;
    assert!(matches!(
        pending.advance(&mut actors, &session, &registry, huge, &mut credits),
        Err(IntentDispatchError::WorkOverflow)
    ));
    assert_eq!(credits, before);
    let mut capped = queue(1, 0)?;
    capped.push(token, 0, TRANSFER).map_err(show)?;
    assert!(matches!(
        capped.advance(&mut actors, &session, &registry, POLICY, &mut credits),
        Err(IntentDispatchError::TooManyIntents)
    ));
    assert_eq!(actors.view(handle).map_err(show)?.revision, 0);
    assert_eq!(actors.change_revision(), 1);
    assert_eq!(registry.lookup(KEY), Some(token));
    assert_eq!(pending.commands(), commands);
    Ok(())
}

#[test]
fn retired_then_reused_slot_does_not_retarget_pending_binding() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = session(&root)?;
    let mut actors = owner()?;
    let old = actors.admit(state()?).map_err(show)?;
    let mut registry = bindings()?;
    let token = registry.grant(&actors, KEY, old).map_err(show)?;
    let mut pending = queue(1, 1)?;
    pending.push(token, 0, TRANSFER).map_err(show)?;
    let returned = actors.retire(old).map_err(show)?;
    let fresh = actors.admit(returned).map_err(show)?;
    assert_eq!(fresh.slot(), old.slot());
    assert_ne!(fresh, old);
    let mut credits = IntentWorkCredits {
        operations: 1,
        queries: 0,
    };
    let results = pending
        .advance(&mut actors, &session, &registry, POLICY, &mut credits)
        .map_err(show)?;
    assert!(matches!(
        &results[0].result,
        Err(BoundIntentError::Binding(BindingError::Actor(
            ActorError::InvalidHandle
        )))
    ));
    assert_eq!(actors.view(fresh).map_err(show)?.revision, 0);
    assert_eq!(actors.change_revision(), 3);
    assert_eq!(
        actors.view(fresh).map_err(show)?.inventory.slots()[0]
            .ok_or("missing reused source")?
            .count(),
        6
    );
    Ok(())
}

#[test]
fn full_and_cancel_affect_pending_requests_without_revoking_or_undoing_success()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = session(&root)?;
    let mut actors = owner()?;
    let handle = actors.admit(state()?).map_err(show)?;
    let mut registry = bindings()?;
    let token = registry.grant(&actors, KEY, handle).map_err(show)?;
    let mut pending = queue(1, 1)?;
    pending.push(token, 0, TRANSFER).map_err(show)?;
    let commands = pending.commands().to_vec();
    assert_eq!(
        pending.push(token, 99, MOVE),
        Err(QueueError::Full { maximum: 1 })
    );
    assert_eq!(pending.commands(), commands);
    let mut credits = IntentWorkCredits {
        operations: 1,
        queries: 0,
    };
    pending
        .advance(&mut actors, &session, &registry, POLICY, &mut credits)
        .map_err(show)?;
    pending.push(token, 1, MOVE).map_err(show)?;
    assert_eq!(pending.cancel_all(), 1);
    assert_eq!(pending.cancel_all(), 0);
    assert_eq!(actors.view(handle).map_err(show)?.revision, 1);
    assert_eq!(registry.resolve(token, &actors).map_err(show)?, handle);
    let mut empty = queue(0, 0)?;
    assert_eq!(
        empty.push(token, 1, TRANSFER),
        Err(QueueError::Full { maximum: 0 })
    );
    assert!(
        empty
            .advance(&mut actors, &session, &registry, POLICY, &mut credits)
            .map_err(show)?
            .is_empty()
    );
    assert_eq!(empty.step(), 1);
    Ok(())
}

#[test]
fn live_binding_with_unavailable_world_fails_motion_then_transfers_same_revision()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = session(&root)?;
    let mut actors = owner()?;
    let handle = actors.admit(state()?).map_err(show)?;
    let mut registry = bindings()?;
    let token = registry.grant(&actors, KEY, handle).map_err(show)?;
    let mut pending = queue(2, 2)?;
    pending.push(token, 0, MOVE).map_err(show)?;
    pending.push(token, 0, TRANSFER).map_err(show)?;
    let mut credits = IntentWorkCredits {
        operations: 2,
        queries: 2,
    };
    let results = pending
        .advance(&mut actors, &session, &registry, POLICY, &mut credits)
        .map_err(show)?;
    assert!(matches!(
        &results[0].result,
        Err(BoundIntentError::Actor(ActorError::Motion(
            MotionError::World(WorldError::Unavailable)
        )))
    ));
    assert!(results[1].result.is_ok());
    assert_eq!(actors.view(handle).map_err(show)?.revision, 1);
    assert_eq!(actors.view(handle).map_err(show)?.position, AIR);
    assert_eq!(
        credits,
        IntentWorkCredits {
            operations: 0,
            queries: 0
        }
    );
    assert_eq!(session.resident_count(), 0);
    Ok(())
}
