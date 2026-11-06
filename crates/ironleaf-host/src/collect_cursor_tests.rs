//! Original multi-slot controller sequences; no actual client or authentication.
use super::*;

fn prepared(capacity: u32, slots: &[(usize, u32)], carried: u8) -> Result<GameplaySlice, String> {
    let mut items = slots.to_vec();
    items.push((3, u32::from(carried)));
    let mut owner = client_owner(capacity_host(capacity, 3, &items)?)?;
    click(&mut owner, 39, 0, 0, &[(39, None)], material(carried))?;
    Ok(owner)
}

fn refused(
    owner: &mut GameplaySlice,
    bytes: &[u8],
    reason: InventoryRefusal,
) -> Result<(), String> {
    let before = state(owner)?;
    assert!(before.outputs.is_empty());
    assert!(matches!(owner.trusted_payload(0x12, bytes).map_err(show)?,
        GameplayReport::InventoryRefused { reason: actual, .. } if actual == reason));
    drain(owner);
    let mut after = state(owner)?;
    // Only this accepted refusal's input charge and correction state may move.
    assert_eq!(after.inputs, before.inputs + 1);
    assert_eq!(after.wire_state, before.wire_state + 1);
    after.inputs = before.inputs;
    after.wire_state = before.wire_state;
    assert_eq!(after, before);
    Ok(())
}

#[test]
fn collection_directions_follow_menu_roles_at_both_material_capacities() -> Result<(), String> {
    for capacity in [8, 64] {
        for reverse in [false, true] {
            let mut owner = prepared(
                capacity,
                &[(36, 3), (9, 3), (4, 4), (40, 2)],
                (capacity - 4) as u8,
            )?;
            let mut expected = ledger(&owner)?;
            let changes = if reverse {
                vec![(45, None), (40, material(2))]
            } else {
                vec![(1, None), (9, material(2))]
            };
            click(
                &mut owner,
                39,
                u8::from(reverse),
                6,
                &changes,
                material(capacity as u8),
            )?;
            let inventory = owner.host().actor().map_err(show)?.inventory;
            assert_eq!(inventory.slots()[3], None);
            assert_eq!(
                inventory.slots()[36].map(Stack::count),
                if reverse { Some(3) } else { None }
            );
            assert_eq!(
                inventory.slots()[9].map(Stack::count),
                Some(if reverse { 3 } else { 2 })
            );
            assert_eq!(
                inventory.slots()[4].map(Stack::count),
                Some(if reverse { 2 } else { 4 })
            );
            assert_eq!(
                inventory.slots()[40].map(Stack::count),
                if reverse { None } else { Some(2) }
            );
            assert_eq!(owner.host().cursor().map(Stack::count), Some(capacity));
            let after = ledger(&owner)?;
            expected.ledger.revision += 1;
            assert_eq!(after, expected);
        }
    }
    Ok(())
}

#[test]
fn collection_uses_partial_sources_before_full_and_keeps_exact_remainder() -> Result<(), String> {
    let mut owner = prepared(64, &[(9, 64), (10, 3), (36, 2), (40, 1)], 60)?;
    // Full menu9 precedes partial menu10, but receives no debit in pass one.
    click(
        &mut owner,
        39,
        0,
        6,
        &[(1, None), (10, material(1))],
        material(64),
    )?;
    let inventory = owner.host().actor().map_err(show)?.inventory;
    assert_eq!(inventory.slots()[9].map(Stack::count), Some(64));
    assert_eq!(inventory.slots()[10].map(Stack::count), Some(1));
    assert_eq!(inventory.slots()[40].map(Stack::count), Some(1));
    Ok(())
}

