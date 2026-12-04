//! Original complete-controller simulations using artificial item/block mappings.
//! The fixture's 733 is deliberately artificial; it does not assert the native
//! 26.3 pickaxe identity. Native projection tests use an independent literal.
//! Payload custody and v3 codec round trips are not a client, socket, native
//! authentication, filesystem durability, or vanilla physics observation.
use super::*;
#[path = "hand_swap_tests.rs"]
mod hand_swap_tests;
#[path = "resource_delayed_controller_tests.rs"]
mod resource_delayed_controller_tests;
#[path = "resource_stack_capacity_tests.rs"]
mod resource_stack_capacity_tests;
use ironleaf_java::gameplay_inventory::ContainerContent;
use ironleaf_storage::playable::{decode_playable_record, encode_playable_record};

fn tool() -> ToolProjection {
    ToolProjection {
        item: ItemId(24),
        item_id: 733,
        durability: 10,
    }
}
fn client_owner(host: SliceHost) -> Result<GameplaySlice, String> {
    let mut owner =
        GameplaySlice::new_resource_motion(host, mapping(), tool(), limits(), 1).map_err(show)?;
    drain(&mut owner);
    Ok(owner)
}
fn ledger(owner: &GameplaySlice) -> Result<ResourceSessionSnapshot, String> {
    owner
        .host()
        .resource_snapshot()
        .map_err(show)?
        .ok_or_else(|| "missing resources".into())
}
fn full_inventory(packets: &[OutputPacket]) -> Result<ContainerContent, String> {
    let packet = packets
        .iter()
        .find(|p| p.id == 0x12)
        .ok_or("full inventory packet")?;
    match gameplay_inventory::decode_inventory_payload(
        packet.id,
        packet.as_bytes(),
        limits().inventory,
    )
    .map_err(show)?
    {
        InventoryPayload::Content(value) => Ok(value),
        value => Err(format!("not full inventory: {value:?}")),
    }
}
fn packet_ids(packets: &[OutputPacket]) -> Vec<i32> {
    packets.iter().map(|p| p.id).collect()
}
fn selected_wear(owner: &GameplaySlice) -> Result<Option<u32>, String> {
    Ok(owner.host().actor().map_err(show)?.inventory.slots()[0]
        .and_then(Stack::wear)
        .map(ToolWear::damage))
}
fn start_and_wait(owner: &mut GameplaySlice, sequence: i32) -> Result<(), String> {
    success(act(owner, 0, sequence)?)?;
    drain(owner);
    tick(owner)?;
    tick(owner)?;
    Ok(())
}
// Explicit synthetic initial custody, with a fresh ledger derived only after
// these finite owned items are created. This is not a resume/refill operation.
fn custom_host(
    damage: u32,
    ordinary_fill: Option<u32>,
    drop_count: u32,
    delay: u64,
) -> Result<SliceHost, String> {
    let mut parts = host(true, false)?
        .into_motion_session_parts()
        .map_err(show)?;
    parts
        .actor
        .inventory
        .set_slot(
            0,
            Some(Stack::tool(
                ItemId(24),
                ToolWear::new(damage, 10).map_err(show)?,
            )),
        )
        .map_err(show)?;
    if let Some(first) = ordinary_fill {
        for slot in 1..36 {
            let count = if slot == 1 { first } else { 8 };
            parts
                .actor
                .inventory
                .set_slot(slot, Some(Stack::new(ItemId(23), count).map_err(show)?))
                .map_err(show)?;
        }
    }
    let mut ground = GroundItems::new(8, 64).map_err(show)?;
    if drop_count != 0 {
        ground
            .prepare_spawn(
                0,
                BlockPos { x: 8, y: 1, z: 8 },
                Stack::new(ItemId(23), drop_count).map_err(show)?,
                delay,
            )
            .map_err(show)?
            .commit();
    }
    let resources = MiningResources::fresh(
        config()?.profile(),
        ResourceView {
            editor: &parts.editor,
            inventory: &parts.actor.inventory,
            cursor: parts.cursor.cursor(),
            ground: ground.items(),
        },
    )
    .map_err(show)?;
    parts.resources = Some(ResourceSessionSnapshot::capture(&ground, &resources).map_err(show)?);
    SliceHost::restore_resource_mode(parts, CONTEXT, config()?, Some((physics()?, 0))).map_err(show)
}

