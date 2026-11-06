//! Original explicit-capacity controller fixtures, not native/client evidence.
use super::*;
#[path = "collect_cursor_tests.rs"]
mod collect_cursor_tests;
#[path = "held_item_placement_tests.rs"]
mod held_item_placement_tests;
#[path = "voluntary_drop_tests.rs"]
mod voluntary_drop_tests;

fn capacity_config() -> Result<ResourceModeConfig, String> {
    config_with_capacity(64)
}
fn config_with_capacity(capacity: u32) -> Result<ResourceModeConfig, String> {
    ResourceModeConfig::new(
        MiningResourceProfile::new(BlockState(9), ItemId(23), capacity, ItemId(24), 10)
            .map_err(show)?,
        config()?.timing(),
        config()?.harvest(),
        8,
        64,
        2.0,
    )
    .map_err(show)
}
// Synthetic fresh custody is assembled before deriving its one fresh ledger.
// This helper is never used to replenish or rewrite resumed resources.
fn capacity_host(
    capacity: u32,
    damage: u32,
    material: &[(usize, u32)],
) -> Result<SliceHost, String> {
    let mut entries = Vec::new();
    for x in 0..16 {
        for z in 0..16 {
            entries.push((LocalBlockPos { x, y: 0, z }, BlockState(9)));
        }
    }
    entries.push((LocalBlockPos { x: 10, y: 1, z: 8 }, BlockState(9)));
    entries.sort_by_key(|entry| entry.0);
    let editor = ChunkEditor::new(
        ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: BlockState(2),
            entries,
        },
        512,
    )
    .map_err(show)?;
    let mut inventory = Inventory::new(41, 41, capacity).map_err(show)?;
    inventory
        .set_slot(
            0,
            Some(Stack::tool(
                ItemId(24),
                ToolWear::new(damage, 10).map_err(show)?,
            )),
        )
        .map_err(show)?;
    for &(slot, count) in material {
        inventory
            .set_slot(slot, Some(Stack::new(ItemId(23), count).map_err(show)?))
            .map_err(show)?;
    }
    let cursor = InventorySession::new();
    let ground = GroundItems::new(8, 64).map_err(show)?;
    let config = config_with_capacity(capacity)?;
    let resources = MiningResources::fresh(
        config.profile(),
        ResourceView {
            editor: &editor,
            inventory: &inventory,
            cursor: None,
            ground: ground.items(),
        },
    )
    .map_err(show)?;
    let parts = FractionalSessionParts {
        editor,
        actor: ActorState {
            position: BlockPos { x: 8, y: 1, z: 8 },
            inventory,
        },
        cursor,
        motion: None,
        resources: Some(ResourceSessionSnapshot::capture(&ground, &resources).map_err(show)?),
    };
    SliceHost::restore_resource_mode(parts, CONTEXT, config, Some((physics()?, 0))).map_err(show)
}
fn capacity_owner(material: &[(usize, u32)]) -> Result<GameplaySlice, String> {
    client_owner(capacity_host(64, 3, material)?)
}
fn material(count: u8) -> Option<InventoryStack> {
    Some(InventoryStack {
        count,
        item_id: 1,
        damage: None,
    })
}
fn worn_tool(count: u8) -> Option<InventoryStack> {
    Some(InventoryStack {
        count,
        item_id: 733,
        damage: Some(3),
    })
}
fn click_bytes(
    state: i32,
    slot: i16,
    button: u8,
    mode: u8,
    changed: &[(i16, Option<InventoryStack>)],
    carried: Option<InventoryStack>,
) -> Vec<u8> {
    fn vi(out: &mut Vec<u8>, value: i32) {
        let (bytes, length) = ironleaf_wire::primitive::encode_varint(value);
        out.extend_from_slice(&bytes[..length]);
    }
    fn stack(out: &mut Vec<u8>, value: Option<InventoryStack>) {
        let Some(value) = value else {
            out.push(0);
            return;
        };
        out.push(1);
        vi(out, value.item_id);
        vi(out, i32::from(value.count));
        if let Some(damage) = value.damage {
            vi(out, 1);
            vi(out, 3);
            out.extend_from_slice(&play_inventory_request::damage_hash(damage).to_be_bytes());
        } else {
            vi(out, 0);
        }
        vi(out, 0);
    }
    let mut out = vec![0];
    vi(&mut out, state);
    out.extend_from_slice(&slot.to_be_bytes());
    out.extend_from_slice(&[button, mode]);
    vi(&mut out, changed.len() as i32);
    for &(slot, value) in changed {
        out.extend_from_slice(&slot.to_be_bytes());
        stack(&mut out, value);
    }
    stack(&mut out, carried);
    out
}
fn click(
    owner: &mut GameplaySlice,
    slot: i16,
    button: u8,
    mode: u8,
    changed: &[(i16, Option<InventoryStack>)],
    carried: Option<InventoryStack>,
) -> Result<(), String> {
    let bytes = click_bytes(
        owner.inventory_state(),
        slot,
        button,
        mode,
        changed,
        carried,
    );
    let report = owner.trusted_payload(0x12, &bytes).map_err(show)?;
    assert!(
        matches!(
            report,
            GameplayReport::InventoryApplied { .. } | GameplayReport::InventoryDragCollected { .. }
        ),
        "{report:?}"
    );
    drain(owner);
    Ok(())
}
fn owned_material(owner: &GameplaySlice) -> Result<u32, String> {
    Ok(owner
        .host()
        .actor()
        .map_err(show)?
        .inventory
        .slots()
        .iter()
        .copied()
        .chain([owner.host().cursor()])
        .flatten()
        .filter(|s| s.item() == ItemId(23))
        .map(Stack::count)
        .sum())
}
type PhysicalCustody = (
    Inventory,
    Option<Stack>,
    u64,
    u64,
    ResourceSessionSnapshot,
    Option<MotionSnapshot>,
    ChunkSnapshot,
);
fn physical(owner: &GameplaySlice) -> Result<PhysicalCustody, String> {
    Ok((
        owner.host().actor().map_err(show)?.inventory.clone(),
        owner.host().cursor(),
        owner.host().actor().map_err(show)?.revision,
        owner.host().inventory_session_revision(),
        ledger(owner)?,
        owner.host().motion_snapshot(),
        owner
            .host()
            .editor()
            .prepare_checkpoint()
            .map_err(show)?
            .snapshot()
            .clone(),
    ))
}