#[test]
fn collection_requires_complete_current_predictions_even_without_tool_projection()
-> Result<(), String> {
    let mut owner = owner()?;
    click(&mut owner, 36, 0, 0, &[(36, None)], material(4))?;
    let forged = click_bytes(owner.inventory_state(), 36, 0, 6, &[], material(8));
    refused(&mut owner, &forged, InventoryRefusal::PredictionMismatch)?;
    let components = click_bytes(owner.inventory_state(), 36, 0, 6, &[], worn_tool(1));
    refused(
        &mut owner,
        &components,
        InventoryRefusal::UnsupportedComponents,
    )?;
    click(
        &mut owner,
        36,
        0,
        6,
        &[(1, None), (37, None), (45, None)],
        material(8),
    )?;
    assert_eq!(total(&owner)?, 8);
    assert_eq!(owner.host().cursor().map(Stack::count), Some(8));
    Ok(())
}

#[test]
fn collection_prediction_components_bounds_and_malformed_input_never_install_items()
-> Result<(), String> {
    let mut owner = prepared(64, &[(9, 2)], 2)?;
    let state_id = owner.inventory_state();
    let valid = click_bytes(state_id, 39, 0, 6, &[(9, None)], material(4));
    let before = state(&owner)?;
    assert!(
        owner
            .trusted_payload(0x12, &valid[..valid.len() - 1])
            .is_err()
    );
    assert_eq!(state(&owner)?, before);
    for (slot, button, changes, carried, reason) in [
        (
            39,
            0,
            vec![],
            material(4),
            InventoryRefusal::PredictionMismatch,
        ),
        (
            39,
            0,
            vec![(9, None), (10, None)],
            material(4),
            InventoryRefusal::PredictionMismatch,
        ),
        (
            39,
            0,
            vec![(9, None)],
            material(5),
            InventoryRefusal::PredictionMismatch,
        ),
        (
            39,
            0,
            vec![(9, None)],
            worn_tool(1),
            InventoryRefusal::PredictionMismatch,
        ),
        (
            39,
            2,
            vec![],
            material(2),
            InventoryRefusal::UnsupportedMode,
        ),
        (0, 0, vec![], material(2), InventoryRefusal::UnsupportedSlot),
        (5, 0, vec![], material(2), InventoryRefusal::UnsupportedSlot),
        (
            -999,
            0,
            vec![],
            material(2),
            InventoryRefusal::UnsupportedSlot,
        ),
    ] {
        let bytes = click_bytes(owner.inventory_state(), slot, button, 6, &changes, carried);
        refused(&mut owner, &bytes, reason)?;
    }
    let future = click_bytes(
        owner.inventory_state() + 1,
        39,
        0,
        6,
        &[(9, None)],
        material(4),
    );
    refused(&mut owner, &future, InventoryRefusal::FutureState)?;
    let unknown = click_bytes(state_id, 39, 0, 6, &[(9, None)], material(4));
    refused(
        &mut owner,
        &unknown,
        InventoryRefusal::UnknownOrExpiredState,
    )?;
    Ok(())
}

#[test]
fn collect_place_cycle_cannot_replay_a_previous_semantic_collection() -> Result<(), String> {
    let mut owner = prepared(64, &[(9, 2)], 2)?;
    let base = owner.inventory_state();
    let collect = click_bytes(base, 39, 0, 6, &[(9, None)], material(4));
    let requests = [
        collect.clone(),
        click_bytes(base, 10, 0, 0, &[(10, material(4))], None),
        click_bytes(base, 10, 1, 0, &[(10, material(2))], material(2)),
        click_bytes(base, 9, 0, 0, &[(9, material(2))], None),
        click_bytes(base, 10, 0, 0, &[(10, None)], material(2)),
    ];
    for bytes in requests {
        assert!(matches!(
            owner.trusted_payload(0x12, &bytes).map_err(show)?,
            GameplayReport::InventoryApplied { .. }
        ));
        drain(&mut owner);
    }
    assert_eq!(owner.peer.replay_history_len(), 5);
    refused(&mut owner, &collect, InventoryRefusal::Replay)?;
    refused(
        &mut owner,
        &collect,
        InventoryRefusal::UnknownOrExpiredState,
    )?;
    assert_eq!(owner.host().cursor().map(Stack::count), Some(2));
    assert_eq!(
        owner.host().actor().map_err(show)?.inventory.slots()[9].map(Stack::count),
        Some(2)
    );
    Ok(())
}

