//! Original fictional payload/model fixtures; no network/authentication execution.
use ironleaf_host::{gameplay_slice::*, slice::SliceHost};
use ironleaf_integration::{
    flat_initialization::FlatContext,
    section_projection::{MapLimits, StateMapping, StateRegistryMap},
    survival_slice::initialize_survival_slice,
};
use ironleaf_java::{
    gameplay::{self, GameplayLimits, PlayerAction, ServerboundGameplay, UseItem},
    gameplay_inventory::{InventoryLimits, InventoryPayload, decode_inventory_payload},
};
use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_sim::inventory::ItemId;
use ironleaf_world::flat::{FlatCredits, FlatLimits, FlatSpec};
fn show(e: impl core::fmt::Debug) -> String {
    format!("{e:?}")
}
fn fixture(limits: GameplaySliceLimits) -> Result<GameplaySlice, String> {
    fixture_mapped(limits, mapping()).map_err(show)
}
fn mapping() -> GameplayMapping {
    GameplayMapping {
        default_state: BlockState(2),
        fill_state: BlockState(9),
        default_id: 17,
        fill_id: 29,
        item: ItemId(23),
        item_id: 41,
    }
}
fn fixture_mapped(
    limits: GameplaySliceLimits,
    mapping: GameplayMapping,
) -> Result<GameplaySlice, GameplaySliceError> {
    let host = staged().map_err(|_| GameplaySliceError::ActorUnavailable)?;
    GameplaySlice::new(host, mapping, limits)
}
fn staged() -> Result<SliceHost, String> {
    let context = FlatContext {
        dimension_id: 0,
        biome_id: 0,
        minimum_y: 0,
        maximum_y: 8,
    };
    let map = StateRegistryMap::new(
        &[
            StateMapping {
                state: BlockState(2),
                external_id: 17,
            },
            StateMapping {
                state: BlockState(9),
                external_id: 29,
            },
        ],
        MapLimits { maximum_entries: 2 },
    )
    .map_err(show)?;
    let pair = initialize_survival_slice(
        FlatSpec {
            position: ChunkPos { x: 0, z: 0 },
            base_y: 0,
            height: 1,
            default_state: BlockState(2),
            fill_state: BlockState(9),
        },
        context,
        &map,
        ItemId(23),
        FlatLimits {
            maximum_cells: 256,
            maximum_entries: 264,
        },
        &mut FlatCredits {
            cells: 256,
            entries: 256,
        },
    )
    .map_err(show)?;
    SliceHost::new(pair, context, BlockState(9), ItemId(23)).map_err(show)
}
fn limits() -> GameplaySliceLimits {
    GameplaySliceLimits {
        gameplay: GameplayLimits {
            maximum_payload_bytes: 64,
        },
        inventory: InventoryLimits {
            maximum_payload_bytes: 512,
        },
    }
}
fn drain(owner: &mut GameplaySlice) -> Vec<OutputPacket> {
    let mut output = Vec::new();
    while let Some(packet) = owner.pop_output() {
        output.push(packet);
    }
    output
}
fn send(owner: &mut GameplaySlice, value: ServerboundGameplay) -> Result<GameplayReport, String> {
    let payload = gameplay::encode_serverbound(&value, limits().gameplay).map_err(show)?;
    owner
        .trusted_payload(value.id(), payload.as_bytes())
        .map_err(show)
}

