//! Original parametric acceptance through the actual fractional actor owner.
//! These are logical transactions, not native packet/client or disk proof.
use ironleaf_integration::{
    actors::ActorState,
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::{
        ControlledAction, ControlledError, ControlledMenuContext, ControlledMiningRules,
        ControlledSurvivalConfig, FractionalSurvival,
    },
    mining_progress::{MiningProgress, MiningTiming},
    survival_resources::{MaterialUnits, SurvivalResourceProfile},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    crafting::{RecipeRules, SurvivalItems},
    inventory::{ClickButton, Inventory, InventoryAction, ItemId, Stack},
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

#[test]
fn inconsistent_dual_grid_restore_and_legacy_retirement_cannot_drop_survival_custody()
-> Result<(), String> {
    let owner = fixture()?;
    let error = owner
        .into_session_parts()
        .err()
        .ok_or("legacy handback accepted")?;
    assert_eq!(error.error,ironleaf_integration::fractional_survival::FractionalRetirementError::ControlledCustodyRequired);
    let error = error
        .owner
        .into_motion_session_parts()
        .err()
        .ok_or("legacy motion handback accepted")?;
    assert_eq!(error.error,ironleaf_integration::fractional_survival::FractionalRetirementError::ControlledCustodyRequired);
    let owner = error
        .owner
        .into_world_editor()
        .err()
        .ok_or("world-only handback accepted")?;
    let mut parts = owner
        .into_controlled_parts()
        .map_err(|_| "complete handback")?;
    parts
        .actor
        .inventory
        .set_slot(36, Some(Stack::new(items().log, 1).map_err(show)?))
        .map_err(show)?;
    let mut cells = [None; 9];
    cells[0] = Some(Stack::new(items().planks, 1).map_err(show)?);
    parts.table =
        ironleaf_sim::crafting_grid::OwnedTableInputs::from_cells(cells, 64).map_err(show)?;
    parts.resources.source.wood += 10;
    assert!(matches!(
        FractionalSurvival::restore_controlled(parts, context(), config()?),
        Err(ControlledError::Shape)
    ));
    Ok(())
}

#[test]
fn quick_take_requires_whole_storage_capacity_and_preserves_the_actual_cursor() -> Result<(), String>
{
    let mut parts = fixture()?.into_controlled_parts().map_err(|_| "parts")?;
    for slot in 0..36 {
        parts
            .actor
            .inventory
            .set_slot(slot, Some(Stack::new(items().stick, 64).map_err(show)?))
            .map_err(show)?;
    }
    parts
        .actor
        .inventory
        .set_slot(0, Some(Stack::new(items().planks, 63).map_err(show)?))
        .map_err(show)?;
    parts
        .actor
        .inventory
        .set_slot(36, Some(Stack::new(items().log, 1).map_err(show)?))
        .map_err(show)?;
    parts.cursor = ironleaf_sim::inventory::InventorySession::with_cursor(Some(
        Stack::new(items().stick, 1).map_err(show)?,
    ));
    parts.resources.source.wood += 35 * 64 + 126 + 8 + 1;
    let mut owner =
        FractionalSurvival::restore_controlled(parts, context(), config()?).map_err(show)?;
    assert_eq!(
        owner
            .controlled_recipe_preview()
            .map_err(show)?
            .map(|v| v.output.count()),
        Some(4)
    );
    let before = fingerprint(&owner)?;
    assert!(
        owner
            .prepare_controlled_inventory(
                owner.controlled_request().map_err(show)?,
                ControlledAction::QuickTakeRecipe
            )
            .is_err()
    );
    assert_eq!(fingerprint(&owner)?, before);
    act(
        &mut owner,
        ControlledAction::Inventory(InventoryAction::SwapOffhand { slot: 1 }),
    )?;
    let cursor = owner.cursor();
    act(&mut owner, ControlledAction::QuickTakeRecipe)?;
    assert_eq!(owner.cursor(), cursor);
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[0].map(Stack::count),
        Some(64)
    );
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[1].map(|s| (s.item(), s.count())),
        Some((items().planks, 3))
    );
    assert_eq!(owner.actor().map_err(show)?.inventory.slots()[36], None);
    assert!(owner.controlled_recipe_preview().map_err(show)?.is_none());
    Ok(())
}
#[test]
fn full_ground_harvest_and_stale_world_pickup_keep_legitimate_proofs_unchanged()
-> Result<(), String> {
    let mut parts = fixture()?.into_controlled_parts().map_err(|_| "parts")?;
    parts
        .actor
        .inventory
        .set_slot(
            0,
            Some(Stack::tool(
                items().wooden_pickaxe,
                ironleaf_sim::inventory::ToolWear::new(10, 11).map_err(show)?,
            )),
        )
        .map_err(show)?;
    parts.resources.source.wood += 8 + 256;
    parts.resources.tools[0] = ironleaf_integration::survival_resources::ToolBudget {
        issued: 1,
        broken: 0,
        issued_wear: 11,
        spent_wear: 10,
    };
    for id in 1..=256 {
        parts
            .ground
            .entries
            .push(ironleaf_sim::ground_items::GroundItem {
                id,
                position: LOGS[0],
                stack: Stack::new(items().stick, 1).map_err(show)?,
                available_at: 0,
            });
    }
    parts.ground.next_id = 257;
    let mut owner =
        FractionalSurvival::restore_controlled(parts, context(), config()?).map_err(show)?;
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    owner
        .prepare_controlled_start(&mut progress, 1, STONE[0])
        .map_err(show)?
        .commit()
        .map_err(show)?;
    ticks(&mut owner, 3)?;
    let before = fingerprint(&owner)?;
    let old = progress.attempt();
    assert!(
        owner
            .prepare_controlled_harvest(
                &mut progress,
                owner.controlled_request().map_err(show)?,
                Some(2),
                STONE[0]
            )
            .is_err()
    );
    assert_eq!(fingerprint(&owner)?, before);
    assert_eq!(progress.attempt(), old);
    assert_eq!(progress.last_sequence(), Some(1));
    owner
        .prepare_controlled_pickup(&mut progress, owner.controlled_request().map_err(show)?, 1)
        .map_err(show)?
        .commit();
    owner
        .prepare_controlled_harvest(
            &mut progress,
            owner.controlled_request().map_err(show)?,
            Some(2),
            STONE[0],
        )
        .map_err(show)?
        .commit();
    assert_eq!(
        owner.controlled_resources().map_err(show)?.tools[0].broken,
        1
    );
    let mut stale_progress = owner.controlled_mining_progress().map_err(show)?;
    stale_progress.select_slot(8).map_err(show)?;
    owner
        .prepare_controlled_start(&mut stale_progress, 1, LOGS[1])
        .map_err(show)?
        .commit()
        .map_err(show)?;
    let old = stale_progress.attempt();
    let mut other = owner.controlled_mining_progress().map_err(show)?;
    other.select_slot(8).map_err(show)?;
    owner
        .prepare_controlled_start(&mut other, 1, STONE[1])
        .map_err(show)?
        .commit()
        .map_err(show)?;
    ticks(&mut owner, 9)?;
    owner
        .prepare_controlled_harvest(
            &mut other,
            owner.controlled_request().map_err(show)?,
            Some(2),
            STONE[1],
        )
        .map_err(show)?
        .commit();
    owner
        .prepare_controlled_pickup(
            &mut stale_progress,
            owner.controlled_request().map_err(show)?,
            2,
        )
        .map_err(show)?
        .commit();
    assert_eq!(stale_progress.attempt(), old);
    assert!(
        owner
            .prepare_controlled_harvest(
                &mut stale_progress,
                owner.controlled_request().map_err(show)?,
                Some(2),
                LOGS[1]
            )
            .is_err()
    );
    Ok(())
}
#[test]
fn unreachable_table_has_withdrawal_only_custody_and_no_derived_result() -> Result<(), String> {
    let mut owner = fixture()?;
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    let mut sequence = 0;
    table_sticks_and_wood_pick(&mut owner, &mut progress, &mut sequence)?;
    act(&mut owner, ControlledAction::OpenTable(pos(8, 1, 9)))?;
    click(&mut owner, 0, ClickButton::Left)?;
    click(&mut owner, 41, ClickButton::Right)?;
    click(&mut owner, 44, ClickButton::Right)?;
    click(&mut owner, 0, ClickButton::Left)?;
    assert_eq!(
        owner
            .controlled_recipe_preview()
            .map_err(show)?
            .map(|v| v.output.item()),
        Some(items().stick)
    );
    for x in [9.5, 10.5, 11.5, 12.5] {
        let revision = owner.actor().map_err(show)?.revision;
        owner
            .move_to(revision, [x, 1.0, 8.5])
            .map_err(|v| show(v.error))?;
    }
    assert!(owner.controlled_recipe_preview().map_err(show)?.is_none());
    let before = fingerprint(&owner)?;
    assert!(
        owner
            .prepare_controlled_inventory(
                owner.controlled_request().map_err(show)?,
                ControlledAction::TakeRecipe
            )
            .is_err()
    );
    assert_eq!(fingerprint(&owner)?, before);
    click(&mut owner, 41, ClickButton::Left)?;
    assert_eq!(owner.cursor().map(Stack::item), Some(items().planks));
    click(&mut owner, 0, ClickButton::Left)?;
    act(&mut owner, ControlledAction::Close)?;
    assert!(owner.controlled_table().map_err(show)?.is_empty());
    Ok(())
}

fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn pos(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos { x, y, z }
}
fn items() -> SurvivalItems {
    SurvivalItems {
        log: ItemId(101),
        planks: ItemId(102),
        stick: ItemId(103),
        table: ItemId(104),
        cobblestone: ItemId(105),
        wooden_pickaxe: ItemId(106),
        stone_pickaxe: ItemId(107),
    }
}
fn context() -> FlatContext {
    FlatContext {
        dimension_id: 0,
        biome_id: 0,
        minimum_y: 0,
        maximum_y: 15,
    }
}
fn config() -> Result<ControlledSurvivalConfig, String> {
    let profile = SurvivalResourceProfile::new(
        items(),
        [
            BlockState(0),
            BlockState(10),
            BlockState(11),
            BlockState(12),
            BlockState(13),
            BlockState(14),
        ],
        RecipeRules::new(11, 19, 23).map_err(show)?,
        64,
    )
    .map_err(show)?
    .with_protected_solid(BlockState(99))
    .map_err(show)?;
    Ok(
        ControlledSurvivalConfig::new(profile).with_mining(ControlledMiningRules {
            log: MiningTiming::new(2, 2)
                .map_err(show)?
                .with_delayed_completion(3, 3)
                .map_err(show)?,
            wooden_stone: MiningTiming::new(9, 3)
                .map_err(show)?
                .with_delayed_completion(12, 4)
                .map_err(show)?,
            stone_stone: MiningTiming::new(9, 2)
                .map_err(show)?
                .with_delayed_completion(12, 3)
                .map_err(show)?,
            pickup_delay: 0,
        }),
    )
}
const LOGS: [BlockPos; 3] = [
    BlockPos { x: 7, y: 1, z: 8 },
    BlockPos { x: 8, y: 1, z: 7 },
    BlockPos { x: 9, y: 1, z: 8 },
];
const STONE: [BlockPos; 4] = [
    BlockPos { x: 7, y: 1, z: 7 },
    BlockPos { x: 9, y: 1, z: 7 },
    BlockPos { x: 7, y: 1, z: 9 },
    BlockPos { x: 9, y: 1, z: 9 },
];
fn fixture() -> Result<FractionalSurvival, String> {
    let mut entries = Vec::new();
    for x in 0..16 {
        for z in 0..16 {
            entries.push((LocalBlockPos { x, y: 0, z }, BlockState(99)));
        }
    }
    for (positions, state) in [(&LOGS[..], BlockState(10)), (&STONE[..], BlockState(11))] {
        for p in positions {
            entries.push((
                LocalBlockPos {
                    x: p.x as u8,
                    y: p.y,
                    z: p.z as u8,
                },
                state,
            ));
        }
    }
    entries.sort_by_key(|v| (v.0.x, v.0.y, v.0.z));
    let editor = ChunkEditor::new(
        ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: BlockState(0),
            entries,
        },
        4096,
    )
    .map_err(show)?;
    FractionalSurvival::new_controlled(
        editor,
        ActorState {
            position: pos(8, 1, 8),
            inventory: Inventory::new(41, 41, 64).map_err(show)?,
        },
        context(),
        config()?,
    )
    .map_err(show)
}
fn act(owner: &mut FractionalSurvival, action: ControlledAction) -> Result<(), String> {
    owner
        .prepare_controlled_inventory(owner.controlled_request().map_err(show)?, action)
        .map_err(show)?
        .commit();
    Ok(())
}
fn click(owner: &mut FractionalSurvival, slot: usize, button: ClickButton) -> Result<(), String> {
    act(
        owner,
        ControlledAction::Inventory(InventoryAction::Click { slot, button }),
    )
}
fn ticks(owner: &mut FractionalSurvival, count: u64) -> Result<(), String> {
    for _ in 0..count {
        // Derive current trusted logical clock from complete typed custody only
        // in the test helper through the public tick getter.
        let next = owner.controlled_tick().map_err(show)? + 1;
        owner.prepare_controlled_tick(next).map_err(show)?.commit();
    }
    Ok(())
}
fn harvest(
    owner: &mut FractionalSurvival,
    progress: &mut MiningProgress,
    sequence: &mut i32,
    target: BlockPos,
    duration: u64,
) -> Result<(), String> {
    *sequence += 1;
    owner
        .prepare_controlled_start(progress, *sequence, target)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    let request = owner.controlled_request().map_err(show)?;
    assert!(
        owner
            .prepare_controlled_harvest(progress, request, Some(*sequence + 1), target)
            .is_err()
    );
    ticks(owner, duration)?;
    *sequence += 1;
    owner
        .prepare_controlled_harvest(progress, request, Some(*sequence), target)
        .map_err(show)?
        .commit();
    let id = owner
        .controlled_ground()
        .map_err(show)?
        .last()
        .ok_or("missing drop")?
        .id;
    owner
        .prepare_controlled_pickup(progress, owner.controlled_request().map_err(show)?, id)
        .map_err(show)?
        .commit();
    Ok(())
}
fn gather_and_planks(
    owner: &mut FractionalSurvival,
    progress: &mut MiningProgress,
    sequence: &mut i32,
) -> Result<(), String> {
    for target in LOGS {
        harvest(owner, progress, sequence, target, 2)?;
    }
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[0].map(Stack::count),
        Some(3)
    );
    click(owner, 0, ClickButton::Left)?;
    click(owner, 36, ClickButton::Left)?;
    for _ in 0..3 {
        act(owner, ControlledAction::TakeRecipe)?;
    }
    click(owner, 0, ClickButton::Left)?;
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[0].map(Stack::count),
        Some(12)
    );
    Ok(())
}
fn table_sticks_and_wood_pick(
    owner: &mut FractionalSurvival,
    progress: &mut MiningProgress,
    sequence: &mut i32,
) -> Result<(), String> {
    gather_and_planks(owner, progress, sequence)?;
    click(owner, 0, ClickButton::Left)?;
    for slot in 36..40 {
        click(owner, slot, ClickButton::Right)?;
    }
    click(owner, 0, ClickButton::Left)?;
    act(owner, ControlledAction::TakeRecipe)?;
    click(owner, 1, ClickButton::Left)?;
    progress.select_slot(1).map_err(show)?;
    *sequence += 1;
    owner
        .prepare_controlled_placement(
            progress,
            owner.controlled_request().map_err(show)?,
            *sequence,
            pos(8, 0, 9),
            1,
            false,
        )
        .map_err(show)?
        .commit();
    click(owner, 0, ClickButton::Left)?;
    for slot in [36, 38] {
        click(owner, slot, ClickButton::Right)?;
    }
    click(owner, 0, ClickButton::Left)?;
    act(owner, ControlledAction::TakeRecipe)?;
    click(owner, 2, ClickButton::Left)?;
    act(owner, ControlledAction::OpenTable(pos(8, 1, 9)))?;
    click(owner, 0, ClickButton::Left)?;
    for slot in [41, 42, 43] {
        click(owner, slot, ClickButton::Right)?;
    }
    click(owner, 0, ClickButton::Left)?;
    click(owner, 2, ClickButton::Left)?;
    for slot in [45, 48] {
        click(owner, slot, ClickButton::Right)?;
    }
    click(owner, 2, ClickButton::Left)?;
    act(owner, ControlledAction::TakeRecipe)?;
    click(owner, 1, ClickButton::Left)?;
    act(owner, ControlledAction::Close)?;
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[1].map(Stack::item),
        Some(items().wooden_pickaxe)
    );
    Ok(())
}
#[test]
fn empty_inventory_complete_progression_uses_one_fractional_owner_and_exact_typed_reopen()
-> Result<(), String> {
    let mut owner = fixture()?;
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    let mut sequence = 0;
    assert_eq!(
        owner.controlled_resources().map_err(show)?.source,
        MaterialUnits { wood: 24, stone: 4 }
    );
    table_sticks_and_wood_pick(&mut owner, &mut progress, &mut sequence)?;
    for target in STONE {
        harvest(&mut owner, &mut progress, &mut sequence, target, 3)?;
    }
    let wood = owner.actor().map_err(show)?.inventory.slots()[1].ok_or("wood tool")?;
    assert_eq!(wood.wear().map(|v| v.damage()), Some(4));
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[3].map(Stack::count),
        Some(4)
    );
    act(&mut owner, ControlledAction::OpenTable(pos(8, 1, 9)))?;
    click(&mut owner, 3, ClickButton::Left)?;
    for slot in [41, 42, 43] {
        click(&mut owner, slot, ClickButton::Right)?;
    }
    click(&mut owner, 3, ClickButton::Left)?;
    click(&mut owner, 2, ClickButton::Left)?;
    for slot in [45, 48] {
        click(&mut owner, slot, ClickButton::Right)?;
    }
    act(&mut owner, ControlledAction::TakeRecipe)?;
    click(&mut owner, 4, ClickButton::Left)?;
    act(&mut owner, ControlledAction::Close)?;
    progress.select_slot(3).map_err(show)?;
    sequence += 1;
    let support = owner.editor().block(pos(8, 0, 7)).map_err(show)?;
    let before_revision = owner.editor().revision();
    owner
        .prepare_controlled_placement(
            &mut progress,
            owner.controlled_request().map_err(show)?,
            sequence,
            pos(8, 0, 7),
            1,
            false,
        )
        .map_err(show)?
        .commit();
    assert_eq!(owner.editor().revision(), before_revision + 1);
    assert_eq!(owner.editor().block(pos(8, 0, 7)).map_err(show)?, support);
    assert_eq!(
        owner.editor().block(pos(8, 1, 7)).map_err(show)?,
        BlockState(12)
    );
    let inventory = owner.actor().map_err(show)?.inventory.clone();
    assert_eq!(inventory.slots()[0].map(Stack::count), Some(3));
    assert_eq!(inventory.slots()[1], Some(wood));
    assert_eq!(inventory.slots()[2], None);
    assert_eq!(inventory.slots()[3], None);
    assert_eq!(
        inventory.slots()[4]
            .and_then(Stack::wear)
            .map(|v| v.damage()),
        Some(0)
    );
    let ledger = owner.controlled_resources().map_err(show)?;
    assert_eq!(ledger.tools[0].issued, 1);
    assert_eq!(ledger.tools[0].spent_wear, 4);
    assert_eq!(ledger.tools[1].issued, 1);
    assert_eq!(ledger.tools[1].spent_wear, 0);
    let stale = owner.controlled_request().map_err(show)?;
    let parts = owner
        .into_controlled_parts()
        .map_err(|_| "handback rejected")?;
    let mut restored =
        FractionalSurvival::restore_controlled(parts, context(), config()?).map_err(show)?;
    assert_eq!(restored.actor().map_err(show)?.inventory, &inventory);
    assert_eq!(restored.controlled_resources().map_err(show)?, ledger);
    assert_eq!(
        restored.editor().block(pos(8, 0, 7)).map_err(show)?,
        support
    );
    assert_eq!(
        restored.editor().block(pos(8, 1, 7)).map_err(show)?,
        BlockState(12)
    );
    assert!(matches!(
        restored.prepare_controlled_inventory(stale, ControlledAction::TakeRecipe),
        Err(ControlledError::Stale)
    ));
    assert_eq!(
        restored.controlled_context().map_err(show)?,
        ControlledMenuContext::Player
    );
    Ok(())
}

