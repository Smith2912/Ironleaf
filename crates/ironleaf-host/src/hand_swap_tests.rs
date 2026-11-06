//! Original F-key controller simulations; no client or native authentication.
use super::*;

fn swap_owner(capacity: u32, delayed: bool) -> Result<GameplaySlice, String> {
    let mut parts = host(true, false)?
        .into_motion_session_parts()
        .map_err(show)?;
    let mut inventory = Inventory::new(41, 41, capacity).map_err(show)?;
    inventory
        .set_slot(3, Some(Stack::new(ItemId(23), capacity - 1).map_err(show)?))
        .map_err(show)?;
    inventory
        .set_slot(
            40,
            Some(Stack::tool(ItemId(24), ToolWear::new(3, 10).map_err(show)?)),
        )
        .map_err(show)?;
    parts.actor.inventory = inventory;
    parts.cursor = InventorySession::with_cursor(Some(Stack::new(ItemId(23), 2).map_err(show)?));
    let timing = if delayed {
        MiningTiming::new(4, 2)
            .and_then(|t| t.with_delayed_completion(6, 4))
            .map_err(show)?
    } else {
        config()?.timing()
    };
    let configuration = ResourceModeConfig::new(
        MiningResourceProfile::new(BlockState(9), ItemId(23), capacity, ItemId(24), 10)
            .map_err(show)?,
        timing,
        config()?.harvest(),
        8,
        64,
        2.0,
    )
    .map_err(show)?;
    let ground = GroundItems::new(8, 64).map_err(show)?;
    let resources = MiningResources::fresh(
        configuration.profile(),
        ResourceView {
            editor: &parts.editor,
            inventory: &parts.actor.inventory,
            cursor: parts.cursor.cursor(),
            ground: ground.items(),
        },
    )
    .map_err(show)?;
    parts.resources = Some(ResourceSessionSnapshot::capture(&ground, &resources).map_err(show)?);
    let host =
        SliceHost::restore_resource_mode(parts, CONTEXT, configuration, Some((physics()?, 0)))
            .map_err(show)?;
    let mut owner = client_owner(host)?;
    send(&mut owner, ServerboundGameplay::SelectedSlot(3)).map_err(show)?;
    drain(&mut owner);
    Ok(owner)
}
fn swap(owner: &mut GameplaySlice) -> Result<(), String> {
    assert!(matches!(
        act(owner, 7, 0)?,
        GameplayReport::Action {
            sequence: 0,
            result: Ok(None)
        }
    ));
    Ok(())
}
fn hands(owner: &GameplaySlice) -> Result<[Option<Stack>; 2], String> {
    let slots = owner.host().actor().map_err(show)?.inventory.slots();
    Ok([slots[usize::from(owner.selected())], slots[40]])
}

#[test]
fn empty_hand_and_two_empty_hands_are_legitimate_zero_sequence_swaps() -> Result<(), String> {
    let mut owner = swap_owner(8, false)?;
    send(&mut owner, ServerboundGameplay::SelectedSlot(4)).map_err(show)?;
    drain(&mut owner);
    let tool = hands(&owner)?[1];
    swap(&mut owner)?;
    drain(&mut owner);
    assert_eq!(hands(&owner)?, [tool, None]);
    send(&mut owner, ServerboundGameplay::SelectedSlot(5)).map_err(show)?;
    drain(&mut owner);
    let revision = owner.host().inventory_session_revision();
    swap(&mut owner)?;
    drain(&mut owner);
    assert_eq!(hands(&owner)?, [None, None]);
    assert_eq!(owner.host().inventory_session_revision(), revision + 1);
    assert_eq!(
        owner.host().actor().map_err(show)?.inventory.slots()[4],
        tool
    );
    assert_eq!(owner.pending_ack(), None);
    assert_eq!(progress(&owner)?.last_sequence(), None);
    Ok(())
}

#[test]
fn repeated_zero_hand_swaps_keep_selected_cursor_wear_budget_and_receipts() -> Result<(), String> {
    for capacity in [8, 64] {
        let mut owner = swap_owner(capacity, false)?;
        success(act(&mut owner, 0, 5)?)?;
        drain(&mut owner);
        let before = state(&owner)?;
        let original = hands(&owner)?;
        for expected in [[original[1], original[0]], original] {
            let actor_revision = owner.host().actor().map_err(show)?.revision;
            let menu_revision = owner.host().inventory_session_revision();
            swap(&mut owner)?;
            assert_eq!(hands(&owner)?, expected);
            assert_eq!(owner.selected(), 3);
            assert_eq!(owner.host().cursor(), before.cursor);
            assert_eq!(
                owner.host().actor().map_err(show)?.revision,
                actor_revision + 1
            );
            assert_eq!(owner.host().inventory_session_revision(), menu_revision + 1);
            assert_eq!(progress(&owner)?.last_sequence(), Some(5));
            assert_eq!(owner.pending_ack(), before.ack);
            assert_eq!(owner.ground_tick(), 0);
            let projected = full_inventory(&drain(&mut owner))?;
            assert_eq!(projected.carried.map(|s| s.count), Some(2));
            let tool_slot = if expected[0].is_some_and(|s| s.wear().is_some()) {
                39
            } else {
                45
            };
            assert_eq!(projected.slots[tool_slot].and_then(|s| s.damage), Some(3));
        }
        assert_eq!(hands(&owner)?, original);
        let after = ledger(&owner)?;
        assert_eq!(
            after.ledger.material_budget,
            before
                .resources
                .as_ref()
                .ok_or("resources")?
                .ledger
                .material_budget
        );
        assert_eq!(after.ledger.spent_wear, 3);
        assert_eq!(after.ledger.broken_tools, 0);
        assert_eq!(after.ground, before.resources.ok_or("resources")?.ground);
    }
    Ok(())
}

