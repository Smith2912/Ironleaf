//! Original bounded complete-controller sequences; no real client or socket.
use super::*;

fn delayed_config() -> Result<ResourceModeConfig, String> {
    ResourceModeConfig::new(
        config()?.profile(),
        MiningTiming::new(4, 2)
            .and_then(|t| t.with_delayed_completion(6, 4))
            .map_err(show)?,
        config()?.harvest(),
        8,
        64,
        2.0,
    )
    .map_err(show)
}
fn delayed_owner(tool_present: bool) -> Result<GameplaySlice, String> {
    delayed_owner_seeded(tool_present, 0)
}
fn delayed_owner_seeded(tool_present: bool, seed: i32) -> Result<GameplaySlice, String> {
    let parts = host(tool_present, false)?
        .into_motion_session_parts()
        .map_err(show)?;
    let host =
        SliceHost::restore_resource_mode(parts, CONTEXT, delayed_config()?, Some((physics()?, 0)))
            .map_err(show)?;
    if tool_present {
        let mut owner = GameplaySlice::new_resource_motion(host, mapping(), tool(), limits(), 1)
            .map_err(show)?;
        let initial = drain(&mut owner);
        if seed != 0 {
            assert_eq!(owner.host().cursor(), None);
            assert_eq!(owner.peer.replay_history_len(), 0);
            assert!(!owner.peer.has_active_drag());
            assert!(owner.visible.is_empty());
            assert_eq!(owner.queued_outputs(), 0);
            let mut content = full_inventory(&initial)?;
            content.state_id = seed;
            owner.peer =
                ironleaf_integration::peer_inventory::HostPeerInitialization::reserve(None)
                    .map_err(show)?
                    .initial_player(content, limits().inventory, limits().gameplay)
                    .map_err(show)?;
            drain(&mut owner);
        }
        Ok(owner)
    } else {
        assert_eq!(seed, 0);
        let mut owner =
            GameplaySlice::new_resource_hand_motion(host, mapping(), limits()).map_err(show)?;
        drain(&mut owner);
        Ok(owner)
    }
}
fn pending(owner: &GameplaySlice) -> Result<Option<(i32, TimedAttempt)>, String> {
    Ok(progress(owner)?.pending_finish())
}
fn early(owner: &mut GameplaySlice) -> Result<(), String> {
    success(act(owner, 0, 1)?)?;
    drain(owner);
    success(act(owner, 3, 2)?)?;
    assert_eq!(pending(owner)?.map(|p| p.0), Some(2));
    assert_eq!(owner.ground_tick(), 0);
    assert_eq!(owner.peer.queued_outputs(), 0);
    Ok(())
}
fn advance(owner: &mut GameplaySlice, count: u64) -> Result<(), String> {
    for _ in 0..count {
        tick(owner)?;
    }
    Ok(())
}
#[test]
fn one_early_finish_completes_once_at_full_time_and_uses_the_whole_harvest_plan()
-> Result<(), String> {
    let mut owner = delayed_owner(true)?;
    let before = ledger(&owner)?;
    early(&mut owner)?;
    for next in 1..=4 {
        let packets = tick(&mut owner)?;
        assert_eq!(owner.ground_tick(), next);
        assert!(packets.iter().all(|p| matches!(
            gameplay::decode_clientbound(p.id, p.as_bytes(), limits().gameplay),
            Ok(ClientboundGameplay::Acknowledgement(_))
        )));
        assert_eq!(selected_wear(&owner)?, Some(3));
        assert_eq!(
            owner.host().editor().block(TARGET).map_err(show)?,
            BlockState(9)
        );
    }
    assert!(send(&mut owner, action(3, 2)?).is_err());
    let packets = tick(&mut owner)?;
    assert_eq!(packet_ids(&packets), [0, 8, 0x12, 1, 0x65, 0]);
    assert_eq!(owner.ground_tick(), 5);
    assert_eq!(selected_wear(&owner)?, Some(4));
    assert_eq!(pending(&owner)?, None);
    assert_eq!(progress(&owner)?.last_sequence(), Some(2));
    assert_eq!(owner.host().ground_items().len(), 1);
    assert_eq!(
        full_inventory(&packets)?.slots[36].and_then(|s| s.damage),
        Some(4)
    );
    assert_eq!(
        ledger(&owner)?.ledger.spent_wear,
        before.ledger.spent_wear + 1
    );
    assert_eq!(
        ledger(&owner)?.ledger.material_budget,
        before.ledger.material_budget
    );
    advance(&mut owner, 5)?;
    assert_eq!(selected_wear(&owner)?, Some(4));
    assert_eq!(
        ledger(&owner)?.ledger.spent_wear,
        before.ledger.spent_wear + 1
    );
    Ok(())
}
#[test]
fn delayed_output_preflight_failure_preserves_all_owners_for_one_exact_retry() -> Result<(), String>
{
    let mut owner = delayed_owner(true)?;
    early(&mut owner)?;
    advance(&mut owner, 4)?;
    let before = ledger(&owner)?;
    let attempt = pending(&owner)?;
    let state_id = owner.inventory_state();
    owner.limits.inventory.maximum_payload_bytes = 1;
    assert!(matches!(
        owner.tick(),
        Err(GameplaySliceError::Inventory(_))
    ));
    assert_eq!(ledger(&owner)?, before);
    assert_eq!(pending(&owner)?, attempt);
    assert_eq!(owner.inventory_state(), state_id);
    assert_eq!(owner.ground_tick(), 4);
    assert_eq!(owner.peer.queued_outputs(), 0);
    owner.limits = limits();
    assert_eq!(packet_ids(&tick(&mut owner)?), [0, 8, 0x12, 1, 0x65, 0]);
    assert_eq!(selected_wear(&owner)?, Some(4));
    assert_eq!(pending(&owner)?, None);
    Ok(())
}
#[test]
fn deferred_completion_counter_failure_preserves_pending_and_time() -> Result<(), String> {
    let mut owner = delayed_owner_seeded(true, i32::MAX)?;
    early(&mut owner)?;
    advance(&mut owner, 4)?;
    let before = ledger(&owner)?;
    let attempt = pending(&owner)?;
    assert!(matches!(
        owner.tick(),
        Err(GameplaySliceError::CounterOverflow)
    ));
    assert_eq!(pending(&owner)?, attempt);
    assert_eq!(ledger(&owner)?, before);
    assert_eq!(owner.inventory_state(), i32::MAX);
    assert_eq!(owner.ground_tick(), 4);
    assert_eq!(owner.queued_outputs(), 0);
    Ok(())
}
#[test]
fn deferred_completion_output_backpressure_grants_no_extra_tick() -> Result<(), String> {
    let mut owner = delayed_owner(true)?;
    early(&mut owner)?;
    advance(&mut owner, 4)?;
    assert!(owner.tick().map_err(show)?);
    let after = ledger(&owner)?;
    assert!(matches!(
        owner.tick(),
        Err(GameplaySliceError::OutputPending)
    ));
    assert_eq!(ledger(&owner)?, after);
    assert_eq!(owner.ground_tick(), 4);
    drain(&mut owner);
    Ok(())
}
#[test]
fn pending_finish_is_cancelled_by_zero_abort_selection_and_new_attempt() -> Result<(), String> {
    for mode in 0..3 {
        let mut owner = delayed_owner(true)?;
        early(&mut owner)?;
        match mode {
            0 => success(act(&mut owner, 2, 0)?)?,
            1 => {
                send(&mut owner, ServerboundGameplay::SelectedSlot(1)).map_err(show)?;
            }
            _ => success(act(&mut owner, 0, 3)?)?,
        }
        drain(&mut owner);
        assert_eq!(pending(&owner)?, None);
        advance(&mut owner, 6)?;
        assert_eq!(
            owner.host().editor().block(TARGET).map_err(show)?,
            BlockState(9)
        );
        assert_eq!(selected_wear(&owner)?, Some(3));
        assert!(owner.host().ground_items().is_empty());
    }
    Ok(())
}
#[test]
fn saved_physical_custody_never_restores_an_old_connections_pending_finish() -> Result<(), String> {
    let mut owner = delayed_owner(true)?;
    early(&mut owner)?;
    advance(&mut owner, 1)?;
    let before = ledger(&owner)?;
    let parts = owner.into_session_parts().map_err(show)?;
    let custody = crate::session_custody::SessionCustody::from_motion_parts(parts, [0x31; 16]);
    let record = custody.record([0x41; 16]).map_err(show)?;
    let bytes = encode_playable_record(&record, crate::session_custody::LIMITS).map_err(show)?;
    let record = decode_playable_record(&bytes, crate::session_custody::LIMITS).map_err(show)?;
    let restored = crate::session_custody::SessionCustody::from_record(&record, 1).map_err(show)?;
    let host = SliceHost::restore_resource_mode(
        restored.into_parts(),
        CONTEXT,
        delayed_config()?,
        Some((physics()?, before.ground.tick)),
    )
    .map_err(show)?;
    let mut owner = client_owner(host)?;
    assert_eq!(pending(&owner)?, None);
    advance(&mut owner, 6)?;
    assert_eq!(
        owner.host().editor().block(TARGET).map_err(show)?,
        BlockState(9)
    );
    assert_eq!(selected_wear(&owner)?, Some(3));
    assert_eq!(ledger(&owner)?.ledger, before.ledger);
    Ok(())
}
#[test]
fn no_finish_packet_never_harvests_and_hand_delayed_finish_creates_no_drop() -> Result<(), String> {
    let mut owner = delayed_owner(true)?;
    success(act(&mut owner, 0, 1)?)?;
    drain(&mut owner);
    advance(&mut owner, 8)?;
    assert_eq!(
        owner.host().editor().block(TARGET).map_err(show)?,
        BlockState(9)
    );
    let mut hand = delayed_owner(false)?;
    early(&mut hand)?;
    advance(&mut hand, 6)?;
    let packets = tick(&mut hand)?;
    assert_eq!(packet_ids(&packets), [8]);
    assert_eq!(hand.ground_tick(), 7);
    assert!(hand.host().ground_items().is_empty());
    assert_eq!(ledger(&hand)?.ledger.destroyed_material, 1);
    Ok(())
}