#[derive(Debug, PartialEq)]
struct Fingerprint {
    inventory: Inventory,
    cursor: Option<Stack>,
    actor_revision: u64,
    menu_revision: u64,
    actions: u32,
    resources: ironleaf_integration::survival_resources::SurvivalResourceSnapshot,
    ground: Vec<ironleaf_sim::ground_items::GroundItem>,
    ground_revision: u64,
    world: ironleaf_world::ChunkSnapshot,
    world_revision: u64,
    table: ironleaf_sim::crafting_grid::OwnedTableInputs,
}
fn fingerprint(owner: &FractionalSurvival) -> Result<Fingerprint, String> {
    Ok(Fingerprint {
        inventory: owner.actor().map_err(show)?.inventory.clone(),
        cursor: owner.cursor(),
        actor_revision: owner.actor().map_err(show)?.revision,
        menu_revision: owner.inventory_session_revision(),
        actions: owner.accepted_actions(),
        resources: owner.controlled_resources().map_err(show)?,
        ground: owner.controlled_ground().map_err(show)?.to_vec(),
        ground_revision: owner.controlled_ground_revision().map_err(show)?,
        world: owner
            .editor()
            .capture_projection_source(4096)
            .map_err(show)?,
        world_revision: owner.editor().revision(),
        table: owner.controlled_table().map_err(show)?.clone(),
    })
}
#[test]
fn discarded_and_stale_recipe_transactions_preserve_all_custody_and_wear() -> Result<(), String> {
    let mut owner = fixture()?;
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    let mut sequence = 0;
    for target in LOGS {
        harvest(&mut owner, &mut progress, &mut sequence, target, 2)?;
    }
    click(&mut owner, 0, ClickButton::Left)?;
    click(&mut owner, 36, ClickButton::Left)?;
    let request = owner.controlled_request().map_err(show)?;
    let before = fingerprint(&owner)?;
    let staged = owner
        .prepare_controlled_inventory(request, ControlledAction::TakeRecipe)
        .map_err(show)?;
    assert_eq!(staged.cursor().map(Stack::count), Some(4));
    drop(staged); // Encoder/outbox failure before admission.
    assert_eq!(fingerprint(&owner)?, before);
    let mut wrong_actor = request;
    wrong_actor.actor_revision += 1;
    let mut wrong_menu = request;
    wrong_menu.menu_revision += 1;
    let mut wrong_ledger = request;
    wrong_ledger.resource_revision += 1;
    for stale in [wrong_actor, wrong_menu, wrong_ledger] {
        assert!(
            owner
                .prepare_controlled_inventory(stale, ControlledAction::TakeRecipe)
                .is_err()
        );
        assert_eq!(fingerprint(&owner)?, before);
    }
    let mut stale_menu = request;
    stale_menu.menu_revision += 1;
    assert!(
        owner
            .prepare_controlled_inventory(stale_menu, ControlledAction::TakeRecipe)
            .is_err()
    );
    owner
        .prepare_controlled_inventory(request, ControlledAction::TakeRecipe)
        .map_err(show)?
        .commit();
    let committed = fingerprint(&owner)?;
    assert!(
        owner
            .prepare_controlled_inventory(request, ControlledAction::TakeRecipe)
            .is_err()
    );
    assert_eq!(fingerprint(&owner)?, committed);
    act(&mut owner, ControlledAction::Close)?;
    assert!(owner.cursor().is_none());
    assert!(
        owner.actor().map_err(show)?.inventory.slots()[36..40]
            .iter()
            .all(Option::is_none)
    );
    Ok(())
}
#[test]
fn actual_pickup_rebases_only_unchanged_mining_and_discard_preserves_delayed_proof()
-> Result<(), String> {
    for delayed in [false, true] {
        let mut owner = fixture()?;
        let mut progress = owner.controlled_mining_progress().map_err(show)?;
        owner
            .prepare_controlled_start(&mut progress, 1, LOGS[0])
            .map_err(show)?
            .commit()
            .map_err(show)?;
        ticks(&mut owner, 2)?;
        owner
            .prepare_controlled_harvest(
                &mut progress,
                owner.controlled_request().map_err(show)?,
                Some(2),
                LOGS[0],
            )
            .map_err(show)?
            .commit();
        progress.select_slot(8).map_err(show)?;
        owner
            .prepare_controlled_start(&mut progress, 3, LOGS[1])
            .map_err(show)?
            .commit()
            .map_err(show)?;
        if delayed {
            owner
                .prepare_controlled_pending_finish(&mut progress, 4, LOGS[1])
                .map_err(show)?
                .commit()
                .map_err(show)?;
        }
        let before = fingerprint(&owner)?;
        let attempt = progress.attempt();
        let last = progress.last_sequence();
        let ack = progress.pending_ack();
        let pending = progress.pending_finish();
        let staged = owner
            .prepare_controlled_pickup(&mut progress, owner.controlled_request().map_err(show)?, 1)
            .map_err(show)?;
        assert_eq!(staged.inventory().slots()[0].map(Stack::count), Some(1));
        drop(staged);
        assert_eq!(fingerprint(&owner)?, before);
        assert_eq!(progress.attempt(), attempt);
        assert_eq!(progress.last_sequence(), last);
        assert_eq!(progress.pending_ack(), ack);
        assert_eq!(progress.pending_finish(), pending);
        let request = owner.controlled_request().map_err(show)?;
        owner
            .prepare_controlled_pickup(&mut progress, request, 1)
            .map_err(show)?
            .commit();
        let rebased = progress.attempt().ok_or("active proof lost")?;
        let original = attempt.ok_or("original proof")?;
        assert_eq!(
            rebased.custody().actor_revision,
            original.custody().actor_revision + 1
        );
        assert_eq!(rebased.ready_at(), original.ready_at());
        assert_eq!(rebased.completion_at(), original.completion_at());
        assert_eq!(rebased.started_at(), original.started_at());
        assert_eq!(rebased.held(), original.held());
        assert_eq!(progress.last_sequence(), last);
        assert_eq!(progress.pending_ack(), ack);
        let after = fingerprint(&owner)?;
        assert!(
            owner
                .prepare_controlled_pickup(&mut progress, request, 1)
                .is_err()
        );
        assert_eq!(fingerprint(&owner)?, after);
        ticks(&mut owner, if delayed { 3 } else { 2 })?;
        owner
            .prepare_controlled_harvest(
                &mut progress,
                owner.controlled_request().map_err(show)?,
                if delayed { None } else { Some(4) },
                LOGS[1],
            )
            .map_err(show)?
            .commit();
        assert!(progress.attempt().is_none());
        assert_eq!(owner.controlled_ground().map_err(show)?.len(), 1);
        assert_eq!(owner.controlled_ground().map_err(show)?[0].id, 2);
    }
    // A legitimate merge into the selected held stack does not refresh it.
    let mut owner = fixture()?;
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    let mut sequence = 0;
    harvest(&mut owner, &mut progress, &mut sequence, LOGS[0], 2)?;
    owner
        .prepare_controlled_start(&mut progress, 3, LOGS[1])
        .map_err(show)?
        .commit()
        .map_err(show)?;
    ticks(&mut owner, 2)?;
    owner
        .prepare_controlled_harvest(
            &mut progress,
            owner.controlled_request().map_err(show)?,
            Some(4),
            LOGS[1],
        )
        .map_err(show)?
        .commit();
    owner
        .prepare_controlled_start(&mut progress, 5, LOGS[2])
        .map_err(show)?
        .commit()
        .map_err(show)?;
    let old = progress.attempt();
    owner
        .prepare_controlled_pickup(&mut progress, owner.controlled_request().map_err(show)?, 2)
        .map_err(show)?
        .commit();
    assert_eq!(progress.attempt(), old);
    ticks(&mut owner, 2)?;
    let before = fingerprint(&owner)?;
    assert!(
        owner
            .prepare_controlled_harvest(
                &mut progress,
                owner.controlled_request().map_err(show)?,
                Some(6),
                LOGS[2]
            )
            .is_err()
    );
    assert_eq!(fingerprint(&owner)?, before);
    Ok(())
}
#[test]
fn per_type_restore_refuses_cross_tool_swap_with_identical_material_and_aggregate_remaining_wear()
-> Result<(), String> {
    let mut owner = fixture()?;
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    let mut sequence = 0;
    table_sticks_and_wood_pick(&mut owner, &mut progress, &mut sequence)?;
    for target in &STONE[..3] {
        harvest(&mut owner, &mut progress, &mut sequence, *target, 3)?;
    }
    let mut parts = owner.into_controlled_parts().map_err(|_| "handback")?;
    assert_eq!(
        parts.actor.inventory.slots()[1]
            .and_then(Stack::wear)
            .map(|v| v.maximum() - v.damage()),
        Some(8)
    );
    assert_eq!(parts.actor.inventory.slots()[3].map(Stack::count), Some(3));
    // Wood pick(8wood)+3cobble(3stone), remaining8 -> stone pick(2wood,
    //3stone)+3planks(6wood), also remaining8. Aggregate-only checks miss this.
    parts.actor.inventory.set_slot(1, None).map_err(show)?;
    parts.actor.inventory.set_slot(3, None).map_err(show)?;
    parts
        .actor
        .inventory
        .set_slot(0, Some(Stack::new(items().planks, 6).map_err(show)?))
        .map_err(show)?;
    parts
        .actor
        .inventory
        .set_slot(
            4,
            Some(Stack::tool(
                items().stone_pickaxe,
                ironleaf_sim::inventory::ToolWear::new(11, 19).map_err(show)?,
            )),
        )
        .map_err(show)?;
    assert!(matches!(
        FractionalSurvival::restore_controlled(parts, context(), config()?),
        Err(ControlledError::Resource(
            ironleaf_integration::survival_resources::SurvivalResourceError::WearBudget
        ))
    ));
    Ok(())
}

