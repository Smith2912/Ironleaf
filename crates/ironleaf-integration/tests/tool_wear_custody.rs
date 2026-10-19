//! Original trusted-owner wear transactions and byte-record recovery; no game I/O.
use ironleaf_integration::actors::{
    ActorError, ActorHandle, ActorLimits, ActorState, ActorToolWearError, Actors,
};
use ironleaf_model::BlockPos;
use ironleaf_sim::inventory::{Inventory, ItemId, Stack, ToolWear};
use ironleaf_storage::{
    actors::{ActorRecordLimits, decode_actor_record, encode_actor_record},
    host::StoredActors,
};
const LIMITS: ActorRecordLimits = ActorRecordLimits {
    maximum_bytes: 512,
    maximum_actors: 1,
    maximum_slots_per_actor: 2,
    maximum_total_slots: 2,
};
const OWNER: ActorLimits = ActorLimits {
    maximum_actors: 1,
    maximum_inventory_slots: 2,
    maximum_stack_count: 8,
};
fn show(e: impl core::fmt::Debug) -> String {
    format!("{e:?}")
}
fn owner() -> Result<(Actors, ActorHandle, Stack), String> {
    let tool = Stack::tool(ItemId(24), ToolWear::new(7, 10).map_err(show)?);
    let mut inventory = Inventory::new(2, 2, 8).map_err(show)?;
    inventory.set_slot(0, Some(tool)).map_err(show)?;
    let mut actors = Actors::new(OWNER).map_err(show)?;
    let handle = actors
        .admit(ActorState {
            position: BlockPos { x: 0, y: 1, z: 0 },
            inventory,
        })
        .map_err(show)?;
    Ok((actors, handle, tool))
}
#[test]
fn rejected_output_then_committed_wear_roundtrips_without_refill_and_final_use_removes_once()
-> Result<(), String> {
    let (mut actors, handle, tool) = owner()?;
    let before = actors
        .prepare_checkpoint(LIMITS)
        .map_err(show)?
        .record()
        .clone();
    let changes = actors.change_revision();
    let pending = actors
        .prepare_tool_wear(handle, 0, 0, tool, 1, 2)
        .map_err(show)?;
    assert_eq!(
        pending.preview_inventory().slots()[0]
            .ok_or("preview")?
            .wear()
            .ok_or("wear")?
            .damage(),
        8
    );
    drop(pending); // Failed output: no state or revision publication.
    assert_eq!(
        actors.prepare_checkpoint(LIMITS).map_err(show)?.record(),
        &before
    );
    assert_eq!(actors.change_revision(), changes);
    let report = actors
        .prepare_tool_wear(handle, 0, 0, tool, 1, 2)
        .map_err(show)?
        .commit();
    assert_eq!(report.spent, 1);
    assert_eq!(report.revision, 1);
    let record = actors
        .prepare_checkpoint(LIMITS)
        .map_err(show)?
        .record()
        .clone();
    let bytes = encode_actor_record(&record, LIMITS).map_err(show)?;
    assert_eq!(bytes[4], 2);
    let saved = StoredActors {
        generation: 1,
        record: decode_actor_record(&bytes, LIMITS).map_err(show)?,
    };
    let mut restored = Actors::from_stored(&saved, OWNER, LIMITS).map_err(show)?;
    let fresh = restored.handle_at_slot(0).ok_or("fresh")?;
    let carried = restored.view(fresh).map_err(show)?.inventory.slots()[0].ok_or("carried")?;
    assert_eq!(carried.wear().ok_or("restored wear")?.damage(), 8);
    assert_eq!(
        restored
            .prepare_tool_wear(handle, 1, 0, carried, 1, 2)
            .err(),
        Some(ActorToolWearError::Actor(ActorError::InvalidHandle))
    );
    let removed = restored
        .prepare_tool_wear(fresh, 1, 0, carried, u32::MAX, 2)
        .map_err(show)?
        .commit();
    assert_eq!(removed.spent, 2);
    assert_eq!(removed.after, None);
    assert_eq!(
        restored.view(fresh).map_err(show)?.inventory.slots()[0],
        None
    );
    assert_eq!(
        restored.prepare_tool_wear(fresh, 2, 0, carried, 1, 2).err(),
        Some(ActorToolWearError::StackChanged)
    );
    assert_eq!(
        restored.prepare_tool_wear(fresh, 1, 0, carried, 1, 2).err(),
        Some(ActorToolWearError::Actor(ActorError::RevisionMismatch {
            expected: 1,
            actual: 2
        }))
    );
    Ok(())
}
#[test]
fn stale_stack_slot_zero_cost_and_capacity_errors_leave_owner_unchanged() -> Result<(), String> {
    let (mut actors, handle, tool) = owner()?;
    let before = actors
        .prepare_checkpoint(LIMITS)
        .map_err(show)?
        .record()
        .clone();
    let other = Stack::tool(ItemId(24), ToolWear::new(6, 10).map_err(show)?);
    for (slot, expected, cost, bound, error) in [
        (0, other, 1, 2, ActorToolWearError::StackChanged),
        (1, tool, 1, 2, ActorToolWearError::StackChanged),
        (0, tool, 0, 2, ActorToolWearError::ZeroDamage),
        (0, tool, 1, 1, ActorToolWearError::StagedSlotLimit),
        (0, tool, 1, 4097, ActorToolWearError::InvalidStagingLimit),
    ] {
        assert_eq!(
            actors
                .prepare_tool_wear(handle, 0, slot, expected, cost, bound)
                .err(),
            Some(error)
        );
        assert_eq!(
            actors.prepare_checkpoint(LIMITS).map_err(show)?.record(),
            &before
        );
    }
    Ok(())
}