#[test]
fn unsupported_item_use_corrects_inventory_without_accepting_rotation_or_items()
-> Result<(), String> {
    let mut owner = fixture(limits())?;
    drain(&mut owner);
    let before_position = owner.host().position();
    let before_rotation = owner.rotation();
    let before_revision = owner.host().editor().revision();
    for sequence in 0..2 {
        let report = send(
            &mut owner,
            ServerboundGameplay::UseItem(UseItem {
                hand: sequence as u8,
                sequence,
                rotation: [42.0, -18.0],
            }),
        )?;
        assert!(matches!(
            report,
            GameplayReport::Action {
                result: Err(ActionRefusal::UnsupportedItemUse),
                ..
            }
        ));
        assert_eq!(owner.pending_ack(), Some(sequence));
        let packets = drain(&mut owner);
        assert_eq!(packets.len(), 1);
        let InventoryPayload::Content(content) =
            decode_inventory_payload(packets[0].id, packets[0].as_bytes(), limits().inventory)
                .map_err(show)?
        else {
            return Err("expected full correction".into());
        };
        assert_eq!(content.slots[36].map(|v| v.count), Some(8));
        assert_eq!(content.slots.iter().flatten().count(), 1);
        assert_eq!(content.state_id, sequence + 1);
        assert_eq!(owner.host().position(), before_position);
        assert_eq!(owner.rotation(), before_rotation);
        assert_eq!(owner.host().editor().revision(), before_revision);
    }
    assert_eq!(owner.accepted_inputs(), 2);
    assert!(
        send(
            &mut owner,
            ServerboundGameplay::UseItem(UseItem {
                hand: 0,
                sequence: 1,
                rotation: [0.0; 2]
            })
        )
        .is_err()
    );
    assert_eq!(owner.accepted_inputs(), 2);
    assert_eq!(owner.queued_outputs(), 0);
    Ok(())
}

#[test]
fn drop_release_swap_and_stab_refuse_with_full_authoritative_inventory() -> Result<(), String> {
    let mut owner = fixture(limits())?;
    drain(&mut owner);
    for action in 4..=8 {
        let report = send(
            &mut owner,
            ServerboundGameplay::Action(PlayerAction {
                action,
                packed_position: 0,
                face: 0,
                sequence: i32::from(action),
            }),
        )?;
        assert!(matches!(
            report,
            GameplayReport::Action {
                result: Err(ActionRefusal::Sequence(_)),
                ..
            }
        ));
        let packets = drain(&mut owner);
        let snapshots: Vec<_> = packets.iter().filter(|p| p.id == 0x12).collect();
        assert_eq!(snapshots.len(), 1);
        let InventoryPayload::Content(content) =
            decode_inventory_payload(snapshots[0].id, snapshots[0].as_bytes(), limits().inventory)
                .map_err(show)?
        else {
            return Err("expected content".into());
        };
        assert_eq!(content.slots[36].map(|v| v.count), Some(8));
        assert_eq!(owner.inventory_state(), i32::from(action) - 3);
        assert_eq!(owner.pending_ack(), Some(i32::from(action)));
    }
    assert_eq!(owner.accepted_inputs(), 5);
    Ok(())
}

#[test]
fn malformed_item_use_and_backpressure_change_nothing() -> Result<(), String> {
    let mut owner = fixture(limits())?;
    drain(&mut owner);
    let mut valid = vec![0, 0];
    valid.extend_from_slice(&0f32.to_be_bytes());
    valid.extend_from_slice(&0f32.to_be_bytes());
    for n in 0..valid.len() {
        assert!(owner.trusted_payload(0x43, &valid[..n]).is_err());
        assert_eq!(owner.accepted_inputs(), 0);
        assert_eq!(owner.pending_ack(), None);
        assert_eq!(owner.queued_outputs(), 0);
    }
    let mut nan = valid.clone();
    nan[2..6].copy_from_slice(&f32::NAN.to_be_bytes());
    assert!(owner.trusted_payload(0x43, &nan).is_err());
    owner
        .trusted_payload(0x12, &[0, 0, 0, 36, 0, 0, 0, 0])
        .map_err(show)?;
    assert!(matches!(
        owner.trusted_payload(0x43, &valid),
        Err(GameplaySliceError::OutputPending)
    ));
    assert_eq!(owner.accepted_inputs(), 1);
    assert_eq!(owner.pending_ack(), None);
    Ok(())
}

