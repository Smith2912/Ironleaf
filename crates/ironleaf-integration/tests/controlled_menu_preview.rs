//! Original semantic preview tests. Authored source only; compilation/execution
//! await allocation. No native menu/codec or durable persistence claim.
use ironleaf_integration::{
    actors::ActorState,
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::{
        ControlledAction, ControlledError, ControlledMenuContext, ControlledMiningRules,
        ControlledRequest, ControlledSurvivalConfig, FractionalSurvival,
    },
    mining_progress::{MiningProgress, MiningTiming},
    survival_resources::{MaterialUnits, SurvivalResourceProfile, SurvivalResourceSnapshot},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    crafting::{MatchedRecipe, Recipe, RecipeRules, SurvivalItems},
    crafting_grid::OwnedTableInputs,
    ground_items::GroundItemsSnapshot,
    inventory::{ClickButton, Inventory, InventoryAction, InventorySession, ItemId, Stack},
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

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
            log: MiningTiming::new(1, 1).map_err(show)?,
            wooden_stone: MiningTiming::new(3, 2).map_err(show)?,
            stone_stone: MiningTiming::new(3, 1).map_err(show)?,
            pickup_delay: 0,
        }),
    )
}
fn fresh() -> Result<FractionalSurvival, String> {
    let mut entries = Vec::new();
    for x in 0..16 {
        for z in 0..16 {
            entries.push((LocalBlockPos { x, y: 0, z }, BlockState(99)));
        }
    }
    // Original finite world source: two logs plus one table = wood24.
    for (x, z, state) in [(7, 8, 10), (8, 7, 10), (8, 9, 14)] {
        entries.push((LocalBlockPos { x, y: 1, z }, BlockState(state)));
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
fn click_action(slot: usize, button: ClickButton) -> ControlledAction {
    ControlledAction::Inventory(InventoryAction::Click { slot, button })
}
fn click(owner: &mut FractionalSurvival, slot: usize, button: ClickButton) -> Result<(), String> {
    act(owner, click_action(slot, button))
}
fn earned_logs() -> Result<(FractionalSurvival, MiningProgress, i32), String> {
    let mut owner = fresh()?;
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    let mut sequence = 0;
    for target in [pos(7, 1, 8), pos(8, 1, 7)] {
        sequence += 1;
        owner
            .prepare_controlled_start(&mut progress, sequence, target)
            .map_err(show)?
            .commit()
            .map_err(show)?;
        owner
            .prepare_controlled_tick(owner.controlled_tick().map_err(show)? + 1)
            .map_err(show)?
            .commit();
        sequence += 1;
        owner
            .prepare_controlled_harvest(
                &mut progress,
                owner.controlled_request().map_err(show)?,
                Some(sequence),
                target,
            )
            .map_err(show)?
            .commit();
        let id = owner
            .controlled_ground()
            .map_err(show)?
            .last()
            .ok_or("drop")?
            .id;
        owner
            .prepare_controlled_pickup(&mut progress, owner.controlled_request().map_err(show)?, id)
            .map_err(show)?
            .commit();
    }
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[0].map(|s| (s.item(), s.count())),
        Some((items().log, 2))
    );
    assert_eq!(
        owner.controlled_resources().map_err(show)?.source,
        MaterialUnits { wood: 24, stone: 0 }
    );
    Ok((owner, progress, sequence))
}
fn player_logs(owner: &mut FractionalSurvival) -> Result<(), String> {
    click(owner, 0, ClickButton::Left)?;
    click(owner, 36, ClickButton::Left)
}
fn table_logs(owner: &mut FractionalSurvival) -> Result<(), String> {
    act(owner, ControlledAction::OpenTable(pos(8, 1, 9)))?;
    click(owner, 0, ClickButton::Left)?;
    click(owner, 41, ClickButton::Left)
}
fn planks_preview(value: Option<MatchedRecipe>) -> Result<(), String> {
    let value = value.ok_or("expected planks preview")?;
    assert_eq!(value.recipe, Recipe::Planks);
    assert_eq!(
        (value.output.item(), value.output.count()),
        (items().planks, 4)
    );
    assert_eq!(value.output.wear(), None);
    assert_eq!(
        value.consumed,
        [true, false, false, false, false, false, false, false, false]
    );
    Ok(())
}
#[derive(Debug, PartialEq)]
struct Seen {
    request: ControlledRequest,
    context: ControlledMenuContext,
    inventory: Inventory,
    menu: InventorySession,
    table: OwnedTableInputs,
    resources: SurvivalResourceSnapshot,
    ground: GroundItemsSnapshot,
    world: ChunkSnapshot,
    world_revision: u64,
    position: [f64; 3],
    actions: u16,
    preview: Option<MatchedRecipe>,
}
fn seen(owner: &FractionalSurvival) -> Result<Seen, String> {
    let view = owner.borrow_controlled_snapshot().map_err(show)?;
    Ok(Seen {
        request: owner.controlled_request().map_err(show)?,
        context: view.context(),
        inventory: view.actor().inventory.clone(),
        menu: view.menu().clone(),
        table: view.table().clone(),
        resources: view.resources(),
        ground: view.ground().try_snapshot().map_err(show)?,
        world: view.world().capture_projection_source(4096).map_err(show)?,
        world_revision: view.world().revision(),
        position: owner.position(),
        actions: owner.accepted_actions(),
        preview: view.recipe_preview().map_err(show)?,
    })
}

#[test]
fn player_candidate_creation_removal_discard_and_consumed_vs_remaining_result() -> Result<(), String>
{
    let (mut owner, _, _) = earned_logs()?;
    assert_eq!(
        owner.borrow_controlled_snapshot().map_err(show)?.context(),
        ControlledMenuContext::Player
    );
    assert_eq!(owner.controlled_recipe_preview().map_err(show)?, None);
    click(&mut owner, 0, ClickButton::Left)?;
    let before = seen(&owner)?;
    {
        let candidate = owner
            .prepare_controlled_inventory(before.request, click_action(36, ClickButton::Left))
            .map_err(show)?;
        assert_eq!(candidate.context(), ControlledMenuContext::Player);
        assert_eq!(candidate.matched(), None);
        planks_preview(candidate.recipe_preview().map_err(show)?)?;
        assert_eq!(candidate.inventory().slots()[36].map(Stack::count), Some(2));
        drop(candidate);
    }
    assert_eq!(seen(&owner)?, before);
    owner
        .prepare_controlled_inventory(before.request, click_action(36, ClickButton::Left))
        .map_err(show)?
        .commit();
    planks_preview(owner.controlled_recipe_preview().map_err(show)?)?;
    let before = seen(&owner)?;
    {
        let candidate = owner
            .prepare_controlled_inventory(before.request, click_action(36, ClickButton::Left))
            .map_err(show)?;
        assert_eq!(candidate.recipe_preview().map_err(show)?, None);
        assert_eq!(
            candidate.cursor().map(|s| (s.item(), s.count())),
            Some((items().log, 2))
        );
        drop(candidate);
    }
    assert_eq!(seen(&owner)?, before);
    {
        let candidate = owner
            .prepare_controlled_inventory(before.request, ControlledAction::TakeRecipe)
            .map_err(show)?;
        planks_preview(candidate.matched())?;
        planks_preview(candidate.recipe_preview().map_err(show)?)?;
        assert_eq!(candidate.inventory().slots()[36].map(Stack::count), Some(1));
        assert_eq!(candidate.cursor().map(Stack::count), Some(4));
        drop(candidate);
    }
    assert_eq!(seen(&owner)?, before);
    owner
        .prepare_controlled_inventory(before.request, ControlledAction::TakeRecipe)
        .map_err(show)?
        .commit();
    planks_preview(
        owner
            .borrow_controlled_snapshot()
            .map_err(show)?
            .recipe_preview()
            .map_err(show)?,
    )?;
    let request = owner.controlled_request().map_err(show)?;
    let candidate = owner
        .prepare_controlled_inventory(request, ControlledAction::TakeRecipe)
        .map_err(show)?;
    planks_preview(candidate.matched())?;
    assert_eq!(candidate.recipe_preview().map_err(show)?, None);
    assert!(candidate.inventory().slots()[36].is_none());
    assert_eq!(
        candidate.cursor().map(|s| (s.item(), s.count())),
        Some((items().planks, 8))
    );
    candidate.commit();
    assert_eq!(owner.controlled_recipe_preview().map_err(show)?, None);
    let after = seen(&owner)?;
    assert!(matches!(
        owner.prepare_controlled_inventory(request, ControlledAction::TakeRecipe),
        Err(ControlledError::Stale)
    ));
    assert_eq!(seen(&owner)?, after);
    assert_eq!(after.resources.source, MaterialUnits { wood: 24, stone: 0 });
    assert_eq!(after.resources.destroyed, MaterialUnits::default());
    Ok(())
}

#[test]
fn same_materials_distinguish_player_grid_from_table_candidate_pickaxe() -> Result<(), String> {
    let (mut owner, _, _) = earned_logs()?;
    player_logs(&mut owner)?;
    act(&mut owner, ControlledAction::QuickTakeRecipe)?;
    act(&mut owner, ControlledAction::QuickTakeRecipe)?;
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[0].map(Stack::count),
        Some(8)
    );
    click(&mut owner, 0, ClickButton::Left)?;
    for slot in [36, 38] {
        click(&mut owner, slot, ClickButton::Right)?;
    }
    click(&mut owner, 0, ClickButton::Left)?;
    act(&mut owner, ControlledAction::QuickTakeRecipe)?;
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[0].map(Stack::count),
        Some(6)
    );
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[1].map(|s| (s.item(), s.count())),
        Some((items().stick, 4))
    );
    click(&mut owner, 0, ClickButton::Left)?;
    for slot in [36, 37, 38] {
        click(&mut owner, slot, ClickButton::Right)?;
    }
    click(&mut owner, 0, ClickButton::Left)?;
    assert_eq!(
        owner.controlled_context().map_err(show)?,
        ControlledMenuContext::Player
    );
    assert_eq!(owner.controlled_recipe_preview().map_err(show)?, None);
    act(&mut owner, ControlledAction::Close)?;
    act(&mut owner, ControlledAction::OpenTable(pos(8, 1, 9)))?;
    click(&mut owner, 0, ClickButton::Left)?;
    for slot in [41, 42, 43] {
        click(&mut owner, slot, ClickButton::Right)?;
    }
    click(&mut owner, 0, ClickButton::Left)?;
    click(&mut owner, 1, ClickButton::Left)?;
    click(&mut owner, 45, ClickButton::Right)?;
    let before = seen(&owner)?;
    assert_eq!(before.preview, None);
    {
        let candidate = owner
            .prepare_controlled_inventory(before.request, click_action(48, ClickButton::Right))
            .map_err(show)?;
        assert_eq!(
            candidate.context(),
            ControlledMenuContext::Table(pos(8, 1, 9))
        );
        assert_eq!(candidate.matched(), None);
        let preview = candidate
            .recipe_preview()
            .map_err(show)?
            .ok_or("wood pick preview")?;
        assert_eq!(preview.recipe, Recipe::WoodenPickaxe);
        assert_eq!(
            (preview.output.item(), preview.output.count()),
            (items().wooden_pickaxe, 1)
        );
        assert_eq!(
            preview.output.wear().map(|w| (w.damage(), w.maximum())),
            Some((0, 11))
        );
        assert_eq!(
            preview.consumed,
            [true, true, true, false, true, false, false, true, false]
        );
        drop(candidate);
    }
    assert_eq!(seen(&owner)?, before);
    owner
        .prepare_controlled_inventory(before.request, click_action(48, ClickButton::Right))
        .map_err(show)?
        .commit();
    click(&mut owner, 1, ClickButton::Left)?;
    let before = seen(&owner)?;
    let candidate = owner
        .prepare_controlled_inventory(before.request, ControlledAction::TakeRecipe)
        .map_err(show)?;
    assert_eq!(
        candidate.matched().map(|m| m.recipe),
        Some(Recipe::WoodenPickaxe)
    );
    assert_eq!(candidate.recipe_preview().map_err(show)?, None);
    assert!(candidate.table().is_empty());
    drop(candidate);
    assert_eq!(seen(&owner)?, before);
    owner
        .prepare_controlled_inventory(before.request, ControlledAction::TakeRecipe)
        .map_err(show)?
        .commit();
    let after = seen(&owner)?;
    assert_eq!(after.preview, None);
    assert_eq!(
        after.menu.cursor().map(|s| (s.item(), s.count())),
        Some((items().wooden_pickaxe, 1))
    );
    assert_eq!(
        after.inventory.slots()[0].map(|s| (s.item(), s.count())),
        Some((items().planks, 3))
    );
    assert_eq!(
        after.inventory.slots()[1].map(|s| (s.item(), s.count())),
        Some((items().stick, 2))
    );
    assert_eq!(after.resources.source, MaterialUnits { wood: 24, stone: 0 });
    Ok(())
}

