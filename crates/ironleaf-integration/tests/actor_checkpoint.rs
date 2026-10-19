//! Independent original owner persistence fixtures; source only, never executed.
use ironleaf_integration::actors::{
    ActorCheckpointError, ActorError, ActorLimits, ActorState, Actors,
};
use ironleaf_model::BlockPos;
use ironleaf_sim::inventory::{Inventory, InventoryError, ItemId, Stack};
use ironleaf_storage::{
    actors::{ActorRecord, ActorRecordError, ActorRecordLimits, StoredActor, StoredStack},
    host::StoredActors,
};

const POSITION: BlockPos = BlockPos {
    x: -1,
    y: i32::MIN,
    z: i32::MAX,
};
const OWNER: ActorLimits = ActorLimits {
    maximum_actors: 2,
    maximum_inventory_slots: 2,
    maximum_stack_count: 10,
};
const RECORD: ActorRecordLimits = ActorRecordLimits {
    maximum_bytes: 1024,
    maximum_actors: 2,
    maximum_slots_per_actor: 2,
    maximum_total_slots: 4,
};
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn state() -> Result<ActorState, String> {
    let mut inventory = Inventory::new(2, 2, 10).map_err(show)?;
    inventory
        .set_slot(0, Some(Stack::new(ItemId(u32::MAX), 6).map_err(show)?))
        .map_err(show)?;
    Ok(ActorState {
        position: POSITION,
        inventory,
    })
}
fn stored(revision: u64, generation: u64) -> StoredActors {
    StoredActors {
        generation,
        record: ActorRecord {
            entries: vec![StoredActor {
                slot: 0,
                revision,
                position: POSITION,
                maximum_stack_count: 10,
                inventory: vec![
                    Some(StoredStack {
                        item: u32::MAX,
                        count: 6,
                        wear: None,
                    }),
                    None,
                ],
            }],
        },
    }
}

#[test]
fn borrowed_restore_preserves_data_but_issues_fresh_handles_and_clean_metadata()
-> Result<(), String> {
    let mut prior = Actors::new(OWNER).map_err(show)?;
    let old = prior.admit(state()?).map_err(show)?;
    let old_token = prior.prepare_checkpoint(RECORD).map_err(show)?;
    let source = stored(7, 3);
    let unchanged = source.clone();
    let restored = Actors::from_stored(&source, OWNER, RECORD).map_err(show)?;
    assert_eq!(source, unchanged);
    assert!(!restored.is_dirty());
    assert_eq!(restored.change_revision(), 0);
    assert_eq!(restored.persisted_generation(), Some(3));
    assert_eq!(restored.len(), 1);
    let fresh = restored
        .handle_at_slot(0)
        .ok_or("missing restored handle")?;
    assert_eq!(fresh.slot(), old.slot());
    assert_eq!(fresh.generation(), 1);
    assert_ne!(fresh, old);
    assert!(restored.handle_at_slot(1).is_none());
    assert!(restored.handle_at_slot(usize::MAX).is_none());
    assert!(matches!(restored.view(old), Err(ActorError::InvalidHandle)));
    assert_eq!(
        restored.validate_checkpoint(&old_token, RECORD),
        Err(ActorCheckpointError::StaleCheckpoint)
    );
    let view = restored.view(fresh).map_err(show)?;
    assert_eq!(view.position, POSITION);
    assert_eq!(view.revision, 7);
    assert_eq!(
        view.inventory.slots()[0]
            .ok_or("missing opaque stack")?
            .item(),
        ItemId(u32::MAX)
    );
    assert_eq!(view.inventory.slots()[0].ok_or("missing count")?.count(), 6);
    let prepared = restored.prepare_checkpoint(RECORD).map_err(show)?;
    assert_eq!(prepared.record(), &source.record);
    assert_eq!(prepared.expected_generation(), Some(3));
    Ok(())
}

