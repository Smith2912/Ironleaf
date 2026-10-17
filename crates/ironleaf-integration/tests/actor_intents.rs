//! Independent original intent fixture source; never executed.
use ironleaf_integration::{
    actor_intents::*,
    actors::{ActorError, ActorLimits, ActorState, Actors},
    generation::generate_session_chunk,
    session::{SessionLimits, WorldSession},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos, WorldError};
use ironleaf_sim::{
    QueueError,
    inventory::{Inventory, InventoryError, ItemId, Stack},
    movement::{MotionDelta, MotionError, MotionLimits},
};
use ironleaf_storage::{RecordLimits, host::HostStore};
use ironleaf_world::generation::{GenerationLimits, GenerationSpec};
use std::{
    fs, io,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

const AIR: BlockPos = BlockPos { x: 0, y: 1, z: 0 };
const POLICY: ActorMotionPolicy = ActorMotionPolicy {
    limits: MotionLimits {
        maximum_distance_cells: 1,
        maximum_queries: 2,
    },
    solid_state: BlockState(1),
};
const DOWN: ActorIntent = ActorIntent::Move(MotionDelta { x: 0, y: -1, z: 0 });
const TRANSFER: ActorIntent = ActorIntent::Transfer {
    source: 0,
    destination: 1,
    count: 2,
};
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn owner() -> Result<Actors, String> {
    Actors::new(ActorLimits {
        maximum_actors: 1,
        maximum_inventory_slots: 2,
        maximum_stack_count: 10,
    })
    .map_err(show)
}
fn state(position: BlockPos) -> Result<ActorState, String> {
    let mut inventory = Inventory::new(2, 2, 10).map_err(show)?;
    inventory
        .set_slot(0, Some(Stack::new(ItemId(7), 6).map_err(show)?))
        .map_err(show)?;
    Ok(ActorState {
        position,
        inventory,
    })
}
fn queue(maximum: usize, per_step: usize) -> Result<ActorIntentQueue, String> {
    ActorIntentQueue::new(ActorIntentLimits {
        maximum_intents: maximum,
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
                "ironleaf-intents-m20-{}-{stamp}-{attempt}",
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
fn literal_payloads_have_only_operation_fields_and_exact_boundaries() -> Result<(), String> {
    let movement = [
        0, 0x80, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 0x7f, 0xff, 0xff, 0xff,
    ];
    assert_eq!(
        parse_actor_intent(&movement),
        Ok(ActorIntent::Move(MotionDelta {
            x: i32::MIN,
            y: -1,
            z: i32::MAX
        }))
    );
    let transfer = [1, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 1, 0, 0, 0, 0];
    assert_eq!(
        parse_actor_intent(&transfer),
        Ok(ActorIntent::Transfer {
            source: u32::MAX,
            destination: 1,
            count: 0
        })
    );
    for literal in [&movement, &transfer] {
        for end in 0..13 {
            assert!(matches!(
                parse_actor_intent(&literal[..end]),
                Err(IntentParseError::Wire(_))
            ));
        }
        let mut trailing = literal.to_vec();
        trailing.push(0);
        assert_eq!(
            parse_actor_intent(&trailing),
            Err(IntentParseError::TrailingPayload)
        );
    }
    assert_eq!(
        parse_actor_intent(&[2]),
        Err(IntentParseError::UnknownIntent(2))
    );
    Ok(())
}

#[test]
fn generated_collision_then_trusted_transfer_preserves_world_and_item_total() -> Result<(), String>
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
    let token = session.prepare_checkpoint(position).map_err(show)?;
    let mut actors = owner()?;
    let handle = actors.admit(state(AIR)?).map_err(show)?;
    let mut pending = queue(2, 2)?;
    pending
        .push(
            handle,
            0,
            parse_actor_intent(&[0, 0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0])
                .map_err(show)?,
        )
        .map_err(show)?;
    pending
        .push(
            handle,
            1,
            parse_actor_intent(&[1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 2]).map_err(show)?,
        )
        .map_err(show)?;
    let mut credits = IntentWorkCredits {
        operations: 2,
        queries: 2,
    };
    let results = pending
        .advance(&mut actors, &session, POLICY, &mut credits)
        .map_err(show)?;
    assert_eq!(results.len(), 2);
    assert_eq!((results[0].step, results[1].index), (1, 1));
    assert!(
        matches!(&results[0].result, Ok(ActorIntentOutcome::Moved(report)) if report.revision == 1 && report.motion.blocked_axes == [false, true, false])
    );
    assert!(
        matches!(&results[1].result, Ok(ActorIntentOutcome::Transferred(report)) if report.revision == 2 && report.transfer.count == 2)
    );
    let view = actors.view(handle).map_err(show)?;
    assert_eq!(view.position, AIR);
    assert_eq!(view.revision, 2);
    assert_eq!(
        view.inventory.slots()[0].ok_or("missing source")?.count(),
        4
    );
    assert_eq!(
        view.inventory.slots()[1]
            .ok_or("missing destination")?
            .count(),
        2
    );
    assert_eq!(
        credits,
        IntentWorkCredits {
            operations: 0,
            queries: 0
        }
    );
    assert!(pending.is_empty());
    assert_eq!(session.step(), 0);
    assert_eq!(
        session
            .prepare_checkpoint(position)
            .map_err(show)?
            .revision(),
        token.revision()
    );
    Ok(())
}

#[test]
fn revision_order_consumes_individual_stale_and_inventory_failures() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = session(&root)?;
    let mut actors = owner()?;
    let handle = actors.admit(state(AIR)?).map_err(show)?;
    let mut pending = queue(4, 4)?;
    pending.push(handle, 0, TRANSFER).map_err(show)?;
    pending.push(handle, 0, DOWN).map_err(show)?;
    pending
        .push(
            handle,
            1,
            ActorIntent::Transfer {
                source: 0,
                destination: 1,
                count: 0,
            },
        )
        .map_err(show)?;
    pending.push(handle, 1, TRANSFER).map_err(show)?;
    let mut credits = IntentWorkCredits {
        operations: 4,
        queries: 2,
    };
    let results = pending
        .advance(&mut actors, &session, POLICY, &mut credits)
        .map_err(show)?;
    assert!(matches!(
        &results[1].result,
        Err(ActorError::RevisionMismatch {
            expected: 0,
            actual: 1
        })
    ));
    assert!(matches!(
        &results[2].result,
        Err(ActorError::Inventory(InventoryError::ZeroCount))
    ));
    assert!(results[0].result.is_ok() && results[3].result.is_ok());
    assert_eq!(actors.view(handle).map_err(show)?.revision, 2);
    assert_eq!(
        actors.view(handle).map_err(show)?.inventory.slots()[1]
            .ok_or("missing destination")?
            .count(),
        4
    );
    assert!(pending.is_empty());
    assert_eq!(credits.queries, 0);
    Ok(())
}

#[test]
fn whole_work_rejection_preserves_queue_actor_step_and_credits() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = session(&root)?;
    let mut actors = owner()?;
    let handle = actors.admit(state(AIR)?).map_err(show)?;
    let before = actors.view(handle).map_err(show)?.inventory.clone();
    let mut pending = queue(2, 2)?;
    pending.push(handle, 0, DOWN).map_err(show)?;
    pending.push(handle, 0, TRANSFER).map_err(show)?;
    let commands = pending.commands().to_vec();
    for mut credits in [
        IntentWorkCredits {
            operations: 1,
            queries: 2,
        },
        IntentWorkCredits {
            operations: 2,
            queries: 1,
        },
    ] {
        let original = credits;
        assert!(matches!(
            pending.advance(&mut actors, &session, POLICY, &mut credits),
            Err(IntentDispatchError::WorkLimit)
        ));
        assert_eq!(credits, original);
        assert_eq!(pending.commands(), commands);
        assert_eq!(pending.step(), 0);
        assert_eq!(actors.view(handle).map_err(show)?.revision, 0);
        assert_eq!(*actors.view(handle).map_err(show)?.inventory, before);
    }
    Ok(())
}

#[test]
fn batch_and_checked_query_preflights_are_independent_of_queue_capacity() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = session(&root)?;
    let mut actors = owner()?;
    let handle = actors.admit(state(AIR)?).map_err(show)?;
    let mut capped = queue(2, 1)?;
    capped.push(handle, 0, TRANSFER).map_err(show)?;
    capped.push(handle, 0, DOWN).map_err(show)?;
    let mut credits = IntentWorkCredits {
        operations: usize::MAX,
        queries: usize::MAX,
    };
    let original = credits;
    assert!(matches!(
        capped.advance(&mut actors, &session, POLICY, &mut credits),
        Err(IntentDispatchError::TooManyIntents)
    ));
    assert_eq!(capped.len(), 2);
    assert_eq!(credits, original);
    let mut overflow = queue(2, 2)?;
    overflow.push(handle, 0, DOWN).map_err(show)?;
    overflow.push(handle, 0, DOWN).map_err(show)?;
    let huge = ActorMotionPolicy {
        limits: MotionLimits {
            maximum_queries: usize::MAX,
            ..POLICY.limits
        },
        ..POLICY
    };
    assert!(matches!(
        overflow.advance(&mut actors, &session, huge, &mut credits),
        Err(IntentDispatchError::WorkOverflow)
    ));
    assert_eq!(overflow.len(), 2);
    assert_eq!(overflow.step(), 0);
    assert_eq!(credits, original);
    assert_eq!(actors.view(handle).map_err(show)?.revision, 0);
    Ok(())
}

