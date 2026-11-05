//! Pure role projections over real owners/guards. Trusted typed recovery fixtures
//! provide literal conserved custody; this is no earned-gameplay or native claim.
use ironleaf_host::survival_projection::{
    ControlledMenuKind as Kind, ControlledMenuProjection, ControlledMenuRole as Role,
    FiniteSurvivalBindings, SurvivalProjectionError,
};
use ironleaf_integration::{
    actors::ActorState,
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::{
        ControlledAction, ControlledError, ControlledMenuContext, ControlledRequest,
        ControlledSurvivalConfig, FractionalSurvival,
    },
    section_projection::StateMapping,
    survival_resources::{MaterialUnits, SurvivalResourceProfile, SurvivalResourceSnapshot},
};
use ironleaf_java::gameplay_inventory::InventoryLimits;
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    crafting::{Recipe, RecipeRules, SurvivalItems},
    crafting_grid::OwnedTableInputs,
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
fn profile(wood_durability: u32) -> Result<SurvivalResourceProfile, String> {
    SurvivalResourceProfile::new(
        items(),
        [0, 10, 11, 12, 13, 14].map(BlockState),
        RecipeRules::new(wood_durability, 19, 23).map_err(show)?,
        64,
    )
    .map_err(show)?
    .with_protected_solid(BlockState(99))
    .map_err(show)
}
fn config() -> Result<ControlledSurvivalConfig, String> {
    Ok(ControlledSurvivalConfig::new(profile(11)?))
}
fn bindings(durability: u32) -> Result<FiniteSurvivalBindings, String> {
    let states = core::array::from_fn::<_, 7, _>(|i| StateMapping {
        state: BlockState([0, 10, 11, 12, 13, 14, 99][i]),
        external_id: [0, 701, 702, 703, 704, 705, 706][i],
    });
    FiniteSurvivalBindings::new(
        profile(durability)?,
        [501, 502, 503, 504, 505, 506, 507],
        &states,
    )
    .map_err(show)
}
fn fresh() -> Result<FractionalSurvival, String> {
    let mut entries = Vec::new();
    for x in 0..16 {
        for z in 0..16 {
            entries.push((LocalBlockPos { x, y: 0, z }, BlockState(99)));
        }
    }
    entries.push((LocalBlockPos { x: 8, y: 1, z: 9 }, BlockState(14)));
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
fn click_action(slot: usize, button: ClickButton) -> ControlledAction {
    ControlledAction::Inventory(InventoryAction::Click { slot, button })
}
fn act(owner: &mut FractionalSurvival, action: ControlledAction) -> Result<(), String> {
    owner
        .prepare_controlled_inventory(owner.controlled_request().map_err(show)?, action)
        .map_err(show)?
        .commit();
    Ok(())
}
fn click(owner: &mut FractionalSurvival, slot: usize, button: ClickButton) -> Result<(), String> {
    act(owner, click_action(slot, button))
}
fn current(
    owner: &FractionalSurvival,
    b: &FiniteSurvivalBindings,
) -> Result<ControlledMenuProjection, String> {
    b.project_current(&owner.borrow_controlled_snapshot().map_err(show)?)
        .map_err(show)
}
fn basic_logs() -> Result<FractionalSurvival, String> {
    let mut parts = fresh()?
        .into_controlled_parts()
        .map_err(|_| "fixture parts")?;
    parts
        .actor
        .inventory
        .set_slot(0, Some(Stack::new(items().log, 2).map_err(show)?))
        .map_err(show)?;
    parts
        .actor
        .inventory
        .set_slot(40, Some(Stack::new(items().stick, 3).map_err(show)?))
        .map_err(show)?;
    // Two retained logs16 + retained sticks3 + authored table8 = wood27.
    parts.resources.source = MaterialUnits { wood: 27, stone: 0 };
    FractionalSurvival::restore_controlled(parts, context(), config()?).map_err(show)
}
fn rich_player() -> Result<FractionalSurvival, String> {
    let mut parts = fresh()?
        .into_controlled_parts()
        .map_err(|_| "fixture parts")?;
    for slot in 0..36 {
        parts
            .actor
            .inventory
            .set_slot(
                slot,
                Some(
                    Stack::new(items().planks, u32::try_from(slot + 1).map_err(show)?)
                        .map_err(show)?,
                ),
            )
            .map_err(show)?;
    }
    parts
        .actor
        .inventory
        .set_slot(36, Some(Stack::new(items().log, 2).map_err(show)?))
        .map_err(show)?;
    parts
        .actor
        .inventory
        .set_slot(40, Some(Stack::new(items().stick, 3).map_err(show)?))
        .map_err(show)?;
    parts.cursor =
        InventorySession::with_cursor(Some(Stack::new(items().cobblestone, 5).map_err(show)?));
    // Storage666 planks*2 + log2*8 + offhand3 + world table8 =1359.
    parts.resources.source = MaterialUnits {
        wood: 1359,
        stone: 5,
    };
    FractionalSurvival::restore_controlled(parts, context(), config()?).map_err(show)
}
fn rich_table() -> Result<FractionalSurvival, String> {
    let mut parts = fresh()?
        .into_controlled_parts()
        .map_err(|_| "fixture parts")?;
    for slot in 0..36 {
        let stack = if slot == 18 {
            Stack::new(items().cobblestone, 5)
        } else {
            Stack::new(items().planks, u32::try_from(slot + 1).map_err(show)?)
        }
        .map_err(show)?;
        parts
            .actor
            .inventory
            .set_slot(slot, Some(stack))
            .map_err(show)?;
    }
    parts
        .actor
        .inventory
        .set_slot(40, Some(Stack::new(items().stick, 3).map_err(show)?))
        .map_err(show)?;
    // Planks647*2 + offhand3 + world table8 =1305; cobble5 is separate.
    parts.resources.source = MaterialUnits {
        wood: 1305,
        stone: 5,
    };
    let mut owner =
        FractionalSurvival::restore_controlled(parts, context(), config()?).map_err(show)?;
    act(&mut owner, ControlledAction::OpenTable(pos(8, 1, 9)))?;
    for (backing, cell) in (9..18).zip(41..50) {
        click(&mut owner, backing, ClickButton::Left)?;
        click(&mut owner, cell, ClickButton::Left)?;
    }
    click(&mut owner, 18, ClickButton::Left)?;
    Ok(owner)
}
#[derive(Debug, PartialEq)]
struct Seen {
    request: ControlledRequest,
    context: ControlledMenuContext,
    inventory: Inventory,
    menu: InventorySession,
    table: OwnedTableInputs,
    resources: SurvivalResourceSnapshot,
    world: ChunkSnapshot,
    world_revision: u64,
    actions: u32,
}
fn seen(owner: &FractionalSurvival) -> Result<Seen, String> {
    let v = owner.borrow_controlled_snapshot().map_err(show)?;
    Ok(Seen {
        request: owner.controlled_request().map_err(show)?,
        context: v.context(),
        inventory: v.actor().inventory.clone(),
        menu: v.menu().clone(),
        table: v.table().clone(),
        resources: v.resources(),
        world: v.world().capture_projection_source(4096).map_err(show)?,
        world_revision: v.world().revision(),
        actions: owner.accepted_actions(),
    })
}
fn pairs(view: &ControlledMenuProjection) -> [Option<(i32, u8)>; 46] {
    view.slots().map(|s| s.map(|v| (v.item_id, v.count)))
}

const PLAYER_VALUES: [Option<(i32, u8)>; 46] = [
    Some((502, 4)),  // slot0
    Some((501, 2)),  // slot1
    None,            // slot2
    None,            // slot3
    None,            // slot4
    None,            // slot5
    None,            // slot6
    None,            // slot7
    None,            // slot8
    Some((502, 10)), // slot9
    Some((502, 11)), // slot10
    Some((502, 12)), // slot11
    Some((502, 13)), // slot12
    Some((502, 14)), // slot13
    Some((502, 15)), // slot14
    Some((502, 16)), // slot15
    Some((502, 17)), // slot16
    Some((502, 18)), // slot17
    Some((502, 19)), // slot18
    Some((502, 20)), // slot19
    Some((502, 21)), // slot20
    Some((502, 22)), // slot21
    Some((502, 23)), // slot22
    Some((502, 24)), // slot23
    Some((502, 25)), // slot24
    Some((502, 26)), // slot25
    Some((502, 27)), // slot26
    Some((502, 28)), // slot27
    Some((502, 29)), // slot28
    Some((502, 30)), // slot29
    Some((502, 31)), // slot30
    Some((502, 32)), // slot31
    Some((502, 33)), // slot32
    Some((502, 34)), // slot33
    Some((502, 35)), // slot34
    Some((502, 36)), // slot35
    Some((502, 1)),  // slot36
    Some((502, 2)),  // slot37
    Some((502, 3)),  // slot38
    Some((502, 4)),  // slot39
    Some((502, 5)),  // slot40
    Some((502, 6)),  // slot41
    Some((502, 7)),  // slot42
    Some((502, 8)),  // slot43
    Some((502, 9)),  // slot44
    Some((503, 3)),  // slot45
];

const TABLE_VALUES: [Option<(i32, u8)>; 46] = [
    None,            // slot0
    Some((502, 10)), // slot1
    Some((502, 11)), // slot2
    Some((502, 12)), // slot3
    Some((502, 13)), // slot4
    Some((502, 14)), // slot5
    Some((502, 15)), // slot6
    Some((502, 16)), // slot7
    Some((502, 17)), // slot8
    Some((502, 18)), // slot9
    None,            // slot10
    None,            // slot11
    None,            // slot12
    None,            // slot13
    None,            // slot14
    None,            // slot15
    None,            // slot16
    None,            // slot17
    None,            // slot18
    None,            // slot19
    Some((502, 20)), // slot20
    Some((502, 21)), // slot21
    Some((502, 22)), // slot22
    Some((502, 23)), // slot23
    Some((502, 24)), // slot24
    Some((502, 25)), // slot25
    Some((502, 26)), // slot26
    Some((502, 27)), // slot27
    Some((502, 28)), // slot28
    Some((502, 29)), // slot29
    Some((502, 30)), // slot30
    Some((502, 31)), // slot31
    Some((502, 32)), // slot32
    Some((502, 33)), // slot33
    Some((502, 34)), // slot34
    Some((502, 35)), // slot35
    Some((502, 36)), // slot36
    Some((502, 1)),  // slot37
    Some((502, 2)),  // slot38
    Some((502, 3)),  // slot39
    Some((502, 4)),  // slot40
    Some((502, 5)),  // slot41
    Some((502, 6)),  // slot42
    Some((502, 7)),  // slot43
    Some((502, 8)),  // slot44
    Some((502, 9)),  // slot45
];

const PLAYER_ROLES: [Role; 46] = [
    Role::Result,
    Role::PlayerInput(0),
    Role::PlayerInput(1),
    Role::PlayerInput(2),
    Role::PlayerInput(3),
    Role::UnsupportedArmor(0),
    Role::UnsupportedArmor(1),
    Role::UnsupportedArmor(2),
    Role::UnsupportedArmor(3),
    Role::Storage(9),
    Role::Storage(10),
    Role::Storage(11),
    Role::Storage(12),
    Role::Storage(13),
    Role::Storage(14),
    Role::Storage(15),
    Role::Storage(16),
    Role::Storage(17),
    Role::Storage(18),
    Role::Storage(19),
    Role::Storage(20),
    Role::Storage(21),
    Role::Storage(22),
    Role::Storage(23),
    Role::Storage(24),
    Role::Storage(25),
    Role::Storage(26),
    Role::Storage(27),
    Role::Storage(28),
    Role::Storage(29),
    Role::Storage(30),
    Role::Storage(31),
    Role::Storage(32),
    Role::Storage(33),
    Role::Storage(34),
    Role::Storage(35),
    Role::Hotbar(0),
    Role::Hotbar(1),
    Role::Hotbar(2),
    Role::Hotbar(3),
    Role::Hotbar(4),
    Role::Hotbar(5),
    Role::Hotbar(6),
    Role::Hotbar(7),
    Role::Hotbar(8),
    Role::Offhand,
];

const TABLE_ROLES: [Role; 46] = [
    Role::Result,
    Role::TableInput(0),
    Role::TableInput(1),
    Role::TableInput(2),
    Role::TableInput(3),
    Role::TableInput(4),
    Role::TableInput(5),
    Role::TableInput(6),
    Role::TableInput(7),
    Role::TableInput(8),
    Role::Storage(9),
    Role::Storage(10),
    Role::Storage(11),
    Role::Storage(12),
    Role::Storage(13),
    Role::Storage(14),
    Role::Storage(15),
    Role::Storage(16),
    Role::Storage(17),
    Role::Storage(18),
    Role::Storage(19),
    Role::Storage(20),
    Role::Storage(21),
    Role::Storage(22),
    Role::Storage(23),
    Role::Storage(24),
    Role::Storage(25),
    Role::Storage(26),
    Role::Storage(27),
    Role::Storage(28),
    Role::Storage(29),
    Role::Storage(30),
    Role::Storage(31),
    Role::Storage(32),
    Role::Storage(33),
    Role::Storage(34),
    Role::Storage(35),
    Role::Hotbar(0),
    Role::Hotbar(1),
    Role::Hotbar(2),
    Role::Hotbar(3),
    Role::Hotbar(4),
    Role::Hotbar(5),
    Role::Hotbar(6),
    Role::Hotbar(7),
    Role::Hotbar(8),
];

#[test]
fn current_player_all_literal_roles_result_cursor_and_legacy_encoder_are_separate()
-> Result<(), String> {
    let owner = rich_player()?;
    let b = bindings(11)?;
    let before = seen(&owner)?;
    let limits = InventoryLimits {
        maximum_payload_bytes: 512,
    };
    let legacy_before = b
        .encode_player_content(&before.inventory, before.menu.cursor(), 7, limits)
        .map_err(show)?;
    let view = current(&owner, &b)?;
    assert_eq!(view.kind(), Kind::Player);
    assert_eq!(pairs(&view), PLAYER_VALUES);
    assert_eq!(view.cursor().map(|s| (s.item_id, s.count)), Some((505, 5)));
    for (slot, expected) in PLAYER_ROLES.into_iter().enumerate() {
        assert_eq!(view.role(slot), Some(expected));
    }
    assert_eq!(view.role(46), None);
    assert_eq!(view.role(usize::MAX), None);
    assert_eq!(current(&owner, &b)?, view);
    let legacy = b
        .player_content(&before.inventory, before.menu.cursor(), 7)
        .map_err(show)?;
    assert_eq!(legacy.slots[0], None);
    assert_eq!(
        legacy.slots[1].map(|s| (s.item_id, s.count)),
        Some((501, 2))
    );
    assert_eq!(legacy.carried, view.cursor());
    assert_eq!(
        b.encode_player_content(&before.inventory, before.menu.cursor(), 7, limits)
            .map_err(show)?,
        legacy_before
    );
    assert_eq!(seen(&owner)?, before);
    assert_eq!(
        before.resources.source,
        MaterialUnits {
            wood: 1359,
            stone: 5
        }
    );
    Ok(())
}
#[test]
fn current_table_all_literal_roles_follow_verified_backing_and_never_project_offhand45()
-> Result<(), String> {
    let owner = rich_table()?;
    let b = bindings(11)?;
    let before = seen(&owner)?;
    let view = current(&owner, &b)?;
    assert_eq!(view.kind(), Kind::Table);
    assert_eq!(pairs(&view), TABLE_VALUES);
    for (slot, expected) in TABLE_ROLES.into_iter().enumerate() {
        assert_eq!(view.role(slot), Some(expected));
    }
    assert_eq!(view.role(45), Some(Role::Hotbar(8)));
    assert_eq!(view.role(46), None);
    assert_eq!(
        view.slots()[45].map(|s| (s.item_id, s.count)),
        Some((502, 9))
    );
    assert_eq!(
        before.inventory.slots()[40].map(|s| (s.item(), s.count())),
        Some((items().stick, 3))
    );
    assert_eq!(view.cursor().map(|s| (s.item_id, s.count)), Some((505, 5)));
    assert_eq!(view.slots()[0], None); // Nine planks do not form a supported recipe.
    assert_eq!(seen(&owner)?, before);
    assert_eq!(
        before.resources.source,
        MaterialUnits {
            wood: 1305,
            stone: 5
        }
    );
    Ok(())
}
#[test]
fn prepared_player_and_table_use_candidate_result_not_consumed_recipe_and_discard_retry()
-> Result<(), String> {
    for table in [false, true] {
        let mut owner = basic_logs()?;
        let b = bindings(11)?;
        let wrong = bindings(12)?;
        if table {
            act(&mut owner, ControlledAction::OpenTable(pos(8, 1, 9)))?;
        }
        let cell = if table { 41 } else { 36 };
        assert_eq!(current(&owner, &b)?.slots()[0], None);
        click(&mut owner, 0, ClickButton::Left)?;
        let before = seen(&owner)?;
        {
            let candidate = owner
                .prepare_controlled_inventory(before.request, click_action(cell, ClickButton::Left))
                .map_err(show)?;
            assert_eq!(candidate.matched(), None);
            let view = b.project_prepared(&candidate).map_err(show)?;
            assert_eq!(
                view.slots()[0].map(|s| (s.item_id, s.count)),
                Some((502, 4))
            );
            assert_eq!(
                view.slots()[1].map(|s| (s.item_id, s.count)),
                Some((501, 2))
            );
            assert_eq!(view.cursor(), None);
            assert_eq!(
                view.role(45),
                Some(if table {
                    Role::Hotbar(8)
                } else {
                    Role::Offhand
                })
            );
            assert_eq!(
                view.slots()[45].map(|s| (s.item_id, s.count)),
                if table { None } else { Some((503, 3)) }
            );
            assert_eq!(
                wrong.project_prepared(&candidate),
                Err(SurvivalProjectionError::ProfileMismatch)
            );
            drop(candidate);
        }
        assert_eq!(seen(&owner)?, before);
        owner
            .prepare_controlled_inventory(before.request, click_action(cell, ClickButton::Left))
            .map_err(show)?
            .commit();
        let before = seen(&owner)?;
        {
            let candidate = owner
                .prepare_controlled_inventory(before.request, ControlledAction::TakeRecipe)
                .map_err(show)?;
            assert_eq!(candidate.matched().map(|m| m.recipe), Some(Recipe::Planks));
            let view = b.project_prepared(&candidate).map_err(show)?;
            assert_eq!(
                view.slots()[0].map(|s| (s.item_id, s.count)),
                Some((502, 4))
            );
            assert_eq!(
                view.slots()[1].map(|s| (s.item_id, s.count)),
                Some((501, 1))
            );
            assert_eq!(view.cursor().map(|s| (s.item_id, s.count)), Some((502, 4)));
            drop(candidate);
        }
        assert_eq!(seen(&owner)?, before);
        owner
            .prepare_controlled_inventory(before.request, ControlledAction::TakeRecipe)
            .map_err(show)?
            .commit();
        let before = seen(&owner)?;
        {
            let candidate = owner
                .prepare_controlled_inventory(before.request, ControlledAction::TakeRecipe)
                .map_err(show)?;
            assert_eq!(candidate.matched().map(|m| m.recipe), Some(Recipe::Planks));
            let view = b.project_prepared(&candidate).map_err(show)?;
            assert_eq!(view.slots()[0], None);
            assert_eq!(view.slots()[1], None);
            assert_eq!(view.cursor().map(|s| (s.item_id, s.count)), Some((502, 8)));
            drop(candidate);
        }
        assert_eq!(seen(&owner)?, before);
        owner
            .prepare_controlled_inventory(before.request, ControlledAction::TakeRecipe)
            .map_err(show)?
            .commit();
        let view = current(&owner, &b)?;
        assert_eq!(view.slots()[0], None);
        assert_eq!(view.slots()[1], None);
        assert_eq!(view.cursor().map(|s| (s.item_id, s.count)), Some((502, 8)));
        let after = seen(&owner)?;
        assert!(matches!(
            owner.prepare_controlled_inventory(before.request, ControlledAction::TakeRecipe),
            Err(ControlledError::Stale)
        ));
        assert_eq!(seen(&owner)?, after);
        assert_eq!(after.resources.source, MaterialUnits { wood: 27, stone: 0 });
        assert_eq!(after.resources.destroyed, MaterialUnits::default());
    }
    Ok(())
}
#[test]
fn profile_and_retained_context_refusals_preserve_actual_custody() -> Result<(), String> {
    let mut owner = basic_logs()?;
    let b = bindings(11)?;
    let wrong = bindings(12)?;
    let before = seen(&owner)?;
    assert_eq!(
        wrong.project_current(&owner.borrow_controlled_snapshot().map_err(show)?),
        Err(SurvivalProjectionError::ProfileMismatch)
    );
    assert_eq!(seen(&owner)?, before);
    act(&mut owner, ControlledAction::OpenTable(pos(8, 1, 9)))?;
    click(&mut owner, 0, ClickButton::Left)?;
    click(&mut owner, 41, ClickButton::Left)?;
    let parts = owner
        .into_controlled_parts()
        .map_err(|_| "typed handback")?;
    let mut owner =
        FractionalSurvival::restore_controlled(parts, context(), config()?).map_err(show)?;
    let before = seen(&owner)?;
    assert_eq!(before.context, ControlledMenuContext::RetainedTable);
    assert_eq!(
        b.project_current(&owner.borrow_controlled_snapshot().map_err(show)?),
        Err(SurvivalProjectionError::MenuContext)
    );
    let candidate = owner
        .prepare_controlled_inventory(before.request, click_action(41, ClickButton::Right))
        .map_err(show)?;
    assert_eq!(candidate.table().cells()[0].map(Stack::count), Some(1));
    assert_eq!(
        b.project_prepared(&candidate),
        Err(SurvivalProjectionError::MenuContext)
    );
    drop(candidate);
    assert_eq!(seen(&owner)?, before);
    Ok(())
}
#[test]
fn unreachable_active_table_projects_inputs_without_result_or_new_permission() -> Result<(), String>
{
    let mut owner = basic_logs()?;
    let b = bindings(11)?;
    act(&mut owner, ControlledAction::OpenTable(pos(8, 1, 9)))?;
    click(&mut owner, 0, ClickButton::Left)?;
    click(&mut owner, 41, ClickButton::Left)?;
    for x in [9.5, 10.5, 11.5, 12.5] {
        owner
            .move_to(owner.actor().map_err(show)?.revision, [x, 1.0, 8.5])
            .map_err(show)?;
    }
    let before = seen(&owner)?;
    let view = current(&owner, &b)?;
    assert_eq!(view.kind(), Kind::Table);
    assert_eq!(view.slots()[0], None);
    assert_eq!(
        view.slots()[1].map(|s| (s.item_id, s.count)),
        Some((501, 2))
    );
    assert!(matches!(
        owner.prepare_controlled_inventory(before.request, ControlledAction::TakeRecipe),
        Err(ControlledError::Table)
    ));
    let candidate = owner
        .prepare_controlled_inventory(before.request, click_action(41, ClickButton::Right))
        .map_err(show)?;
    let view = b.project_prepared(&candidate).map_err(show)?;
    assert_eq!(view.slots()[0], None);
    assert_eq!(
        view.slots()[1].map(|s| (s.item_id, s.count)),
        Some((501, 1))
    );
    assert_eq!(view.cursor().map(|s| (s.item_id, s.count)), Some((501, 1)));
    drop(candidate);
    assert_eq!(seen(&owner)?, before);
    Ok(())
}