#[test]
fn timed_tool_finish_publishes_complete_harvest_plan_and_actual_committed_revision()
-> Result<(), String> {
    let mut owner = client_owner(host(true, false)?)?;
    let initial = ledger(&owner)?;
    assert_eq!(initial.ledger.spent_wear, 3);
    start_and_wait(&mut owner, 1)?;
    let before_actor = owner.host().actor().map_err(show)?.revision;
    let report = act(&mut owner, 3, 2)?;
    let GameplayReport::Action {
        sequence: 2,
        result: Ok(Some(SliceOutcome::Broken(broken))),
    } = report
    else {
        return Err(format!("missing tool outcome: {report:?}"));
    };
    assert_eq!(
        owner.host().editor().block(TARGET).map_err(show)?,
        BlockState(2)
    );
    assert_eq!(selected_wear(&owner)?, Some(4));
    assert_eq!(
        broken.actor_revision,
        owner.host().actor().map_err(show)?.revision
    );
    assert_eq!(broken.actor_revision, before_actor + 1);
    assert_eq!(broken.remaining_items, 1);
    let packets = drain(&mut owner);
    assert_eq!(packet_ids(&packets), [0, 8, 0x12, 1, 0x65, 0]);
    assert!(packets[0].as_bytes().is_empty() && packets[5].as_bytes().is_empty());
    assert!(matches!(
        gameplay::decode_clientbound(packets[1].id, packets[1].as_bytes(), limits().gameplay)
            .map_err(show)?,
        ClientboundGameplay::BlockUpdate { state_id: 0, .. }
    ));
    let inventory = full_inventory(&packets)?;
    assert_eq!(inventory.state_id, owner.inventory_state());
    assert_eq!(
        inventory.slots[36],
        Some(InventoryStack {
            count: 1,
            item_id: 733,
            damage: Some(4)
        })
    );
    assert_eq!(inventory.carried, None);
    let ground = owner.host().ground_items();
    assert_eq!(ground.len(), 1);
    assert_eq!(ground[0].id, 1);
    assert_eq!(ground[0].position, TARGET);
    assert_eq!(ground[0].stack.count(), 1);
    assert_eq!(ground[0].available_at, 4);
    let spawn = packets[3].as_bytes();
    assert_eq!(spawn[0], 17); // Original per-ground-ID projection, player ID1 excluded.
    assert_eq!(spawn[17], 72);
    assert_eq!(&spawn[18..26], &10.5_f64.to_be_bytes());
    assert_eq!(&spawn[26..34], &1.25_f64.to_be_bytes());
    assert_eq!(&spawn[34..42], &8.5_f64.to_be_bytes());
    assert_eq!(&spawn[42..], &[0, 0, 0, 0, 0]);
    assert_eq!(packets[4].as_bytes(), [17, 5, 8, 1, 8, 7, 1, 1, 0, 0, 0xff]);
    let after = ledger(&owner)?;
    assert_eq!(after.ledger.material_budget, initial.ledger.material_budget);
    assert_eq!(after.ledger.tool_budget, initial.ledger.tool_budget);
    assert_eq!(after.ledger.destroyed_material, 0);
    assert_eq!(after.ledger.spent_wear, initial.ledger.spent_wear + 1);
    assert_eq!(after.ledger.broken_tools, 0);
    assert_eq!(owner.pending_ack(), Some(2));
    Ok(())
}

#[test]
fn tool_harvest_delay_then_full_pickup_admits_inventory_collect_remove_bundle() -> Result<(), String>
{
    let mut owner = client_owner(host(true, false)?)?;
    start_and_wait(&mut owner, 1)?;
    success(act(&mut owner, 3, 2)?)?;
    drain(&mut owner);
    let total_before = total(&owner)?;
    let initial = ledger(&owner)?;
    for next in [3, 4] {
        let packets = tick(&mut owner)?;
        assert!(!packets.iter().any(|p| matches!(p.id, 0x7f | 0x4e)));
        assert_eq!(owner.ground_tick(), next);
        assert_eq!(owner.host().ground_items().len(), 1);
        assert_eq!(total(&owner)?, total_before);
    }
    let packets = tick(&mut owner)?;
    assert_eq!(packet_ids(&packets), [0, 0x12, 0x7f, 0x4e, 0]);
    assert_eq!(packets[2].as_bytes(), [17, 1, 1]);
    assert_eq!(packets[3].as_bytes(), [1, 17]);
    assert!(owner.host().ground_items().is_empty());
    assert_eq!(owner.ground_tick(), 5); // Pickup and physics share one trusted interval.
    assert_eq!(total(&owner)?, total_before + 1);
    assert_eq!(
        full_inventory(&packets)?.slots[37].map(|s| s.count),
        Some(3)
    );
    let after = ledger(&owner)?;
    assert_eq!(after.ledger.material_budget, initial.ledger.material_budget);
    assert_eq!(after.ledger.spent_wear, initial.ledger.spent_wear);
    assert_eq!(after.ledger.destroyed_material, 0);
    assert_eq!(owner.visible.len(), 0);
    Ok(())
}

#[test]
fn initially_saved_drop_pairs_once_and_full_inventory_does_not_stall_clock_or_mint()
-> Result<(), String> {
    let mut owner = client_owner(custom_host(3, Some(8), 3, 0)?)?;
    let before = ledger(&owner)?;
    let inventory = owner.host().actor().map_err(show)?.inventory.clone();
    let packets = tick(&mut owner)?;
    assert_eq!(packet_ids(&packets), [0, 1, 0x65, 0]);
    assert_eq!(owner.ground_tick(), 1);
    assert_eq!(owner.visible.len(), 1);
    for next in 2..=4 {
        let packets = tick(&mut owner)?;
        assert!(
            !packets
                .iter()
                .any(|p| matches!(p.id, 1 | 0x65 | 0x7f | 0x4e | 0x12))
        );
        assert_eq!(owner.ground_tick(), next);
        assert_eq!(owner.host().actor().map_err(show)?.inventory, &inventory);
        let after = ledger(&owner)?;
        assert_eq!(after.ledger, before.ledger);
        assert_eq!(after.ground.entries, before.ground.entries);
        assert_eq!(after.ground.revision, before.ground.revision);
        assert_eq!(after.ground.next_id, before.ground.next_id);
    }
    Ok(())
}

#[test]
fn partial_pickup_updates_same_entity_stack_and_preserves_exact_remainder() -> Result<(), String> {
    let mut owner = client_owner(custom_host(3, Some(7), 3, 0)?)?;
    let before = ledger(&owner)?;
    let count = total(&owner)?;
    tick(&mut owner)?; // Initial pairing only.
    let packets = tick(&mut owner)?;
    assert_eq!(packet_ids(&packets), [0, 0x12, 0x65, 0]);
    assert_eq!(packets[2].as_bytes(), [17, 5, 8, 1, 8, 7, 2, 1, 0, 0, 0xff]);
    assert_eq!(
        full_inventory(&packets)?.slots[37].map(|s| s.count),
        Some(8)
    );
    assert_eq!(total(&owner)?, count + 1);
    assert_eq!(owner.host().ground_items()[0].id, 1);
    assert_eq!(owner.host().ground_items()[0].stack.count(), 2);
    assert_eq!(owner.ground_tick(), 2);
    assert_eq!(owner.visible.len(), 1);
    assert_eq!(
        ledger(&owner)?.ledger.material_budget,
        before.ledger.material_budget
    );
    assert_eq!(ledger(&owner)?.ledger.spent_wear, before.ledger.spent_wear);
    let ground = owner.host().ground_items().to_vec();
    let packets = tick(&mut owner)?;
    assert!(
        !packets
            .iter()
            .any(|p| matches!(p.id, 0x12 | 0x65 | 0x7f | 0x4e))
    );
    assert_eq!(owner.host().ground_items(), ground);
    assert_eq!(owner.ground_tick(), 3);
    assert_eq!(total(&owner)?, count + 1);
    Ok(())
}