#[test]
fn full_queue_and_cancellation_preserve_already_accepted_actor_state() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = session(&root)?;
    let mut actors = owner()?;
    let handle = actors.admit(state(AIR)?).map_err(show)?;
    let mut pending = queue(1, 1)?;
    pending.push(handle, 0, TRANSFER).map_err(show)?;
    let commands = pending.commands().to_vec();
    assert_eq!(
        pending.push(handle, 9, DOWN),
        Err(QueueError::Full { maximum: 1 })
    );
    assert_eq!(pending.commands(), commands);
    let mut credits = IntentWorkCredits {
        operations: 1,
        queries: 0,
    };
    pending
        .advance(&mut actors, &session, POLICY, &mut credits)
        .map_err(show)?;
    pending.push(handle, 1, DOWN).map_err(show)?;
    assert_eq!(pending.cancel_all(), 1);
    assert_eq!(pending.cancel_all(), 0);
    assert_eq!(actors.view(handle).map_err(show)?.revision, 1);
    assert_eq!(pending.step(), 1);
    let mut empty = queue(0, 0)?;
    assert_eq!(
        empty.push(handle, 0, TRANSFER),
        Err(QueueError::Full { maximum: 0 })
    );
    assert!(
        empty
            .advance(&mut actors, &session, POLICY, &mut credits)
            .map_err(show)?
            .is_empty()
    );
    assert_eq!(empty.step(), 1);
    Ok(())
}

