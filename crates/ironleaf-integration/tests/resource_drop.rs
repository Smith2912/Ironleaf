//! Original bounded paired-custody fixtures, not a client or reference run.
use ironleaf_integration::{
    actors::ActorState,
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::{
        FractionalError, FractionalSessionParts, FractionalSurvival, ResourceModeConfig,
    },
    mining_harvest::HarvestPolicy,
    mining_progress::MiningTiming,
    mining_resources::{MiningResourceError, MiningResourceProfile, MiningResources, ResourceView},
    resource_custody::ResourceSessionSnapshot,
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    ground_items::{GroundItemError, GroundItems, GroundItemsSnapshot},
    inventory::{
        ClickButton, Inventory, InventoryAction, InventorySession, InventorySource,
        InventoryTransactionError, ItemId, Stack, ToolWear,
    },
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

type TestResult = Result<(), String>;
fn show(e: impl core::fmt::Debug) -> String {
    format!("{e:?}")
}
fn material(count: u32) -> Result<Stack, String> {
    Stack::new(ItemId(23), count).map_err(show)
}
const CONTEXT: FlatContext = FlatContext {
    dimension_id: 0,
    biome_id: 0,
    minimum_y: -4,
    maximum_y: 8,
};
#[derive(Clone, Copy)]
struct Fixture {
    capacity: u32,
    items: usize,
    units: u64,
    staging: usize,
    tick: u64,
    ground_revision: u64,
    next_id: u64,
    ledger_revision: u64,
    menu_revision: u64,
    chunk: ChunkPos,
}
impl Default for Fixture {
    fn default() -> Self {
        Self {
            capacity: 8,
            items: 16,
            units: 128,
            staging: 41,
            tick: 0,
            ground_revision: 0,
            next_id: 1,
            ledger_revision: 0,
            menu_revision: 0,
            chunk: ChunkPos { x: 0, z: 0 },
        }
    }
}
fn config(f: Fixture) -> Result<ResourceModeConfig, String> {
    ResourceModeConfig::new(
        MiningResourceProfile::new(BlockState(9), ItemId(23), f.capacity, ItemId(24), 10)
            .map_err(show)?,
        MiningTiming::new(4, 2).map_err(show)?,
        HarvestPolicy {
            wear_cost: 1,
            pickup_delay: 2,
            maximum_staged_slots: f.staging,
            maximum_staged_entries: 512,
        },
        f.items,
        f.units,
        2.0,
    )
    .map_err(show)
}
fn fixture(f: Fixture) -> Result<FractionalSurvival, String> {
    let mut entries = Vec::new();
    for x in 0..16 {
        for z in 0..16 {
            entries.push((LocalBlockPos { x, y: 0, z }, BlockState(9)));
        }
    }
    entries.sort_by_key(|e| e.0);
    let editor = ChunkEditor::new(
        ChunkSnapshot {
            position: f.chunk,
            default_state: BlockState(2),
            entries,
        },
        512,
    )
    .map_err(show)?;
    let mut inventory = Inventory::new(41, 41, f.capacity).map_err(show)?;
    inventory
        .set_slot(
            0,
            Some(Stack::tool(ItemId(24), ToolWear::new(3, 10).map_err(show)?)),
        )
        .map_err(show)?;
    inventory
        .set_slot(1, Some(material(f.capacity)?))
        .map_err(show)?;
    let cursor = if f.menu_revision == 0 {
        InventorySession::with_cursor(Some(material(2)?))
    } else {
        InventorySession::at_revision(f.menu_revision)
    };
    let ground = GroundItems::from_snapshot(
        &GroundItemsSnapshot {
            revision: f.ground_revision,
            tick: f.tick,
            next_id: f.next_id,
            entries: Vec::new(),
        },
        f.items,
        f.units,
    )
    .map_err(show)?;
    let ledger = MiningResources::fresh(
        config(f)?.profile(),
        ResourceView {
            editor: &editor,
            inventory: &inventory,
            cursor: cursor.cursor(),
            ground: ground.items(),
        },
    )
    .map_err(show)?;
    let mut resources = ResourceSessionSnapshot::capture(&ground, &ledger).map_err(show)?;
    resources.ledger.revision = f.ledger_revision;
    let parts = FractionalSessionParts {
        editor,
        actor: ActorState {
            position: BlockPos {
                x: f.chunk.x * 16 + 8,
                y: 1,
                z: f.chunk.z * 16 + 8,
            },
            inventory,
        },
        cursor,
        motion: None,
        resources: Some(resources),
    };
    FractionalSurvival::restore_resource_mode(parts, CONTEXT, config(f)?, None).map_err(show)
}
#[derive(Debug, PartialEq)]
struct State {
    world: ChunkSnapshot,
    world_revision: u64,
    inventory: Inventory,
    actor_revision: u64,
    cursor: Option<Stack>,
    menu_revision: u64,
    resources: Option<ResourceSessionSnapshot>,
    actions: u16,
    position: [f64; 3],
}
fn state(owner: &FractionalSurvival) -> Result<State, String> {
    let actor = owner.actor().map_err(show)?;
    Ok(State {
        world: owner
            .editor()
            .prepare_checkpoint()
            .map_err(show)?
            .snapshot()
            .clone(),
        world_revision: owner.editor().revision(),
        inventory: actor.inventory.clone(),
        actor_revision: actor.revision,
        cursor: owner.cursor(),
        menu_revision: owner.inventory_session_revision(),
        resources: owner.resource_snapshot().map_err(show)?,
        actions: owner.accepted_actions(),
        position: owner.position(),
    })
}
fn unchanged_budgets(before: &State, after: &State) -> TestResult {
    let b = before.resources.as_ref().ok_or("fixture resources")?.ledger;
    let a = after.resources.as_ref().ok_or("fixture resources")?.ledger;
    assert_eq!(
        (
            a.material_budget,
            a.tool_budget,
            a.destroyed_material,
            a.spent_wear,
            a.broken_tools
        ),
        (
            b.material_budget,
            b.tool_budget,
            b.destroyed_material,
            b.spent_wear,
            b.broken_tools
        )
    );
    assert_eq!(before.world, after.world);
    assert_eq!(before.position, after.position);
    Ok(())
}

#[test]
fn one_and_all_material_transfers_keep_exact_budgets_at_both_capacities() -> TestResult {
    for capacity in [8, 64] {
        for count in [1, capacity] {
            let mut owner = fixture(Fixture {
                capacity,
                ..Fixture::default()
            })?;
            let before = state(&owner)?;
            let intent = owner
                .drop_intent(InventorySource::Slot(1), count)
                .map_err(show)?;
            let prepared = owner.prepare_resource_drop(intent).map_err(show)?;
            assert_eq!(prepared.cursor(), before.cursor);
            assert_eq!(
                prepared.inventory().slots()[1].map(Stack::count),
                (capacity > count).then_some(capacity - count)
            );
            assert_eq!(
                (prepared.actor_revision(), prepared.menu_revision()),
                (1, 1)
            );
            let item = prepared.item();
            assert_eq!(item.stack, material(count)?);
            assert_eq!(
                (item.id, item.position, item.available_at),
                (1, BlockPos { x: 8, y: 1, z: 8 }, 40)
            );
            let report = prepared.commit();
            assert_eq!(report.item, item);
            assert_eq!(
                (report.inventory.revision, report.inventory.menu_revision),
                (1, 1)
            );
            assert_eq!(owner.ground_items(), &[item]);
            let after = state(&owner)?;
            assert_eq!(after.actions, before.actions + 1);
            assert_eq!(
                after.resources.as_ref().ok_or("resources")?.ledger.revision,
                1
            );
            unchanged_budgets(&before, &after)?;
        }
    }
    Ok(())
}

#[test]
fn cursor_only_and_worn_tool_extraction_keep_identity_and_actor_lineage() -> TestResult {
    for source in [InventorySource::Cursor, InventorySource::Slot(0)] {
        let mut owner = fixture(Fixture::default())?;
        let before = state(&owner)?;
        let intent = owner.drop_intent(source, 1).map_err(show)?;
        let expected = intent.expected_stack.with_count(1).map_err(show)?;
        let prepared = owner.prepare_resource_drop(intent).map_err(show)?;
        assert_eq!(prepared.item().stack, expected);
        assert_eq!(prepared.actor_revision(), 1);
        prepared.commit();
        let after = state(&owner)?;
        match source {
            InventorySource::Cursor => {
                assert_eq!(after.inventory, before.inventory);
                assert_eq!(after.cursor, Some(material(1)?));
            }
            InventorySource::Slot(_) => {
                assert_eq!(after.inventory.slots()[0], None);
                assert_eq!(after.cursor, before.cursor);
                assert_eq!(expected.wear(), Some(ToolWear::new(3, 10).map_err(show)?));
            }
        }
        unchanged_budgets(&before, &after)?;
    }
    Ok(())
}

#[test]
fn dropped_candidate_retains_every_owner_and_retry_publishes_once() -> TestResult {
    let mut owner = fixture(Fixture::default())?;
    let before = state(&owner)?;
    let intent = owner
        .drop_intent(InventorySource::Slot(1), 3)
        .map_err(show)?;
    let candidate = owner.prepare_resource_drop(intent).map_err(show)?;
    assert_eq!(candidate.inventory().slots()[1], Some(material(5)?));
    assert_eq!(candidate.item().stack, material(3)?);
    drop(candidate); // Rejected complete host-output admission, no socket claim.
    assert_eq!(state(&owner)?, before);
    owner.prepare_resource_drop(intent).map_err(show)?.commit();
    let committed = state(&owner)?;
    assert!(owner.prepare_resource_drop(intent).is_err());
    assert_eq!(state(&owner)?, committed);
    assert_eq!(owner.ground_items().len(), 1);
    Ok(())
}

#[test]
fn every_captured_revision_stack_count_and_source_is_checked_without_mutation() -> TestResult {
    let mut owner = fixture(Fixture::default())?;
    let intent = owner
        .drop_intent(InventorySource::Slot(1), 1)
        .map_err(show)?;
    let before = state(&owner)?;
    for which in 0..9 {
        let mut bad = intent;
        match which {
            0 => bad.actor_revision += 1,
            1 => bad.menu_revision += 1,
            2 => bad.ground_revision += 1,
            3 => bad.resource_revision += 1,
            4 => bad.expected_stack = material(7)?,
            5 => bad.count = 0,
            6 => bad.count = 9,
            7 => bad.source = InventorySource::Slot(usize::MAX),
            _ => bad.source = InventorySource::Slot(2),
        }
        assert!(owner.prepare_resource_drop(bad).is_err(), "case {which}");
        assert_eq!(state(&owner)?, before);
    }
    for (source, count) in [
        (InventorySource::Slot(2), 1),
        (InventorySource::Slot(41), 1),
        (InventorySource::Slot(1), 0),
        (InventorySource::Cursor, 3),
    ] {
        assert!(owner.drop_intent(source, count).is_err());
        assert_eq!(state(&owner)?, before);
    }
    Ok(())
}

#[test]
fn ground_capacity_units_and_staging_refusals_discard_the_extraction() -> TestResult {
    for (f, kind) in [
        (
            Fixture {
                items: 0,
                ..Fixture::default()
            },
            0,
        ),
        (
            Fixture {
                units: 0,
                ..Fixture::default()
            },
            1,
        ),
        (
            Fixture {
                staging: 40,
                ..Fixture::default()
            },
            2,
        ),
    ] {
        let mut owner = fixture(f)?;
        let before = state(&owner)?;
        let intent = owner
            .drop_intent(InventorySource::Slot(1), 1)
            .map_err(show)?;
        let error = owner
            .prepare_resource_drop(intent)
            .err()
            .ok_or("expected refusal")?;
        assert!(match kind {
            0 => matches!(
                error,
                FractionalError::Ground(GroundItemError::ItemCapacity)
            ),
            1 => matches!(
                error,
                FractionalError::Ground(GroundItemError::CountCapacity)
            ),
            _ => matches!(
                error,
                FractionalError::InventoryTransaction(InventoryTransactionError::StagingLimit)
            ),
        });
        assert_eq!(state(&owner)?, before);
    }
    Ok(())
}

#[test]
fn ground_menu_and_ledger_counter_overflow_never_publish_partial_custody() -> TestResult {
    for (f, kind) in [
        (
            Fixture {
                ground_revision: u64::MAX,
                ..Fixture::default()
            },
            0,
        ),
        (
            Fixture {
                next_id: u64::MAX,
                ..Fixture::default()
            },
            1,
        ),
        (
            Fixture {
                tick: u64::MAX - 39,
                ..Fixture::default()
            },
            2,
        ),
        (
            Fixture {
                ledger_revision: u64::MAX,
                ..Fixture::default()
            },
            3,
        ),
        (
            Fixture {
                menu_revision: u64::MAX,
                ..Fixture::default()
            },
            4,
        ),
    ] {
        let mut owner = fixture(f)?;
        let before = state(&owner)?;
        let intent = owner
            .drop_intent(InventorySource::Slot(1), 1)
            .map_err(show)?;
        let error = owner
            .prepare_resource_drop(intent)
            .err()
            .ok_or("expected overflow")?;
        assert!(match kind {
            0 => matches!(
                error,
                FractionalError::Ground(GroundItemError::RevisionOverflow)
            ),
            1 => matches!(error, FractionalError::Ground(GroundItemError::IdOverflow)),
            2 => matches!(
                error,
                FractionalError::Ground(GroundItemError::AvailabilityOverflow)
            ),
            3 => matches!(
                error,
                FractionalError::Resource(MiningResourceError::RevisionOverflow)
            ),
            _ => matches!(
                error,
                FractionalError::InventoryTransaction(InventoryTransactionError::RevisionOverflow)
            ),
        });
        assert_eq!(state(&owner)?, before);
    }
    Ok(())
}

#[test]
fn voluntary_delay_blocks_pickup_until_owned_tick_forty_then_conserves() -> TestResult {
    let mut owner = fixture(Fixture::default())?;
    let initial = state(&owner)?;
    let intent = owner
        .drop_intent(InventorySource::Slot(1), 8)
        .map_err(show)?;
    let item = owner
        .prepare_resource_drop(intent)
        .map_err(show)?
        .commit()
        .item;
    for tick in 1..40 {
        owner.prepare_resource_tick(tick).map_err(show)?.commit();
    }
    let before = state(&owner)?;
    let pickup = owner.pickup_intent(item.id).map_err(show)?;
    assert!(owner.prepare_resource_pickup(pickup).is_err());
    assert_eq!(state(&owner)?, before);
    owner.prepare_resource_tick(40).map_err(show)?.commit();
    owner
        .prepare_resource_pickup(pickup)
        .map_err(show)?
        .commit();
    assert!(owner.ground_items().is_empty());
    unchanged_budgets(&initial, &state(&owner)?)?;
    assert_eq!(owner.accepted_actions(), 2);
    Ok(())
}

#[test]
fn cursor_origin_close_and_terminal_snapshot_restore_preserve_all_units() -> TestResult {
    let mut owner = fixture(Fixture::default())?;
    // Return the initial cursor, then pick up a real slot to capture its origin.
    owner
        .prepare_inventory(InventoryAction::Close)
        .map_err(show)?
        .commit();
    owner
        .prepare_inventory(InventoryAction::Click {
            slot: 1,
            button: ClickButton::Left,
        })
        .map_err(show)?
        .commit();
    let before = state(&owner)?;
    let intent = owner
        .drop_intent(InventorySource::Cursor, 1)
        .map_err(show)?;
    owner.prepare_resource_drop(intent).map_err(show)?.commit();
    owner
        .prepare_inventory(InventoryAction::Close)
        .map_err(show)?
        .commit();
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[1],
        Some(material(7)?)
    );
    assert_eq!(owner.cursor(), None);
    let snapshot = owner.resource_snapshot().map_err(show)?;
    let inventory = owner.actor().map_err(show)?.inventory.clone();
    let parts = owner.into_motion_session_parts().map_err(show)?;
    let restored = FractionalSurvival::restore_resource_mode(
        parts,
        CONTEXT,
        config(Fixture::default())?,
        None,
    )
    .map_err(show)?;
    assert_eq!(restored.resource_snapshot().map_err(show)?, snapshot);
    assert_eq!(*restored.actor().map_err(show)?.inventory, inventory);
    unchanged_budgets(&before, &state(&restored)?)?;
    Ok(())
}

