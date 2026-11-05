//! Original actual-owner borrow tests; no native or disk qualification claim.
use ironleaf_integration::{
    actors::{ActorHandle, ActorState},
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::{
        ControlledAction, ControlledError, ControlledMenuContext, ControlledMiningRules,
        ControlledRequest, ControlledSurvivalConfig, FractionalSurvival,
    },
    mining_progress::{MiningProgress, MiningTiming},
    survival_resources::{SurvivalResourceProfile, SurvivalResourceSnapshot},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    crafting::{RecipeRules, SurvivalItems},
    crafting_grid::OwnedTableInputs,
    ground_items::GroundItemsSnapshot,
    inventory::{ClickButton, Inventory, InventoryAction, InventorySession, ItemId, Stack},
    player_motion::{MotionProfile, MotionSnapshot},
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
    Ok(ControlledSurvivalConfig::new(
        SurvivalResourceProfile::new(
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
        .map_err(show)?,
    )
    .with_mining(ControlledMiningRules {
        log: MiningTiming::new(1, 1).map_err(show)?,
        wooden_stone: MiningTiming::new(3, 2).map_err(show)?,
        stone_stone: MiningTiming::new(3, 1).map_err(show)?,
        pickup_delay: 0,
    }))
}
fn editor() -> Result<ChunkEditor, String> {
    let mut entries = Vec::new();
    for x in 0..16 {
        for z in 0..16 {
            entries.push((LocalBlockPos { x, y: 0, z }, BlockState(99)));
        }
    }
    for (x, z, state) in [(7, 8, 10), (8, 7, 10), (9, 8, 11)] {
        entries.push((LocalBlockPos { x, y: 1, z }, BlockState(state)));
    }
    entries.sort_by_key(|v| (v.0.x, v.0.y, v.0.z));
    ChunkEditor::new(
        ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: BlockState(0),
            entries,
        },
        4096,
    )
    .map_err(show)
}
fn fixture() -> Result<FractionalSurvival, String> {
    FractionalSurvival::new_controlled(
        editor()?,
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
fn mine_and_pickup(
    owner: &mut FractionalSurvival,
    progress: &mut MiningProgress,
    sequence: &mut i32,
    target: BlockPos,
) -> Result<ActorHandle, String> {
    *sequence += 1;
    owner
        .prepare_controlled_start(progress, *sequence, target)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    let handle = progress.attempt().ok_or("attempt")?.actor();
    owner
        .prepare_controlled_tick(owner.controlled_tick().map_err(show)? + 1)
        .map_err(show)?
        .commit();
    *sequence += 1;
    owner
        .prepare_controlled_harvest(
            progress,
            owner.controlled_request().map_err(show)?,
            Some(*sequence),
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
        .prepare_controlled_pickup(progress, owner.controlled_request().map_err(show)?, id)
        .map_err(show)?
        .commit();
    Ok(handle)
}
#[derive(Debug, PartialEq)]
struct Observed {
    request: ControlledRequest,
    position: BlockPos,
    actor_revision: u64,
    inventory: Inventory,
    menu: InventorySession,
    table: OwnedTableInputs,
    ground: GroundItemsSnapshot,
    resources: SurvivalResourceSnapshot,
    motion: Option<MotionSnapshot>,
    world: ChunkSnapshot,
    world_revision: u64,
    generation: Option<u64>,
    actions: u32,
}
fn observe(owner: &FractionalSurvival) -> Result<Observed, String> {
    let view = owner.borrow_controlled_snapshot().map_err(show)?;
    let actor = view.actor();
    // Allocations below are the test consumer's explicit bounded owned capture,
    // not guard construction. The source stays shared through the whole work.
    Ok(Observed {
        request: owner.controlled_request().map_err(show)?,
        position: actor.position,
        actor_revision: actor.revision,
        inventory: actor.inventory.clone(),
        menu: view.menu().clone(),
        table: view.table().clone(),
        ground: view.ground().try_snapshot().map_err(show)?,
        resources: view.resources(),
        motion: view.motion(),
        world: view.world().capture_projection_source(4096).map_err(show)?,
        world_revision: view.world().revision(),
        generation: view.world().persisted_generation(),
        actions: owner.accepted_actions(),
    })
}

#[test]
fn bounded_capture_failure_keeps_live_actor_cursor_inputs_ids_and_next_action() -> Result<(), String>
{
    let mut owner = fixture()?;
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    let mut sequence = 0;
    let handle = mine_and_pickup(&mut owner, &mut progress, &mut sequence, pos(7, 1, 8))?;
    assert_eq!(
        mine_and_pickup(&mut owner, &mut progress, &mut sequence, pos(8, 1, 7))?,
        handle
    );
    for slot in [0, 36] {
        act(
            &mut owner,
            ControlledAction::Inventory(InventoryAction::Click {
                slot,
                button: ClickButton::Left,
            }),
        )?;
    }
    act(&mut owner, ControlledAction::TakeRecipe)?;
    let before = observe(&owner)?;
    let view = owner.borrow_controlled_snapshot().map_err(show)?;
    assert_eq!(view.ground().next_id(), 3);
    assert!(view.ground().items().is_empty());
    assert_eq!(view.ground().tick(), 2);
    assert_eq!(
        view.menu().cursor().map(|s| (s.item(), s.count())),
        Some((items().planks, 4))
    );
    assert_eq!(
        view.actor().inventory.slots()[36].map(|s| (s.item(), s.count())),
        Some((items().log, 1))
    );
    assert!(std::ptr::eq(
        view.actor().inventory,
        owner.actor().map_err(show)?.inventory
    ));
    assert!(std::ptr::eq(view.world(), owner.editor()));
    assert!(view.world().capture_projection_source(0).is_err()); // Real quota refusal.
    assert_eq!(view.actor().revision, before.actor_revision);
    assert_eq!(view.resources(), before.resources);
    drop(view);
    assert_eq!(observe(&owner)?, before);
    // Same connection/menu/actor lineage remains usable after the failed work.
    act(
        &mut owner,
        ControlledAction::Inventory(InventoryAction::Click {
            slot: 0,
            button: ClickButton::Left,
        }),
    )?;
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[0].map(Stack::count),
        Some(4)
    );
    sequence += 1;
    owner
        .prepare_controlled_start(&mut progress, sequence, pos(9, 1, 8))
        .map_err(show)?
        .commit()
        .map_err(show)?;
    assert_eq!(progress.attempt().ok_or("next attempt")?.actor(), handle);
    Ok(())
}
#[test]
fn retained_table_and_cursor_are_borrowed_once_without_reopening_a_menu() -> Result<(), String> {
    let mut parts = fixture()?.into_controlled_parts().map_err(|_| "parts")?;
    // Synthetic already-owned recovery checkpoint, not a fresh item grant path.
    let mut cells = [None; 9];
    cells[8] = Some(Stack::new(items().planks, 1).map_err(show)?);
    parts.table = OwnedTableInputs::from_cells(cells, 64).map_err(show)?;
    parts.cursor = InventorySession::with_cursor(Some(Stack::new(items().stick, 1).map_err(show)?));
    parts.resources.source.wood += 3;
    let mut owner =
        FractionalSurvival::restore_controlled(parts, context(), config()?).map_err(show)?;
    let before = observe(&owner)?;
    let request = owner.controlled_request().map_err(show)?;
    let first = owner.borrow_controlled_snapshot().map_err(show)?;
    let second = owner.borrow_controlled_snapshot().map_err(show)?;
    assert!(std::ptr::eq(first.table(), second.table()));
    assert!(std::ptr::eq(first.menu(), second.menu()));
    assert!(std::ptr::eq(first.ground(), second.ground()));
    assert_eq!(first.table().cells().iter().flatten().count(), 1);
    assert_eq!(first.menu().cursor().map(Stack::count), Some(1));
    assert!(first.actor().inventory.slots().iter().all(Option::is_none));
    assert_eq!(
        first
            .world()
            .capture_projection_source(4096)
            .map_err(show)?,
        before.world
    );
    drop(first);
    drop(second);
    assert_eq!(observe(&owner)?, before);
    assert_eq!(owner.controlled_request().map_err(show)?, request);
    assert_eq!(
        owner.controlled_context().map_err(show)?,
        ControlledMenuContext::RetainedTable
    );
    assert!(
        act(
            &mut owner,
            ControlledAction::Inventory(InventoryAction::Click {
                slot: 49,
                button: ClickButton::Left,
            }),
        )
        .is_err(),
        "incompatible cursor must not replace retained table custody"
    );
    assert_eq!(observe(&owner)?, before);
    act(&mut owner, ControlledAction::Close)?;
    assert!(owner.cursor().is_none());
    assert!(owner.controlled_table().map_err(show)?.is_empty());
    Ok(())
}
#[test]
fn exact_live_motion_clock_and_next_id_survive_failed_and_successful_view_work()
-> Result<(), String> {
    let mut owner = fixture()?;
    let profile = MotionProfile::new(0.42, 0.08, 0.98, 1.2).map_err(show)?;
    owner.enable_motion(profile).map_err(show)?;
    owner
        .prepare_motion_controls(ironleaf_sim::ground_locomotion::GroundControls {
            jump_requested: true,
            ..Default::default()
        })
        .map_err(show)?
        .commit();
    let actor = owner.actor().map_err(show)?.revision;
    let world = owner.editor().revision();
    owner
        .prepare_motion_step(actor, world, 1, [0.1, 0.0], 256)
        .map_err(show)?
        .commit();
    let before = observe(&owner)?;
    let view = owner.borrow_controlled_snapshot().map_err(show)?;
    assert_eq!(view.motion(), before.motion);
    assert_eq!(view.ground().tick(), 1);
    assert_eq!(view.ground().next_id(), 1);
    assert!(!view.motion().ok_or("motion")?.grounded);
    assert!(view.world().capture_projection_source(1).is_err());
    assert_eq!(
        view.world().capture_projection_source(4096).map_err(show)?,
        before.world
    );
    drop(view);
    assert_eq!(observe(&owner)?, before);
    owner
        .prepare_motion_step(actor, world, 2, [0.1, 0.0], 256)
        .map_err(show)?
        .commit();
    assert_eq!(owner.controlled_tick().map_err(show)?, 2);
    assert_eq!(owner.motion_tick(), Some(2));
    Ok(())
}
#[test]
fn noncontrolled_refusal_leaves_the_same_legacy_owner_usable() -> Result<(), String> {
    let mut inventory = Inventory::new(1, 1, 8).map_err(show)?;
    inventory
        .set_slot(0, Some(Stack::new(ItemId(23), 8).map_err(show)?))
        .map_err(show)?;
    let mut owner = FractionalSurvival::new(
        editor()?,
        ActorState {
            position: pos(8, 1, 8),
            inventory,
        },
        context(),
        BlockState(99),
        ItemId(23),
    )
    .map_err(show)?;
    let before = (
        owner.actor().map_err(show)?.inventory.clone(),
        owner.actor().map_err(show)?.revision,
        owner
            .editor()
            .capture_projection_source(4096)
            .map_err(show)?,
        owner.position(),
    );
    assert!(matches!(
        owner.borrow_controlled_snapshot(),
        Err(ControlledError::Mode)
    ));
    assert_eq!(
        (
            owner.actor().map_err(show)?.inventory.clone(),
            owner.actor().map_err(show)?.revision,
            owner
                .editor()
                .capture_projection_source(4096)
                .map_err(show)?,
            owner.position()
        ),
        before
    );
    owner
        .prepare_inventory(InventoryAction::Click {
            slot: 0,
            button: ClickButton::Right,
        })
        .map_err(show)?
        .commit();
    assert_eq!(owner.cursor().map(Stack::count), Some(4));
    Ok(())
}