#[test]
fn complete_output_preflight_failure_rolls_back_tool_finish_and_automatic_pickup()
-> Result<(), String> {
    let mut owner = client_owner(host(true, false)?)?;
    start_and_wait(&mut owner, 1)?;
    owner.limits.inventory.maximum_payload_bytes = 1;
    let before = state(&owner)?;
    let visible = format!("{:?}", owner.visible);
    assert!(send(&mut owner, action(3, 2)?).is_err());
    assert_eq!(state(&owner)?, before);
    assert_eq!(format!("{:?}", owner.visible), visible);
    owner.limits.inventory = limits().inventory;
    success(act(&mut owner, 3, 2)?)?; // Same sequence remains valid after discarded preparation.
    drain(&mut owner);
    tick(&mut owner)?;
    tick(&mut owner)?;
    owner.limits.inventory.maximum_payload_bytes = 1;
    let before = state(&owner)?;
    let visible = format!("{:?}", owner.visible);
    assert!(owner.tick().is_err());
    assert_eq!(state(&owner)?, before);
    assert_eq!(format!("{:?}", owner.visible), visible);
    owner.limits.inventory = limits().inventory;
    let packets = tick(&mut owner)?;
    assert_eq!(packet_ids(&packets), [0, 0x12, 0x7f, 0x4e, 0]);
    assert!(owner.host().ground_items().is_empty());
    Ok(())
}

#[test]
fn active_attempt_pickup_output_refusal_keeps_both_proofs_then_same_retry_finishes_once()
-> Result<(), String> {
    let mut owner = client_owner(custom_host(3, None, 1, 2)?)?;
    tick(&mut owner)?; // Pair the earlier item; complete its trusted interval1.
    assert_eq!(owner.ground_tick(), 1);
    success(act(&mut owner, 0, 1)?)?;
    drain(&mut owner);
    tick(&mut owner)?; // Interval2 makes pickup eligible; no pickup yet.
    let original = progress(&owner)?.attempt().ok_or("attempt")?;
    assert_eq!((original.started_at(), original.ready_at()), (1, 3));
    let before = state(&owner)?;
    let carried = total(&owner)?;
    owner.limits.inventory.maximum_payload_bytes = 1;
    assert!(matches!(
        owner.tick(),
        Err(GameplaySliceError::Inventory(_))
    ));
    assert_eq!(state(&owner)?, before);
    assert!(!owner.tick_pending());
    owner.limits.inventory = limits().inventory;
    let packets = tick(&mut owner)?; // Retry SAME pickup, no second START.
    assert_eq!(packet_ids(&packets), [0, 0x12, 0x7f, 0x4e, 0]);
    assert_eq!(owner.ground_tick(), 3);
    assert_eq!(total(&owner)?, carried + 1);
    assert!(owner.host().ground_items().is_empty());
    let rebased = progress(&owner)?.attempt().ok_or("attempt")?;
    assert_eq!(
        rebased.custody().actor_revision,
        original.custody().actor_revision + 1
    );
    assert_eq!(
        (
            rebased.started_at(),
            rebased.ready_at(),
            rebased.completion_at(),
            rebased.held()
        ),
        (
            original.started_at(),
            original.ready_at(),
            original.completion_at(),
            original.held()
        )
    );
    assert_eq!(progress(&owner)?.last_sequence(), Some(1));
    assert_eq!(progress(&owner)?.pending_ack(), None);
    success(act(&mut owner, 3, 2)?)?;
    drain(&mut owner);
    assert_eq!(selected_wear(&owner)?, Some(4));
    assert_eq!(
        owner.host().editor().block(TARGET).map_err(show)?,
        BlockState(2)
    );
    assert_eq!(owner.host().ground_items().len(), 1);
    assert_eq!(owner.host().ground_items()[0].id, 2);
    let after = state(&owner)?;
    assert!(send(&mut owner, action(3, 2)?).is_err());
    assert_eq!(state(&owner)?, after);
    Ok(())
}

#[test]
fn early_finish_receipt_replay_and_selected_tool_placement_cannot_spend_or_rebind_attempt()
-> Result<(), String> {
    let mut owner = client_owner(host(true, false)?)?;
    success(act(&mut owner, 0, 1)?)?;
    drain(&mut owner);
    let initial = ledger(&owner)?;
    rejected(act(&mut owner, 3, 2)?)?;
    drain(&mut owner);
    tick(&mut owner)?;
    tick(&mut owner)?;
    let before = state(&owner)?;
    assert!(send(&mut owner, action(3, 2)?).is_err());
    assert_eq!(state(&owner)?, before);
    let attempt = progress(&owner)?.attempt();
    rejected(send(&mut owner, placement(3)?).map_err(show)?)?;
    drain(&mut owner);
    assert_eq!(progress(&owner)?.attempt(), attempt);
    assert_eq!(selected_wear(&owner)?, Some(3));
    assert_eq!(ledger(&owner)?.ledger, initial.ledger);
    assert_eq!(ledger(&owner)?.ground.entries, initial.ground.entries);
    assert_eq!(owner.ground_tick(), 2);
    success(act(&mut owner, 3, 4)?)?;
    drain(&mut owner);
    let before = state(&owner)?;
    assert!(send(&mut owner, action(3, 4)?).is_err());
    assert_eq!(state(&owner)?, before);
    assert_eq!(selected_wear(&owner)?, Some(4));
    Ok(())
}

