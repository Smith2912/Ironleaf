//! Original complete-controller simulations, not a Minecraft-client playtest.
use super::*;

fn selected(owner: &mut GameplaySlice, slot: i16) -> Result<(), String> {
    send(owner, ServerboundGameplay::SelectedSlot(slot)).map_err(show)?;
    drain(owner);
    Ok(())
}
fn ground_units(owner: &GameplaySlice) -> u32 {
    owner
        .host()
        .ground_items()
        .iter()
        .map(|item| item.stack.count())
        .sum()
}
fn refusal(
    owner: &mut GameplaySlice,
    bytes: &[u8],
    reason: InventoryRefusal,
) -> Result<(), String> {
    let before = physical(owner)?;
    assert!(matches!(owner.trusted_payload(0x12, bytes).map_err(show)?,
        GameplayReport::InventoryRefused { reason: actual, .. } if actual == reason));
    drain(owner);
    assert_eq!(physical(owner)?, before);
    Ok(())
}

#[test]
fn selected_one_all_repeated_controls_keep_wear_receipts_and_conserved_custody()
-> Result<(), String> {
    for capacity in [8, 64] {
        let mut owner = client_owner(capacity_host(capacity, 3, &[(3, capacity)])?)?;
        selected(&mut owner, 3)?;
        success(act(&mut owner, 0, 5)?)?;
        drain(&mut owner);
        let before = ledger(&owner)?;
        // Retained26.3 facts:5 drops one,4 drops all. These are independent
        // protocol expectations, not aliases derived from the dispatcher.
        for status in [5, 5, 4] {
            success(act(&mut owner, status, 0)?)?;
            assert_eq!(packet_ids(&drain(&mut owner)), [0x12, 0, 1, 0x65, 0]);
            assert_eq!(owner.pending_ack(), Some(5));
            assert_eq!(progress(&owner)?.last_sequence(), Some(5));
            assert_eq!(progress(&owner)?.attempt(), None);
            assert_eq!(owner.ground_tick(), 0);
            assert_eq!(owned_material(&owner)? + ground_units(&owner), capacity);
        }
        assert_eq!(ground_units(&owner), capacity);
        assert_eq!(
            owner
                .host()
                .ground_items()
                .iter()
                .map(|i| i.stack.count())
                .collect::<Vec<_>>(),
            [1, 1, capacity - 2]
        );
        assert!(
            owner
                .host()
                .ground_items()
                .iter()
                .all(|i| i.available_at == 40 && i.position == BlockPos { x: 8, y: 1, z: 8 })
        );
        selected(&mut owner, 0)?;
        let tool = owner.host().actor().map_err(show)?.inventory.slots()[0];
        // The 64-unit fixture reaches its explicit ground-unit bound before tool drop.
        if capacity == 8 {
            success(act(&mut owner, 5, 0)?)?;
            drain(&mut owner);
            assert_eq!(owner.host().ground_items().last().map(|i| i.stack), tool);
        }
        let after = ledger(&owner)?;
        assert_eq!(after.ledger.material_budget, before.ledger.material_budget);
        assert_eq!(after.ledger.tool_budget, before.ledger.tool_budget);
        assert_eq!(after.ledger.spent_wear, 3);
        assert_eq!(after.ledger.broken_tools, 0);
    }
    Ok(())
}