#[test]
fn inventory_click_prediction_never_mints_items_and_resets_all_slots_and_cursor()
-> Result<(), String> {
    let mut owner = fixture(limits())?;
    drain(&mut owner);
    // Client claims an unrelated 64-item stack in offhand and cursor, with
    // arbitrary component hash. A complete parse grants none of that state.
    let bytes = [
        0, 99, 0, 45, 0, 0, 1, 0, 45, 1, 99, 64, 1, 5, 1, 2, 3, 4, 0, 1, 99, 64, 0, 0,
    ];
    let before = owner.host().editor().revision();
    let report = owner.trusted_payload(0x12, &bytes).map_err(show)?;
    assert!(matches!(
        report,
        GameplayReport::InventoryRefused { state_id: 1, .. }
    ));
    let packets = drain(&mut owner);
    assert_eq!(packets.len(), 1);
    let InventoryPayload::Content(content) =
        decode_inventory_payload(0x12, packets[0].as_bytes(), limits().inventory).map_err(show)?
    else {
        return Err("expected fullsnapshot".into());
    };
    assert_eq!(
        content.slots[36].map(|v| (v.item_id, v.count)),
        Some((41, 8))
    );
    assert_eq!(content.slots.iter().flatten().count(), 1);
    assert_eq!(content.slots[45], None);
    assert_eq!(owner.inventory_state(), 1);
    assert_eq!(owner.host().editor().revision(), before);
    assert_eq!(owner.pending_ack(), None);
    assert_eq!(owner.accepted_inputs(), 1);
    for n in 0..bytes.len() {
        assert!(owner.trusted_payload(0x12, &bytes[..n]).is_err());
        assert_eq!(owner.accepted_inputs(), 1);
        assert_eq!(owner.queued_outputs(), 0);
    }
    Ok(())
}

#[test]
fn inventory_snapshot_encoding_failure_is_transactional_at_state_varint_growth()
-> Result<(), String> {
    let mut reference = fixture(limits())?;
    let original = drain(&mut reference);
    let maximum = original[0].as_bytes().len();
    let mut tight = limits();
    tight.inventory.maximum_payload_bytes = maximum;
    let mut owner = fixture(tight)?;
    drain(&mut owner);
    for version in 1..=127 {
        owner
            .trusted_payload(0x12, &[0, 0, 0, 36, 0, 0, 0, 0])
            .map_err(show)?;
        assert_eq!(owner.inventory_state(), version);
        drain(&mut owner);
    }
    // State128 needs another VarInt byte; capacity is exhausted before model,
    // inventory version, input charge, receipts or output ownership change.
    assert!(matches!(
        owner.trusted_payload(0x12, &[0, 0, 0, 36, 0, 0, 0, 0]),
        Err(GameplaySliceError::Inventory(_))
    ));
    assert_eq!(owner.inventory_state(), 127);
    assert_eq!(owner.accepted_inputs(), 127);
    assert_eq!(owner.pending_ack(), None);
    assert_eq!(owner.queued_outputs(), 0);
    Ok(())
}