#[test]
fn retained_table_preview_never_reacquires_result_permission_on_withdrawal() -> Result<(), String> {
    let (mut owner, _, _) = earned_logs()?;
    table_logs(&mut owner)?;
    planks_preview(owner.controlled_recipe_preview().map_err(show)?)?;
    let before = seen(&owner)?;
    let parts = owner
        .into_controlled_parts()
        .map_err(|_| "typed handback")?;
    let mut owner =
        FractionalSurvival::restore_controlled(parts, context(), config()?).map_err(show)?;
    let retained = seen(&owner)?;
    assert_eq!(retained.context, ControlledMenuContext::RetainedTable);
    assert_eq!(retained.preview, None);
    assert_eq!(retained.inventory, before.inventory);
    assert_eq!(retained.table, before.table);
    assert_eq!(retained.menu.cursor(), before.menu.cursor());
    assert_eq!(retained.resources, before.resources);
    assert_eq!(retained.ground, before.ground);
    assert_eq!(retained.world, before.world);
    assert_ne!(retained.request, before.request);
    assert!(matches!(
        owner.prepare_controlled_inventory(retained.request, ControlledAction::TakeRecipe),
        Err(ControlledError::Table)
    ));
    {
        let candidate = owner
            .prepare_controlled_inventory(retained.request, click_action(41, ClickButton::Right))
            .map_err(show)?;
        assert_eq!(candidate.context(), ControlledMenuContext::RetainedTable);
        assert_eq!(candidate.table().cells()[0].map(Stack::count), Some(1));
        assert_eq!(candidate.cursor().map(Stack::count), Some(1));
        assert_eq!(candidate.recipe_preview().map_err(show)?, None);
        drop(candidate);
    }
    assert_eq!(seen(&owner)?, retained);
    owner
        .prepare_controlled_inventory(retained.request, click_action(41, ClickButton::Right))
        .map_err(show)?
        .commit();
    assert_eq!(owner.controlled_recipe_preview().map_err(show)?, None);
    act(&mut owner, ControlledAction::Close)?;
    assert_eq!(
        owner.controlled_context().map_err(show)?,
        ControlledMenuContext::Player
    );
    assert_eq!(owner.controlled_recipe_preview().map_err(show)?, None);
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[0].map(|s| (s.item(), s.count())),
        Some((items().log, 2))
    );
    Ok(())
}