#[test]
fn menu_throw_and_outside_cursor_drop_cover_storage_inputs_offhand_and_close() -> Result<(), String>
{
    for capacity in [8, 64] {
        let mut owner = client_owner(capacity_host(capacity, 3, &[(3, 4), (36, 2), (40, 2)])?)?;
        click(&mut owner, 1, 0, 4, &[(1, material(1))], None)?;
        click(&mut owner, 45, 1, 4, &[(45, None)], None)?;
        click(&mut owner, 39, 0, 0, &[(39, None)], material(4))?;
        // THROW while carrying has no extraction; its exact unchanged claims still matter.
        click(&mut owner, 1, 1, 4, &[], material(4))?;
        assert_eq!(owner.host().cursor().map(Stack::count), Some(4));
        click(&mut owner, -999, 1, 0, &[], material(3))?;
        click(&mut owner, -999, 0, 1, &[], None)?;
        assert_eq!(ground_units(&owner), 7);
        owner.trusted_payload(0x13, &[0]).map_err(show)?;
        drain(&mut owner);
        assert_eq!(owned_material(&owner)?, 1);
        assert_eq!(owner.host().cursor(), None);
        assert_eq!(
            owner.host().actor().map_err(show)?.inventory.slots()[36],
            None
        );
        assert_eq!(
            owner.host().actor().map_err(show)?.inventory.slots()[0]
                .and_then(Stack::wear)
                .map(ToolWear::damage),
            Some(3)
        );
    }
    Ok(())
}

#[test]
fn drop_prediction_stale_malformed_and_nonowned_requests_cannot_take_items() -> Result<(), String> {
    let mut owner = capacity_owner(&[(3, 4)])?;
    for (slot, button, mode, changes, carried, reason) in [
        (39, 0, 4, vec![], None, InventoryRefusal::PredictionMismatch),
        (
            39,
            1,
            4,
            vec![(39, material(3))],
            None,
            InventoryRefusal::PredictionMismatch,
        ),
        (0, 0, 4, vec![], None, InventoryRefusal::UnsupportedSlot),
        (5, 0, 4, vec![], None, InventoryRefusal::UnsupportedSlot),
        (-999, 0, 4, vec![], None, InventoryRefusal::UnsupportedSlot),
    ] {
        let bytes = click_bytes(
            owner.inventory_state(),
            slot,
            button,
            mode,
            &changes,
            carried,
        );
        refusal(&mut owner, &bytes, reason)?;
    }
    let bytes = click_bytes(
        owner.inventory_state(),
        39,
        0,
        4,
        &[(39, material(3))],
        None,
    );
    for end in 0..bytes.len() {
        let before = state(&owner)?;
        assert!(owner.trusted_payload(0x12, &bytes[..end]).is_err());
        assert_eq!(state(&owner)?, before);
    }
    let old_state = owner.inventory_state();
    selected(&mut owner, 3)?;
    success(act(&mut owner, 5, 0)?)?;
    drain(&mut owner);
    let stale = click_bytes(old_state, 39, 0, 4, &[(39, material(2))], None);
    refusal(&mut owner, &stale, InventoryRefusal::UnknownOrExpiredState)?;
    let before = physical(&owner)?;
    rejected(act(&mut owner, 4, 8)?)?;
    drain(&mut owner);
    assert_eq!(physical(&owner)?, before);
    Ok(())
}

#[test]
fn drop_output_failure_keeps_all_owners_history_drag_and_mining_unchanged() -> Result<(), String> {
    let mut owner = capacity_owner(&[(3, 4), (4, 2)])?;
    selected(&mut owner, 3)?;
    success(act(&mut owner, 0, 5)?)?;
    drain(&mut owner);
    let before = state(&owner)?;
    let history_len = owner.peer.replay_history_len();
    let complete_history = format!("{:?}", owner.peer.replay_history_observation());
    owner.limits.inventory.maximum_payload_bytes = 0;
    assert!(send(&mut owner, action(4, 0)?).is_err());
    assert_eq!(state(&owner)?, before);
    assert_eq!(owner.peer.replay_history_len(), history_len);
    assert_eq!(
        format!("{:?}", owner.peer.replay_history_observation()),
        complete_history
    );
    owner.limits = limits();
    click(&mut owner, 40, 0, 0, &[(40, None)], material(2))?;
    click(&mut owner, -999, 0, 5, &[], material(2))?;
    let before = state(&owner)?;
    assert!(owner.peer.has_active_drag());
    let drag = format!("{:?}", owner.peer.drag_observation());
    owner.limits.inventory.maximum_payload_bytes = 0;
    let outside = click_bytes(owner.inventory_state(), -999, 0, 0, &[], None);
    assert!(owner.trusted_payload(0x12, &outside).is_err());
    assert_eq!(state(&owner)?, before);
    assert!(owner.peer.has_active_drag());
    assert_eq!(format!("{:?}", owner.peer.drag_observation()), drag);
    owner.limits = limits();
    refusal(&mut owner, &outside, InventoryRefusal::DragInterrupted)?;
    assert!(!owner.peer.has_active_drag());
    click(&mut owner, -999, 0, 0, &[], None)?;
    assert_eq!(ground_units(&owner), 2);
    Ok(())
}

