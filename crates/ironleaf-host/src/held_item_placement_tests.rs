//! Original explicit-hand controller fixtures; no client/authentication claim.
use super::*;

fn placement_owner(capacity: u32, offhand_count: u32) -> Result<GameplaySlice, String> {
    placement_owner_seeded(capacity, offhand_count, 0)
}
fn placement_owner_seeded(
    capacity: u32,
    offhand_count: u32,
    seed: i32,
) -> Result<GameplaySlice, String> {
    let mut entries = Vec::new();
    for x in 0..16 {
        for z in 0..16 {
            entries.push((LocalBlockPos { x, y: 0, z }, BlockState(9)));
        }
    }
    entries.extend([
        (LocalBlockPos { x: 10, y: 1, z: 8 }, BlockState(9)),
        (LocalBlockPos { x: 10, y: 3, z: 8 }, BlockState(9)),
    ]);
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
            3,
            Some(Stack::tool(ItemId(24), ToolWear::new(3, 10).map_err(show)?)),
        )
        .map_err(show)?;
    for slot in [4, 9] {
        inventory
            .set_slot(slot, Some(Stack::new(ItemId(23), 2).map_err(show)?))
            .map_err(show)?;
    }
    if offhand_count != 0 {
        inventory
            .set_slot(
                40,
                Some(Stack::new(ItemId(23), offhand_count).map_err(show)?),
            )
            .map_err(show)?;
    }
    let ground = GroundItems::new(8, 64).map_err(show)?;
    let configuration = ResourceModeConfig::new(
        MiningResourceProfile::new(BlockState(9), ItemId(23), capacity, ItemId(24), 10)
            .map_err(show)?,
        MiningTiming::new(4, 2)
            .and_then(|t| t.with_delayed_completion(6, 4))
            .map_err(show)?,
        config()?.harvest(),
        8,
        64,
        2.0,
    )
    .map_err(show)?;
    // Fresh synthetic custody is complete before its only ledger derivation.
    // This helper is never used to rewrite a resumed record or replenish it.
    let resources = MiningResources::fresh(
        configuration.profile(),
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
        cursor: InventorySession::new(),
        motion: None,
        resources: Some(ResourceSessionSnapshot::capture(&ground, &resources).map_err(show)?),
    };
    let host =
        SliceHost::restore_resource_mode(parts, CONTEXT, configuration, Some((physics()?, 0)))
            .map_err(show)?;
    let mut owner =
        GameplaySlice::new_resource_motion(host, mapping(), tool(), limits(), 1).map_err(show)?;
    let initial = drain(&mut owner);
    if seed != 0 {
        // Unpublished fixture setup: seed the one peer before any input,
        // mining, replay history or drag is created.
        assert_eq!(owner.host().cursor(), None);
        assert_eq!(owner.peer.replay_history_len(), 0);
        assert!(!owner.peer.has_active_drag());
        assert!(owner.visible.is_empty());
        assert_eq!(owner.queued_outputs(), 0);
        let mut content = full_inventory(&initial)?;
        content.state_id = seed;
        let peer = ironleaf_integration::peer_inventory::HostPeerInitialization::reserve(None)
            .map_err(show)?
            .initial_player(content, limits().inventory, limits().gameplay)
            .map_err(show)?;
        owner.peer = peer;
        drain(&mut owner);
    }
    send(&mut owner, ServerboundGameplay::SelectedSlot(3)).map_err(show)?;
    drain(&mut owner);
    click(&mut owner, 9, 1, 0, &[(9, material(1))], material(1))?;
    Ok(owner)
}
fn place(hand: u8, sequence: i32, hit: BlockPos, face: u8) -> Result<ServerboundGameplay, String> {
    Ok(ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
        hand,
        sequence,
        packed_position: packed_position::pack(hit.x, hit.y, hit.z).map_err(show)?,
        face,
        relative_hit: [0.5; 3],
        inside: false,
        world_border_hit: false,
    }))
}
fn ordinary(hand: u8, sequence: i32) -> Result<ServerboundGameplay, String> {
    place(hand, sequence, BlockPos { x: 9, y: 0, z: 8 }, 1)
}
fn assert_refused(
    owner: &mut GameplaySlice,
    packet: ServerboundGameplay,
) -> Result<GameplayReport, String> {
    let before = physical(owner)?;
    let attempt = progress(owner)?.attempt();
    let pending_finish = progress(owner)?.pending_finish();
    let report = send(owner, packet).map_err(show)?;
    assert!(
        matches!(report, GameplayReport::Action { result: Err(_), .. }),
        "{report:?}"
    );
    drain(owner);
    assert_eq!(physical(owner)?, before);
    assert_eq!(progress(owner)?.attempt(), attempt);
    assert_eq!(progress(owner)?.pending_finish(), pending_finish);
    Ok(report)
}

