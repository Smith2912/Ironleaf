//! Synthetic fully accounted restoration tests for connection revocation and
//! full-inventory cancellation. Earned progression is separately framed in the
//! private resident suite; this fixture is neither an item grant nor native proof.
use ironleaf_host::slice::SliceHost;
use ironleaf_integration::{
    actors::ActorState,
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::{
        ControlledAction, ControlledError, ControlledMenuContext, ControlledSessionParts,
        ControlledSurvivalConfig, FractionalSurvival,
    },
    survival_resources::{
        MaterialUnits, SurvivalResourceProfile, SurvivalResourceSnapshot, ToolBudget,
    },
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    crafting::{RecipeRules, SurvivalItems},
    crafting_grid::OwnedTableInputs,
    ground_items::GroundItemsSnapshot,
    inventory::{Inventory, InventorySession, ItemId, Stack},
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};
fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn fixture() -> Result<SliceHost, String> {
    let items = SurvivalItems {
        log: ItemId(101),
        planks: ItemId(102),
        stick: ItemId(103),
        table: ItemId(104),
        cobblestone: ItemId(105),
        wooden_pickaxe: ItemId(106),
        stone_pickaxe: ItemId(107),
    };
    let profile = SurvivalResourceProfile::new(
        items,
        [0, 10, 11, 12, 13, 14].map(BlockState),
        RecipeRules::new(11, 19, 23).map_err(show)?,
        64,
    )
    .map_err(show)?
    .with_protected_solid(BlockState(99))
    .map_err(show)?;
    let mut entries: Vec<_> = (0..16)
        .flat_map(|x| (0..16).map(move |z| (LocalBlockPos { x, y: 0, z }, BlockState(99))))
        .collect();
    entries.push((LocalBlockPos { x: 3, y: 1, z: 2 }, BlockState(14)));
    entries.sort_by_key(|entry| entry.0);
    let editor = ChunkEditor::new(
        ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: BlockState(0),
            entries,
        },
        4096,
    )
    .map_err(show)?;
    let mut inventory = Inventory::new(41, 41, 64).map_err(show)?;
    for slot in 0..36 {
        inventory
            .set_slot(slot, Some(Stack::new(items.cobblestone, 64).map_err(show)?))
            .map_err(show)?;
    }
    let mut cells = [None; 9];
    for slot in [0, 1, 3, 4] {
        cells[slot] = Some(Stack::new(items.planks, 1).map_err(show)?);
    }
    let parts = ControlledSessionParts {
        editor,
        actor: ActorState {
            position: BlockPos { x: 2, y: 1, z: 2 },
            inventory,
        },
        cursor: InventorySession::with_cursor(Some(Stack::new(items.planks, 64).map_err(show)?)),
        table: OwnedTableInputs::from_cells(cells, 64).map_err(show)?,
        ground: GroundItemsSnapshot {
            revision: 0,
            tick: 0,
            next_id: 1,
            entries: vec![],
        },
        resources: SurvivalResourceSnapshot {
            profile,
            revision: 0,
            source: MaterialUnits {
                wood: 144,
                stone: 2304,
            },
            destroyed: MaterialUnits::default(),
            tools: [ToolBudget::default(); 2],
        },
        motion: None,
    };
    let owner = FractionalSurvival::restore_controlled(
        parts,
        FlatContext {
            dimension_id: 0,
            biome_id: 0,
            minimum_y: 0,
            maximum_y: 15,
        },
        ControlledSurvivalConfig::new(profile),
    )
    .map_err(show)?;
    SliceHost::from_controlled_owner(owner).map_err(|_| "controlled adoption".into())
}
#[test]
fn closed_connection_revokes_old_request_without_resetting_full_inventory_cursor_or_inputs()
-> Result<(), String> {
    let mut host = fixture()?;
    let old = host.controlled_request().map_err(show)?;
    let view = host.borrow_controlled_snapshot().map_err(show)?;
    let inventory = view.actor().inventory.clone();
    let cursor = view.menu().cursor();
    let table = *view.table().cells();
    let resources = view.resources();
    let world = view.world().capture_projection_source(4096).map_err(show)?;
    drop(view);
    host.end_controlled_connection().map_err(show)?;
    assert!(matches!(
        host.prepare_controlled_inventory(old, ControlledAction::Close),
        Err(ControlledError::Stale)
    ));
    let current = host.controlled_request().map_err(show)?;
    assert_ne!(old, current);
    assert!(
        host.prepare_controlled_inventory(current, ControlledAction::Close)
            .is_err()
    );
    assert!(matches!(
        host.prepare_controlled_inventory(current, ControlledAction::TakeRecipe),
        Err(ControlledError::Table)
    ));
    let after = host.borrow_controlled_snapshot().map_err(show)?;
    assert_eq!(after.context(), ControlledMenuContext::RetainedTable);
    assert_eq!(after.actor().inventory, &inventory);
    assert_eq!(after.menu().cursor(), cursor);
    assert_eq!(after.table().cells(), &table);
    assert_eq!(after.resources(), resources);
    assert_eq!(
        after
            .world()
            .capture_projection_source(4096)
            .map_err(show)?,
        world
    );
    Ok(())
}