#[test]
fn nine_material_units_merge_split_quickmove_drag_and_worn_tool_roundtrip() -> Result<(), String> {
    let mut owner = capacity_owner(&[(1, 8), (9, 1)])?;
    let initial = ledger(&owner)?;
    click(&mut owner, 9, 0, 0, &[(9, None)], material(1))?;
    click(&mut owner, 37, 0, 0, &[(37, material(9))], None)?;
    assert_eq!(
        owner.host().actor().map_err(show)?.inventory.slots()[1].map(Stack::count),
        Some(9)
    );
    click(&mut owner, 37, 1, 0, &[(37, material(4))], material(5))?;
    click(&mut owner, 9, 0, 0, &[(9, material(5))], None)?;
    click(&mut owner, 9, 0, 1, &[(9, None), (37, material(9))], None)?;
    click(&mut owner, 37, 0, 0, &[(37, None)], material(9))?;
    click(&mut owner, -999, 0, 5, &[], material(9))?;
    click(&mut owner, 9, 1, 5, &[], material(9))?;
    click(&mut owner, 10, 1, 5, &[], material(9))?;
    click(
        &mut owner,
        -999,
        2,
        5,
        &[(9, material(4)), (10, material(4))],
        material(1),
    )?;
    click(&mut owner, 11, 0, 0, &[(11, material(1))], None)?;
    click(&mut owner, 36, 0, 0, &[(36, None)], worn_tool(1))?;
    click(&mut owner, 45, 0, 0, &[(45, worn_tool(1))], None)?;
    click(
        &mut owner,
        36,
        40,
        2,
        &[(36, worn_tool(1)), (45, None)],
        None,
    )?;
    click(&mut owner, 9, 0, 0, &[(9, None)], material(4))?;
    owner.trusted_payload(0x13, &[0]).map_err(show)?;
    drain(&mut owner);
    assert_eq!(owned_material(&owner)?, 9);
    assert_eq!(selected_wear(&owner)?, Some(3));
    let final_ledger = ledger(&owner)?.ledger;
    assert_eq!(final_ledger.material_budget, initial.ledger.material_budget);
    assert_eq!(final_ledger.tool_budget, initial.ledger.tool_budget);
    assert_eq!(final_ledger.spent_wear, initial.ledger.spent_wear);
    assert_eq!(
        final_ledger.destroyed_material,
        initial.ledger.destroyed_material
    );
    assert_eq!(final_ledger.broken_tools, initial.ledger.broken_tools);
    let before = physical(&owner)?;
    let custody = crate::session_custody::SessionCustody::from_motion_parts(
        owner.into_session_parts().map_err(show)?,
        [0x31; 16],
    );
    let record = custody.record([0x41; 16]).map_err(show)?;
    let encoded = encode_playable_record(&record, crate::session_custody::LIMITS).map_err(show)?;
    let decoded = decode_playable_record(&encoded, crate::session_custody::LIMITS).map_err(show)?;
    assert_eq!(decoded, record);
    let restored =
        crate::session_custody::SessionCustody::from_record(&decoded, 1).map_err(show)?;
    let host = SliceHost::restore_resource_mode(
        restored.into_parts(),
        CONTEXT,
        capacity_config()?,
        Some((physics()?, 0)),
    )
    .map_err(show)?;
    let owner = client_owner(host)?;
    assert_eq!(owner.host().actor().map_err(show)?.inventory, &before.0);
    assert_eq!(owner.host().cursor(), before.1);
    assert_eq!(ledger(&owner)?, before.4);
    assert_eq!(owner.host().motion_snapshot(), before.5);
    assert_eq!(owned_material(&owner)?, 9);
    Ok(())
}