#[test]
fn offhand_partial_and_last_material_preserve_selected_worn_tool_cursor_and_source_budget()
-> Result<(), String> {
    for capacity in [8, 64] {
        for count in [1, capacity] {
            let mut owner = placement_owner(capacity, count)?;
            let before = state(&owner)?;
            let report = send(&mut owner, ordinary(1, 1)?).map_err(show)?;
            let GameplayReport::Action {
                sequence: 1,
                result: Ok(Some(SliceOutcome::Placed(placed))),
            } = report
            else {
                return Err(format!("missing offhand placement: {report:?}"));
            };
            assert_eq!(placed.actor_revision, before.actor_revision + 1);
            assert_eq!(placed.remaining_items, count - 1);
            assert_eq!(owner.selected(), 3);
            assert_eq!(
                owner.host().actor().map_err(show)?.inventory.slots()[3],
                before.inventory.slots()[3]
            );
            assert_eq!(owner.host().cursor(), before.cursor);
            assert_eq!(
                owner
                    .host()
                    .editor()
                    .block(BlockPos { x: 9, y: 1, z: 8 })
                    .map_err(show)?,
                BlockState(9)
            );
            assert_eq!(owner.ground_tick(), before.tick);
            assert_eq!(owner.host().inventory_session_revision(), before.menu + 1);
            let content = full_inventory(&drain(&mut owner))?;
            assert_eq!(content.slots[39], worn_tool(1));
            assert_eq!(content.carried, material(1));
            assert_eq!(
                content.slots[45],
                if count == 1 {
                    None
                } else {
                    material((count - 1) as u8)
                }
            );
            let after = ledger(&owner)?;
            let previous = before.resources.ok_or("resources")?;
            assert_eq!(
                after.ledger.material_budget,
                previous.ledger.material_budget
            );
            assert_eq!(after.ledger.spent_wear, previous.ledger.spent_wear);
            assert_eq!(after.ground, previous.ground);
            assert_eq!(owner.pending_ack(), Some(1));
            owner.trusted_payload(0x13, &[0]).map_err(show)?;
            drain(&mut owner);
            assert_eq!(
                owner.host().actor().map_err(show)?.inventory.slots()[9].map(Stack::count),
                Some(2)
            );
            assert_eq!(owner.host().cursor(), None);
        }
    }
    Ok(())
}

#[test]
fn explicit_offhand_uses_the_same_six_authoritative_face_offsets() -> Result<(), String> {
    let anchor = BlockPos { x: 10, y: 3, z: 8 };
    for (face, target) in [
        (0, BlockPos { x: 10, y: 2, z: 8 }),
        (1, BlockPos { x: 10, y: 4, z: 8 }),
        (2, BlockPos { x: 10, y: 3, z: 7 }),
        (3, BlockPos { x: 10, y: 3, z: 9 }),
        (4, BlockPos { x: 9, y: 3, z: 8 }),
        (5, BlockPos { x: 11, y: 3, z: 8 }),
    ] {
        let mut owner = placement_owner(64, 2)?;
        success(send(&mut owner, place(1, 1, anchor, face)?).map_err(show)?)?;
        drain(&mut owner);
        assert_eq!(
            owner.host().editor().block(target).map_err(show)?,
            BlockState(9)
        );
        assert_eq!(
            owner.host().actor().map_err(show)?.inventory.slots()[40].map(Stack::count),
            Some(1)
        );
        assert_eq!(
            owner.host().actor().map_err(show)?.inventory.slots()[3]
                .and_then(Stack::wear)
                .map(ToolWear::damage),
            Some(3)
        );
    }
    Ok(())
}