#[test]
fn final_wear_removes_tool_in_inventory_and_conserves_break_and_material_equations()
-> Result<(), String> {
    let mut owner = client_owner(custom_host(9, None, 0, 0)?)?;
    let before = ledger(&owner)?;
    start_and_wait(&mut owner, 1)?;
    success(act(&mut owner, 3, 2)?)?;
    let packets = drain(&mut owner);
    assert_eq!(packet_ids(&packets), [0, 8, 0x12, 1, 0x65, 0]);
    assert_eq!(full_inventory(&packets)?.slots[36], None);
    assert_eq!(selected_wear(&owner)?, None);
    assert_eq!(
        owner.host().actor().map_err(show)?.inventory.slots()[0],
        None
    );
    assert_eq!(packets[4].as_bytes(), [17, 5, 8, 1, 8, 7, 1, 1, 0, 0, 0xff]);
    let after = ledger(&owner)?;
    assert_eq!(after.ledger.material_budget, before.ledger.material_budget);
    assert_eq!(after.ledger.tool_budget, 1);
    assert_eq!(after.ledger.spent_wear, 10);
    assert_eq!(after.ledger.broken_tools, 1);
    assert_eq!(after.ledger.destroyed_material, 0);
    assert_eq!(after.ground.entries.len(), 1);
    Ok(())
}

#[test]
fn v3_codec_restore_preserves_wear_pending_drop_and_clock_but_requires_fresh_timed_start()
-> Result<(), String> {
    let mut owner = client_owner(host(true, false)?)?;
    start_and_wait(&mut owner, 1)?;
    success(act(&mut owner, 3, 2)?)?;
    drain(&mut owner);
    // Retire with a live attempt at a different, still-material target. The
    // saved physical custody must not turn that old connection proof into a new
    // connection's completed attempt.
    let next_target = BlockPos { x: 10, y: 0, z: 8 };
    let at = |status, sequence| -> Result<ServerboundGameplay, String> {
        Ok(ServerboundGameplay::Action(gameplay::PlayerAction {
            action: status,
            packed_position: packed_position::pack(next_target.x, next_target.y, next_target.z)
                .map_err(show)?,
            face: 1,
            sequence,
        }))
    };
    success(send(&mut owner, at(0, 3)?).map_err(show)?)?;
    drain(&mut owner);
    assert!(progress(&owner)?.attempt().is_some());
    let before = ledger(&owner)?;
    let carried_before = total(&owner)?;
    let motion = owner.host().motion_snapshot();
    let parts = owner.into_session_parts().map_err(show)?;
    let custody = crate::session_custody::SessionCustody::from_motion_parts(parts, [0x31; 16]);
    let record = custody.record([0x41; 16]).map_err(show)?;
    let bytes = encode_playable_record(&record, crate::session_custody::LIMITS).map_err(show)?;
    let record = decode_playable_record(&bytes, crate::session_custody::LIMITS).map_err(show)?;
    let restored = crate::session_custody::SessionCustody::from_record(&record, 1).map_err(show)?;
    assert!(restored.matches_identity(&[0x31; 16]));
    assert_eq!(restored.resource_snapshot(), Some(&before));
    assert_eq!(restored.motion_snapshot(), motion);
    let host = SliceHost::restore_resource_mode(
        restored.into_parts(),
        CONTEXT,
        config()?,
        Some((physics()?, before.ground.tick)),
    )
    .map_err(show)?;
    let mut owner = client_owner(host)?;
    assert_eq!(ledger(&owner)?, before);
    assert_eq!(owner.ground_tick(), 2);
    assert_eq!(selected_wear(&owner)?, Some(4));
    assert!(progress(&owner)?.attempt().is_none());
    assert_eq!(progress(&owner)?.last_sequence(), None);
    let packets = tick(&mut owner)?;
    assert_eq!(packet_ids(&packets), [0, 1, 0x65, 0]);
    let mut after_pairing = before.clone();
    after_pairing.ground.tick += 1;
    assert_eq!(ledger(&owner)?, after_pairing);
    rejected(send(&mut owner, at(3, 1)?).map_err(show)?)?;
    drain(&mut owner);
    assert_eq!(owner.host().ground_items(), before.ground.entries);
    assert_eq!(selected_wear(&owner)?, Some(4));
    assert_eq!(
        owner.host().editor().block(next_target).map_err(show)?,
        BlockState(9)
    );
    success(send(&mut owner, at(0, 2)?).map_err(show)?)?;
    drain(&mut owner);
    tick(&mut owner)?;
    tick(&mut owner)?;
    success(send(&mut owner, at(3, 3)?).map_err(show)?)?;
    drain(&mut owner);
    assert_eq!(
        owner.host().editor().block(next_target).map_err(show)?,
        BlockState(2)
    );
    assert_eq!(selected_wear(&owner)?, Some(5));
    // Drop A was collected during the unchanged-tool attempt on B. Preserve
    // exact custody instead of assuming that both drops remain on the ground.
    assert_eq!(owner.host().ground_items().len(), 1);
    let remaining = owner.host().ground_items()[0];
    assert_eq!(
        (remaining.id, remaining.position, remaining.stack.count()),
        (2, next_target, 1)
    );
    assert_eq!(remaining.stack.item(), ItemId(23));
    assert_eq!(total(&owner)?, carried_before + 1);
    assert_eq!(
        ledger(&owner)?.ledger.material_budget,
        before.ledger.material_budget
    );
    Ok(())
}