#[test]
fn stale_global_tokens_and_failed_operations_preserve_exact_owner_metadata() -> Result<(), String> {
    let mut actors = Actors::new(OWNER).map_err(show)?;
    assert!(actors.is_dirty());
    assert_eq!(actors.change_revision(), 0);
    let empty = actors.prepare_checkpoint(RECORD).map_err(show)?;
    let handle = actors.admit(state()?).map_err(show)?;
    assert_eq!(actors.change_revision(), 1);
    assert_eq!(
        actors.validate_checkpoint(&empty, RECORD),
        Err(ActorCheckpointError::StaleCheckpoint)
    );
    let before = actors.prepare_checkpoint(RECORD).map_err(show)?;
    assert_eq!(
        actors.transfer_actor(handle, 0, 0, 1, 0),
        Err(ActorError::Inventory(InventoryError::ZeroCount))
    );
    assert_eq!(actors.change_revision(), 1);
    actors.validate_checkpoint(&before, RECORD).map_err(show)?;
    actors.transfer_actor(handle, 0, 0, 1, 2).map_err(show)?;
    assert_eq!(actors.change_revision(), 2);
    assert_eq!(actors.view(handle).map_err(show)?.revision, 1);
    assert_eq!(
        actors.validate_checkpoint(&before, RECORD),
        Err(ActorCheckpointError::StaleCheckpoint)
    );
    let current = actors.prepare_checkpoint(RECORD).map_err(show)?;
    let returned = actors.retire(handle).map_err(show)?;
    assert_eq!(actors.change_revision(), 3);
    assert_eq!(actors.len(), 0);
    assert_eq!(
        returned.inventory.slots()[1]
            .ok_or("lost retired stack")?
            .count(),
        2
    );
    assert_eq!(
        actors.validate_checkpoint(&current, RECORD),
        Err(ActorCheckpointError::StaleCheckpoint)
    );
    assert!(matches!(
        actors.retire(handle),
        Err(ActorError::InvalidHandle)
    ));
    assert_eq!(actors.change_revision(), 3);
    Ok(())
}

#[test]
fn visible_generation_is_not_a_durability_ack_and_old_tokens_cannot_be_reused() -> Result<(), String>
{
    let mut actors = Actors::new(OWNER).map_err(show)?;
    let handle = actors.admit(state()?).map_err(show)?;
    let first = actors.prepare_checkpoint(RECORD).map_err(show)?;
    assert_eq!(
        actors.accept_checkpoint(&first, 2, true, RECORD),
        Err(ActorCheckpointError::GenerationMismatch {
            expected: 1,
            actual: 2
        })
    );
    assert!(actors.is_dirty());
    assert_eq!(actors.persisted_generation(), None);
    assert_eq!(actors.change_revision(), 1);
    actors
        .accept_checkpoint(&first, 1, false, RECORD)
        .map_err(show)?;
    assert!(actors.is_dirty());
    assert_eq!(actors.persisted_generation(), Some(1));
    assert_eq!(actors.change_revision(), 1);
    assert_eq!(
        actors.accept_checkpoint(&first, 1, true, RECORD),
        Err(ActorCheckpointError::StaleCheckpoint)
    );
    let second = actors.prepare_checkpoint(RECORD).map_err(show)?;
    assert_eq!(second.expected_generation(), Some(1));
    actors
        .accept_checkpoint(&second, 2, true, RECORD)
        .map_err(show)?;
    assert!(!actors.is_dirty());
    assert_eq!(actors.persisted_generation(), Some(2));
    actors.transfer_actor(handle, 0, 0, 1, 1).map_err(show)?;
    assert!(actors.is_dirty());
    assert_eq!(actors.change_revision(), 2);
    assert_eq!(actors.persisted_generation(), Some(2));
    Ok(())
}