#[test]
fn main_hand_still_debits_selected_material_and_never_falls_back_to_offhand() -> Result<(), String>
{
    let mut owner = placement_owner(64, 2)?;
    assert_refused(&mut owner, ordinary(0, 1)?)?; // Selected pickaxe is not a block.
    send(&mut owner, ServerboundGameplay::SelectedSlot(4)).map_err(show)?;
    drain(&mut owner);
    success(send(&mut owner, ordinary(0, 2)?).map_err(show)?)?;
    let content = full_inventory(&drain(&mut owner))?;
    assert_eq!(content.slots[40], material(1));
    assert_eq!(content.slots[45], material(2));
    assert_eq!(content.slots[39], worn_tool(1));
    assert_eq!(content.carried, material(1));
    Ok(())
}

#[test]
fn empty_and_wrong_item_offhand_cannot_spend_main_hand_or_change_mining() -> Result<(), String> {
    let mut empty = placement_owner(8, 0)?;
    assert!(matches!(
        assert_refused(&mut empty, ordinary(1, 1)?)?,
        GameplayReport::Action {
            result: Err(ActionRefusal::OffhandEmptySlot),
            ..
        }
    ));
    let mut tool = placement_owner(8, 2)?;
    click(
        &mut tool,
        39,
        40,
        2,
        &[(39, material(2)), (45, worn_tool(1))],
        material(1),
    )?;
    assert!(matches!(
        assert_refused(&mut tool, ordinary(1, 1)?)?,
        GameplayReport::Action {
            result: Err(ActionRefusal::UnsupportedPlacementItem),
            ..
        }
    ));
    assert_eq!(
        tool.host().actor().map_err(show)?.inventory.slots()[3].map(Stack::count),
        Some(2)
    );
    assert_eq!(
        tool.host().actor().map_err(show)?.inventory.slots()[40]
            .and_then(Stack::wear)
            .map(ToolWear::damage),
        Some(3)
    );
    let mut hand_only = owner()?;
    assert!(matches!(
        assert_refused(&mut hand_only, ordinary(1, 1)?)?,
        GameplayReport::Action {
            result: Err(ActionRefusal::UnsupportedHand),
            ..
        }
    ));
    Ok(())
}

#[test]
fn offhand_world_refusals_and_stale_or_negative_sequences_keep_owned_custody() -> Result<(), String>
{
    let mut malformed = placement_owner(64, 2)?;
    let packet = ordinary(1, 1)?;
    let mut payload = gameplay::encode_serverbound(&packet, limits().gameplay)
        .map_err(show)?
        .as_bytes()
        .to_vec();
    payload.pop();
    let before = state(&malformed)?;
    assert!(malformed.trusted_payload(packet.id(), &payload).is_err());
    assert_eq!(state(&malformed)?, before);
    for packet in [
        place(1, 1, BlockPos { x: 8, y: 0, z: 8 }, 1)?, // body
        place(1, 1, BlockPos { x: 10, y: 0, z: 8 }, 1)?, // occupied
        place(1, 1, BlockPos { x: 15, y: 0, z: 8 }, 1)?, // reach
        place(1, 1, BlockPos { x: 15, y: 0, z: 8 }, 5)?, // outside owned chunk
    ] {
        let mut owner = placement_owner(64, 2)?;
        assert_refused(&mut owner, packet)?;
    }
    let mut owner = placement_owner(64, 2)?;
    let mut border = ordinary(1, 1)?;
    if let ServerboundGameplay::UseItemOn(value) = &mut border {
        value.world_border_hit = true;
    }
    assert_refused(&mut owner, border)?;
    for sequence in [-1, 0, 1] {
        let before = state(&owner)?;
        assert!(send(&mut owner, ordinary(1, sequence)?).is_err());
        assert_eq!(state(&owner)?, before);
    }
    success(send(&mut owner, ordinary(1, 2)?).map_err(show)?)?;
    drain(&mut owner);
    let after = state(&owner)?;
    assert!(send(&mut owner, ordinary(1, 2)?).is_err());
    assert_eq!(state(&owner)?, after);
    Ok(())
}