#[test]
fn source_position_is_authoritative_floor_in_negative_chunk_and_action_limit_stays_closed()
-> TestResult {
    let mut owner = fixture(Fixture {
        chunk: ChunkPos { x: -1, z: -1 },
        ..Fixture::default()
    })?;
    let revision = owner.actor().map_err(show)?.revision;
    owner.move_to(revision, [-7.75, 1.0, -8.25]).map_err(show)?;
    let intent = owner
        .drop_intent(InventorySource::Slot(1), 1)
        .map_err(show)?;
    let item = owner
        .prepare_resource_drop(intent)
        .map_err(show)?
        .commit()
        .item;
    assert_eq!(item.position, BlockPos { x: -8, y: 1, z: -9 });
    let mut owner = fixture(Fixture::default())?;
    for _ in 0..owner.policy().model_inputs() {
        owner
            .prepare_inventory(InventoryAction::SwapOffhand { slot: 1 })
            .map_err(show)?
            .commit();
    }
    let before = state(&owner)?;
    let source = if owner.actor().map_err(show)?.inventory.slots()[1].is_some() {
        1
    } else {
        40
    };
    let intent = owner
        .drop_intent(InventorySource::Slot(source), 1)
        .map_err(show)?;
    assert!(matches!(
        owner.prepare_resource_drop(intent),
        Err(FractionalError::ActionLimit)
    ));
    assert_eq!(state(&owner)?, before);
    Ok(())
}