#[test]
fn ground_capacity_refuses_with_correction_and_no_extraction() -> Result<(), String> {
    let mut owner = capacity_owner(&[(3, 16)])?;
    selected(&mut owner, 3)?;
    for _ in 0..8 {
        success(act(&mut owner, 5, 0)?)?;
        drain(&mut owner);
    }
    let before = physical(&owner)?;
    rejected(act(&mut owner, 5, 0)?)?;
    assert_eq!(
        owner.last_inventory_refusal(),
        Some(InventoryRefusal::DropUnavailable)
    );
    drain(&mut owner);
    assert_eq!(physical(&owner)?, before);
    assert_eq!(owned_material(&owner)?, 8);
    assert_eq!(ground_units(&owner), 8);
    Ok(())
}

#[test]
fn empty_drop_replay_and_future_menu_bases_do_not_create_items() -> Result<(), String> {
    let mut owner = capacity_owner(&[(3, 4)])?;
    let base = owner.inventory_state();
    let empty = click_bytes(base, 40, 0, 4, &[], None);
    assert!(matches!(
        owner.trusted_payload(0x12, &empty).map_err(show)?,
        GameplayReport::InventoryApplied { .. }
    ));
    drain(&mut owner);
    refusal(&mut owner, &empty, InventoryRefusal::Replay)?;
    let future = click_bytes(
        owner.inventory_state() + 1,
        39,
        0,
        4,
        &[(39, material(3))],
        None,
    );
    refusal(&mut owner, &future, InventoryRefusal::FutureState)?;
    assert_eq!(ground_units(&owner), 0);
    assert_eq!(owned_material(&owner)?, 4);
    Ok(())
}

#[test]
fn ordinary_drops_keep_correction_and_deferred_close_authority() -> Result<(), String> {
    let mut owner = capacity_owner(&[(3, 4)])?;
    selected(&mut owner, 3)?;
    send(
        &mut owner,
        ServerboundGameplay::Move(gameplay::Movement {
            position: Some([8.0, 3.0, 8.0]),
            rotation: None,
            flags: 0,
        }),
    )
    .map_err(show)?;
    drain(&mut owner);
    let pending = owner.pending_teleport().ok_or("pending correction")?;
    owner.trusted_payload(0x13, &[0]).map_err(show)?;
    assert!(owner.close_pending);
    for status in [4, 5] {
        let before = physical(&owner)?;
        rejected(act(&mut owner, status, 0)?)?;
        drain(&mut owner);
        assert_eq!(physical(&owner)?, before);
        assert_eq!(owner.pending_teleport(), Some(pending));
    }
    let position = owner.host().position();
    acknowledge(&mut owner, pending.id(), position)?;
    drain(&mut owner);
    assert!(owner.pending_teleport().is_none());
    assert!(owner.close_pending);
    for status in [4, 5] {
        let before = physical(&owner)?;
        rejected(act(&mut owner, status, 0)?)?;
        drain(&mut owner);
        assert_eq!(physical(&owner)?, before);
    }
    tick(&mut owner)?;
    assert!(!owner.close_pending);
    assert_eq!(ground_units(&owner), 0);
    assert_eq!(owned_material(&owner)?, 4);
    Ok(())
}