#[test]
fn failed_offhand_output_preserves_pending_mining_history_drag_and_all_revisions()
-> Result<(), String> {
    let mut owner = placement_owner_seeded(64, 2, 126)?;
    success(act(&mut owner, 0, 1)?)?;
    success(act(&mut owner, 3, 2)?)?;
    let pending = progress(&owner)?.pending_finish();
    assert!(pending.is_some());
    click(&mut owner, -999, 0, 5, &[], material(1))?;
    let history = format!("{:?}", owner.peer.replay_history_observation());
    let drag = format!("{:?}", owner.peer.drag_observation());
    let before = state(&owner)?;
    owner.limits.inventory.maximum_payload_bytes = 1;
    assert!(send(&mut owner, ordinary(1, 3)?).is_err());
    assert_eq!(state(&owner)?, before);
    assert_eq!(progress(&owner)?.pending_finish(), pending);
    assert_eq!(
        format!("{:?}", owner.peer.replay_history_observation()),
        history
    );
    assert_eq!(format!("{:?}", owner.peer.drag_observation()), drag);
    owner.limits = limits();
    // Current state127 fits exactly. Candidate state128 has a longer VarInt,
    // while offhand2 ->1 retains the same item/count widths. Thus the current
    // reconciliation encodes successfully and the prepared success snapshot
    // fails only after world/debit/motion/ledger/menu have all been staged.
    assert_eq!(owner.inventory_state(), 127);
    let actor = owner.host().actor().map_err(show)?;
    let mut content = ironleaf_integration::peer_inventory::project_legacy_inventory(
        owner.mapping(),
        owner.tool_projection(),
        actor.inventory,
        owner.host().cursor(),
    )
    .map_err(show)?;
    content.state_id = owner.inventory_state();
    let current_size = gameplay_inventory::encode_inventory_payload(
        &InventoryPayload::Content(content),
        limits().inventory,
    )
    .map_err(show)?
    .len();
    owner.limits.inventory.maximum_payload_bytes = current_size;
    let before = state(&owner)?;
    assert!(send(&mut owner, ordinary(1, 3)?).is_err());
    assert_eq!(state(&owner)?, before);
    assert_eq!(progress(&owner)?.pending_finish(), pending);
    assert_eq!(
        format!("{:?}", owner.peer.replay_history_observation()),
        history
    );
    assert_eq!(format!("{:?}", owner.peer.drag_observation()), drag);
    owner.limits = limits();
    success(send(&mut owner, ordinary(1, 3)?).map_err(show)?)?;
    drain(&mut owner);
    assert_eq!(progress(&owner)?.attempt(), None);
    assert_eq!(progress(&owner)?.pending_finish(), None);
    assert!(!owner.peer.has_active_drag());
    assert_eq!(owner.inventory_state(), 128);
    assert_eq!(
        owner.host().actor().map_err(show)?.inventory.slots()[40].map(Stack::count),
        Some(1)
    );
    Ok(())
}

#[test]
fn max_wire_state_refuses_offhand_placement_without_losing_pending_custody() -> Result<(), String> {
    let mut owner = placement_owner_seeded(64, 2, i32::MAX - 1)?;
    assert_eq!(owner.inventory_state(), i32::MAX);
    success(act(&mut owner, 0, 1)?)?;
    success(act(&mut owner, 3, 2)?)?;
    let pending = progress(&owner)?.pending_finish();
    assert!(pending.is_some());
    click(&mut owner, -999, 0, 5, &[], material(1))?;
    let before = state(&owner)?;
    let history = format!("{:?}", owner.peer.replay_history_observation());
    let drag = format!("{:?}", owner.peer.drag_observation());
    assert!(matches!(
        send(&mut owner, ordinary(1, 3)?),
        Err(GameplaySliceError::CounterOverflow)
    ));
    assert_eq!(state(&owner)?, before);
    assert_eq!(progress(&owner)?.pending_finish(), pending);
    assert_eq!(
        format!("{:?}", owner.peer.replay_history_observation()),
        history
    );
    assert_eq!(format!("{:?}", owner.peer.drag_observation()), drag);
    Ok(())
}