#[test]
fn restore_policy_and_shape_failures_preserve_borrowed_input() -> Result<(), String> {
    let source = stored(0, 1);
    let unchanged = source.clone();
    assert!(matches!(
        Actors::from_stored(
            &source,
            ActorLimits {
                maximum_actors: 0,
                ..OWNER
            },
            RECORD
        ),
        Err(ActorCheckpointError::Actor(ActorError::Capacity))
    ));
    assert!(matches!(
        Actors::from_stored(
            &source,
            ActorLimits {
                maximum_inventory_slots: 1,
                ..OWNER
            },
            RECORD
        ),
        Err(ActorCheckpointError::Actor(ActorError::InventoryCapacity))
    ));
    assert!(matches!(
        Actors::from_stored(
            &source,
            ActorLimits {
                maximum_stack_count: 9,
                ..OWNER
            },
            RECORD
        ),
        Err(ActorCheckpointError::Actor(ActorError::CountCapacity))
    ));
    assert!(matches!(
        Actors::from_stored(
            &source,
            OWNER,
            ActorRecordLimits {
                maximum_total_slots: 1,
                ..RECORD
            }
        ),
        Err(ActorCheckpointError::Record(
            ActorRecordError::TotalSlotLimit
        ))
    ));
    assert_eq!(source, unchanged);
    let invalid = stored(0, 0);
    assert!(matches!(
        Actors::from_stored(&invalid, OWNER, RECORD),
        Err(ActorCheckpointError::InvalidGeneration)
    ));
    assert_eq!(invalid.generation, 0);
    let mut invalid_count = stored(0, 1);
    invalid_count.record.entries[0].inventory[0] = Some(StoredStack {
        item: 7,
        count: 0,
        wear: None,
    });
    let before = invalid_count.clone();
    assert!(matches!(
        Actors::from_stored(&invalid_count, OWNER, RECORD),
        Err(ActorCheckpointError::Record(ActorRecordError::InvalidCount))
    ));
    assert_eq!(invalid_count, before);
    Ok(())
}

#[test]
fn exhausted_actor_and_disk_generations_do_not_wrap_or_change_inventory() -> Result<(), String> {
    let source = stored(u64::MAX, 9);
    let mut actors = Actors::from_stored(&source, OWNER, RECORD).map_err(show)?;
    let handle = actors.handle_at_slot(0).ok_or("missing exhausted actor")?;
    let prepared = actors.prepare_checkpoint(RECORD).map_err(show)?;
    assert_eq!(
        actors.transfer_actor(handle, u64::MAX, 0, 1, 1),
        Err(ActorError::RevisionOverflow)
    );
    assert_eq!(actors.view(handle).map_err(show)?.revision, u64::MAX);
    assert_eq!(actors.change_revision(), 0);
    assert!(!actors.is_dirty());
    assert_eq!(
        actors.prepare_checkpoint(RECORD).map_err(show)?.record(),
        &source.record
    );
    actors
        .validate_checkpoint(&prepared, RECORD)
        .map_err(show)?;
    let source = stored(0, u64::MAX);
    let exhausted = Actors::from_stored(&source, OWNER, RECORD).map_err(show)?;
    assert!(matches!(
        exhausted.prepare_checkpoint(RECORD),
        Err(ActorCheckpointError::GenerationOverflow)
    ));
    assert_eq!(exhausted.persisted_generation(), Some(u64::MAX));
    assert!(!exhausted.is_dirty());
    Ok(())
}

#[test]
fn checkpoint_exact_record_budgets_reject_before_owner_state_changes() -> Result<(), String> {
    let mut actors = Actors::new(OWNER).map_err(show)?;
    let handle = actors.admit(state()?).map_err(show)?;
    // 9 header + 32 actor + 9 occupied slot + 1 empty slot = 51 bytes.
    let exact = ActorRecordLimits {
        maximum_bytes: 51,
        maximum_actors: 1,
        maximum_slots_per_actor: 2,
        maximum_total_slots: 2,
    };
    let prepared = actors.prepare_checkpoint(exact).map_err(show)?;
    actors.validate_checkpoint(&prepared, exact).map_err(show)?;
    assert!(matches!(
        actors.prepare_checkpoint(ActorRecordLimits {
            maximum_bytes: 50,
            ..exact
        }),
        Err(ActorCheckpointError::Record(ActorRecordError::ByteLimit))
    ));
    assert_eq!(
        actors.validate_checkpoint(
            &prepared,
            ActorRecordLimits {
                maximum_slots_per_actor: 1,
                ..exact
            }
        ),
        Err(ActorCheckpointError::Record(ActorRecordError::SlotLimit))
    );
    assert_eq!(
        actors.accept_checkpoint(
            &prepared,
            1,
            true,
            ActorRecordLimits {
                maximum_actors: 0,
                ..exact
            }
        ),
        Err(ActorCheckpointError::Record(ActorRecordError::ActorLimit))
    );
    assert_eq!(actors.persisted_generation(), None);
    assert!(actors.is_dirty());
    assert_eq!(actors.change_revision(), 1);
    assert_eq!(actors.view(handle).map_err(show)?.revision, 0);
    Ok(())
}