#[test]
fn selection_change_makes_old_tool_attempt_stale_without_spending_wear_or_material()
-> Result<(), String> {
    let mut owner = client_owner(host(true, false)?)?;
    let before = ledger(&owner)?;
    success(act(&mut owner, 0, 1)?)?;
    drain(&mut owner);
    assert!(progress(&owner)?.attempt().is_some());
    for selected in [1, 0] {
        send(&mut owner, ServerboundGameplay::SelectedSlot(selected)).map_err(show)?;
        drain(&mut owner);
    }
    assert!(progress(&owner)?.attempt().is_none());
    tick(&mut owner)?;
    tick(&mut owner)?;
    rejected(act(&mut owner, 3, 2)?)?;
    drain(&mut owner);
    assert_eq!(
        owner.host().editor().block(TARGET).map_err(show)?,
        BlockState(9)
    );
    assert_eq!(selected_wear(&owner)?, Some(3));
    assert!(owner.host().ground_items().is_empty());
    assert_eq!(ledger(&owner)?.ledger, before.ledger);
    assert_eq!(progress(&owner)?.last_sequence(), Some(2));
    let after = state(&owner)?;
    assert!(send(&mut owner, action(3, 2)?).is_err());
    assert_eq!(state(&owner)?, after);
    Ok(())
}

#[test]
fn jump_on_last_tool_interval_cancels_attempt_and_airborne_requests_cannot_harvest()
-> Result<(), String> {
    let mut owner = client_owner(host(true, false)?)?;
    let before = ledger(&owner)?;
    success(act(&mut owner, 0, 1)?)?;
    drain(&mut owner);
    tick(&mut owner)?;
    assert_eq!(owner.ground_tick(), 1);
    assert!(progress(&owner)?.attempt().is_some());
    owner.trusted_ground_input(16).map_err(show)?;
    tick(&mut owner)?;
    assert_eq!(owner.ground_tick(), 2);
    assert!(!owner.host().motion_snapshot().ok_or("motion")?.grounded);
    assert!(progress(&owner)?.attempt().is_none());
    for (status, sequence) in [(0, 2), (3, 3)] {
        let report = act(&mut owner, status, sequence)?;
        assert!(matches!(
            report,
            GameplayReport::Action {
                result: Err(ActionRefusal::UnsupportedMiningConditions),
                ..
            }
        ));
        drain(&mut owner);
    }
    assert_eq!(selected_wear(&owner)?, Some(3));
    assert_eq!(
        owner.host().editor().block(TARGET).map_err(show)?,
        BlockState(9)
    );
    assert!(owner.host().ground_items().is_empty());
    assert_eq!(ledger(&owner)?.ledger, before.ledger);
    owner.trusted_ground_input(0).map_err(show)?;
    for _ in 0..12 {
        if owner.host().motion_snapshot().ok_or("motion")?.grounded {
            break;
        }
        tick(&mut owner)?;
    }
    assert!(
        owner
            .host()
            .motion_snapshot()
            .ok_or("landed motion")?
            .grounded
    );
    rejected(act(&mut owner, 3, 4)?)?;
    drain(&mut owner);
    assert_eq!(selected_wear(&owner)?, Some(3));
    start_and_wait(&mut owner, 5)?;
    success(act(&mut owner, 3, 6)?)?;
    drain(&mut owner);
    assert_eq!(selected_wear(&owner)?, Some(4));
    Ok(())
}

#[test]
fn raw_tool_resource_item_alias_is_refused_at_explicit_projection_admission() -> Result<(), String>
{
    let mut alias = tool();
    alias.item_id = mapping().item_id;
    assert!(matches!(
        GameplaySlice::new_resource_motion(host(true, false)?, mapping(), alias, limits(), 1),
        Err(GameplaySliceError::Mapping)
    ));
    Ok(())
}

mod plains_region_drops_and_placement_tests {
    use super::*;
    use ironleaf_integration::normal_region::{
        AIR, APPLE_ITEM, DIRT, DIRT_ITEM, GRASS, OAK_LEAVES, OAK_LOG, OAK_LOG_ITEM,
        OAK_SAPLING_ITEM, SHORT_GRASS, STICK_ITEM, SURFACE, generate_full_depth_region,
        region_harvest_drop,
    };
    use ironleaf_java::{
        gameplay::{ClientboundGameplay, decode_clientbound},
        item_entities::{self, ItemEntityPacket},
    };

    fn region_mapping() -> GameplayMapping {
        GameplayMapping {
            default_state: AIR,
            fill_state: SURFACE,
            default_id: 0,
            fill_id: 14,
            item: ItemId(23),
            item_id: 62,
        }
    }

    fn region_tool() -> ToolProjection {
        ToolProjection {
            item: ItemId(24),
            item_id: ToolProjection::STONE_PICKAXE_26_3_ITEM_ID,
            durability: 131,
        }
    }

    fn region_config(editor: &ChunkEditor) -> Result<ResourceModeConfig, String> {
        ResourceModeConfig::new(
            MiningResourceProfile::new(SURFACE, ItemId(23), 64, ItemId(24), 131).map_err(show)?,
            MiningTiming::new(4, 2).map_err(show)?,
            HarvestPolicy {
                wear_cost: 1,
                pickup_delay: 2,
                maximum_staged_slots: 41,
                maximum_staged_entries: 512,
            },
            8,
            64,
            2.0,
        )
        .map(|config| config.for_full_depth_region(editor))
        .map_err(show)
    }

    fn find_stand_and_target(
        editor: &ChunkEditor,
        mut predicate: impl FnMut(BlockPos, BlockState) -> bool,
    ) -> Option<(BlockPos, BlockPos)> {
        for x in -14..30 {
            for z in -14..30 {
                for y in 55..110 {
                    let stand = BlockPos { x, y, z };
                    let below = BlockPos { x, y: y - 1, z };
                    let head = BlockPos { x, y: y + 1, z };
                    if editor.block(below) != Ok(GRASS)
                        || editor.block(stand) != Ok(AIR)
                        || editor.block(head) != Ok(AIR)
                    {
                        continue;
                    }
                    for dx in -1..=1 {
                        for dy in -1..=1 {
                            for dz in -1..=1 {
                                if dx * dx + dy * dy + dz * dz > 2 {
                                    continue;
                                }
                                let target = BlockPos {
                                    x: x + dx,
                                    y: y + dy,
                                    z: z + dz,
                                };
                                if target == stand || target == head || target == below {
                                    continue;
                                }
                                if let Ok(state) = editor.block(target)
                                    && predicate(target, state)
                                {
                                    return Some((stand, target));
                                }
                            }
                        }
                    }
                }
            }
        }
        None
    }