fn click_bytes(state: i32, slot: i16, button: u8, mode: u8) -> Vec<u8> {
    let (state_bytes, n) = ironleaf_wire::primitive::encode_varint(state);
    let mut bytes = vec![0];
    bytes.extend_from_slice(&state_bytes[..n]);
    bytes.extend_from_slice(&slot.to_be_bytes());
    bytes.extend([button, mode, 0, 0]); // No client predictions grant item authority.
    bytes
}
fn predicted_click(
    state: i32,
    slot: i16,
    button: u8,
    changes: &[(i16, Option<(i32, u32)>)],
    carried: Option<(i32, u32)>,
    opaque: bool,
) -> Vec<u8> {
    fn varint(bytes: &mut Vec<u8>, value: i32) {
        let (encoded, length) = ironleaf_wire::primitive::encode_varint(value);
        bytes.extend_from_slice(&encoded[..length]);
    }
    fn stack(bytes: &mut Vec<u8>, value: Option<(i32, u32)>, opaque: bool) {
        match value {
            None => bytes.push(0),
            Some((item, count)) => {
                bytes.push(1);
                varint(bytes, item);
                varint(bytes, count as i32);
                varint(bytes, i32::from(opaque));
                if opaque {
                    varint(bytes, 5);
                    bytes.extend_from_slice(&[0; 4]);
                }
                bytes.push(0);
            }
        }
    }
    let mut bytes = vec![0];
    varint(&mut bytes, state);
    bytes.extend_from_slice(&slot.to_be_bytes());
    bytes.extend([button, 0]);
    varint(&mut bytes, changes.len() as i32);
    for (slot, value) in changes {
        bytes.extend_from_slice(&slot.to_be_bytes());
        stack(&mut bytes, *value, opaque);
    }
    stack(&mut bytes, carried, opaque);
    bytes
}
fn predicted_apply(owner: &mut GameplaySlice, bytes: &[u8]) -> Result<(), String> {
    assert!(matches!(
        owner.trusted_payload(0x12, bytes).map_err(show)?,
        GameplayReport::InventoryApplied { .. }
    ));
    let packets = drain(owner);
    let InventoryPayload::Content(content) = decode_inventory_payload(
        0x12,
        packets.first().ok_or("inventory output")?.as_bytes(),
        limits().inventory,
    )
    .map_err(show)?
    else {
        return Err("expected inventory snapshot".into());
    };
    assert_eq!(
        content.carried.map(|stack| u32::from(stack.count)),
        owner.host().cursor().map(|stack| stack.count())
    );
    assert_eq!(content.state_id, owner.inventory_state());
    conserved(owner, 8)
}
fn conserved(owner: &GameplaySlice, expected: u32) -> Result<(), String> {
    let actor = owner.host().actor().map_err(show)?;
    let sum: u32 = actor
        .inventory
        .slots()
        .iter()
        .flatten()
        .map(|s| s.count())
        .sum();
    assert_eq!(
        sum + owner.host().cursor().map_or(0, |s| s.count()),
        expected
    );
    Ok(())
}
fn click(owner: &mut GameplaySlice, slot: i16, button: u8, mode: u8) -> Result<(), String> {
    let bytes = click_bytes(owner.inventory_state(), slot, button, mode);
    let report = owner.trusted_payload(0x12, &bytes).map_err(show)?;
    assert!(matches!(report, GameplayReport::InventoryApplied { .. }));
    let output = drain(owner);
    assert_eq!(output.len(), 1);
    let InventoryPayload::Content(content) =
        decode_inventory_payload(0x12, output[0].as_bytes(), limits().inventory).map_err(show)?
    else {
        return Err("not content".into());
    };
    assert_eq!(
        content.carried.map(|s| u32::from(s.count)),
        owner.host().cursor().map(|s| s.count())
    );
    Ok(())
}
#[test]
fn real_pickup_split_merge_move_swap_and_selected_placement_conserve_items() -> Result<(), String> {
    use ironleaf_java::gameplay::UseItemOn;
    let mut owner = fixture(limits())?;
    drain(&mut owner);
    for (slot, button, mode) in [
        (36, 0, 0),
        (9, 1, 0),
        (9, 1, 0),
        (10, 0, 0),
        (9, 0, 0),
        (10, 0, 0),
        (10, 2, 2),
    ] {
        click(&mut owner, slot, button, mode)?;
        conserved(&owner, 8)?;
    }
    assert_eq!(
        owner.host().actor().map_err(show)?.inventory.slots()[2].map(|s| s.count()),
        Some(8)
    );
    send(&mut owner, ServerboundGameplay::SelectedSlot(2))?;
    drain(&mut owner);
    let report = send(
        &mut owner,
        ServerboundGameplay::UseItemOn(UseItemOn {
            hand: 0,
            packed_position: ironleaf_java::packed_position::pack(9, 0, 8).map_err(show)?,
            face: 1,
            relative_hit: [0.5; 3],
            inside: false,
            world_border_hit: false,
            sequence: 1,
        }),
    )?;
    assert!(matches!(
        report,
        GameplayReport::Action {
            result: Ok(Some(_)),
            ..
        }
    ));
    conserved(&owner, 7)?;
    assert_eq!(
        owner.host().actor().map_err(show)?.inventory.slots()[2].map(|s| s.count()),
        Some(7)
    );
    let outputs = drain(&mut owner);
    let packet = outputs.last().ok_or("slot correction")?;
    let InventoryPayload::Slot(slot) =
        decode_inventory_payload(packet.id, packet.as_bytes(), limits().inventory).map_err(show)?
    else {
        return Err("expected slot".into());
    };
    assert_eq!(slot.slot, 38);
    assert_eq!(slot.stack.map(|s| s.count), Some(7));
    Ok(())
}
#[test]
fn stale_replay_and_close_preserve_live_cursor_and_revisioned_actor() -> Result<(), String> {
    let mut owner = fixture(limits())?;
    drain(&mut owner);
    let replay = click_bytes(0, 36, 0, 0);
    owner.trusted_payload(0x12, &replay).map_err(show)?;
    drain(&mut owner);
    let actor = owner.host().actor().map_err(show)?.revision;
    assert_eq!(owner.host().cursor().map(|s| s.count()), Some(8));
    for old in [replay, click_bytes(999, 36, 0, 0), click_bytes(0, 45, 0, 0)] {
        assert!(matches!(
            owner.trusted_payload(0x12, &old).map_err(show)?,
            GameplayReport::InventoryRefused { .. }
        ));
        conserved(&owner, 8)?;
        assert_eq!(owner.host().actor().map_err(show)?.revision, actor);
        assert_eq!(owner.host().cursor().map(|s| s.count()), Some(8));
        drain(&mut owner);
    }
    owner.trusted_payload(0x13, &[0]).map_err(show)?;
    drain(&mut owner);
    assert_eq!(owner.host().cursor(), None);
    conserved(&owner, 8)?;
    assert_eq!(
        owner.host().actor().map_err(show)?.inventory.slots()[0].map(|s| s.count()),
        Some(8)
    );
    // Closing again cannot mint, lose or duplicate returned cursor items.
    owner.trusted_payload(0x13, &[0]).map_err(show)?;
    drain(&mut owner);
    conserved(&owner, 8)?;
    Ok(())
}