#[test]
fn checkpoint_budget_counts_tool_and_every_plain_presence_before_staging() -> Result<(), String> {
    use ironleaf_integration::actors::ActorCheckpointError;
    use ironleaf_storage::actors::ActorRecordError;
    let (actors, handle, _) = owner()?;
    // Header9 + actor32 + occupied tool18 + empty1 =60.
    let exact = ActorRecordLimits {
        maximum_bytes: 60,
        ..LIMITS
    };
    let before = actors.prepare_checkpoint(exact).map_err(show)?;
    assert_eq!(
        encode_actor_record(before.record(), exact)
            .map_err(show)?
            .len(),
        60
    );
    assert!(matches!(
        actors.prepare_checkpoint(ActorRecordLimits {
            maximum_bytes: 59,
            ..exact
        }),
        Err(ActorCheckpointError::Record(ActorRecordError::ByteLimit))
    ));
    let mut inventory = Inventory::new(2, 2, 8).map_err(show)?;
    inventory
        .set_slot(0, Some(Stack::new(ItemId(23), 8).map_err(show)?))
        .map_err(show)?;
    inventory
        .set_slot(1, actors.view(handle).map_err(show)?.inventory.slots()[0])
        .map_err(show)?;
    let mut mixed = Actors::new(OWNER).map_err(show)?;
    mixed
        .admit(ActorState {
            position: BlockPos { x: 0, y: 1, z: 0 },
            inventory,
        })
        .map_err(show)?;
    // Both stacks carry v2 presence, even the plain stack before the tool.
    let exact = ActorRecordLimits {
        maximum_bytes: 69,
        ..LIMITS
    };
    let prepared = mixed.prepare_checkpoint(exact).map_err(show)?;
    assert_eq!(
        encode_actor_record(prepared.record(), exact)
            .map_err(show)?
            .len(),
        69
    );
    assert!(matches!(
        mixed.prepare_checkpoint(ActorRecordLimits {
            maximum_bytes: 68,
            ..exact
        }),
        Err(ActorCheckpointError::Record(ActorRecordError::ByteLimit))
    ));
    Ok(())
}