    fn build_region_host(
        editor: ChunkEditor,
        stand: BlockPos,
        revision: u64,
        extra_slots: &[(usize, Stack)],
    ) -> Result<SliceHost, String> {
        let mut inventory = Inventory::new(41, 41, 64).map_err(show)?;
        inventory
            .set_slot(
                0,
                Some(Stack::tool(
                    ItemId(24),
                    ToolWear::new(0, 131).map_err(show)?,
                )),
            )
            .map_err(show)?;
        for &(slot, stack) in extra_slots {
            inventory.set_slot(slot, Some(stack)).map_err(show)?;
        }
        let cursor = InventorySession::new();
        let ground = GroundItems::new(8, 64).map_err(show)?;
        let config = region_config(&editor)?;
        let ledger = MiningResources::fresh(
            config.profile(),
            ResourceView {
                editor: &editor,
                inventory: &inventory,
                cursor: cursor.cursor(),
                ground: ground.items(),
            },
        )
        .map_err(show)?;
        let mut snapshot = ledger.snapshot();
        snapshot.revision = revision;
        let ledger = MiningResources::restore(
            config.profile(),
            &snapshot,
            ResourceView {
                editor: &editor,
                inventory: &inventory,
                cursor: cursor.cursor(),
                ground: ground.items(),
            },
        )
        .map_err(show)?;
        let resources = ResourceSessionSnapshot::capture(&ground, &ledger).map_err(show)?;
        SliceHost::restore_resource_mode(
            FractionalSessionParts {
                editor,
                actor: ActorState {
                    position: stand,
                    inventory,
                },
                cursor,
                motion: None,
                resources: Some(resources),
            },
            FlatContext {
                dimension_id: 0,
                biome_id: 0,
                minimum_y: -64,
                maximum_y: 319,
            },
            config,
            Some((physics()?, 0)),
        )
        .map_err(show)
    }

    fn build_region_slice(
        editor: ChunkEditor,
        stand: BlockPos,
        revision: u64,
        extra_slots: &[(usize, Stack)],
    ) -> Result<GameplaySlice, String> {
        let host = build_region_host(editor, stand, revision, extra_slots)?;
        let mut owner =
            GameplaySlice::new_resource_motion(host, region_mapping(), region_tool(), limits(), 1)
                .map_err(show)?;
        drain(&mut owner);
        Ok(owner)
    }

    fn break_target_and_check_wire(
        target_block: BlockState,
        desired_drop: Option<ItemId>,
        expected_wire_item: Option<i32>,
    ) -> Result<(), String> {
        let editor = generate_full_depth_region(0, ChunkPos { x: 0, z: 0 }).map_err(show)?;
        let mut chosen_rev = None;
        let (stand, target) = find_stand_and_target(&editor, |pos, state| {
            if state != target_block {
                return false;
            }
            if target_block == OAK_LEAVES {
                for rev in 0..600_u64 {
                    if region_harvest_drop(OAK_LEAVES, None, pos, rev) == desired_drop {
                        chosen_rev = Some(rev);
                        return true;
                    }
                }
                false
            } else {
                chosen_rev = Some(0);
                true
            }
        })
        .ok_or_else(|| format!("missing reachable {target_block:?} for {desired_drop:?}"))?;
        let rev = chosen_rev.ok_or("missing revision")?;
        let mut owner = build_region_slice(editor, stand, rev, &[])?;
        send(&mut owner, ServerboundGameplay::SelectedSlot(2)).map_err(show)?;
        drain(&mut owner);

        let packed = packed_position::pack(target.x, target.y, target.z).map_err(show)?;
        let start = ServerboundGameplay::Action(gameplay::PlayerAction {
            action: 0,
            packed_position: packed,
            face: 1,
            sequence: 1,
        });
        success(send(&mut owner, start).map_err(show)?)?;
        drain(&mut owner);
        let finish = ServerboundGameplay::Action(gameplay::PlayerAction {
            action: 3,
            packed_position: packed,
            face: 1,
            sequence: 2,
        });
        success(send(&mut owner, finish).map_err(show)?)?;
        let mut packets = drain(&mut owner);
        for _ in 0..100 {
            if packets.iter().any(|p| p.id == 0x08) {
                break;
            }
            packets.extend(tick(&mut owner)?);
        }
        let block_update = packets
            .iter()
            .find(|p| p.id == 0x08)
            .ok_or("missing BlockUpdate")?;
        assert_eq!(
            decode_clientbound(0x08, block_update.as_bytes(), limits().gameplay).map_err(show)?,
            ClientboundGameplay::BlockUpdate {
                packed_position: packed,
                state_id: 0,
            }
        );
        assert!(packets.iter().all(|p| p.id != 0x12));

        if let Some(wire_item_id) = expected_wire_item {
            assert!(packets.iter().any(|p| p.id == 1), "missing AddEntity");
            let data_pkt = packets
                .iter()
                .find(|p| p.id == 0x65)
                .ok_or("missing SetEntityData")?;
            let (entity_id, _) =
                ironleaf_wire::primitive::decode_varint(data_pkt.as_bytes()).map_err(show)?;
            let expected_data = item_entities::encode(
                ItemEntityPacket::Stack {
                    id: entity_id,
                    stack: InventoryStack {
                        count: 1,
                        item_id: wire_item_id,
                        damage: None,
                    },
                },
                item_entities::MAXIMUM_PAYLOAD_BYTES,
            )
            .map_err(show)?;
            assert_eq!(data_pkt.as_bytes(), expected_data.as_slice());

            let mut collected_packets = Vec::new();
            for _ in 0..10 {
                collected_packets.extend(tick(&mut owner)?);
                if collected_packets.iter().any(|p| p.id == 0x12) {
                    break;
                }
            }
            let content = full_inventory(&collected_packets)?;
            assert_eq!(
                content.slots[37],
                Some(InventoryStack {
                    count: 1,
                    item_id: wire_item_id,
                    damage: None,
                })
            );
        } else {
            assert!(packets.iter().all(|p| p.id != 1 && p.id != 0x65));
        }
        Ok(())
    }

