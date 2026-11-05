//! Staged content bodies from actual current/prepared views. Trusted typed
//! custody fixtures are not earned gameplay, native send or lifecycle authority.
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
use ironleaf_java::gameplay_inventory::{
    ContainerContentEnvelope, InventoryCodecError, InventoryLimits, InventoryPayload,
    decode_container_content, decode_inventory_payload,
};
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

fn limits() -> InventoryLimits {
    InventoryLimits {
        maximum_payload_bytes: 512,
    }
}
fn literal_stack(out: &mut Vec<u8>, value: Option<(i32, u8)>) -> Result<(), String> {
    match value {
        None => out.push(0),
        Some((id, count)) => {
            let item = match id {
                501 => [0xf5, 3],
                502 => [0xf6, 3],
                503 => [0xf7, 3],
                505 => [0xf9, 3],
                _ => return Err("unexpected literal item".into()),
            };
            out.push(count);
            out.extend_from_slice(&item);
            out.extend_from_slice(&[0, 0]);
        }
    }
    Ok(())
}
fn literal_body(
    header: &[u8],
    slots: [Option<(i32, u8)>; 46],
    cursor: Option<(i32, u8)>,
) -> Result<Vec<u8>, String> {
    let mut out = header.to_vec();
    for slot in slots {
        literal_stack(&mut out, slot)?;
    }
    literal_stack(&mut out, cursor)?;
    Ok(out)
}
fn decode(body: &[u8]) -> Result<ContainerContentEnvelope, String> {
    decode_container_content(body, limits()).map_err(show)
}
fn stage_current(
    owner: &FractionalSurvival,
    b: &FiniteSurvivalBindings,
    container: i32,
    state: i32,
) -> Result<Vec<u8>, String> {
    b.stage_current_menu_content(
        &owner.borrow_controlled_snapshot().map_err(show)?,
        container,
        state,
        limits(),
    )
    .map_err(show)
}
#[test]
fn current_player_staged_body_matches_literal_roles_result_cursor_and_preserves_legacy()
-> Result<(), String> {
    let owner = rich_player()?;
    let b = bindings(11)?;
    let before = seen(&owner)?;
    let legacy_before = b
        .encode_player_content(&before.inventory, before.menu.cursor(), 7, limits())
        .map_err(show)?;
    let body = stage_current(&owner, &b, 0, 7)?;
    let expected = literal_body(&[0, 7, 46], PLAYER_VALUES, Some((505, 5)))?;
    assert_eq!(body, expected);
    assert_eq!(body.len(), 210);
    let decoded = decode(&body)?;
    assert_eq!((decoded.container_id, decoded.content.state_id), (0, 7));
    assert_eq!(
        decoded
            .content
            .slots
            .map(|s| s.map(|s| (s.item_id, s.count))),
        PLAYER_VALUES
    );
    assert_eq!(
        decoded.content.carried.map(|s| (s.item_id, s.count)),
        Some((505, 5))
    );
    assert_eq!(pairs(&current(&owner, &b)?), PLAYER_VALUES);
    assert_eq!(current(&owner, &b)?.kind(), Kind::Player);
    assert_eq!(current(&owner, &b)?.role(45), Some(Role::Offhand));
    let InventoryPayload::Content(legacy) =
        decode_inventory_payload(0x12, &legacy_before, limits()).map_err(show)?
    else {
        return Err("legacy content".into());
    };
    assert_eq!(legacy.slots[0], None);
    assert_eq!(
        decoded.content.slots[0].map(|s| (s.item_id, s.count)),
        Some((502, 4))
    );
    assert_eq!(&body[8..], &legacy_before[4..]); // Only derived result replaces empty slot0.
    assert_eq!(
        b.encode_player_content(&before.inventory, before.menu.cursor(), 7, limits())
            .map_err(show)?,
        legacy_before
    );
    assert_eq!(seen(&owner)?, before);
    Ok(())
}
#[test]
fn current_table_staged_body_uses_nonzero_identity_and_hotbar45_without_offhand()
-> Result<(), String> {
    let owner = rich_table()?;
    let b = bindings(11)?;
    let before = seen(&owner)?;
    let body = stage_current(&owner, &b, 128, 300)?;
    assert_eq!(
        body,
        literal_body(&[0x80, 1, 0xac, 2, 46], TABLE_VALUES, Some((505, 5)))?
    );
    assert_eq!(body.len(), 196);
    let decoded = decode(&body)?;
    assert_eq!((decoded.container_id, decoded.content.state_id), (128, 300));
    assert_eq!(
        decoded
            .content
            .slots
            .map(|s| s.map(|s| (s.item_id, s.count))),
        TABLE_VALUES
    );
    assert_eq!(
        decoded.content.slots[45].map(|s| (s.item_id, s.count)),
        Some((502, 9))
    );
    assert_eq!(
        decoded.content.carried.map(|s| (s.item_id, s.count)),
        Some((505, 5))
    );
    assert_eq!(current(&owner, &b)?.role(45), Some(Role::Hotbar(8)));
    assert_eq!(
        before.inventory.slots()[40].map(|s| (s.item(), s.count())),
        Some((items().stick, 3))
    );
    assert_eq!(
        decode_inventory_payload(0x12, &body, limits()),
        Err(InventoryCodecError::Container)
    );
    assert_eq!(seen(&owner)?, before);
    Ok(())
}
#[test]
fn prepared_body_is_post_action_and_quota_discard_retry_never_commits_or_mints_output()
-> Result<(), String> {
    for table in [false, true] {
        let mut owner = basic_logs()?;
        let b = bindings(11)?;
        let container = if table { 128 } else { 0 };
        let cell = if table { 41 } else { 36 };
        if table {
            act(&mut owner, ControlledAction::OpenTable(pos(8, 1, 9)))?;
        }
        click(&mut owner, 0, ClickButton::Left)?;
        let before = seen(&owner)?;
        let staged;
        {
            let candidate = owner
                .prepare_controlled_inventory(before.request, click_action(cell, ClickButton::Left))
                .map_err(show)?;
            assert_eq!(candidate.matched(), None);
            assert_eq!(
                b.stage_prepared_menu_content(
                    &candidate,
                    container,
                    300,
                    InventoryLimits {
                        maximum_payload_bytes: 1
                    }
                ),
                Err(SurvivalProjectionError::Inventory(
                    InventoryCodecError::PayloadLimit
                ))
            );
            staged = b
                .stage_prepared_menu_content(&candidate, container, 300, limits())
                .map_err(show)?;
            let decoded = decode(&staged)?;
            assert_eq!(
                (decoded.container_id, decoded.content.state_id),
                (container, 300)
            );
            assert_eq!(
                decoded.content.slots[0].map(|s| (s.item_id, s.count)),
                Some((502, 4))
            );
            assert_eq!(
                decoded.content.slots[1].map(|s| (s.item_id, s.count)),
                Some((501, 2))
            );
            assert_eq!(decoded.content.carried, None);
            assert_eq!(
                decoded.content.slots[45].map(|s| (s.item_id, s.count)),
                if table { None } else { Some((503, 3)) }
            );
            assert_eq!(
                b.stage_prepared_menu_content(&candidate, -1, 300, limits()),
                Err(SurvivalProjectionError::Inventory(
                    InventoryCodecError::Container
                ))
            );
            assert_eq!(
                b.stage_prepared_menu_content(&candidate, container, -1, limits()),
                Err(SurvivalProjectionError::Inventory(
                    InventoryCodecError::State
                ))
            );
            assert_eq!(
                b.stage_prepared_menu_content(&candidate, container, 300, limits())
                    .map_err(show)?,
                staged
            );
            drop(candidate);
        }
        assert_eq!(seen(&owner)?, before);
        let candidate = owner
            .prepare_controlled_inventory(before.request, click_action(cell, ClickButton::Left))
            .map_err(show)?;
        assert_eq!(
            b.stage_prepared_menu_content(&candidate, container, 300, limits())
                .map_err(show)?,
            staged
        );
        candidate.commit();
        assert_eq!(stage_current(&owner, &b, container, 300)?, staged);
        let before = seen(&owner)?;
        {
            let candidate = owner
                .prepare_controlled_inventory(before.request, ControlledAction::TakeRecipe)
                .map_err(show)?;
            assert_eq!(candidate.matched().map(|m| m.recipe), Some(Recipe::Planks));
            let decoded = decode(
                &b.stage_prepared_menu_content(&candidate, container, 301, limits())
                    .map_err(show)?,
            )?;
            assert_eq!(
                decoded.content.slots[0].map(|s| (s.item_id, s.count)),
                Some((502, 4))
            );
            assert_eq!(
                decoded.content.slots[1].map(|s| (s.item_id, s.count)),
                Some((501, 1))
            );
            assert_eq!(
                decoded.content.carried.map(|s| (s.item_id, s.count)),
                Some((502, 4))
            );
            assert_eq!(
                b.stage_prepared_menu_content(
                    &candidate,
                    container,
                    301,
                    InventoryLimits {
                        maximum_payload_bytes: 1
                    }
                ),
                Err(SurvivalProjectionError::Inventory(
                    InventoryCodecError::PayloadLimit
                ))
            );
            drop(candidate);
        }
        assert_eq!(seen(&owner)?, before);
        let candidate = owner
            .prepare_controlled_inventory(before.request, ControlledAction::TakeRecipe)
            .map_err(show)?;
        let ready = b
            .stage_prepared_menu_content(&candidate, container, 301, limits())
            .map_err(show)?;
        candidate.commit();
        assert_eq!(stage_current(&owner, &b, container, 301)?, ready);
        let before = seen(&owner)?;
        {
            let candidate = owner
                .prepare_controlled_inventory(before.request, ControlledAction::TakeRecipe)
                .map_err(show)?;
            assert_eq!(candidate.matched().map(|m| m.recipe), Some(Recipe::Planks));
            let decoded = decode(
                &b.stage_prepared_menu_content(&candidate, container, 302, limits())
                    .map_err(show)?,
            )?;
            assert_eq!(decoded.content.slots[0], None);
            assert_eq!(decoded.content.slots[1], None);
            assert_eq!(
                decoded.content.carried.map(|s| (s.item_id, s.count)),
                Some((502, 8))
            );
            drop(candidate);
        }
        assert_eq!(seen(&owner)?, before);
        let candidate = owner
            .prepare_controlled_inventory(before.request, ControlledAction::TakeRecipe)
            .map_err(show)?;
        let ready = b
            .stage_prepared_menu_content(&candidate, container, 302, limits())
            .map_err(show)?;
        candidate.commit();
        assert_eq!(stage_current(&owner, &b, container, 302)?, ready);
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
fn current_metadata_profile_and_retained_context_failures_preserve_owner_and_guard()
-> Result<(), String> {
    let mut owner = basic_logs()?;
    let b = bindings(11)?;
    let wrong = bindings(12)?;
    let before = seen(&owner)?;
    let v = owner.borrow_controlled_snapshot().map_err(show)?;
    assert_eq!(
        b.stage_current_menu_content(&v, -1, 7, limits()),
        Err(SurvivalProjectionError::Inventory(
            InventoryCodecError::Container
        ))
    );
    assert_eq!(
        b.stage_current_menu_content(&v, 0, -1, limits()),
        Err(SurvivalProjectionError::Inventory(
            InventoryCodecError::State
        ))
    );
    assert_eq!(
        b.stage_current_menu_content(
            &v,
            0,
            7,
            InventoryLimits {
                maximum_payload_bytes: 513
            }
        ),
        Err(SurvivalProjectionError::Inventory(
            InventoryCodecError::InvalidLimits
        ))
    );
    assert_eq!(
        b.stage_current_menu_content(
            &v,
            0,
            7,
            InventoryLimits {
                maximum_payload_bytes: 1
            }
        ),
        Err(SurvivalProjectionError::Inventory(
            InventoryCodecError::PayloadLimit
        ))
    );
    assert_eq!(
        wrong.stage_current_menu_content(&v, 0, 7, limits()),
        Err(SurvivalProjectionError::ProfileMismatch)
    );
    drop(v);
    assert_eq!(seen(&owner)?, before);
    click(&mut owner, 0, ClickButton::Left)?;
    let before = seen(&owner)?;
    let candidate = owner
        .prepare_controlled_inventory(before.request, click_action(36, ClickButton::Left))
        .map_err(show)?;
    assert_eq!(
        wrong.stage_prepared_menu_content(&candidate, 0, 7, limits()),
        Err(SurvivalProjectionError::ProfileMismatch)
    );
    drop(candidate);
    assert_eq!(seen(&owner)?, before);
    click(&mut owner, 0, ClickButton::Left)?;
    act(&mut owner, ControlledAction::OpenTable(pos(8, 1, 9)))?;
    click(&mut owner, 0, ClickButton::Left)?;
    click(&mut owner, 41, ClickButton::Left)?;
    let parts = owner.into_controlled_parts().map_err(|_| "parts")?;
    let mut owner =
        FractionalSurvival::restore_controlled(parts, context(), config()?).map_err(show)?;
    let before = seen(&owner)?;
    assert_eq!(before.context, ControlledMenuContext::RetainedTable);
    assert_eq!(
        b.stage_current_menu_content(
            &owner.borrow_controlled_snapshot().map_err(show)?,
            128,
            7,
            limits()
        ),
        Err(SurvivalProjectionError::MenuContext)
    );
    let candidate = owner
        .prepare_controlled_inventory(before.request, click_action(41, ClickButton::Right))
        .map_err(show)?;
    assert_eq!(
        b.stage_prepared_menu_content(&candidate, 128, 7, limits()),
        Err(SurvivalProjectionError::MenuContext)
    );
    drop(candidate);
    assert_eq!(seen(&owner)?, before);
    Ok(())
}
#[test]
fn unreachable_table_staged_body_retains_inputs_with_no_result_or_take_permission()
-> Result<(), String> {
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
    let decoded = decode(&stage_current(&owner, &b, 128, 7)?)?;
    assert_eq!(decoded.content.slots[0], None);
    assert_eq!(
        decoded.content.slots[1].map(|s| (s.item_id, s.count)),
        Some((501, 2))
    );
    assert!(matches!(
        owner.prepare_controlled_inventory(before.request, ControlledAction::TakeRecipe),
        Err(ControlledError::Table)
    ));
    let candidate = owner
        .prepare_controlled_inventory(before.request, click_action(41, ClickButton::Right))
        .map_err(show)?;
    let decoded = decode(
        &b.stage_prepared_menu_content(&candidate, 128, 7, limits())
            .map_err(show)?,
    )?;
    assert_eq!(decoded.content.slots[0], None);
    assert_eq!(
        decoded.content.slots[1].map(|s| (s.item_id, s.count)),
        Some((501, 1))
    );
    assert_eq!(
        decoded.content.carried.map(|s| (s.item_id, s.count)),
        Some((501, 1))
    );
    drop(candidate);
    assert_eq!(seen(&owner)?, before);
    Ok(())
}
