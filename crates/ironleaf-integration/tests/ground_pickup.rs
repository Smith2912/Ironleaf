//! Original composed custody simulations, not a native entity/client playtest.
use ironleaf_integration::{
    actors::{ActorLimits, ActorPickupError, ActorState, Actors},
    ground_pickup::{PickupError, PickupIntent, PickupPolicy, prepare_ground_pickup},
};
use ironleaf_model::{BlockPos, ChunkPos};
use ironleaf_sim::{
    ground_items::{GroundChange, GroundItemError, GroundItems},
    inventory::{
        Inventory, InventoryLayout, InventorySession, InventoryTransactionError, ItemId, Stack,
        ToolWear,
    },
};
use ironleaf_storage::actors::ActorRecordLimits;
const RECORD: ActorRecordLimits = ActorRecordLimits {
    maximum_bytes: 1024,
    maximum_actors: 1,
    maximum_slots_per_actor: 41,
    maximum_total_slots: 41,
};
fn show(e: impl core::fmt::Debug) -> String {
    format!("{e:?}")
}
fn policy() -> Result<PickupPolicy, String> {
    PickupPolicy::new(
        ChunkPos { x: 0, z: 0 },
        0,
        8,
        1.5,
        InventoryLayout::player_custody(),
        41,
    )
    .map_err(show)
}
fn fixture(
    partial: bool,
    drop: Stack,
    delay: u64,
) -> Result<(Actors, InventorySession, GroundItems, PickupIntent), String> {
    let mut inventory = Inventory::new(41, 41, 8).map_err(show)?;
    inventory
        .set_slot(0, Some(Stack::new(ItemId(23), 7).map_err(show)?))
        .map_err(show)?;
    if partial {
        for slot in 1..36 {
            inventory
                .set_slot(slot, Some(Stack::new(ItemId(23), 8).map_err(show)?))
                .map_err(show)?;
        }
    }
    let mut actors = Actors::new(ActorLimits {
        maximum_actors: 1,
        maximum_inventory_slots: 41,
        maximum_stack_count: 8,
    })
    .map_err(show)?;
    let actor = actors
        .admit(ActorState {
            position: BlockPos { x: 8, y: 1, z: 8 },
            inventory,
        })
        .map_err(show)?;
    let menu = InventorySession::with_cursor(Some(Stack::new(ItemId(23), 2).map_err(show)?));
    let mut ground = GroundItems::new(8, 64).map_err(show)?;
    let GroundChange::Spawned(item) = ground
        .prepare_spawn(0, BlockPos { x: 9, y: 1, z: 8 }, drop, delay)
        .map_err(show)?
        .commit()
    else {
        return Err("spawn report".into());
    };
    let intent = PickupIntent {
        actor,
        actor_revision: 0,
        menu_revision: 0,
        ground_revision: ground.revision(),
        item_id: item.id,
        expected_stack: item.stack,
    };
    Ok((actors, menu, ground, intent))
}
fn total(
    actors: &Actors,
    menu: &InventorySession,
    ground: &GroundItems,
    intent: PickupIntent,
) -> Result<u64, String> {
    Ok(actors
        .view(intent.actor)
        .map_err(show)?
        .inventory
        .slots()
        .iter()
        .copied()
        .chain([menu.cursor()])
        .flatten()
        .map(|stack| u64::from(stack.count()))
        .sum::<u64>()
        + ground.total_count())
}
#[test]
fn delay_partial_pickup_replay_and_empty_auxiliary_slots_conserve_all_items() -> Result<(), String>
{
    let (mut actors, mut menu, mut ground, intent) =
        fixture(true, Stack::new(ItemId(23), 5).map_err(show)?, 2)?;
    let before = total(&actors, &menu, &ground, intent)?;
    let record = actors
        .prepare_checkpoint(RECORD)
        .map_err(show)?
        .record()
        .clone();
    assert_eq!(
        prepare_ground_pickup(&mut actors, &mut menu, &mut ground, intent, policy()?).err(),
        Some(PickupError::Ground(GroundItemError::PickupDelayed {
            now: 0,
            available_at: 2
        }))
    );
    assert_eq!(
        actors.prepare_checkpoint(RECORD).map_err(show)?.record(),
        &record
    );
    assert_eq!(menu.revision(), 0);
    ground.advance_tick(1).map_err(show)?;
    ground.advance_tick(2).map_err(show)?;
    let candidate = prepare_ground_pickup(&mut actors, &mut menu, &mut ground, intent, policy()?)
        .map_err(show)?;
    assert_eq!(candidate.report().inventory.accepted, 1);
    assert_eq!(
        candidate.report().inventory.cursor.map(|s| s.count()),
        Some(2)
    );
    assert!(
        candidate.preview_inventory().slots()[36..]
            .iter()
            .all(Option::is_none)
    );
    let report = candidate.commit();
    assert_eq!(report.after.ok_or("remainder")?.stack.count(), 4);
    assert_eq!(report.removed.count(), 1);
    assert_eq!(report.inventory.revision, 1);
    assert_eq!(menu.revision(), 1);
    assert_eq!(total(&actors, &menu, &ground, intent)?, before);
    assert_eq!(
        prepare_ground_pickup(&mut actors, &mut menu, &mut ground, intent, policy()?).err(),
        Some(PickupError::StaleGround)
    );
    let current = PickupIntent {
        actor_revision: 1,
        menu_revision: 1,
        ground_revision: ground.revision(),
        expected_stack: report.after.ok_or("remainder")?.stack,
        ..intent
    };
    let saved = ground.try_snapshot().map_err(show)?;
    assert_eq!(
        prepare_ground_pickup(&mut actors, &mut menu, &mut ground, current, policy()?).err(),
        Some(PickupError::Inventory(ActorPickupError::Full))
    );
    assert_eq!(ground.try_snapshot().map_err(show)?, saved);
    assert_eq!(menu.revision(), 1);
    Ok(())
}
#[test]
fn failed_output_discards_all_three_candidates_before_real_collection() -> Result<(), String> {
    let (mut actors, mut menu, mut ground, intent) =
        fixture(false, Stack::new(ItemId(23), 5).map_err(show)?, 0)?;
    let source = ground.try_snapshot().map_err(show)?;
    let record = actors
        .prepare_checkpoint(RECORD)
        .map_err(show)?
        .record()
        .clone();
    let cursor = menu.clone();
    let before = total(&actors, &menu, &ground, intent)?;
    let prepared = prepare_ground_pickup(&mut actors, &mut menu, &mut ground, intent, policy()?)
        .map_err(show)?;
    assert_eq!(prepared.report().inventory.accepted, 5);
    assert_eq!(prepared.report().after, None);
    drop(prepared); // Failed packet encoding/output reservation.
    assert_eq!(
        actors.prepare_checkpoint(RECORD).map_err(show)?.record(),
        &record
    );
    assert_eq!(menu, cursor);
    assert_eq!(ground.try_snapshot().map_err(show)?, source);
    prepare_ground_pickup(&mut actors, &mut menu, &mut ground, intent, policy()?)
        .map_err(show)?
        .commit();
    assert!(ground.items().is_empty());
    assert_eq!(ground.next_id(), 2);
    assert_eq!(total(&actors, &menu, &ground, intent)?, before);
    Ok(())
}

