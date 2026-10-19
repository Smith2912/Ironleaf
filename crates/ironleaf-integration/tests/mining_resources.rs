//! Original accounting fixtures. Candidate edits here are not a composed harvest
//! transaction, native persistence, timing qualification or Minecraft behavior.
use ironleaf_integration::{
    edit_owner::ChunkEditor,
    mining_resources::{
        MiningResourceError, MiningResourceProfile, MiningResourceSnapshot, MiningResources,
        ResourceEffect, ResourceView,
    },
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    BlockCommand,
    ground_items::GroundItem,
    inventory::{Inventory, ItemId, Stack, ToolWear},
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos, SnapshotCaptureError};

type TestResult = Result<(), String>;
fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn profile() -> Result<MiningResourceProfile, String> {
    MiningResourceProfile::new(BlockState(9), ItemId(23), 8, ItemId(24), 10).map_err(show)
}
fn inventory() -> Result<Inventory, String> {
    Inventory::new(41, 41, 8).map_err(show)
}
fn resource(count: u32) -> Result<Stack, String> {
    Stack::new(ItemId(23), count).map_err(show)
}
fn tool(damage: u32) -> Result<Stack, String> {
    Ok(Stack::tool(
        ItemId(24),
        ToolWear::new(damage, 10).map_err(show)?,
    ))
}
fn editor(material: usize) -> Result<ChunkEditor, String> {
    let mut entries = (0..material)
        .map(|index| {
            (
                LocalBlockPos {
                    x: (index % 16) as u8,
                    y: (index / 256) as i32,
                    z: ((index / 16) % 16) as u8,
                },
                BlockState(9),
            )
        })
        .collect::<Vec<_>>();
    entries.sort_by_key(|(position, _)| *position);
    ChunkEditor::new(
        ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: BlockState(2),
            entries,
        },
        material.max(4096),
    )
    .map_err(show)
}
fn ground(id: u64, stack: Stack) -> GroundItem {
    GroundItem {
        id,
        position: BlockPos { x: 3, y: 0, z: 3 },
        stack,
        available_at: 0,
    }
}
fn view<'a>(
    editor: &'a ChunkEditor,
    inventory: &'a Inventory,
    cursor: Option<Stack>,
    ground: &'a [GroundItem],
) -> ResourceView<'a> {
    ResourceView {
        editor,
        inventory,
        cursor,
        ground,
    }
}

#[test]
fn explicit_profile_and_fresh_budgets_include_all_locations_and_existing_damage() -> TestResult {
    let p = profile()?;
    assert_eq!(
        (
            p.material(),
            p.resource(),
            p.resource_stack_limit(),
            p.tool(),
            p.tool_durability()
        ),
        (BlockState(9), ItemId(23), 8, ItemId(24), 10)
    );
    for (resource, limit, tool, durability) in [(23, 0, 24, 10), (23, 8, 23, 10), (23, 8, 24, 0)] {
        assert_eq!(
            MiningResourceProfile::new(
                BlockState(9),
                ItemId(resource),
                limit,
                ItemId(tool),
                durability
            ),
            Err(MiningResourceError::InvalidProfile)
        );
    }
    let editor = editor(2)?;
    let mut inventory = inventory()?;
    inventory.set_slot(0, Some(resource(3)?)).map_err(show)?;
    inventory.set_slot(40, Some(tool(4)?)).map_err(show)?;
    let ground = [ground(1, resource(2)?), ground(2, tool(9)?)];
    let current = view(&editor, &inventory, Some(resource(1)?), &ground);
    let ledger = MiningResources::fresh(p, current).map_err(show)?;
    let snapshot = ledger.snapshot();
    assert_eq!(
        (
            snapshot.material_budget,
            snapshot.tool_budget,
            snapshot.spent_wear,
            snapshot.destroyed_material,
            snapshot.broken_tools,
            snapshot.revision
        ),
        (8, 2, 13, 0, 0, 0)
    );
    ledger.validate(current).map_err(show)?;
    assert_eq!(
        MiningResources::restore(p, &snapshot, current)
            .map_err(show)?
            .snapshot(),
        snapshot
    );
    let other =
        MiningResourceProfile::new(BlockState(9), ItemId(23), 8, ItemId(24), 11).map_err(show)?;
    assert_eq!(
        MiningResources::restore(other, &snapshot, current).err(),
        Some(MiningResourceError::ProfileMismatch)
    );
    Ok(())
}