#[test]
fn retained_table_and_full_inventory_never_drop_custody_or_admit_a_recipe() -> Result<(), String> {
    // A synthetic already-owned checkpoint for capacity rejection, not a fresh
    // progression constructor and not a source grant in any product path.
    let owner = fixture()?;
    let mut parts = owner.into_controlled_parts().map_err(|_| "parts")?;
    for slot in 0..36 {
        parts
            .actor
            .inventory
            .set_slot(slot, Some(Stack::new(items().stick, 64).map_err(show)?))
            .map_err(show)?;
    }
    let mut cells = [None; 9];
    cells[0] = Some(Stack::new(items().planks, 4).map_err(show)?);
    parts.table =
        ironleaf_sim::crafting_grid::OwnedTableInputs::from_cells(cells, 64).map_err(show)?;
    parts
        .ground
        .entries
        .push(ironleaf_sim::ground_items::GroundItem {
            id: 1,
            position: LOGS[0],
            stack: Stack::new(items().log, 1).map_err(show)?,
            available_at: 2,
        });
    parts.ground.next_id = 2;
    parts.resources.source.wood += 2304 + 8 + 8;
    let mut owner =
        FractionalSurvival::restore_controlled(parts, context(), config()?).map_err(show)?;
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    assert_eq!(
        owner.controlled_context().map_err(show)?,
        ControlledMenuContext::RetainedTable
    );
    let before = fingerprint(&owner)?;
    assert!(
        owner
            .prepare_controlled_inventory(
                owner.controlled_request().map_err(show)?,
                ControlledAction::TakeRecipe
            )
            .is_err()
    );
    assert!(
        owner
            .prepare_controlled_inventory(
                owner.controlled_request().map_err(show)?,
                ControlledAction::Close
            )
            .is_err()
    );
    assert!(
        owner
            .prepare_controlled_pickup(&mut progress, owner.controlled_request().map_err(show)?, 1)
            .is_err()
    );
    assert_eq!(fingerprint(&owner)?, before);
    ticks(&mut owner, 2)?;
    assert!(
        owner
            .prepare_controlled_pickup(&mut progress, owner.controlled_request().map_err(show)?, 1)
            .is_err()
    );
    assert_eq!(fingerprint(&owner)?, before);
    click(&mut owner, 41, ClickButton::Left)?;
    assert_eq!(owner.cursor().map(Stack::count), Some(4));
    let before = fingerprint(&owner)?;
    assert!(
        owner
            .prepare_controlled_inventory(
                owner.controlled_request().map_err(show)?,
                ControlledAction::Inventory(InventoryAction::Click {
                    slot: 41,
                    button: ClickButton::Left
                })
            )
            .is_err()
    );
    assert_eq!(fingerprint(&owner)?, before);
    act(
        &mut owner,
        ControlledAction::Inventory(InventoryAction::SwapOffhand { slot: 0 }),
    )?;
    act(&mut owner, ControlledAction::Close)?;
    assert_eq!(
        owner.controlled_context().map_err(show)?,
        ControlledMenuContext::Player
    );
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[0].map(|s| (s.item(), s.count())),
        Some((items().planks, 4))
    );
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[40].map(Stack::count),
        Some(64)
    );
    assert!(owner.controlled_table().map_err(show)?.is_empty());
    let saved = owner.into_controlled_parts().map_err(|_| "parts")?;
    let mut restored =
        FractionalSurvival::restore_controlled(saved, context(), config()?).map_err(show)?;
    click(&mut restored, 0, ClickButton::Left)?;
    let mut progress = restored.controlled_mining_progress().map_err(show)?;
    restored
        .prepare_controlled_pickup(
            &mut progress,
            restored.controlled_request().map_err(show)?,
            1,
        )
        .map_err(show)?
        .commit();
    assert_eq!(
        restored.actor().map_err(show)?.inventory.slots()[0].map(Stack::item),
        Some(items().log)
    );
    assert_eq!(restored.cursor().map(Stack::count), Some(4));
    let before = fingerprint(&restored)?;
    assert!(
        restored
            .prepare_controlled_inventory(
                restored.controlled_request().map_err(show)?,
                ControlledAction::Close
            )
            .is_err()
    );
    assert_eq!(fingerprint(&restored)?, before);
    Ok(())
}
#[test]
fn delayed_partial_pickup_and_foreign_or_stale_proofs_do_not_gain_authority() -> Result<(), String>
{
    let mut parts = fixture()?.into_controlled_parts().map_err(|_| "parts")?;
    parts
        .actor
        .inventory
        .set_slot(0, Some(Stack::new(items().log, 63).map_err(show)?))
        .map_err(show)?;
    for slot in 1..36 {
        parts
            .actor
            .inventory
            .set_slot(slot, Some(Stack::new(items().stick, 64).map_err(show)?))
            .map_err(show)?;
    }
    parts
        .ground
        .entries
        .push(ironleaf_sim::ground_items::GroundItem {
            id: 1,
            position: LOGS[0],
            stack: Stack::new(items().log, 2).map_err(show)?,
            available_at: 2,
        });
    parts.ground.next_id = 2;
    parts.resources.source.wood += 504 + 2240 + 16;
    let mut owner =
        FractionalSurvival::restore_controlled(parts, context(), config()?).map_err(show)?;
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    progress.select_slot(8).map_err(show)?;
    owner
        .prepare_controlled_start(&mut progress, 1, LOGS[1])
        .map_err(show)?
        .commit()
        .map_err(show)?;
    let attempt = progress.attempt();
    let before = fingerprint(&owner)?;
    assert!(
        owner
            .prepare_controlled_pickup(&mut progress, owner.controlled_request().map_err(show)?, 1)
            .is_err()
    );
    assert_eq!(fingerprint(&owner)?, before);
    assert_eq!(progress.attempt(), attempt);
    ticks(&mut owner, 2)?;
    owner
        .prepare_controlled_pickup(&mut progress, owner.controlled_request().map_err(show)?, 1)
        .map_err(show)?
        .commit();
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[0].map(Stack::count),
        Some(64)
    );
    assert_eq!(owner.controlled_ground().map_err(show)?[0].stack.count(), 1);
    let before = fingerprint(&owner)?;
    let attempt = progress.attempt();
    assert!(
        owner
            .prepare_controlled_pickup(&mut progress, owner.controlled_request().map_err(show)?, 1)
            .is_err()
    );
    assert_eq!(fingerprint(&owner)?, before);
    assert_eq!(progress.attempt(), attempt);
    owner
        .prepare_controlled_harvest(
            &mut progress,
            owner.controlled_request().map_err(show)?,
            Some(2),
            LOGS[1],
        )
        .map_err(show)?
        .commit();
    assert_eq!(owner.controlled_ground().map_err(show)?.len(), 2);
    // Another actor's valid attempt is not refreshed by this owner's pickup.
    let foreign = fixture()?;
    let mut foreign_progress = foreign.controlled_mining_progress().map_err(show)?;
    foreign
        .prepare_controlled_start(&mut foreign_progress, 1, LOGS[1])
        .map_err(show)?
        .commit()
        .map_err(show)?;
    let old_foreign = foreign_progress.attempt();
    act(
        &mut owner,
        ControlledAction::Inventory(InventoryAction::SwapOffhand { slot: 0 }),
    )?;
    owner
        .prepare_controlled_pickup(
            &mut foreign_progress,
            owner.controlled_request().map_err(show)?,
            1,
        )
        .map_err(show)?
        .commit();
    assert_eq!(foreign_progress.attempt(), old_foreign);
    // An unrelated menu mutation cannot mint the accounted-pickup refresh.
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    progress.select_slot(8).map_err(show)?;
    owner
        .prepare_controlled_start(&mut progress, 1, LOGS[2])
        .map_err(show)?
        .commit()
        .map_err(show)?;
    let old = progress.attempt();
    click(&mut owner, 1, ClickButton::Left)?;
    assert_eq!(progress.attempt(), old);
    ticks(&mut owner, 2)?;
    assert!(
        owner
            .prepare_controlled_harvest(
                &mut progress,
                owner.controlled_request().map_err(show)?,
                Some(2),
                LOGS[2]
            )
            .is_err()
    );
    Ok(())
}
#[test]
fn hand_mining_cancellation_and_last_tool_use_account_for_destroyed_material_and_wear()
-> Result<(), String> {
    let mut owner = fixture()?;
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    owner
        .prepare_controlled_start(&mut progress, 1, STONE[0])
        .map_err(show)?
        .commit()
        .map_err(show)?;
    ticks(&mut owner, 8)?;
    let before = fingerprint(&owner)?;
    assert!(
        owner
            .prepare_controlled_harvest(
                &mut progress,
                owner.controlled_request().map_err(show)?,
                Some(2),
                STONE[0]
            )
            .is_err()
    );
    assert_eq!(fingerprint(&owner)?, before);
    owner
        .prepare_controlled_cancel(&mut progress, 0, STONE[0])
        .map_err(show)?
        .commit()
        .map_err(show)?;
    ticks(&mut owner, 1)?;
    assert!(
        owner
            .prepare_controlled_harvest(
                &mut progress,
                owner.controlled_request().map_err(show)?,
                Some(2),
                STONE[0]
            )
            .is_err()
    );
    owner
        .prepare_controlled_start(&mut progress, 2, STONE[0])
        .map_err(show)?
        .commit()
        .map_err(show)?;
    ticks(&mut owner, 9)?;
    owner
        .prepare_controlled_harvest(
            &mut progress,
            owner.controlled_request().map_err(show)?,
            Some(3),
            STONE[0],
        )
        .map_err(show)?
        .commit();
    assert!(owner.controlled_ground().map_err(show)?.is_empty());
    assert_eq!(
        owner.controlled_resources().map_err(show)?.destroyed,
        MaterialUnits { wood: 0, stone: 1 }
    );
    let mut parts = owner.into_controlled_parts().map_err(|_| "parts")?;
    parts
        .actor
        .inventory
        .set_slot(
            0,
            Some(Stack::tool(
                items().wooden_pickaxe,
                ironleaf_sim::inventory::ToolWear::new(10, 11).map_err(show)?,
            )),
        )
        .map_err(show)?;
    parts.resources.source.wood += 8;
    parts.resources.tools[0] = ironleaf_integration::survival_resources::ToolBudget {
        issued: 1,
        broken: 0,
        issued_wear: 11,
        spent_wear: 10,
    };
    let mut owner =
        FractionalSurvival::restore_controlled(parts, context(), config()?).map_err(show)?;
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    owner
        .prepare_controlled_start(&mut progress, 1, STONE[1])
        .map_err(show)?
        .commit()
        .map_err(show)?;
    ticks(&mut owner, 3)?;
    let before = fingerprint(&owner)?;
    let attempt = progress.attempt();
    drop(
        owner
            .prepare_controlled_harvest(
                &mut progress,
                owner.controlled_request().map_err(show)?,
                Some(2),
                STONE[1],
            )
            .map_err(show)?,
    );
    assert_eq!(fingerprint(&owner)?, before);
    assert_eq!(progress.attempt(), attempt);
    owner
        .prepare_controlled_harvest(
            &mut progress,
            owner.controlled_request().map_err(show)?,
            Some(2),
            STONE[1],
        )
        .map_err(show)?
        .commit();
    assert_eq!(owner.actor().map_err(show)?.inventory.slots()[0], None);
    assert_eq!(
        owner.controlled_resources().map_err(show)?.tools[0],
        ironleaf_integration::survival_resources::ToolBudget {
            issued: 1,
            broken: 1,
            issued_wear: 11,
            spent_wear: 11
        }
    );
    assert_eq!(
        owner.controlled_resources().map_err(show)?.destroyed,
        MaterialUnits { wood: 8, stone: 1 }
    );
    assert_eq!(
        owner.controlled_ground().map_err(show)?[0].stack.item(),
        items().cobblestone
    );
    Ok(())
}