#[test]
fn compatible_partial_stack_is_filled_before_an_earlier_empty_storage_slot() -> Result<(), String> {
    use ironleaf_sim::inventory::InventoryAction;
    let (mut actors, mut menu, mut ground, intent) =
        fixture(false, Stack::new(ItemId(23), 5).map_err(show)?, 0)?;
    actors
        .prepare_inventory(
            intent.actor,
            0,
            &mut menu,
            InventoryAction::SwapHotbar { slot: 0, hotbar: 1 },
            InventoryLayout::player_custody(),
            0,
            41,
        )
        .map_err(show)?
        .commit();
    let intent = PickupIntent {
        actor_revision: 1,
        menu_revision: 1,
        ..intent
    };
    let prepared = prepare_ground_pickup(&mut actors, &mut menu, &mut ground, intent, policy()?)
        .map_err(show)?;
    assert_eq!(
        prepared.preview_inventory().slots()[0].map(|stack| stack.count()),
        Some(4)
    );
    assert_eq!(
        prepared.preview_inventory().slots()[1].map(|stack| stack.count()),
        Some(8)
    );
    assert!(
        prepared.preview_inventory().slots()[2..]
            .iter()
            .all(Option::is_none)
    );
    assert_eq!(
        prepared
            .report()
            .inventory
            .cursor
            .map(|stack| stack.count()),
        Some(2)
    );
    prepared.commit();
    assert_eq!(menu.revision(), 2);
    assert!(ground.items().is_empty());
    assert_eq!(total(&actors, &menu, &ground, intent)?, 14);
    Ok(())
}
#[test]
fn stale_menu_source_and_spatial_refusals_publish_no_inventory_or_drop_changes()
-> Result<(), String> {
    let (mut actors, mut menu, mut ground, intent) =
        fixture(false, Stack::new(ItemId(23), 5).map_err(show)?, 0)?;
    let source = ground.try_snapshot().map_err(show)?;
    let record = actors
        .prepare_checkpoint(RECORD)
        .map_err(show)?
        .record()
        .clone();
    let stale = PickupIntent {
        menu_revision: 1,
        ..intent
    };
    assert_eq!(
        prepare_ground_pickup(&mut actors, &mut menu, &mut ground, stale, policy()?).err(),
        Some(PickupError::Inventory(ActorPickupError::Transaction(
            InventoryTransactionError::StaleRevision {
                expected: 1,
                actual: 0
            }
        )))
    );
    let wrong = PickupIntent {
        expected_stack: Stack::new(ItemId(23), 4).map_err(show)?,
        ..intent
    };
    assert_eq!(
        prepare_ground_pickup(&mut actors, &mut menu, &mut ground, wrong, policy()?).err(),
        Some(PickupError::StackChanged)
    );
    for (position, error) in [
        (BlockPos { x: 15, y: 1, z: 8 }, PickupError::Reach),
        (BlockPos { x: 16, y: 1, z: 8 }, PickupError::Boundary),
    ] {
        let mut saved = source.clone();
        saved.entries[0].position = position;
        let mut moved = GroundItems::from_snapshot(&saved, 8, 64).map_err(show)?;
        assert_eq!(
            prepare_ground_pickup(&mut actors, &mut menu, &mut moved, intent, policy()?).err(),
            Some(error)
        );
        assert_eq!(moved.try_snapshot().map_err(show)?, saved);
    }
    assert_eq!(
        actors.prepare_checkpoint(RECORD).map_err(show)?.record(),
        &record
    );
    assert_eq!(menu.revision(), 0);
    assert_eq!(ground.try_snapshot().map_err(show)?, source);
    Ok(())
}
#[test]
fn tool_pickup_preserves_wear_and_revision_overflows_preserve_all_custody() -> Result<(), String> {
    let tool = Stack::tool(ItemId(24), ToolWear::new(7, 10).map_err(show)?);
    let (mut actors, mut menu, mut ground, intent) = fixture(false, tool, 0)?;
    let before = total(&actors, &menu, &ground, intent)?;
    let report = prepare_ground_pickup(&mut actors, &mut menu, &mut ground, intent, policy()?)
        .map_err(show)?
        .commit();
    assert_eq!(report.removed, tool);
    assert_eq!(
        actors.view(intent.actor).map_err(show)?.inventory.slots()[1],
        Some(tool)
    );
    assert_eq!(total(&actors, &menu, &ground, intent)?, before);
    let (mut actors, _, mut ground, intent) = fixture(false, tool, 0)?;
    let mut menu = InventorySession::at_revision(u64::MAX);
    let overflow = PickupIntent {
        menu_revision: u64::MAX,
        ..intent
    };
    let before = ground.try_snapshot().map_err(show)?;
    assert_eq!(
        prepare_ground_pickup(&mut actors, &mut menu, &mut ground, overflow, policy()?).err(),
        Some(PickupError::Inventory(ActorPickupError::Transaction(
            InventoryTransactionError::RevisionOverflow
        )))
    );
    assert_eq!(menu.revision(), u64::MAX);
    assert_eq!(ground.try_snapshot().map_err(show)?, before);
    let mut saved = before;
    saved.revision = u64::MAX;
    let mut ground = GroundItems::from_snapshot(&saved, 8, 64).map_err(show)?;
    let mut menu = InventorySession::new();
    let overflow = PickupIntent {
        ground_revision: u64::MAX,
        ..intent
    };
    assert_eq!(
        prepare_ground_pickup(&mut actors, &mut menu, &mut ground, overflow, policy()?).err(),
        Some(PickupError::Ground(GroundItemError::RevisionOverflow))
    );
    assert_eq!(actors.view(intent.actor).map_err(show)?.revision, 0);
    assert_eq!(menu.revision(), 0);
    assert_eq!(ground.try_snapshot().map_err(show)?, saved);
    Ok(())
}