#[test]
fn actual_world_drop_inventory_cursor_and_placement_conserve_one_material_budget() -> TestResult {
    let mut editor = editor(2)?;
    let mut inventory = inventory()?;
    inventory.set_slot(0, Some(resource(2)?)).map_err(show)?;
    let cursor = Some(resource(1)?);
    let mut dropped = vec![ground(1, resource(3)?)];
    let mut ledger =
        MiningResources::fresh(profile()?, view(&editor, &inventory, cursor, &dropped))
            .map_err(show)?;
    assert_eq!(ledger.snapshot().material_budget, 8);
    editor
        .apply(BlockCommand {
            position: BlockPos { x: 0, y: 0, z: 0 },
            expected: BlockState(9),
            replacement: BlockState(2),
        })
        .map_err(show)?;
    dropped.push(ground(2, resource(1)?));
    ledger
        .prepare_transition(
            0,
            ResourceEffect::Conserve,
            view(&editor, &inventory, cursor, &dropped),
        )
        .map_err(show)?
        .commit();
    dropped.pop(); // Candidate pickup transfers the same one item into storage.
    inventory.set_slot(0, Some(resource(3)?)).map_err(show)?;
    ledger
        .prepare_transition(
            1,
            ResourceEffect::Conserve,
            view(&editor, &inventory, cursor, &dropped),
        )
        .map_err(show)?
        .commit();
    editor
        .apply(BlockCommand {
            position: BlockPos { x: 10, y: 0, z: 0 },
            expected: BlockState(2),
            replacement: BlockState(9),
        })
        .map_err(show)?;
    inventory.set_slot(0, Some(resource(2)?)).map_err(show)?;
    ledger
        .prepare_transition(
            2,
            ResourceEffect::Conserve,
            view(&editor, &inventory, cursor, &dropped),
        )
        .map_err(show)?
        .commit();
    assert_eq!(ledger.snapshot().material_budget, 8);
    assert_eq!(ledger.snapshot().destroyed_material, 0);
    assert_eq!(ledger.revision(), 3);
    let saved = ledger.snapshot();
    assert_eq!(
        MiningResources::restore(
            profile()?,
            &saved,
            view(&editor, &inventory, cursor, &dropped)
        )
        .map_err(show)?
        .snapshot(),
        saved
    );
    inventory.set_slot(0, Some(resource(3)?)).map_err(show)?;
    assert_eq!(
        ledger.validate(view(&editor, &inventory, cursor, &dropped)),
        Err(MiningResourceError::MaterialBudget)
    );
    Ok(())
}

#[test]
fn hand_loss_requires_one_destroyed_unit_and_cannot_be_replayed() -> TestResult {
    let mut world = editor(1)?;
    let inventory = inventory()?;
    let mut ledger =
        MiningResources::fresh(profile()?, view(&world, &inventory, None, &[])).map_err(show)?;
    world
        .apply(BlockCommand {
            position: BlockPos { x: 0, y: 0, z: 0 },
            expected: BlockState(9),
            replacement: BlockState(2),
        })
        .map_err(show)?;
    let candidate = view(&world, &inventory, None, &[]);
    assert_eq!(
        ledger
            .prepare_transition(0, ResourceEffect::Conserve, candidate)
            .err(),
        Some(MiningResourceError::MaterialBudget)
    );
    let before = ledger.snapshot();
    let guard = ledger
        .prepare_transition(0, ResourceEffect::HandBreak, candidate)
        .map_err(show)?;
    assert_eq!(guard.preview().destroyed_material, 1);
    drop(guard); // Output/paired-owner admission failed; accounting remains exact.
    assert_eq!(ledger.snapshot(), before);
    ledger
        .prepare_transition(0, ResourceEffect::HandBreak, candidate)
        .map_err(show)?
        .commit();
    assert_eq!(ledger.snapshot().destroyed_material, 1);
    assert_eq!(
        ledger
            .prepare_transition(0, ResourceEffect::HandBreak, candidate)
            .err(),
        Some(MiningResourceError::StaleRevision {
            expected: 0,
            actual: 1
        })
    );
    assert_eq!(
        ledger
            .prepare_transition(1, ResourceEffect::HandBreak, candidate)
            .err(),
        Some(MiningResourceError::MaterialBudget)
    );
    assert_eq!(ledger.snapshot().destroyed_material, 1);
    Ok(())
}