#[test]
fn correction_ack_and_deferred_close_preserve_close_first_failure_semantics() -> Result<(), String>
{
    let mut owner = delayed_owner(true)?;
    early(&mut owner)?;
    advance(&mut owner, 4)?;
    let id = owner.queue_initial_position().map_err(show)?;
    drain(&mut owner);
    let pending_before = pending(&owner)?;
    let before = ledger(&owner)?;
    assert!(matches!(
        owner.tick(),
        Err(GameplaySliceError::PendingPosition)
    ));
    assert_eq!(ledger(&owner)?, before);
    assert_eq!(pending(&owner)?, pending_before);
    assert!(matches!(
        owner.trusted_payload(0x13, &[0]).map_err(show)?,
        GameplayReport::InventoryCloseDeferred
    ));
    acknowledge(&mut owner, id, owner_position())?;
    drain(&mut owner);
    assert!(owner.close_pending);
    let acked = ledger(&owner)?;
    owner.limits.inventory.maximum_payload_bytes = 1;
    assert!(matches!(
        owner.tick(),
        Err(GameplaySliceError::Inventory(_))
    ));
    assert!(owner.close_pending);
    assert_eq!(ledger(&owner)?, acked);
    assert_eq!(pending(&owner)?, pending_before);
    assert_eq!(selected_wear(&owner)?, Some(3));
    owner.limits = limits();
    let packets = tick(&mut owner)?;
    assert_eq!(packet_ids(&packets), [0x12]);
    assert!(!owner.close_pending);
    assert_eq!(owner.ground_tick(), 5);
    assert_eq!(selected_wear(&owner)?, Some(3));
    assert!(owner.host().ground_items().is_empty());
    tick(&mut owner)?;
    assert_eq!(pending(&owner)?, None);
    assert_eq!(selected_wear(&owner)?, Some(3));
    assert_eq!(
        owner.host().editor().block(TARGET).map_err(show)?,
        BlockState(9)
    );
    Ok(())
}
fn owner_position() -> [f64; 3] {
    [8.5, 1.0, 8.5]
}