#[test]
fn dropped_items_wait_forty_ticks_then_rejoin_inventory_and_v3_custody() -> Result<(), String> {
    let mut owner = capacity_owner(&[(3, 7)])?;
    selected(&mut owner, 3)?;
    success(act(&mut owner, 4, 0)?)?;
    drain(&mut owner);
    for _ in 0..39 {
        tick(&mut owner)?;
    }
    assert_eq!(ground_units(&owner), 7);
    let resources = ledger(&owner)?;
    let mut parts = owner.into_session_parts().map_err(show)?;
    assert_eq!(parts.resources, Some(resources.clone()));
    let custody = crate::session_custody::SessionCustody::from_motion_parts(parts, [7; 16]);
    let record = custody.record([3; 16]).map_err(show)?;
    let encoded = encode_playable_record(&record, crate::session_custody::LIMITS).map_err(show)?;
    let decoded = decode_playable_record(&encoded, crate::session_custody::LIMITS).map_err(show)?;
    let restored =
        crate::session_custody::SessionCustody::from_record(&decoded, 1).map_err(show)?;
    assert_eq!(restored.resource_snapshot(), Some(&resources));
    parts = restored.into_parts();
    let tick_value = parts.resources.as_ref().ok_or("resources")?.ground.tick;
    let host = SliceHost::restore_resource_mode(
        parts,
        CONTEXT,
        capacity_config()?,
        Some((physics()?, tick_value)),
    )
    .map_err(show)?;
    let mut owner = client_owner(host)?;
    drain(&mut owner);
    tick(&mut owner)?;
    tick(&mut owner)?;
    tick(&mut owner)?;
    assert_eq!(ground_units(&owner), 0);
    assert_eq!(owned_material(&owner)?, 7);
    Ok(())
}

#[test]
fn literal_action_four_drops_all_and_five_drops_one_with_zero_sequence() -> Result<(), String> {
    // Fixed payloads: action VarInt, packed position0 (eight bytes), face0,
    // sequence0. Numeric meanings come from M62_GAMEPLAY_FACTS_RELAY.md:33
    // and voluntary-drop-control-facts-70d65961.json ordinary_control_identity.
    // These are original literal vectors, not captured client traffic.
    const DROP_ALL: [u8; 11] = [4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    const DROP_ONE: [u8; 11] = [5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    for capacity in [8, 64] {
        for (payload, expected_remaining, expected_ground) in [
            (DROP_ALL, None, capacity),
            (DROP_ONE, Some(capacity - 1), 1),
        ] {
            let mut owner = client_owner(capacity_host(capacity, 3, &[(3, capacity)])?)?;
            selected(&mut owner, 3)?;
            let before = ledger(&owner)?;
            assert!(matches!(
                owner.trusted_payload(0x29, &payload).map_err(show)?,
                GameplayReport::Action {
                    sequence: 0,
                    result: Ok(None)
                }
            ));
            drain(&mut owner);
            assert_eq!(
                owner.host().actor().map_err(show)?.inventory.slots()[3].map(Stack::count),
                expected_remaining
            );
            assert_eq!(owner.host().ground_items().len(), 1);
            assert_eq!(
                owner.host().ground_items()[0].stack.count(),
                expected_ground
            );
            assert_eq!(owned_material(&owner)? + ground_units(&owner), capacity);
            assert_eq!(owner.selected(), 3);
            assert_eq!(progress(&owner)?.last_sequence(), None);
            assert_eq!(owner.pending_ack(), None);
            assert_eq!(owner.ground_tick(), 0);
            let after = ledger(&owner)?;
            assert_eq!(after.ledger.material_budget, before.ledger.material_budget);
            assert_eq!(after.ledger.spent_wear, before.ledger.spent_wear);
        }
    }
    Ok(())
}
