//! Original same-owner host custody seam tests; synthetic policy, no native or disk claim.
use ironleaf_host::slice::SliceHost;
use ironleaf_integration::{
    actors::{ActorHandle, ActorState},
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::{
        ControlledAction, ControlledError, ControlledMiningRules, ControlledRequest,
        ControlledSurvivalConfig, FractionalSurvival,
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
fn act(owner: &mut SliceHost, action: ControlledAction) -> Result<(), String> {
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
fn observe(owner: &SliceHost) -> Result<Observed, String> {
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

fn adopt(owner: FractionalSurvival) -> Result<SliceHost, String> {
    SliceHost::from_controlled_owner(owner).map_err(|_| "controlled adoption".into())
}
fn click(host: &mut SliceHost, slot: usize, button: ClickButton) -> Result<(), String> {
    act(
        host,
        ControlledAction::Inventory(InventoryAction::Click { slot, button }),
    )
}

#[test]
fn gathered_log_recipe_uses_original_guard_and_keeps_owner_on_discard_and_stale_request()
-> Result<(), String> {
    let mut owner = fixture()?;
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    let mut sequence = 0;
    let handle = mine_and_pickup(&mut owner, &mut progress, &mut sequence, pos(7, 1, 8))?;
    assert_eq!(
        mine_and_pickup(&mut owner, &mut progress, &mut sequence, pos(8, 1, 7))?,
        handle
    );
    let request = owner.controlled_request().map_err(show)?;
    let inventory_address = owner.actor().map_err(show)?.inventory as *const Inventory;
    let mut host = adopt(owner)?;
    assert_eq!(host.controlled_request().map_err(show)?, request);
    assert_eq!(
        host.actor().map_err(show)?.inventory as *const Inventory,
        inventory_address
    );
    assert_eq!(
        host.actor().map_err(show)?.inventory.slots()[0].map(Stack::count),
        Some(2)
    );
    click(&mut host, 0, ClickButton::Left)?;
    click(&mut host, 36, ClickButton::Left)?;
    let before = observe(&host)?;
    assert_eq!(
        host.controlled_recipe_preview()
            .map_err(show)?
            .map(|v| (v.output.item(), v.output.count())),
        Some((items().planks, 4))
    );
    let prepared = host
        .prepare_controlled_inventory(before.request, ControlledAction::TakeRecipe)
        .map_err(show)?;
    assert_eq!(
        prepared.cursor().map(|s| (s.item(), s.count())),
        Some((items().planks, 4))
    );
    assert_eq!(prepared.inventory().slots()[36].map(Stack::count), Some(1));
    drop(prepared); // Complete output admission has not happened.
    assert_eq!(observe(&host)?, before);
    host.prepare_controlled_inventory(before.request, ControlledAction::TakeRecipe)
        .map_err(show)?
        .commit();
    assert_eq!(
        host.cursor().map(|s| (s.item(), s.count())),
        Some((items().planks, 4))
    );
    assert_eq!(
        host.actor().map_err(show)?.inventory.slots()[36].map(Stack::count),
        Some(1)
    );
    let after = observe(&host)?;
    assert!(matches!(
        host.prepare_controlled_inventory(before.request, ControlledAction::TakeRecipe),
        Err(ControlledError::Stale)
    ));
    assert_eq!(observe(&host)?, after);
    act(&mut host, ControlledAction::TakeRecipe)?;
    assert_eq!(host.cursor().map(Stack::count), Some(8));
    assert_eq!(host.actor().map_err(show)?.inventory.slots()[36], None);
    assert!(host.controlled_recipe_preview().map_err(show)?.is_none());
    assert_eq!(
        host.borrow_controlled_snapshot()
            .map_err(show)?
            .ground()
            .next_id(),
        3
    );
    assert_eq!(
        host.borrow_controlled_snapshot()
            .map_err(show)?
            .ground()
            .tick(),
        2
    );
    Ok(())
}

#[test]
fn failed_shared_capture_keeps_original_request_and_next_valid_operation() -> Result<(), String> {
    let mut owner = fixture()?;
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    mine_and_pickup(&mut owner, &mut progress, &mut 0, pos(7, 1, 8))?;
    let mut host = adopt(owner)?;
    let before = observe(&host)?;
    let view = host.borrow_controlled_snapshot().map_err(show)?;
    assert!(std::ptr::eq(
        view.actor().inventory,
        host.actor().map_err(show)?.inventory
    ));
    assert!(std::ptr::eq(view.world(), host.editor()));
    assert!(view.world().capture_projection_source(0).is_err());
    assert_eq!(view.ground().next_id(), 2);
    drop(view);
    assert_eq!(observe(&host)?, before);
    host.prepare_controlled_inventory(
        before.request,
        ControlledAction::Inventory(InventoryAction::Click {
            slot: 0,
            button: ClickButton::Left,
        }),
    )
    .map_err(show)?
    .commit();
    assert_eq!(
        host.cursor().map(|s| (s.item(), s.count())),
        Some((items().log, 1))
    );
    Ok(())
}

#[test]
fn full_storage_quick_take_is_atomic_then_original_guard_succeeds() -> Result<(), String> {
    // Synthetic already-owned capacity checkpoint, separate from gather progression.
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
    parts.cursor = InventorySession::with_cursor(Some(Stack::new(items().stick, 1).map_err(show)?));
    parts.resources.source.wood += 35 * 64 + 126 + 8 + 1;
    let mut host =
        adopt(FractionalSurvival::restore_controlled(parts, context(), config()?).map_err(show)?)?;
    let before = observe(&host)?;
    assert_eq!(
        host.controlled_recipe_preview()
            .map_err(show)?
            .map(|v| v.output.count()),
        Some(4)
    );
    assert!(
        host.prepare_controlled_inventory(before.request, ControlledAction::QuickTakeRecipe)
            .is_err()
    );
    assert_eq!(observe(&host)?, before);
    act(
        &mut host,
        ControlledAction::Inventory(InventoryAction::SwapOffhand { slot: 1 }),
    )?;
    let cursor = host.cursor();
    act(&mut host, ControlledAction::QuickTakeRecipe)?;
    assert_eq!(host.cursor(), cursor);
    let inventory = host.actor().map_err(show)?.inventory;
    assert_eq!(inventory.slots()[0].map(Stack::count), Some(64));
    assert_eq!(
        inventory.slots()[1].map(|s| (s.item(), s.count())),
        Some((items().planks, 3))
    );
    assert_eq!(inventory.slots()[36], None);
    assert!(host.controlled_recipe_preview().map_err(show)?.is_none());
    Ok(())
}

#[test]
fn complete_handback_keeps_retained_table_cursor_ground_tools_motion_and_fresh_routing()
-> Result<(), String> {
    // Synthetic rich owned checkpoint tests handback, not crafting acquisition.
    let mut parts = fixture()?.into_controlled_parts().map_err(|_| "parts")?;
    let mut cells = [None; 9];
    cells[8] = Some(Stack::new(items().planks, 1).map_err(show)?);
    parts.table = OwnedTableInputs::from_cells(cells, 64).map_err(show)?;
    parts.cursor = InventorySession::with_cursor(Some(Stack::new(items().stick, 1).map_err(show)?));
    for (slot, item, damage, maximum) in [
        (0, items().wooden_pickaxe, 4, 11),
        (1, items().stone_pickaxe, 2, 19),
    ] {
        parts
            .actor
            .inventory
            .set_slot(
                slot,
                Some(Stack::tool(
                    item,
                    ironleaf_sim::inventory::ToolWear::new(damage, maximum).map_err(show)?,
                )),
            )
            .map_err(show)?;
        parts.resources.tools[slot] = ironleaf_integration::survival_resources::ToolBudget {
            issued: 1,
            broken: 0,
            issued_wear: maximum.into(),
            spent_wear: damage.into(),
        };
    }
    parts.ground.next_id = 8;
    parts.ground.tick = 7;
    parts
        .ground
        .entries
        .push(ironleaf_sim::ground_items::GroundItem {
            id: 4,
            position: pos(7, 1, 8),
            stack: Stack::new(items().log, 1).map_err(show)?,
            available_at: 9,
        });
    parts.resources.source.wood += 3 + 8 + 2 + 8;
    parts.resources.source.stone += 3;
    let mut owner =
        FractionalSurvival::restore_controlled(parts, context(), config()?).map_err(show)?;
    let profile = MotionProfile::new(0.42, 0.08, 0.98, 1.2).map_err(show)?;
    owner.enable_motion(profile).map_err(show)?;
    owner
        .prepare_motion_controls(ironleaf_sim::ground_locomotion::GroundControls {
            jump_requested: true,
            ..Default::default()
        })
        .map_err(show)?
        .commit();
    owner
        .prepare_motion_step(
            owner.actor().map_err(show)?.revision,
            owner.editor().revision(),
            8,
            [0.1, 0.0],
            256,
        )
        .map_err(show)?
        .commit();
    let host = adopt(owner)?;
    let before = observe(&host)?;
    assert!(!before.motion.ok_or("motion")?.grounded);
    assert!(host.controlled_recipe_preview().map_err(show)?.is_none());
    let parts = host
        .into_controlled_parts()
        .map_err(|_| "complete handback")?;
    assert_eq!(parts.actor.inventory, before.inventory);
    assert_eq!(parts.cursor, before.menu);
    assert_eq!(parts.table, before.table);
    assert_eq!(parts.ground, before.ground);
    assert_eq!(parts.resources, before.resources);
    assert_eq!(parts.motion, before.motion);
    assert_eq!(
        parts.editor.capture_projection_source(4096).map_err(show)?,
        before.world
    );
    let mut host = adopt(
        FractionalSurvival::restore_controlled_with_motion(parts, context(), config()?, profile)
            .map_err(show)?,
    )?;
    let restored = observe(&host)?;
    assert_eq!(restored.inventory, before.inventory);
    assert_eq!(restored.menu.cursor(), before.menu.cursor());
    assert_eq!(restored.table, before.table);
    assert_eq!(restored.ground, before.ground);
    assert_eq!(restored.resources, before.resources);
    assert_eq!(restored.motion, before.motion);
    assert_eq!(restored.world, before.world);
    assert_ne!(restored.request, before.request);
    assert!(matches!(
        host.prepare_controlled_inventory(before.request, ControlledAction::Close),
        Err(ControlledError::Stale)
    ));
    assert_eq!(observe(&host)?, restored);
    // Retained custody remains withdrawal-only and usable, without reopening.
    assert!(
        host.prepare_controlled_inventory(restored.request, ControlledAction::TakeRecipe)
            .is_err()
    );
    assert_eq!(observe(&host)?, restored);
    act(&mut host, ControlledAction::Close)?;
    assert!(host.cursor().is_none());
    assert!(
        host.borrow_controlled_snapshot()
            .map_err(show)?
            .table()
            .is_empty()
    );
    Ok(())
}

fn legacy_owner() -> Result<FractionalSurvival, String> {
    let mut inventory = Inventory::new(1, 1, 8).map_err(show)?;
    inventory
        .set_slot(0, Some(Stack::new(ItemId(23), 8).map_err(show)?))
        .map_err(show)?;
    FractionalSurvival::new(
        editor()?,
        ActorState {
            position: pos(8, 1, 8),
            inventory,
        },
        context(),
        BlockState(99),
        ItemId(23),
    )
    .map_err(show)
}

#[test]
fn wrong_mode_adoption_and_handback_return_the_same_usable_legacy_owner() -> Result<(), String> {
    let owner = legacy_owner()?;
    let address = owner.actor().map_err(show)?.inventory as *const Inventory;
    let mut owner = SliceHost::from_controlled_owner(owner)
        .err()
        .ok_or("legacy adoption accepted")?;
    assert_eq!(
        owner.actor().map_err(show)?.inventory as *const Inventory,
        address
    );
    owner
        .prepare_inventory(InventoryAction::Click {
            slot: 0,
            button: ClickButton::Right,
        })
        .map_err(show)?
        .commit();
    assert_eq!(owner.cursor().map(Stack::count), Some(4));
    let parts = owner.into_session_parts().map_err(|_| "legacy parts")?;
    let host = SliceHost::restore(parts, context(), BlockState(99), ItemId(23)).map_err(show)?;
    let address = host.actor().map_err(show)?.inventory as *const Inventory;
    let mut host = host
        .into_controlled_parts()
        .err()
        .ok_or("legacy controlled handback accepted")?;
    assert_eq!(
        host.actor().map_err(show)?.inventory as *const Inventory,
        address
    );
    assert!(matches!(
        host.borrow_controlled_snapshot(),
        Err(ControlledError::Mode)
    ));
    assert!(matches!(
        host.controlled_request(),
        Err(ControlledError::Mode)
    ));
    assert!(matches!(
        host.controlled_recipe_preview(),
        Err(ControlledError::Mode)
    ));
    host.prepare_inventory(InventoryAction::Click {
        slot: 0,
        button: ClickButton::Left,
    })
    .map_err(show)?
    .commit();
    assert!(host.cursor().is_none());
    assert_eq!(
        host.actor().map_err(show)?.inventory.slots()[0].map(Stack::count),
        Some(8)
    );
    Ok(())
}

#[test]
fn lossy_legacy_handbacks_still_refuse_complete_controlled_custody() -> Result<(), String> {
    let host = adopt(fixture()?)?;
    let request = host.controlled_request().map_err(show)?;
    let host = host
        .into_world_editor()
        .err()
        .ok_or("lossy world handback accepted")?;
    assert_eq!(host.controlled_request().map_err(show)?, request);
    let error = host
        .into_session_parts()
        .err()
        .ok_or("legacy handback accepted")?;
    assert_eq!(error.error, ironleaf_integration::fractional_survival::FractionalRetirementError::ControlledCustodyRequired);
    let host = adopt(error.owner)?;
    assert_eq!(host.controlled_request().map_err(show)?, request);
    let error = host
        .into_motion_session_parts()
        .err()
        .ok_or("legacy motion handback accepted")?;
    assert_eq!(error.error, ironleaf_integration::fractional_survival::FractionalRetirementError::ControlledCustodyRequired);
    let host = adopt(error.owner)?;
    assert_eq!(host.controlled_request().map_err(show)?, request);
    assert!(host.into_controlled_parts().is_ok());
    Ok(())
}