#[test]
fn unreachable_table_current_and_candidate_previews_remain_empty() -> Result<(), String> {
    let (mut owner, _, _) = earned_logs()?;
    table_logs(&mut owner)?;
    for x in [9.5, 10.5, 11.5, 12.5] {
        owner
            .move_to(owner.actor().map_err(show)?.revision, [x, 1.0, 8.5])
            .map_err(show)?;
    }
    let before = seen(&owner)?;
    assert_eq!(before.context, ControlledMenuContext::Table(pos(8, 1, 9)));
    assert_eq!(before.preview, None);
    assert_eq!(before.table.cells()[0].map(Stack::count), Some(2));
    assert!(matches!(
        owner.prepare_controlled_inventory(before.request, ControlledAction::TakeRecipe),
        Err(ControlledError::Table)
    ));
    let candidate = owner
        .prepare_controlled_inventory(before.request, click_action(41, ClickButton::Right))
        .map_err(show)?;
    assert_eq!(candidate.table().cells()[0].map(Stack::count), Some(1));
    assert_eq!(candidate.recipe_preview().map_err(show)?, None);
    drop(candidate);
    assert_eq!(seen(&owner)?, before);
    Ok(())
}

#[test]
fn candidate_world_table_removal_revokes_preview_before_commit_and_discard_restores_it()
-> Result<(), String> {
    let (mut owner, mut progress, mut sequence) = earned_logs()?;
    table_logs(&mut owner)?;
    let target = pos(8, 1, 9);
    sequence += 1;
    owner
        .prepare_controlled_start(&mut progress, sequence, target)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    owner
        .prepare_controlled_tick(owner.controlled_tick().map_err(show)? + 1)
        .map_err(show)?
        .commit();
    let before = seen(&owner)?;
    planks_preview(before.preview)?;
    sequence += 1;
    {
        let candidate = owner
            .prepare_controlled_harvest(&mut progress, before.request, Some(sequence), target)
            .map_err(show)?;
        assert_eq!(candidate.context(), ControlledMenuContext::Table(target));
        assert_eq!(candidate.table().cells()[0].map(Stack::count), Some(2));
        assert_eq!(candidate.matched(), None);
        assert_eq!(candidate.recipe_preview().map_err(show)?, None);
        assert_eq!(candidate.ground().len(), 1);
        assert_eq!(candidate.ground()[0].stack.item(), items().table);
        drop(candidate);
    }
    assert_eq!(seen(&owner)?, before);
    assert_eq!(progress.last_sequence(), Some(sequence - 1));
    owner
        .prepare_controlled_harvest(&mut progress, before.request, Some(sequence), target)
        .map_err(show)?
        .commit();
    let after = seen(&owner)?;
    assert_eq!(after.preview, None);
    assert_eq!(after.table, before.table);
    assert_eq!(owner.editor().block(target).map_err(show)?, BlockState(0));
    assert_eq!(after.resources.source, MaterialUnits { wood: 24, stone: 0 });
    assert_eq!(after.resources.destroyed, MaterialUnits::default());
    assert!(matches!(
        owner.prepare_controlled_inventory(after.request, ControlledAction::TakeRecipe),
        Err(ControlledError::Table)
    ));
    assert_eq!(seen(&owner)?, after);
    Ok(())
}