#[test]
fn trusted_airborne_motion_cancels_pending_harvest_without_wear_or_resource_loss()
-> Result<(), String> {
    let mut owner = delayed_owner(true)?;
    early(&mut owner)?;
    tick(&mut owner)?;
    owner.trusted_ground_input(16).map_err(show)?;
    drain(&mut owner);
    tick(&mut owner)?;
    assert!(!owner.host().motion_snapshot().ok_or("motion")?.grounded);
    assert_eq!(pending(&owner)?, None);
    owner.trusted_ground_input(0).map_err(show)?;
    drain(&mut owner);
    advance(&mut owner, 20)?;
    assert_eq!(selected_wear(&owner)?, Some(3));
    assert_eq!(
        owner.host().editor().block(TARGET).map_err(show)?,
        BlockState(9)
    );
    assert!(owner.host().ground_items().is_empty());
    Ok(())
}

#[test]
fn delayed_final_tool_use_removes_one_tool_and_preserves_one_harvested_unit() -> Result<(), String>
{
    let parts = custom_host(9, None, 0, 0)?
        .into_motion_session_parts()
        .map_err(show)?;
    let host =
        SliceHost::restore_resource_mode(parts, CONTEXT, delayed_config()?, Some((physics()?, 0)))
            .map_err(show)?;
    let mut owner = client_owner(host)?;
    let before = ledger(&owner)?;
    early(&mut owner)?;
    advance(&mut owner, 4)?;
    let packets = tick(&mut owner)?;
    assert_eq!(packet_ids(&packets), [0, 8, 0x12, 1, 0x65, 0]);
    assert_eq!(full_inventory(&packets)?.slots[36], None);
    assert_eq!(selected_wear(&owner)?, None);
    assert_eq!(owner.host().ground_items().len(), 1);
    let after = ledger(&owner)?;
    assert_eq!(after.ledger.spent_wear, before.ledger.spent_wear + 1);
    assert_eq!(after.ledger.broken_tools, before.ledger.broken_tools + 1);
    assert_eq!(after.ledger.material_budget, before.ledger.material_budget);
    advance(&mut owner, 4)?;
    assert_eq!(ledger(&owner)?.ledger.spent_wear, after.ledger.spent_wear);
    Ok(())
}