#[test]
fn collect_output_failure_retains_candidate_and_history_then_retry_commits_once()
-> Result<(), String> {
    let mut owner = prepared(64, &[(9, 2), (36, 1), (40, 3)], 2)?;
    let bytes = click_bytes(
        owner.inventory_state(),
        39,
        0,
        6,
        &[(1, None), (9, None), (45, None)],
        material(8),
    );
    let before = state(&owner)?;
    let history = format!("{:?}", owner.peer.replay_history_observation());
    owner.limits.inventory.maximum_payload_bytes = 1;
    assert!(matches!(
        owner.trusted_payload(0x12, &bytes),
        Err(GameplaySliceError::Inventory(_))
    ));
    assert_eq!(state(&owner)?, before);
    assert_eq!(
        format!("{:?}", owner.peer.replay_history_observation()),
        history
    );
    owner.limits = limits();
    assert!(matches!(
        owner.trusted_payload(0x12, &bytes).map_err(show)?,
        GameplayReport::InventoryApplied { .. }
    ));
    drain(&mut owner);
    assert_eq!(owner.host().cursor().map(Stack::count), Some(8));
    refused(&mut owner, &bytes, InventoryRefusal::Replay)?;
    Ok(())
}

#[test]
fn collection_interrupts_drag_on_a_separate_publication_before_any_transfer() -> Result<(), String>
{
    let mut owner = prepared(64, &[(9, 2)], 2)?;
    click(&mut owner, -999, 0, 5, &[], material(2))?;
    assert!(owner.peer.has_active_drag());
    let bytes = click_bytes(owner.inventory_state(), 39, 0, 6, &[(9, None)], material(4));
    let before = state(&owner)?;
    let drag = format!("{:?}", owner.peer.drag_observation());
    owner.limits.inventory.maximum_payload_bytes = 1;
    assert!(matches!(
        owner.trusted_payload(0x12, &bytes),
        Err(GameplaySliceError::Inventory(_))
    ));
    assert_eq!(state(&owner)?, before);
    assert_eq!(format!("{:?}", owner.peer.drag_observation()), drag);
    owner.limits = limits();
    refused(&mut owner, &bytes, InventoryRefusal::DragInterrupted)?;
    assert!(!owner.peer.has_active_drag());
    click(&mut owner, 39, 0, 6, &[(9, None)], material(4))?;
    Ok(())
}

#[test]
fn empty_full_occupied_trigger_and_singular_worn_tool_collection_are_valid_noops()
-> Result<(), String> {
    let mut owner = capacity_owner(&[(3, 64), (9, 2)])?;
    click(&mut owner, 10, 0, 6, &[], None)?;
    click(&mut owner, 39, 0, 0, &[(39, None)], material(64))?;
    click(&mut owner, 39, 0, 6, &[], material(64))?;
    click(&mut owner, 39, 0, 0, &[(39, material(64))], None)?;
    click(&mut owner, 9, 0, 0, &[(9, None)], material(2))?;
    click(&mut owner, 39, 0, 6, &[], material(2))?;
    click(&mut owner, 9, 0, 0, &[(9, material(2))], None)?;
    click(&mut owner, 36, 0, 0, &[(36, None)], worn_tool(1))?;
    let mut expected = ledger(&owner)?;
    click(&mut owner, 36, 1, 6, &[], worn_tool(1))?;
    assert_eq!(
        owner
            .host()
            .cursor()
            .and_then(Stack::wear)
            .map(ToolWear::damage),
        Some(3)
    );
    expected.ledger.revision += 1;
    assert_eq!(ledger(&owner)?, expected);
    Ok(())
}