#[test]
fn sixty_four_boundary_keeps_remainder_and_failed_output_or_forged_claims_keep_custody()
-> Result<(), String> {
    let mut owner = capacity_owner(&[(1, 63), (9, 2)])?;
    click(&mut owner, 9, 0, 0, &[(9, None)], material(2))?;
    let bytes = click_bytes(
        owner.inventory_state(),
        37,
        0,
        0,
        &[(37, material(64))],
        material(1),
    );
    let before = physical(&owner)?;
    let wire = owner.inventory_state();
    let inputs = owner.accepted_inputs();
    let history = *owner.peer.inventory_clicks;
    owner.limits.inventory.maximum_payload_bytes = 1;
    assert!(matches!(
        owner.trusted_payload(0x12, &bytes),
        Err(GameplaySliceError::Inventory(_))
    ));
    assert_eq!(physical(&owner)?, before);
    assert_eq!(owner.inventory_state(), wire);
    assert_eq!(owner.accepted_inputs(), inputs);
    assert_eq!(owner.peer.inventory_clicks.length, history.length);
    assert_eq!(
        owner
            .peer
            .inventory_clicks
            .entries
            .map(|e| e.map(|e| (e.key, e.published_state))),
        history
            .entries
            .map(|e| e.map(|e| (e.key, e.published_state)))
    );
    assert_eq!(owner.peer.queued, 0);
    owner.limits = limits();
    assert!(matches!(
        owner.trusted_payload(0x12, &bytes).map_err(show)?,
        GameplayReport::InventoryApplied { .. }
    ));
    let packets = drain(&mut owner);
    assert_eq!(full_inventory(&packets)?.slots[37], material(64));
    assert_eq!(owner.host().cursor().map(Stack::count), Some(1));
    let before = physical(&owner)?;
    let forged = click_bytes(
        owner.inventory_state(),
        37,
        0,
        0,
        &[(37, material(65))],
        None,
    );
    assert!(matches!(
        owner.trusted_payload(0x12, &forged).map_err(show)?,
        GameplayReport::InventoryRefused {
            reason: InventoryRefusal::PredictionMismatch,
            ..
        }
    ));
    drain(&mut owner);
    assert_eq!(physical(&owner)?, before);
    // A count-two damage claim is opaque, even though material counts now reach64.
    let forged = click_bytes(
        owner.inventory_state(),
        36,
        0,
        0,
        &[(36, None)],
        worn_tool(2),
    );
    assert!(matches!(
        owner.trusted_payload(0x12, &forged).map_err(show)?,
        GameplayReport::InventoryRefused {
            reason: InventoryRefusal::UnsupportedComponents,
            ..
        }
    ));
    drain(&mut owner);
    assert_eq!(physical(&owner)?, before);
    owner.trusted_payload(0x13, &[0]).map_err(show)?;
    drain(&mut owner);
    assert_eq!(owned_material(&owner)?, 65);
    assert_eq!(selected_wear(&owner)?, Some(3));
    assert_eq!(
        owner.host().actor().map_err(show)?.inventory.slots()[1].map(Stack::count),
        Some(64)
    );
    Ok(())
}

