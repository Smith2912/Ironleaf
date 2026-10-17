//! Independent authoritative actor fixture source, compiled but never executed.
use ironleaf_integration::{
    actors::{ActorError, ActorLimits, ActorState, Actors},
    generation::generate_session_chunk,
    session::{SessionLimits, WorldSession},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos, WorldError};
use ironleaf_sim::{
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

const LIMITS: ActorLimits = ActorLimits {
    maximum_actors: 1,
    maximum_inventory_slots: 2,
    maximum_stack_count: 16,
};
const AIR: BlockPos = BlockPos { x: 0, y: 1, z: 0 };
const MOTION: MotionLimits = MotionLimits {
    maximum_distance_cells: 2,
    maximum_queries: 3,
};
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn state() -> Result<ActorState, String> {
    let mut inventory = Inventory::new(2, 2, 16).map_err(show)?;
    inventory
        .set_slot(0, Some(Stack::new(ItemId(7), 5).map_err(show)?))
        .map_err(show)?;
    Ok(ActorState {
        position: AIR,
        inventory,
    })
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
                "ironleaf-actors-m19-{}-{stamp}-{attempt}",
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
fn rejected_admission_returns_complete_inventory_and_does_not_consume_a_slot() -> Result<(), String>
{
    let mut actors = Actors::new(ActorLimits {
        maximum_inventory_slots: 1,
        ..LIMITS
    })
    .map_err(show)?;
    let incoming = state()?;
    let before = incoming.inventory.clone();
    let rejected = match actors.admit(incoming) {
        Err(error) => error,
        Ok(_) => return Err("oversized inventory admitted".into()),
    };
    assert!(matches!(rejected.error, ActorError::InventoryCapacity));
    assert_eq!(rejected.actor.inventory, before);
    assert_eq!(rejected.actor.position, AIR);
    assert!(actors.is_empty());
    let mut actors = Actors::new(ActorLimits {
        maximum_stack_count: 8,
        ..LIMITS
    })
    .map_err(show)?;
    let rejected = match actors.admit(rejected.actor) {
        Err(error) => error,
        Ok(_) => return Err("broader inventory count policy admitted".into()),
    };
    assert!(matches!(rejected.error, ActorError::CountCapacity));
    assert_eq!(rejected.actor.inventory, before);
    assert_eq!(actors.len(), 0);
    Ok(())
}

#[test]
fn capacity_zero_and_full_return_incoming_owned_state() -> Result<(), String> {
    let mut zero = Actors::new(ActorLimits {
        maximum_actors: 0,
        ..LIMITS
    })
    .map_err(show)?;
    let rejected = match zero.admit(state()?) {
        Err(error) => error,
        Ok(_) => return Err("zero capacity admitted".into()),
    };
    assert!(matches!(rejected.error, ActorError::Capacity));
    assert_eq!(
        rejected.actor.inventory.slots()[0]
            .ok_or("lost stack")?
            .count(),
        5
    );
    let mut actors = Actors::new(LIMITS).map_err(show)?;
    let first = actors.admit(rejected.actor).map_err(show)?;
    let rejected = match actors.admit(state()?) {
        Err(error) => error,
        Ok(_) => return Err("full actor owner admitted".into()),
    };
    assert!(matches!(rejected.error, ActorError::Capacity));
    assert_eq!(actors.view(first).map_err(show)?.revision, 0);
    assert_eq!(actors.len(), 1);
    assert_eq!(
        rejected.actor.inventory.slots()[0]
            .ok_or("lost incoming stack")?
            .count(),
        5
    );
    Ok(())
}

#[test]
fn retirement_reuse_and_foreign_handles_cannot_address_another_actor() -> Result<(), String> {
    let mut actors = Actors::new(LIMITS).map_err(show)?;
    let first = actors.admit(state()?).map_err(show)?;
    let mut foreign = Actors::new(LIMITS).map_err(show)?;
    let other = foreign.admit(state()?).map_err(show)?;
    assert_ne!(first, other);
    assert!(matches!(actors.view(other), Err(ActorError::InvalidHandle)));
    assert!(matches!(
        actors.retire(other),
        Err(ActorError::InvalidHandle)
    ));
    assert_eq!(actors.len(), 1);
    actors.transfer_actor(first, 0, 0, 1, 2).map_err(show)?;
    let returned = actors.retire(first).map_err(show)?;
    assert_eq!(
        returned.inventory.slots()[1]
            .ok_or("lost transferred stack")?
            .count(),
        2
    );
    let second = actors.admit(returned).map_err(show)?;
    assert_eq!(first.slot(), second.slot());
    assert_eq!(first.generation() + 1, second.generation());
    assert_ne!(first, second);
    assert!(matches!(actors.view(first), Err(ActorError::InvalidHandle)));
    assert!(matches!(
        actors.transfer_actor(first, 0, 0, 1, 1),
        Err(ActorError::InvalidHandle)
    ));
    assert_eq!(actors.view(second).map_err(show)?.revision, 0);
    assert_eq!(
        actors.view(second).map_err(show)?.inventory.slots()[1]
            .ok_or("lost reused inventory")?
            .count(),
        2
    );
    Ok(())
}

#[test]
fn revisioned_inventory_transfer_conserves_counts_and_failures_preserve_authoritative_state()
-> Result<(), String> {
    let mut actors = Actors::new(LIMITS).map_err(show)?;
    let handle = actors.admit(state()?).map_err(show)?;
    let moved = actors.transfer_actor(handle, 0, 0, 1, 2).map_err(show)?;
    assert_eq!(moved.revision, 1);
    assert_eq!(moved.transfer.count, 2);
    let before = actors.view(handle).map_err(show)?.inventory.clone();
    assert!(matches!(
        actors.transfer_actor(handle, 0, 99, 99, 0),
        Err(ActorError::RevisionMismatch {
            expected: 0,
            actual: 1
        })
    ));
    assert!(matches!(
        actors.transfer_actor(handle, 1, 0, 1, 4),
        Err(ActorError::Inventory(InventoryError::InsufficientCount))
    ));
    assert!(matches!(
        actors.transfer_actor(handle, 1, 0, 1, 0),
        Err(ActorError::Inventory(InventoryError::ZeroCount))
    ));
    let view = actors.view(handle).map_err(show)?;
    assert_eq!(view.inventory, &before);
    assert_eq!(view.revision, 1);
    assert_eq!(view.position, AIR);
    assert_eq!(
        view.inventory
            .slots()
            .iter()
            .flatten()
            .map(|stack| stack.count())
            .sum::<u32>(),
        5
    );
    Ok(())
}

#[test]
fn unloaded_motion_and_stale_revision_preserve_position_inventory_and_revision()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = session(&root)?;
    let mut actors = Actors::new(LIMITS).map_err(show)?;
    let handle = actors.admit(state()?).map_err(show)?;
    let before = actors.view(handle).map_err(show)?.inventory.clone();
    assert!(matches!(
        actors.move_actor(
            &session,
            handle,
            0,
            MotionDelta { x: 1, y: 0, z: 0 },
            MOTION,
            |_| false
        ),
        Err(ActorError::Motion(MotionError::World(
            WorldError::Unavailable
        )))
    ));
    assert!(matches!(
        actors.move_actor(
            &session,
            handle,
            1,
            MotionDelta { x: 1, y: 0, z: 0 },
            MOTION,
            |_| false
        ),
        Err(ActorError::RevisionMismatch {
            expected: 1,
            actual: 0
        })
    ));
    let view = actors.view(handle).map_err(show)?;
    assert_eq!(view.position, AIR);
    assert_eq!(view.revision, 0);
    assert_eq!(view.inventory, &before);
    assert_eq!(session.step(), 0);
    Ok(())
}

#[test]
fn generated_resident_collision_and_inventory_share_actor_revision_without_world_edits()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut session = session(&root)?;
    generate_session_chunk(
        &mut session,
        GenerationSpec {
            position: ChunkPos { x: 0, z: 0 },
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
    let checkpoint = session
        .prepare_checkpoint(ChunkPos { x: 0, z: 0 })
        .map_err(show)?;
    let mut actors = Actors::new(LIMITS).map_err(show)?;
    let handle = actors.admit(state()?).map_err(show)?;
    let blocked = actors
        .move_actor(
            &session,
            handle,
            0,
            MotionDelta { x: 0, y: -1, z: 0 },
            MOTION,
            |state| state == BlockState(1),
        )
        .map_err(show)?;
    assert_eq!(blocked.revision, 1);
    assert_eq!(blocked.motion.position, AIR);
    assert_eq!(blocked.motion.blocked_axes, [false, true, false]);
    let before = actors.view(handle).map_err(show)?.inventory.clone();
    assert!(matches!(
        actors.move_actor(
            &session,
            handle,
            1,
            MotionDelta { x: -1, y: 0, z: 0 },
            MOTION,
            |state| state == BlockState(1)
        ),
        Err(ActorError::Motion(MotionError::World(
            WorldError::Unavailable
        )))
    ));
    assert_eq!(actors.view(handle).map_err(show)?.revision, 1);
    assert_eq!(actors.view(handle).map_err(show)?.inventory, &before);
    actors.transfer_actor(handle, 1, 0, 1, 1).map_err(show)?;
    let moved = actors
        .move_actor(
            &session,
            handle,
            2,
            MotionDelta { x: 1, y: 0, z: 0 },
            MOTION,
            |state| state == BlockState(1),
        )
        .map_err(show)?;
    assert_eq!(moved.revision, 3);
    assert_eq!(moved.motion.position, BlockPos { x: 1, ..AIR });
    assert_eq!(session.step(), 0);
    assert_eq!(
        session
            .prepare_checkpoint(ChunkPos { x: 0, z: 0 })
            .map_err(show)?,
        checkpoint
    );
    assert!(
        session
            .resident(ChunkPos { x: 0, z: 0 })
            .ok_or("lost terrain")?
            .is_dirty()
    );
    Ok(())
}