    #[test]
    fn plains_hand_break_emits_drop_entities_and_picks_up_region_items_into_hotbar()
    -> Result<(), String> {
        break_target_and_check_wire(GRASS, Some(DIRT_ITEM), Some(55))?;
        break_target_and_check_wire(DIRT, Some(DIRT_ITEM), Some(55))?;
        break_target_and_check_wire(OAK_LOG, Some(OAK_LOG_ITEM), Some(163))?;
        break_target_and_check_wire(OAK_LEAVES, Some(OAK_SAPLING_ITEM), Some(77))?;
        break_target_and_check_wire(OAK_LEAVES, Some(STICK_ITEM), Some(1060))?;
        break_target_and_check_wire(OAK_LEAVES, Some(APPLE_ITEM), Some(1007))?;
        break_target_and_check_wire(OAK_LEAVES, None, None)?;
        Ok(())
    }

    #[test]
    fn plains_place_dirt_and_oak_log_into_air_and_short_grass_and_refuse_nonplaceable()
    -> Result<(), String> {
        let editor = generate_full_depth_region(0, ChunkPos { x: 0, z: 0 }).map_err(show)?;
        let (stand, grass_target) = find_stand_and_target(&editor, |pos, state| {
            let below = BlockPos {
                x: pos.x,
                y: pos.y - 1,
                z: pos.z,
            };
            state == SHORT_GRASS && editor.block(below) == Ok(GRASS)
        })
        .ok_or("missing reachable SHORT_GRASS")?;
        let air_support = find_stand_and_target(&editor, |pos, state| {
            let above = BlockPos {
                x: pos.x,
                y: pos.y + 1,
                z: pos.z,
            };
            state == GRASS
                && editor.block(above) == Ok(AIR)
                && above != stand
                && above
                    != BlockPos {
                        x: stand.x,
                        y: stand.y + 1,
                        z: stand.z,
                    }
        })
        .map(|(_, pos)| pos)
        .filter(|pos| {
            (pos.x - stand.x).abs() <= 2
                && (pos.y - stand.y).abs() <= 2
                && (pos.z - stand.z).abs() <= 2
        });

        let mut owner = build_region_slice(
            editor,
            stand,
            0,
            &[
                (1, Stack::new(DIRT_ITEM, 2).map_err(show)?),
                (2, Stack::new(OAK_LOG_ITEM, 2).map_err(show)?),
                (3, Stack::new(OAK_SAPLING_ITEM, 1).map_err(show)?),
                (4, Stack::new(STICK_ITEM, 1).map_err(show)?),
                (5, Stack::new(APPLE_ITEM, 1).map_err(show)?),
            ],
        )?;

        // Place DIRT_ITEM into SHORT_GRASS.
        send(&mut owner, ServerboundGameplay::SelectedSlot(1)).map_err(show)?;
        drain(&mut owner);
        let grass_packed =
            packed_position::pack(grass_target.x, grass_target.y, grass_target.z).map_err(show)?;
        let place_dirt = ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
            hand: 0,
            packed_position: grass_packed,
            face: 1,
            relative_hit: [0.5; 3],
            inside: false,
            world_border_hit: false,
            sequence: 1,
        });
        assert!(matches!(
            send(&mut owner, place_dirt).map_err(show)?,
            GameplayReport::Action {
                result: Ok(Some(SliceOutcome::Placed(_))),
                ..
            }
        ));
        let packets = drain(&mut owner);
        let update = packets
            .iter()
            .find(|p| p.id == 0x08)
            .ok_or("missing DIRT BlockUpdate")?;
        assert_eq!(
            decode_clientbound(0x08, update.as_bytes(), limits().gameplay).map_err(show)?,
            ClientboundGameplay::BlockUpdate {
                packed_position: grass_packed,
                state_id: 10,
            }
        );
        assert_eq!(
            owner.host().editor().block(grass_target).map_err(show)?,
            DIRT
        );

        // Place OAK_LOG_ITEM onto the newly placed DIRT (into AIR above it) or air_support.
        send(&mut owner, ServerboundGameplay::SelectedSlot(2)).map_err(show)?;
        drain(&mut owner);
        let support = air_support.unwrap_or(grass_target);
        let above = BlockPos {
            x: support.x,
            y: support.y + 1,
            z: support.z,
        };
        let support_packed =
            packed_position::pack(support.x, support.y, support.z).map_err(show)?;
        let above_packed = packed_position::pack(above.x, above.y, above.z).map_err(show)?;
        let place_log = ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
            hand: 0,
            packed_position: support_packed,
            face: 1,
            relative_hit: [0.5; 3],
            inside: false,
            world_border_hit: false,
            sequence: 2,
        });
        assert!(matches!(
            send(&mut owner, place_log).map_err(show)?,
            GameplayReport::Action {
                result: Ok(Some(SliceOutcome::Placed(_))),
                ..
            }
        ));
        let packets = drain(&mut owner);
        let log_update = packets
            .iter()
            .filter(|p| p.id == 0x08)
            .filter_map(|p| decode_clientbound(0x08, p.as_bytes(), limits().gameplay).ok())
            .find(|msg| {
                matches!(
                    msg,
                    ClientboundGameplay::BlockUpdate {
                        packed_position,
                        ..
                    } if *packed_position == above_packed
                )
            })
            .ok_or("missing OAK_LOG BlockUpdate")?;
        assert_eq!(
            log_update,
            ClientboundGameplay::BlockUpdate {
                packed_position: above_packed,
                state_id: 140,
            }
        );
        assert_eq!(owner.host().editor().block(above).map_err(show)?, OAK_LOG);

        // Non-placeable region items (sapling, stick, apple) refuse cleanly without mutating.
        for (seq, slot) in [(3, 3_i16), (4, 4), (5, 5)] {
            send(&mut owner, ServerboundGameplay::SelectedSlot(slot)).map_err(show)?;
            drain(&mut owner);
            let try_place = ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
                hand: 0,
                packed_position: support_packed,
                face: 1,
                relative_hit: [0.5; 3],
                inside: false,
                world_border_hit: false,
                sequence: seq,
            });
            assert!(matches!(
                send(&mut owner, try_place).map_err(show)?,
                GameplayReport::Action {
                    result: Err(ActionRefusal::UnsupportedPlacementItem),
                    ..
                }
            ));
            drain(&mut owner);
        }
        assert_eq!(owner.host().editor().block(above).map_err(show)?, OAK_LOG);
        Ok(())
    }

    #[test]
    fn resource_motion_with_view_restores_slot_rotation_and_validates() -> Result<(), String> {
        let initial_editor =
            generate_full_depth_region(0, ChunkPos { x: 0, z: 0 }).map_err(show)?;
        let (stand, _) = find_stand_and_target(&initial_editor, |_, state| state == GRASS)
            .ok_or("missing grass stand position")?;
        let slice = GameplaySlice::new_resource_motion_with_view(
            build_region_host(initial_editor, stand, 1, &[])?,
            region_mapping(),
            region_tool(),
            limits(),
            1,
            Some(RestoredPlayerView {
                selected: 3,
                rotation: [125.5, -18.25],
            }),
        )
        .map_err(show)?;
        assert_eq!(slice.selected_slot(), 3);
        assert_eq!(slice.selected(), 3);
        assert_eq!(slice.rotation(), [125.5, -18.25]);
        assert_eq!(progress(&slice)?.selected_slot(), 3);
        let (issued_wear, broken_wear) = slice
            .host()
            .resource_wear_totals()
            .ok_or("missing resource wear totals")?;
        let parts = slice.into_session_parts().map_err(show)?;
        let config_editor = generate_full_depth_region(0, ChunkPos { x: 0, z: 0 }).map_err(show)?;
        let restored = SliceHost::restore_region_resource_mode(
            parts,
            FlatContext {
                dimension_id: 0,
                biome_id: 0,
                minimum_y: -64,
                maximum_y: 319,
            },
            region_config(&config_editor)?,
            Some((physics()?, 0)),
            issued_wear,
            broken_wear,
        )
        .map_err(show)?;
        assert_eq!(
            restored.resource_wear_totals(),
            Some((issued_wear, broken_wear))
        );

        for bad_view in [
            RestoredPlayerView {
                selected: 9,
                rotation: [0.0, 0.0],
            },
            RestoredPlayerView {
                selected: 0,
                rotation: [0.0, 91.0],
            },
            RestoredPlayerView {
                selected: 0,
                rotation: [f32::NAN, 0.0],
            },
        ] {
            let editor = generate_full_depth_region(0, ChunkPos { x: 0, z: 0 }).map_err(show)?;
            let err = GameplaySlice::new_resource_motion_with_view(
                build_region_host(editor, stand, 1, &[])?,
                region_mapping(),
                region_tool(),
                limits(),
                1,
                Some(bad_view),
            );
            assert!(matches!(err, Err(GameplaySliceError::Mapping)));
        }
        Ok(())
    }

    #[test]
    fn resource_bootstrap_with_view_emits_restored_slot_and_rotation() -> Result<(), String> {
        use crate::candidate_bootstrap::{BootstrapSpec, CandidateBootstrap};
        let editor = generate_full_depth_region(0, ChunkPos { x: 0, z: 0 }).map_err(show)?;
        let (stand, _) = find_stand_and_target(&editor, |_, state| state == GRASS)
            .ok_or("missing grass stand position")?;
        let host = build_region_host(editor, stand, 1, &[])?
            .with_policy(ironleaf_session_policy::SessionPolicy::Railway60)
            .map_err(show)?;
        let mut credits = projection_credits();
        let mut bootstrap = CandidateBootstrap::new_resource_motion_with_view(
            host,
            region_mapping(),
            region_tool(),
            BootstrapSpec {
                player_id: 1,
                seed: 0,
                sea_level: -64,
            },
            bootstrap_limits(),
            &mut credits,
            Some(RestoredPlayerView {
                selected: 4,
                rotation: [-45.0, 12.5],
            }),
        )
        .map_err(show)?;
        assert_eq!(bootstrap.gameplay().selected_slot(), 4);
        assert_eq!(bootstrap.gameplay().rotation(), [-45.0, 12.5]);
        assert_eq!(progress(bootstrap.gameplay())?.selected_slot(), 4);
        let pending = bootstrap
            .gameplay()
            .pending_teleport()
            .ok_or("missing initial pending teleport")?;
        assert_eq!(pending.rotation(), [-45.0, 12.5]);

        let mut packets = Vec::new();
        while let Some(packet) = bootstrap.pop_output() {
            packets.push(packet);
        }
        let selected_pkt = packets
            .iter()
            .find(|pkt| pkt.id() == 0x6b)
            .ok_or("missing selected slot packet")?;
        assert_eq!(selected_pkt.as_bytes(), &[4]);
        Ok(())
    }
}