#[test]
fn deferred_close_is_settled_before_a_reopened_menu_can_pick_up_again() -> Result<(), String> {
    use ironleaf_java::{
        gameplay::Movement,
        teleport::{self, TeleportAccept, TeleportLimits},
    };
    let mut owner = fixture(limits())?;
    drain(&mut owner);
    click(&mut owner, 36, 0, 0)?;
    assert_eq!(owner.host().cursor().map(|stack| stack.count()), Some(8));
    send(
        &mut owner,
        ServerboundGameplay::Move(Movement {
            position: Some([100.0, 1.0, 8.0]),
            rotation: None,
            flags: 0,
        }),
    )?;
    drain(&mut owner);
    let pending = owner.pending_teleport().ok_or("pending correction")?;
    assert!(matches!(
        owner.trusted_payload(0x13, &[0]).map_err(show)?,
        GameplayReport::InventoryCloseDeferred
    ));
    let accept = teleport::encode_accept(
        TeleportAccept {
            id: pending.id(),
            position: owner.host().position(),
            yaw: owner.rotation()[0],
            pitch: owner.rotation()[1],
        },
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    owner
        .trusted_payload(teleport::ACCEPT_ID, accept.as_bytes())
        .map_err(show)?;
    drain(&mut owner);
    assert_eq!(owner.pending_teleport(), None);

    // The first click after reopening still names the pre-close menu snapshot.
    // Settle the older close and return its authoritative cursor/storage result
    // before admitting a new transaction from a refreshed snapshot.
    let old = click_bytes(owner.inventory_state(), 9, 0, 0);
    assert!(matches!(
        owner.trusted_payload(0x12, &old).map_err(show)?,
        GameplayReport::InventoryRefused { .. }
    ));
    let output = drain(&mut owner);
    let InventoryPayload::Content(content) = decode_inventory_payload(
        0x12,
        output.first().ok_or("close correction")?.as_bytes(),
        limits().inventory,
    )
    .map_err(show)?
    else {
        return Err("expected complete close correction".into());
    };
    assert_eq!(content.carried, None);
    assert_eq!(content.slots[36].map(|stack| stack.count), Some(8));
    assert_eq!(owner.host().cursor(), None);
    conserved(&owner, 8)?;

    click(&mut owner, 36, 0, 0)?;
    assert_eq!(owner.host().cursor().map(|stack| stack.count()), Some(8));
    owner.tick().map_err(show)?;
    drain(&mut owner);
    assert_eq!(owner.host().cursor().map(|stack| stack.count()), Some(8));
    conserved(&owner, 8)?;
    Ok(())
}

#[test]
fn immediate_pickup_place_split_and_merge_verify_server_candidates_at_the_same_base()
-> Result<(), String> {
    let mut owner = fixture(limits())?;
    drain(&mut owner);
    for (slot, button, changes, carried) in [
        (36, 0, vec![(36, None)], Some((41, 8))),
        (9, 1, vec![(9, Some((41, 1)))], Some((41, 7))),
        (9, 1, vec![(9, Some((41, 2)))], Some((41, 6))),
        (10, 0, vec![(10, Some((41, 6)))], None),
        (9, 0, vec![(9, None)], Some((41, 2))),
        (10, 0, vec![(10, Some((41, 8)))], None),
    ] {
        predicted_apply(
            &mut owner,
            &predicted_click(0, slot, button, &changes, carried, false),
        )?;
    }
    assert_eq!(owner.inventory_state(), 6);
    assert_eq!(owner.host().cursor(), None);
    assert_eq!(
        owner.host().actor().map_err(show)?.inventory.slots()[10].map(|stack| stack.count()),
        Some(8)
    );
    assert_eq!(owner.inventory_refusals(), 0);
    Ok(())
}

#[test]
fn interleaved_recent_published_base_remains_valid_and_full_cycle_replay_is_refused()
-> Result<(), String> {
    let mut owner = fixture(limits())?;
    drain(&mut owner);
    let first = predicted_click(0, 36, 0, &[(36, None)], Some((41, 8)), false);
    for bytes in [
        first.clone(),
        predicted_click(0, 9, 0, &[(9, Some((41, 8)))], None, false),
        // Client has received publication1, while publication2 is still in flight.
        predicted_click(1, 9, 0, &[(9, None)], Some((41, 8)), false),
        predicted_click(1, 36, 0, &[(36, Some((41, 8)))], None, false),
    ] {
        predicted_apply(&mut owner, &bytes)?;
    }
    assert_eq!(owner.inventory_state(), 4);
    assert_eq!(owner.inventory_refusals(), 0);
    let revision = owner.host().actor().map_err(show)?.revision;
    assert!(matches!(
        owner.trusted_payload(0x12, &first).map_err(show)?,
        GameplayReport::InventoryRefused {
            reason: InventoryRefusal::Replay,
            ..
        }
    ));
    assert_eq!(owner.host().actor().map_err(show)?.revision, revision);
    assert_eq!(owner.host().cursor(), None);
    conserved(&owner, 8)
}

#[test]
fn full_cycle_pickup_replay_and_duplicate_stale_noop_cannot_execute_again() -> Result<(), String> {
    let mut owner = fixture(limits())?;
    drain(&mut owner);
    let first = predicted_click(0, 36, 0, &[(36, None)], Some((41, 8)), false);
    for bytes in [
        first.clone(),
        predicted_click(0, 9, 0, &[(9, Some((41, 8)))], None, false),
        predicted_click(0, 9, 0, &[(9, None)], Some((41, 8)), false),
        predicted_click(0, 36, 0, &[(36, Some((41, 8)))], None, false),
    ] {
        predicted_apply(&mut owner, &bytes)?;
    }
    let actor = owner.host().actor().map_err(show)?.revision;
    assert!(matches!(
        owner.trusted_payload(0x12, &first).map_err(show)?,
        GameplayReport::InventoryRefused {
            reason: InventoryRefusal::Replay,
            ..
        }
    ));
    assert_eq!(owner.host().actor().map_err(show)?.revision, actor);
    assert_eq!(owner.host().cursor(), None);
    conserved(&owner, 8)?;
    drain(&mut owner);
    let noop = predicted_click(owner.inventory_state(), 11, 0, &[], None, false);
    predicted_apply(&mut owner, &noop)?;
    let actor = owner.host().actor().map_err(show)?.revision;
    assert!(matches!(
        owner.trusted_payload(0x12, &noop).map_err(show)?,
        GameplayReport::InventoryRefused {
            reason: InventoryRefusal::Replay,
            ..
        }
    ));
    assert_eq!(owner.host().actor().map_err(show)?.revision, actor);
    assert_eq!(owner.inventory_refusals(), 2);
    conserved(&owner, 8)
}

#[test]
fn future_expired_state_and_history_exhaustion_resync_without_inventory_mutation()
-> Result<(), String> {
    let mut owner = fixture(limits())?;
    drain(&mut owner);
    for slot in 9..9 + MAXIMUM_PIPELINED_INVENTORY_CLICKS as i16 {
        predicted_apply(&mut owner, &predicted_click(0, slot, 0, &[], None, false))?;
    }
    let actor = owner.host().actor().map_err(show)?.revision;
    assert!(matches!(
        owner
            .trusted_payload(0x12, &predicted_click(0, 25, 0, &[], None, false))
            .map_err(show)?,
        GameplayReport::InventoryRefused {
            reason: InventoryRefusal::HistoryExhausted,
            ..
        }
    ));
    drain(&mut owner);
    for (state, reason) in [
        (0, InventoryRefusal::UnknownOrExpiredState),
        (999, InventoryRefusal::FutureState),
    ] {
        assert!(
            matches!(owner.trusted_payload(0x12, &predicted_click(state, 26, 0, &[], None, false)).map_err(show)?,
            GameplayReport::InventoryRefused { reason: actual, .. } if actual == reason)
        );
        assert_eq!(owner.host().actor().map_err(show)?.revision, actor);
        conserved(&owner, 8)?;
        drain(&mut owner);
    }
    click(&mut owner, 36, 0, 0)?;
    assert_eq!(owner.host().cursor().map(|stack| stack.count()), Some(8));
    Ok(())
}

#[test]
fn incomplete_extra_wrong_or_opaque_predictions_cannot_authorize_old_state_clicks()
-> Result<(), String> {
    for (changes, carried, opaque) in [
        (vec![], None, false),
        (vec![(10, Some((41, 8)))], None, false),
        (vec![(9, Some((41, 8))), (45, None)], None, false),
        (vec![(9, Some((41, 7)))], None, false),
        (vec![(9, Some((99, 8)))], None, false),
        (vec![(9, Some((41, 8)))], Some((41, 8)), false),
        (vec![(9, Some((41, 8)))], None, true),
    ] {
        let mut owner = fixture(limits())?;
        drain(&mut owner);
        click(&mut owner, 36, 0, 0)?;
        let actor = owner.host().actor().map_err(show)?.revision;
        let reason = if opaque {
            InventoryRefusal::UnsupportedComponents
        } else {
            InventoryRefusal::PredictionMismatch
        };
        assert!(matches!(
            owner
                .trusted_payload(0x12, &predicted_click(0, 9, 0, &changes, carried, opaque))
                .map_err(show)?,
            GameplayReport::InventoryRefused { reason: actual, .. } if actual == reason
        ));
        assert_eq!(owner.host().actor().map_err(show)?.revision, actor);
        assert_eq!(owner.host().cursor().map(|stack| stack.count()), Some(8));
        conserved(&owner, 8)?;
    }
    Ok(())
}

#[test]
fn opaque_components_refuse_current_and_old_states_without_executing_plain_item_actions()
-> Result<(), String> {
    for old in [false, true] {
        let mut owner = fixture(limits())?;
        drain(&mut owner);
        if old {
            click(&mut owner, 36, 0, 0)?;
        }
        let cursor = owner.host().cursor();
        let actor = owner.host().actor().map_err(show)?;
        let revision = actor.revision;
        let slots = actor.inventory.slots().to_vec();
        let state = owner.inventory_state();
        let bytes = if old {
            predicted_click(0, 9, 0, &[(9, Some((41, 8)))], None, true)
        } else {
            predicted_click(state, 36, 0, &[(36, None)], Some((41, 8)), true)
        };
        assert!(matches!(
            owner.trusted_payload(0x12, &bytes).map_err(show)?,
            GameplayReport::InventoryRefused {
                reason: InventoryRefusal::UnsupportedComponents,
                ..
            }
        ));
        assert_eq!(owner.host().actor().map_err(show)?.revision, revision);
        assert_eq!(owner.host().actor().map_err(show)?.inventory.slots(), slots);
        assert_eq!(owner.host().cursor(), cursor);
        assert_eq!(owner.inventory_state(), state + 1);
        assert_eq!(owner.inventory_refusals(), 1);
        assert_eq!(drain(&mut owner).len(), 1);
        conserved(&owner, 8)?;
    }
    Ok(())
}

#[test]
fn failed_pipelined_output_publishes_neither_history_nor_inventory() -> Result<(), String> {
    let mut reference = fixture(limits())?;
    let mut tight = limits();
    tight.inventory.maximum_payload_bytes = drain(&mut reference)[0].as_bytes().len();
    let mut owner = fixture(tight)?;
    drain(&mut owner);
    click(&mut owner, 36, 0, 0)?;
    let actor = owner.host().actor().map_err(show)?.revision;
    let inputs = owner.accepted_inputs();
    let state = owner.inventory_state();
    let bytes = predicted_click(0, 9, 1, &[(9, Some((41, 1)))], Some((41, 7)), false);
    for _rejected_output in 0..2 {
        assert!(matches!(
            owner.trusted_payload(0x12, &bytes),
            Err(GameplaySliceError::Inventory(_))
        ));
        assert_eq!(owner.host().actor().map_err(show)?.revision, actor);
        assert_eq!(owner.host().cursor().map(|stack| stack.count()), Some(8));
        assert_eq!(
            (
                owner.inventory_state(),
                owner.accepted_inputs(),
                owner.inventory_refusals(),
                owner.queued_outputs()
            ),
            (state, inputs, 0, 0)
        );
        conserved(&owner, 8)?;
    }
    Ok(())
}
#[test]
fn failed_candidate_output_preserves_storage_cursor_revisions_and_credits() -> Result<(), String> {
    let mut reference = fixture(limits())?;
    let maximum = drain(&mut reference)[0].as_bytes().len();
    let mut tight = limits();
    tight.inventory.maximum_payload_bytes = maximum;
    let mut owner = fixture(tight)?;
    drain(&mut owner);
    click(&mut owner, 36, 0, 0)?;
    let before = owner.host().actor().map_err(show)?.revision;
    let inputs = owner.accepted_inputs();
    let state = owner.inventory_state();
    let bytes = click_bytes(state, 9, 1, 0);
    assert!(matches!(
        owner.trusted_payload(0x12, &bytes),
        Err(GameplaySliceError::Inventory(_))
    ));
    assert_eq!(owner.host().actor().map_err(show)?.revision, before);
    assert_eq!(owner.host().cursor().map(|s| s.count()), Some(8));
    assert_eq!(owner.inventory_state(), state);
    assert_eq!(owner.accepted_inputs(), inputs);
    assert_eq!(owner.queued_outputs(), 0);
    conserved(&owner, 8)?;
    for n in 0..bytes.len() {
        assert!(owner.trusted_payload(0x12, &bytes[..n]).is_err());
        conserved(&owner, 8)?;
    }
    Ok(())
}