#[test]
fn retired_reused_and_foreign_handles_fail_without_addressing_live_actor() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = session(&root)?;
    let mut actors = owner()?;
    let stale = actors.admit(state(AIR)?).map_err(show)?;
    let returned = actors.retire(stale).map_err(show)?;
    let live = actors.admit(returned).map_err(show)?;
    let mut other = owner()?;
    let foreign = other.admit(state(AIR)?).map_err(show)?;
    let mut pending = queue(3, 3)?;
    pending.push(stale, 0, TRANSFER).map_err(show)?;
    pending.push(foreign, 0, DOWN).map_err(show)?;
    pending.push(live, 0, TRANSFER).map_err(show)?;
    let mut credits = IntentWorkCredits {
        operations: 3,
        queries: 2,
    };
    let results = pending
        .advance(&mut actors, &session, POLICY, &mut credits)
        .map_err(show)?;
    assert!(matches!(&results[0].result, Err(ActorError::InvalidHandle)));
    assert!(matches!(&results[1].result, Err(ActorError::InvalidHandle)));
    assert!(results[2].result.is_ok());
    assert_eq!(actors.view(live).map_err(show)?.revision, 1);
    assert_eq!(other.view(foreign).map_err(show)?.revision, 0);
    assert_eq!(credits.queries, 0);
    Ok(())
}

#[test]
fn unavailable_movement_consumes_intent_but_allows_same_revision_transfer() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut session = session(&root)?;
    session
        .create_empty(ChunkPos { x: 0, z: 0 }, BlockState(0))
        .map_err(show)?;
    let position = BlockPos { x: 15, y: 1, z: 0 };
    let mut actors = owner()?;
    let handle = actors.admit(state(position)?).map_err(show)?;
    let mut pending = queue(2, 2)?;
    pending
        .push(
            handle,
            0,
            ActorIntent::Move(MotionDelta { x: 1, y: 0, z: 0 }),
        )
        .map_err(show)?;
    pending.push(handle, 0, TRANSFER).map_err(show)?;
    let mut credits = IntentWorkCredits {
        operations: 2,
        queries: 2,
    };
    let results = pending
        .advance(&mut actors, &session, POLICY, &mut credits)
        .map_err(show)?;
    assert!(matches!(
        &results[0].result,
        Err(ActorError::Motion(MotionError::World(
            WorldError::Unavailable
        )))
    ));
    assert!(results[1].result.is_ok());
    assert_eq!(actors.view(handle).map_err(show)?.position, position);
    assert_eq!(actors.view(handle).map_err(show)?.revision, 1);
    assert_eq!(session.resident_count(), 1);
    assert_eq!(session.step(), 0);
    assert_eq!(credits.queries, 0);
    Ok(())
}

#[test]
fn query_limit_and_distance_limit_leave_actor_unchanged_without_credit_refund() -> Result<(), String>
{
    let root = FixtureRoot::new()?;
    let mut session = session(&root)?;
    session
        .create_empty(ChunkPos { x: 0, z: 0 }, BlockState(0))
        .map_err(show)?;
    let mut actors = owner()?;
    let handle = actors.admit(state(AIR)?).map_err(show)?;
    let mut pending = queue(2, 2)?;
    pending.push(handle, 0, DOWN).map_err(show)?;
    pending
        .push(
            handle,
            0,
            ActorIntent::Move(MotionDelta {
                x: i32::MIN,
                y: 0,
                z: 0,
            }),
        )
        .map_err(show)?;
    let policy = ActorMotionPolicy {
        limits: MotionLimits {
            maximum_queries: 1,
            ..POLICY.limits
        },
        ..POLICY
    };
    let mut credits = IntentWorkCredits {
        operations: 2,
        queries: 2,
    };
    let results = pending
        .advance(&mut actors, &session, policy, &mut credits)
        .map_err(show)?;
    assert!(matches!(
        &results[0].result,
        Err(ActorError::Motion(MotionError::QueryLimit))
    ));
    assert!(matches!(
        &results[1].result,
        Err(ActorError::Motion(MotionError::DistanceLimit))
    ));
    assert_eq!(actors.view(handle).map_err(show)?.position, AIR);
    assert_eq!(actors.view(handle).map_err(show)?.revision, 0);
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