#[test]
fn existing_wear_final_use_and_restore_reject_refill_mint_and_unexplained_loss() -> TestResult {
    let world = editor(1)?;
    let mut inventory = inventory()?;
    inventory.set_slot(0, Some(tool(7)?)).map_err(show)?;
    let mut ledger =
        MiningResources::fresh(profile()?, view(&world, &inventory, None, &[])).map_err(show)?;
    assert_eq!(ledger.snapshot().spent_wear, 7);
    inventory.set_slot(0, Some(tool(8)?)).map_err(show)?;
    assert_eq!(
        ledger
            .prepare_transition(
                0,
                ResourceEffect::Conserve,
                view(&world, &inventory, None, &[])
            )
            .err(),
        Some(MiningResourceError::WearBudget)
    );
    ledger
        .prepare_transition(
            0,
            ResourceEffect::ToolBreak {
                spent: 1,
                broke: false,
            },
            view(&world, &inventory, None, &[]),
        )
        .map_err(show)?
        .commit();
    let damaged = ledger.snapshot();
    inventory.set_slot(0, Some(tool(7)?)).map_err(show)?;
    assert_eq!(
        MiningResources::restore(profile()?, &damaged, view(&world, &inventory, None, &[])).err(),
        Some(MiningResourceError::WearBudget)
    );
    inventory.set_slot(0, None).map_err(show)?;
    assert_eq!(
        ledger
            .prepare_transition(
                1,
                ResourceEffect::Conserve,
                view(&world, &inventory, None, &[])
            )
            .err(),
        Some(MiningResourceError::ToolBudget)
    );
    ledger
        .prepare_transition(
            1,
            ResourceEffect::ToolBreak {
                spent: 2,
                broke: true,
            },
            view(&world, &inventory, None, &[]),
        )
        .map_err(show)?
        .commit();
    let exhausted = ledger.snapshot();
    assert_eq!(
        (
            exhausted.tool_budget,
            exhausted.spent_wear,
            exhausted.broken_tools
        ),
        (1, 10, 1)
    );
    let restored =
        MiningResources::restore(profile()?, &exhausted, view(&world, &inventory, None, &[]))
            .map_err(show)?;
    assert_eq!(restored.snapshot(), exhausted);
    inventory.set_slot(0, Some(tool(0)?)).map_err(show)?;
    assert_eq!(
        restored.validate(view(&world, &inventory, None, &[])),
        Err(MiningResourceError::ToolBudget)
    );
    Ok(())
}

#[test]
fn invalid_item_profiles_and_stack_metadata_are_never_counted_as_resources() -> TestResult {
    let world = editor(0)?;
    let mut inventory = inventory()?;
    for (stack, error) in [
        (
            Stack::new(ItemId(99), 1).map_err(show)?,
            MiningResourceError::UnknownItem,
        ),
        (
            Stack::tool(ItemId(23), ToolWear::new(0, 10).map_err(show)?),
            MiningResourceError::ResourceWear,
        ),
        (
            Stack::new(ItemId(24), 1).map_err(show)?,
            MiningResourceError::ToolWear,
        ),
        (
            Stack::new(ItemId(24), 2).map_err(show)?,
            MiningResourceError::ToolCount,
        ),
        (
            Stack::tool(ItemId(24), ToolWear::new(1, 11).map_err(show)?),
            MiningResourceError::ToolWear,
        ),
    ] {
        inventory.set_slot(0, Some(stack)).map_err(show)?;
        assert_eq!(
            MiningResources::fresh(profile()?, view(&world, &inventory, None, &[])).err(),
            Some(error)
        );
    }
    inventory.set_slot(0, None).map_err(show)?;
    assert_eq!(
        MiningResources::fresh(
            profile()?,
            view(&world, &inventory, Some(resource(9)?), &[])
        )
        .err(),
        Some(MiningResourceError::ResourceCount)
    );
    let oversized = [ground(1, resource(9)?)];
    assert_eq!(
        MiningResources::fresh(profile()?, view(&world, &inventory, None, &oversized)).err(),
        Some(MiningResourceError::ResourceCount)
    );
    Ok(())
}