#[test]
fn nine_item_full_cycle_rejects_replayed_pipeline_without_count_or_wear_change()
-> Result<(), String> {
    let mut owner = capacity_owner(&[(1, 9)])?;
    let base = owner.inventory_state();
    let first = click_bytes(base, 37, 0, 0, &[(37, None)], material(9));
    let second = click_bytes(base, 37, 0, 0, &[(37, material(9))], None);
    for bytes in [&first, &second] {
        assert!(matches!(
            owner.trusted_payload(0x12, bytes).map_err(show)?,
            GameplayReport::InventoryApplied { .. }
        ));
        drain(&mut owner);
    }
    let before = physical(&owner)?;
    assert!(matches!(
        owner.trusted_payload(0x12, &first).map_err(show)?,
        GameplayReport::InventoryRefused {
            reason: InventoryRefusal::Replay,
            ..
        }
    ));
    drain(&mut owner);
    assert_eq!(physical(&owner)?, before);
    let future = click_bytes(
        owner.inventory_state() + 1,
        37,
        0,
        0,
        &[(37, None)],
        material(9),
    );
    assert!(matches!(
        owner.trusted_payload(0x12, &future).map_err(show)?,
        GameplayReport::InventoryRefused {
            reason: InventoryRefusal::FutureState,
            ..
        }
    ));
    drain(&mut owner);
    assert_eq!(physical(&owner)?, before);
    Ok(())
}

#[test]
fn wider_profiles_and_two_undamaged_tools_are_not_admitted_as_material_stacks() -> Result<(), String>
{
    let host = capacity_host(65, 0, &[(1, 9)])?;
    assert!(matches!(
        GameplaySlice::new_resource_motion(host, mapping(), tool(), limits(), 1),
        Err(GameplaySliceError::Mapping)
    ));
    let mut owner = client_owner(capacity_host(64, 0, &[])?)?;
    let before = physical(&owner)?;
    let two_tools = Some(InventoryStack {
        item_id: 733,
        count: 2,
        damage: None,
    });
    let bytes = click_bytes(owner.inventory_state(), 36, 0, 0, &[(36, None)], two_tools);
    assert!(matches!(
        owner.trusted_payload(0x12, &bytes).map_err(show)?,
        GameplayReport::InventoryRefused {
            reason: InventoryRefusal::PredictionMismatch,
            ..
        }
    ));
    drain(&mut owner);
    assert_eq!(physical(&owner)?, before);
    assert_eq!(
        owner.host().actor().map_err(show)?.inventory.slots()[0].map(Stack::count),
        Some(1)
    );
    Ok(())
}