#[test]
fn committed_hand_swap_cancels_active_and_delayed_mining_without_clock_credit() -> Result<(), String>
{
    for delayed in [false, true] {
        let mut owner = swap_owner(64, delayed)?;
        swap(&mut owner)?; // Select the real worn tool before starting the attempt.
        drain(&mut owner);
        success(act(&mut owner, 0, 1)?)?;
        if delayed {
            success(act(&mut owner, 3, 2)?)?;
        }
        assert!(progress(&owner)?.attempt().is_some());
        assert_eq!(progress(&owner)?.pending_finish().is_some(), delayed);
        let receipt = (progress(&owner)?.last_sequence(), owner.pending_ack());
        swap(&mut owner)?;
        drain(&mut owner);
        assert_eq!(progress(&owner)?.attempt(), None);
        assert_eq!(progress(&owner)?.pending_finish(), None);
        assert_eq!(
            (progress(&owner)?.last_sequence(), owner.pending_ack()),
            receipt
        );
        for _ in 0..7 {
            tick(&mut owner)?;
        }
        assert_eq!(
            owner.host().editor().block(TARGET).map_err(show)?,
            BlockState(9)
        );
        assert!(owner.host().ground_items().is_empty());
        assert_eq!(ledger(&owner)?.ledger.spent_wear, 3);
    }
    Ok(())
}

#[test]
fn failed_swap_output_preserves_pending_finish_and_retries_without_receipt_charge()
-> Result<(), String> {
    let mut owner = swap_owner(64, true)?;
    swap(&mut owner)?;
    drain(&mut owner);
    success(act(&mut owner, 0, 1)?)?;
    success(act(&mut owner, 3, 2)?)?;
    let before = state(&owner)?;
    let finish = progress(&owner)?.pending_finish();
    owner.limits.inventory.maximum_payload_bytes = 1;
    assert!(matches!(
        send(&mut owner, action(7, 0)?),
        Err(GameplaySliceError::Inventory(_))
    ));
    assert_eq!(state(&owner)?, before);
    assert_eq!(progress(&owner)?.pending_finish(), finish);
    owner.limits = limits();
    swap(&mut owner)?;
    let committed = state(&owner)?;
    assert!(matches!(
        send(&mut owner, action(7, 0)?),
        Err(GameplaySliceError::OutputPending)
    ));
    assert_eq!(state(&owner)?, committed);
    drain(&mut owner);
    assert_eq!(progress(&owner)?.pending_finish(), None);
    Ok(())
}

#[test]
fn correction_and_deferred_close_block_hands_and_positive_or_malformed_actions_refuse()
-> Result<(), String> {
    let mut owner = swap_owner(8, false)?;
    let before = state(&owner)?;
    let mut malformed = gameplay::encode_serverbound(&action(7, 0)?, limits().gameplay)
        .map_err(show)?
        .as_bytes()
        .to_vec();
    malformed.pop();
    assert!(
        owner
            .trusted_payload(action(7, 0)?.id(), &malformed)
            .is_err()
    );
    assert_eq!(state(&owner)?, before);
    rejected(act(&mut owner, 7, 1)?)?;
    drain(&mut owner);
    assert_eq!(
        hands(&owner)?,
        [before.inventory.slots()[3], before.inventory.slots()[40]]
    );
    let id = owner.queue_initial_position().map_err(show)?;
    drain(&mut owner);
    let physical = hands(&owner)?;
    let cursor = owner.host().cursor();
    assert!(!matches!(
        act(&mut owner, 7, 0)?,
        GameplayReport::Action { result: Ok(_), .. }
    ));
    drain(&mut owner);
    assert_eq!(hands(&owner)?, physical);
    assert_eq!(owner.host().cursor(), cursor);
    owner.trusted_payload(0x13, &[0]).map_err(show)?;
    assert!(owner.close_pending);
    let pending = owner.pending_teleport().ok_or("pending")?;
    acknowledge(&mut owner, pending.id(), pending.position())?;
    drain(&mut owner);
    assert!(owner.close_pending);
    assert!(!matches!(
        act(&mut owner, 7, 0)?,
        GameplayReport::Action { result: Ok(_), .. }
    ));
    drain(&mut owner);
    assert_eq!(hands(&owner)?, physical);
    assert_eq!(owner.host().cursor(), cursor);
    assert!(owner.close_pending);
    assert!(id > 0);
    Ok(())
}