#[test]
fn every_face_and_hand_changes_one_cell_one_item_including_negative_chunk_edges_and_reopen()
-> Result<(), String> {
    for chunk_x in [-1, 0] {
        for face in 0..6 {
            for offhand in [false, true] {
                let base = chunk_x * 16;
                let support = pos(base + 14, 3, 14);
                let mut entries = Vec::new();
                for x in 0..16 {
                    for z in 0..16 {
                        entries.push((LocalBlockPos { x, y: 0, z }, BlockState(99)));
                    }
                }
                entries.push((LocalBlockPos { x: 14, y: 3, z: 14 }, BlockState(11)));
                entries.sort_by_key(|v| (v.0.x, v.0.y, v.0.z));
                let editor = ChunkEditor::new(
                    ChunkSnapshot {
                        position: ChunkPos { x: chunk_x, z: 0 },
                        default_state: BlockState(0),
                        entries,
                    },
                    4096,
                )
                .map_err(show)?;
                let fresh = FractionalSurvival::new_controlled(
                    editor,
                    ActorState {
                        position: pos(base + 13, 1, 13),
                        inventory: Inventory::new(41, 41, 64).map_err(show)?,
                    },
                    context(),
                    config()?,
                )
                .map_err(show)?;
                let mut parts = fresh.into_controlled_parts().map_err(|_| "parts")?;
                let slot = if offhand { 40 } else { 0 };
                parts
                    .actor
                    .inventory
                    .set_slot(
                        slot,
                        Some(Stack::new(items().cobblestone, 2).map_err(show)?),
                    )
                    .map_err(show)?;
                parts.resources.source.stone += 2;
                let mut owner = FractionalSurvival::restore_controlled(parts, context(), config()?)
                    .map_err(show)?;
                let mut progress = owner.controlled_mining_progress().map_err(show)?;
                let before = owner
                    .editor()
                    .capture_projection_source(4096)
                    .map_err(show)?;
                let request = owner.controlled_request().map_err(show)?;
                let original = fingerprint(&owner)?;
                drop(
                    owner
                        .prepare_controlled_placement(
                            &mut progress,
                            request,
                            1,
                            support,
                            face,
                            offhand,
                        )
                        .map_err(show)?,
                );
                assert_eq!(fingerprint(&owner)?, original);
                assert_eq!(progress.last_sequence(), None);
                owner
                    .prepare_controlled_placement(&mut progress, request, 1, support, face, offhand)
                    .map_err(show)?
                    .commit();
                let after = owner
                    .editor()
                    .capture_projection_source(4096)
                    .map_err(show)?;
                assert_eq!(after.entries.len(), before.entries.len() + 1);
                for (cell, state) in &before.entries {
                    assert_eq!(
                        after.entries.iter().find(|v| v.0 == *cell).map(|v| v.1),
                        Some(*state)
                    );
                }
                let added: Vec<_> = after
                    .entries
                    .iter()
                    .filter(|v| !before.entries.iter().any(|old| old.0 == v.0))
                    .collect();
                assert_eq!(added.len(), 1);
                assert_eq!(added[0].1, BlockState(12));
                assert_eq!(owner.editor().block(support).map_err(show)?, BlockState(11));
                assert_eq!(
                    owner.actor().map_err(show)?.inventory.slots()[slot].map(Stack::count),
                    Some(1)
                );
                let committed = fingerprint(&owner)?;
                if face == 5 {
                    let edge_support = pos(base + 15, 3, 14);
                    let current = owner.controlled_request().map_err(show)?;
                    assert!(
                        owner
                            .prepare_controlled_placement(
                                &mut progress,
                                current,
                                2,
                                edge_support,
                                5,
                                offhand
                            )
                            .is_err()
                    );
                    assert_eq!(fingerprint(&owner)?, committed);
                }
                assert!(
                    owner
                        .prepare_controlled_placement(
                            &mut progress,
                            request,
                            1,
                            support,
                            face,
                            offhand
                        )
                        .is_err()
                );
                assert_eq!(fingerprint(&owner)?, committed);
                let parts = owner.into_controlled_parts().map_err(|_| "parts")?;
                let restored = FractionalSurvival::restore_controlled(parts, context(), config()?)
                    .map_err(show)?;
                assert_eq!(
                    restored
                        .editor()
                        .capture_projection_source(4096)
                        .map_err(show)?,
                    after
                );
                assert_eq!(
                    restored.actor().map_err(show)?.inventory.slots()[slot].map(Stack::count),
                    Some(1)
                );
            }
        }
    }
    Ok(())
}
#[test]
fn exact_fractional_motion_and_ground_clock_survive_explicit_profile_restore() -> Result<(), String>
{
    let mut owner = fixture()?;
    let profile =
        ironleaf_sim::player_motion::MotionProfile::new(0.42, 0.08, 0.98, 1.2).map_err(show)?;
    owner.enable_motion(profile).map_err(show)?;
    owner
        .prepare_motion_controls(ironleaf_sim::ground_locomotion::GroundControls {
            jump_requested: true,
            ..Default::default()
        })
        .map_err(show)?
        .commit();
    let actor_revision = owner.actor().map_err(show)?.revision;
    let world_revision = owner.editor().revision();
    owner
        .prepare_motion_step(actor_revision, world_revision, 1, [0.1, 0.0], 256)
        .map_err(show)?
        .commit();
    let motion = owner.motion_snapshot().ok_or("motion")?;
    assert!(!motion.grounded);
    assert!(motion.position[1] > 1.0);
    assert_eq!(owner.controlled_tick().map_err(show)?, 1);
    assert!(owner.prepare_controlled_tick(2).is_err());
    let parts = owner.into_controlled_parts().map_err(|_| "parts")?;
    let mut restored =
        FractionalSurvival::restore_controlled_with_motion(parts, context(), config()?, profile)
            .map_err(show)?;
    assert_eq!(restored.motion_snapshot(), Some(motion));
    assert_eq!(restored.motion_tick(), Some(1));
    assert_eq!(restored.controlled_tick().map_err(show)?, 1);
    let revision = restored.actor().map_err(show)?.revision;
    let world = restored.editor().revision();
    let before = restored.motion_snapshot();
    assert!(
        restored
            .prepare_motion_step(revision, world, 1, [0.1, 0.0], 256)
            .is_err()
    );
    assert_eq!(restored.motion_snapshot(), before);
    restored
        .prepare_motion_step(revision, world, 2, [0.1, 0.0], 256)
        .map_err(show)?
        .commit();
    assert_eq!(restored.controlled_tick().map_err(show)?, 2);
    assert_eq!(restored.motion_tick(), Some(2));
    Ok(())
}