#[test]
fn correction_and_deferred_close_gate_both_hands_without_spending_items_or_clock()
-> Result<(), String> {
    let mut owner = placement_owner(8, 2)?;
    let id = owner.queue_initial_position().map_err(show)?;
    drain(&mut owner);
    let before = state(&owner)?;
    for hand in [0, 1] {
        assert!(matches!(
            send(&mut owner, ordinary(hand, 1)?),
            Err(GameplaySliceError::PendingPosition)
        ));
        assert_eq!(state(&owner)?, before);
    }
    owner.trusted_payload(0x13, &[0]).map_err(show)?;
    assert!(owner.close_pending);
    let pending = owner.pending_teleport().ok_or("correction")?;
    assert_eq!(pending.id(), id);
    acknowledge(&mut owner, id, pending.position())?;
    drain(&mut owner);
    assert!(owner.close_pending);
    for (hand, sequence) in [(0, 1), (1, 2)] {
        assert!(matches!(
            assert_refused(&mut owner, ordinary(hand, sequence)?)?,
            GameplayReport::Action {
                result: Err(ActionRefusal::DeferredClose),
                ..
            }
        ));
        assert!(owner.close_pending);
    }
    assert_eq!(owner.ground_tick(), before.tick);
    assert_eq!(owner.host().cursor(), before.cursor);
    tick(&mut owner)?;
    assert!(!owner.close_pending);
    assert_eq!(owner.host().cursor(), None);
    success(send(&mut owner, ordinary(1, 3)?).map_err(show)?)?;
    drain(&mut owner);
    assert_eq!(
        owner.host().actor().map_err(show)?.inventory.slots()[40].map(Stack::count),
        Some(1)
    );
    Ok(())
}

#[test]
fn offhand_placement_v3_retains_exact_wear_cursor_and_budget_then_continues_without_refill()
-> Result<(), String> {
    let mut owner = placement_owner(64, 2)?;
    success(send(&mut owner, ordinary(1, 1)?).map_err(show)?)?;
    drain(&mut owner);
    let before = physical(&owner)?;
    let parts = owner.into_session_parts().map_err(show)?;
    let custody = crate::session_custody::SessionCustody::from_motion_parts(parts, [7; 16]);
    let record = custody.record([3; 16]).map_err(show)?;
    let encoded = encode_playable_record(&record, crate::session_custody::LIMITS).map_err(show)?;
    let decoded = decode_playable_record(&encoded, crate::session_custody::LIMITS).map_err(show)?;
    let restored =
        crate::session_custody::SessionCustody::from_record(&decoded, 1).map_err(show)?;
    let parts = restored.into_parts();
    assert_eq!(parts.actor.inventory, before.0);
    assert_eq!(parts.cursor.cursor(), before.1);
    assert_eq!(parts.motion, before.5);
    assert_eq!(parts.resources, Some(before.4.clone()));
    let tick_value = before.4.ground.tick;
    let configuration = ResourceModeConfig::new(
        capacity_config()?.profile(),
        MiningTiming::new(4, 2)
            .and_then(|t| t.with_delayed_completion(6, 4))
            .map_err(show)?,
        config()?.harvest(),
        8,
        64,
        2.0,
    )
    .map_err(show)?;
    let host = SliceHost::restore_resource_mode(
        parts,
        CONTEXT,
        configuration,
        Some((physics()?, tick_value)),
    )
    .map_err(show)?;
    let mut owner = client_owner(host)?;
    send(&mut owner, ServerboundGameplay::SelectedSlot(3)).map_err(show)?;
    drain(&mut owner);
    success(send(&mut owner, place(1, 1, BlockPos { x: 9, y: 0, z: 9 }, 1)?).map_err(show)?)?;
    drain(&mut owner);
    assert_eq!(
        owner.host().actor().map_err(show)?.inventory.slots()[40],
        None
    );
    assert_eq!(
        owner.host().actor().map_err(show)?.inventory.slots()[3]
            .and_then(Stack::wear)
            .map(ToolWear::damage),
        Some(3)
    );
    assert_eq!(owner.host().cursor(), before.1);
    let resources = ledger(&owner)?;
    let mut expected_ledger = before.4.ledger;
    expected_ledger.revision += 1;
    assert_eq!(resources.ledger, expected_ledger);
    assert_eq!(resources.ground, before.4.ground);
    Ok(())
}