#[test]
fn failed_swap_preserves_real_click_history_and_drag_until_successful_publication()
-> Result<(), String> {
    let mut owner = swap_owner(64, false)?;
    for (cursor, changes) in [(None, vec![(9, Some(2))]), (Some(2), vec![(9, None)])] {
        let click = inventory_click(owner.inventory_state(), 9, 0, &changes, cursor);
        owner.trusted_payload(0x12, &click).map_err(show)?;
        drain(&mut owner);
    }
    assert!(owner.peer.replay_history_len() != 0);
    let (state_bytes, length) = ironleaf_wire::primitive::encode_varint(owner.inventory_state());
    let mut drag = vec![0];
    drag.extend_from_slice(&state_bytes[..length]);
    drag.extend_from_slice(&(-999i16).to_be_bytes());
    drag.extend_from_slice(&[0, 5, 0, 1, 1, 2, 0, 0]);
    owner.trusted_payload(0x12, &drag).map_err(show)?;
    assert!(owner.peer.has_active_drag());
    let history = format!("{:?}", owner.peer.replay_history_observation());
    let drag = format!("{:?}", owner.peer.drag_observation());
    let before = state(&owner)?;
    owner.limits.inventory.maximum_payload_bytes = 1;
    assert!(matches!(
        send(&mut owner, action(7, 0)?),
        Err(GameplaySliceError::Inventory(_))
    ));
    assert_eq!(state(&owner)?, before);
    assert_eq!(
        format!("{:?}", owner.peer.replay_history_observation()),
        history
    );
    assert_eq!(format!("{:?}", owner.peer.drag_observation()), drag);
    owner.limits = limits();
    swap(&mut owner)?;
    assert_eq!(owner.peer.replay_history_len(), 0);
    assert!(!owner.peer.has_active_drag());
    Ok(())
}

#[test]
fn hand_swap_expires_old_click_history_drag_and_roundtrips_complete_custody() -> Result<(), String>
{
    let mut owner = swap_owner(64, false)?;
    let (state_bytes, state_length) =
        ironleaf_wire::primitive::encode_varint(owner.inventory_state());
    let mut drag = vec![0];
    drag.extend_from_slice(&state_bytes[..state_length]);
    drag.extend_from_slice(&(-999i16).to_be_bytes());
    drag.extend_from_slice(&[0, 5, 0, 1, 1, 2, 0, 0]);
    owner.trusted_payload(0x12, &drag).map_err(show)?;
    assert!(owner.peer.has_active_drag());
    swap(&mut owner)?;
    assert!(!owner.peer.has_active_drag());
    drain(&mut owner);
    swap(&mut owner)?;
    drain(&mut owner);
    let old_state = owner.inventory_state();
    let click = inventory_click(old_state, 39, 0, &[(39, None)], Some(63));
    // Current tool mode requires the complete carried prediction: move the
    // existing cursor first, then pick up the selected material.
    let place = inventory_click(old_state, 9, 0, &[(9, Some(2))], None);
    owner.trusted_payload(0x12, &place).map_err(show)?;
    drain(&mut owner);
    assert_eq!(owner.peer.replay_history_len(), 1);
    swap(&mut owner)?;
    drain(&mut owner);
    assert_eq!(owner.peer.replay_history_len(), 0);
    let before = hands(&owner)?;
    owner.trusted_payload(0x12, &click).map_err(show)?;
    drain(&mut owner);
    assert_eq!(
        owner.last_inventory_refusal(),
        Some(InventoryRefusal::UnknownOrExpiredState)
    );
    assert_eq!(hands(&owner)?, before);
    let snapshot = ledger(&owner)?;
    let physical = owner.host().motion_snapshot();
    let custody = crate::session_custody::SessionCustody::from_motion_parts(
        owner.into_session_parts().map_err(show)?,
        [0x31; 16],
    );
    let record = custody.record([0x41; 16]).map_err(show)?;
    let bytes = encode_playable_record(&record, crate::session_custody::LIMITS).map_err(show)?;
    assert_eq!(bytes[4], 5);
    let decoded = decode_playable_record(&bytes, crate::session_custody::LIMITS).map_err(show)?;
    let restored =
        crate::session_custody::SessionCustody::from_record(&decoded, 1).map_err(show)?;
    assert_eq!(restored.actor().inventory, custody.actor().inventory);
    // Menu replay revisions are connection-local; the saved item custody is exact.
    assert_eq!(restored.cursor().cursor(), custody.cursor().cursor());
    assert_eq!(restored.resource_snapshot(), Some(&snapshot));
    assert_eq!(restored.motion_snapshot(), physical);
    Ok(())
}