#[test]
fn complete_shape_world_default_and_ground_chunk_bounds_precede_accounting() -> TestResult {
    let p = profile()?;
    let world = editor(0)?;
    let inventory = inventory()?;
    let oversized = Inventory::new(257, 257, 8).map_err(show)?;
    assert_eq!(
        MiningResources::fresh(p, view(&world, &oversized, None, &[])).err(),
        Some(MiningResourceError::InventoryShape)
    );
    let wrong_limit = Inventory::new(41, 41, 9).map_err(show)?;
    assert_eq!(
        MiningResources::fresh(p, view(&world, &wrong_limit, None, &[])).err(),
        Some(MiningResourceError::InventoryCountLimit)
    );
    let crowded = vec![ground(1, resource(1)?); 257];
    assert_eq!(
        MiningResources::fresh(p, view(&world, &inventory, None, &crowded)).err(),
        Some(MiningResourceError::GroundShape)
    );
    let wrong_chunk = [GroundItem {
        position: BlockPos { x: 16, y: 0, z: 0 },
        ..ground(1, resource(1)?)
    }];
    assert_eq!(
        MiningResources::fresh(p, view(&world, &inventory, None, &wrong_chunk)).err(),
        Some(MiningResourceError::GroundChunk)
    );
    let implicit = ChunkEditor::new(
        ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: p.material(),
            entries: Vec::new(),
        },
        4096,
    )
    .map_err(show)?;
    assert_eq!(
        MiningResources::fresh(p, view(&implicit, &inventory, None, &[])).err(),
        Some(MiningResourceError::DefaultMaterial)
    );
    let crowded_world = editor(4097)?;
    assert_eq!(
        MiningResources::fresh(p, view(&crowded_world, &inventory, None, &[])).err(),
        Some(MiningResourceError::World(SnapshotCaptureError::Capacity))
    );
    Ok(())
}

#[test]
fn stale_discard_revision_counter_and_product_overflow_leave_ledger_unchanged() -> TestResult {
    let p = profile()?;
    let world = editor(0)?;
    let inventory = inventory()?;
    let current = view(&world, &inventory, None, &[]);
    let mut ledger = MiningResources::fresh(p, current).map_err(show)?;
    let before = ledger.snapshot();
    assert_eq!(
        ledger
            .prepare_transition(1, ResourceEffect::Conserve, current)
            .err(),
        Some(MiningResourceError::StaleRevision {
            expected: 1,
            actual: 0
        })
    );
    for spent in [0, 11] {
        assert_eq!(
            ledger
                .prepare_transition(
                    0,
                    ResourceEffect::ToolBreak {
                        spent,
                        broke: false
                    },
                    current
                )
                .err(),
            Some(MiningResourceError::InvalidWearEffect)
        );
    }
    drop(
        ledger
            .prepare_transition(0, ResourceEffect::Conserve, current)
            .map_err(show)?,
    );
    assert_eq!(ledger.snapshot(), before);
    let exhausted_revision = MiningResourceSnapshot {
        revision: u64::MAX,
        ..before
    };
    let mut ledger = MiningResources::restore(p, &exhausted_revision, current).map_err(show)?;
    assert_eq!(
        ledger
            .prepare_transition(u64::MAX, ResourceEffect::Conserve, current)
            .err(),
        Some(MiningResourceError::RevisionOverflow)
    );
    assert_eq!(ledger.snapshot(), exhausted_revision);
    let full_loss = MiningResourceSnapshot {
        material_budget: u64::MAX,
        destroyed_material: u64::MAX,
        ..before
    };
    let mut ledger = MiningResources::restore(p, &full_loss, current).map_err(show)?;
    assert_eq!(
        ledger
            .prepare_transition(0, ResourceEffect::HandBreak, current)
            .err(),
        Some(MiningResourceError::ArithmeticOverflow)
    );
    assert_eq!(ledger.snapshot(), full_loss);
    let overflow = MiningResourceSnapshot {
        tool_budget: u64::MAX,
        broken_tools: u64::MAX,
        ..before
    };
    assert_eq!(
        MiningResources::restore(p, &overflow, current).err(),
        Some(MiningResourceError::ArithmeticOverflow)
    );
    let single_wear =
        MiningResourceProfile::new(BlockState(9), ItemId(23), 8, ItemId(24), 1).map_err(show)?;
    let full_wear = MiningResourceSnapshot {
        profile: single_wear,
        tool_budget: u64::MAX,
        broken_tools: u64::MAX,
        spent_wear: u64::MAX,
        ..before
    };
    let mut ledger = MiningResources::restore(single_wear, &full_wear, current).map_err(show)?;
    assert_eq!(
        ledger
            .prepare_transition(
                0,
                ResourceEffect::ToolBreak {
                    spent: 1,
                    broke: false
                },
                current
            )
            .err(),
        Some(MiningResourceError::ArithmeticOverflow)
    );
    assert_eq!(ledger.snapshot(), full_wear);
    Ok(())
}
