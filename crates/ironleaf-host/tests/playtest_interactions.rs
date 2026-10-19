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
fn custody_fixture(limits: GameplaySliceLimits) -> Result<GameplaySlice, String> {
    GameplaySlice::new(staged_with_custody(true)?, mapping(), limits).map_err(show)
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
    staged_with_custody(false)
}
fn staged_with_custody(custody: bool) -> Result<SliceHost, String> {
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
    if custody {
        SliceHost::new_player_custody(pair, context, BlockState(9), ItemId(23)).map_err(show)
    } else {
        SliceHost::new(pair, context, BlockState(9), ItemId(23)).map_err(show)
    }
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
    let report = owner.trusted_payload(0x12, bytes).map_err(show)?;
    assert!(
        matches!(report, GameplayReport::InventoryApplied { .. }),
        "{report:?}"
    );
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
fn drag_bytes(
    state: i32,
    slot: i16,
    button: u8,
    changes: &[(i16, Option<(i32, u32)>)],
    carried: Option<(i32, u32)>,
    opaque: bool,
) -> Vec<u8> {
    let mut bytes = predicted_click(state, slot, button, changes, carried, opaque);
    let (_, state_length) = ironleaf_wire::primitive::encode_varint(state);
    bytes[4 + state_length] = 5;
    bytes
}
fn quick_move_bytes(
    state: i32,
    slot: i16,
    button: u8,
    changes: &[(i16, Option<(i32, u32)>)],
    carried: Option<(i32, u32)>,
    opaque: bool,
) -> Vec<u8> {
    let mut bytes = predicted_click(state, slot, button, changes, carried, opaque);
    let (_, state_length) = ironleaf_wire::primitive::encode_varint(state);
    bytes[4 + state_length] = 1;
    bytes
}

#[test]
fn quick_move_both_buttons_pipeline_and_full_cycle_replay_are_authoritative() -> Result<(), String>
{
    let mut owner = fixture(limits())?;
    drain(&mut owner);
    let first = quick_move_bytes(0, 36, 0, &[(36, None), (9, Some((41, 8)))], None, false);
    predicted_apply(&mut owner, &first)?;
    assert_eq!(
        owner.host().actor().map_err(show)?.inventory.slots()[9].map(|value| value.count()),
        Some(8)
    );
    predicted_apply(
        &mut owner,
        &quick_move_bytes(0, 9, 1, &[(9, None), (36, Some((41, 8)))], None, false),
    )?;
    assert_eq!(owner.inventory_state(), 2);
    assert_eq!(owner.inventory_refusals(), 0);
    refuse_drag(&mut owner, &first, InventoryRefusal::Replay)?;
    assert_eq!(
        owner.host().actor().map_err(show)?.inventory.slots()[0].map(|value| value.count()),
        Some(8)
    );
    let state = owner.inventory_state();
    let noop = quick_move_bytes(state, 9, 0, &[], None, false);
    predicted_apply(&mut owner, &noop)?;
    // The alternate shift button cannot evade the same semantic no-op identity.
    refuse_drag(
        &mut owner,
        &quick_move_bytes(state, 9, 1, &[], None, false),
        InventoryRefusal::Replay,
    )
}

#[test]
fn quick_move_current_predictions_components_modes_and_unknown_states_fail_closed()
-> Result<(), String> {
    for (changes, carried, opaque, reason) in [
        (vec![], None, false, InventoryRefusal::PredictionMismatch),
        (
            vec![(9, Some((41, 8)))],
            None,
            false,
            InventoryRefusal::PredictionMismatch,
        ),
        (
            vec![(36, None), (9, Some((41, 7)))],
            None,
            false,
            InventoryRefusal::PredictionMismatch,
        ),
        (
            vec![(36, None), (10, Some((41, 8)))],
            None,
            false,
            InventoryRefusal::PredictionMismatch,
        ),
        (
            vec![(36, None), (9, Some((99, 8)))],
            None,
            false,
            InventoryRefusal::PredictionMismatch,
        ),
        (
            vec![(36, None), (9, Some((41, 8))), (45, None)],
            None,
            false,
            InventoryRefusal::PredictionMismatch,
        ),
        (
            vec![(36, None), (9, Some((41, 8)))],
            Some((41, 1)),
            false,
            InventoryRefusal::PredictionMismatch,
        ),
        (
            vec![(36, None), (9, Some((41, 8)))],
            None,
            true,
            InventoryRefusal::UnsupportedComponents,
        ),
    ] {
        let mut owner = fixture(limits())?;
        drain(&mut owner);
        refuse_drag(
            &mut owner,
            &quick_move_bytes(0, 36, 0, &changes, carried, opaque),
            reason,
        )?;
    }
    for (slot, button, reason) in [
        (-999, 0, InventoryRefusal::UnsupportedSlot),
        (0, 0, InventoryRefusal::UnsupportedSlot),
        (45, 1, InventoryRefusal::UnsupportedSlot),
        (36, 2, InventoryRefusal::UnsupportedMode),
    ] {
        let mut owner = fixture(limits())?;
        drain(&mut owner);
        refuse_drag(
            &mut owner,
            &quick_move_bytes(0, slot, button, &[], None, false),
            reason,
        )?;
    }
    let mut owner = fixture(limits())?;
    drain(&mut owner);
    refuse_drag(
        &mut owner,
        &quick_move_bytes(999, 36, 0, &[], None, false),
        InventoryRefusal::FutureState,
    )?;
    refuse_drag(
        &mut owner,
        &quick_move_bytes(0, 36, 0, &[], None, false),
        InventoryRefusal::UnknownOrExpiredState,
    )
}

#[test]
fn quick_move_preserves_live_cursor_merges_before_empty_and_interrupts_drag() -> Result<(), String>
{
    let mut owner = fixture(limits())?;
    drain(&mut owner);
    click(&mut owner, 36, 0, 0)?; // Cursor8.
    click(&mut owner, 37, 1, 0)?; // Hotbar1=1, cursor7; hotbar0 remains empty.
    click(&mut owner, 9, 1, 0)?; // Storage9=1, cursor6.
    let state = owner.inventory_state();
    predicted_apply(
        &mut owner,
        &quick_move_bytes(
            state,
            9,
            0,
            &[(9, None), (37, Some((41, 2)))],
            Some((41, 6)),
            false,
        ),
    )?;
    assert_eq!(
        owner.host().actor().map_err(show)?.inventory.slots()[0],
        None
    );
    assert_eq!(owner.host().cursor().map(|value| value.count()), Some(6));
    let state = owner.inventory_state();
    collect_drag(&mut owner, state, -999, 0, 0)?;
    collect_drag(&mut owner, state, 10, 1, 1)?;
    predicted_apply(
        &mut owner,
        &quick_move_bytes(
            state,
            37,
            1,
            &[(37, None), (9, Some((41, 2)))],
            Some((41, 6)),
            false,
        ),
    )?;
    let state = owner.inventory_state();
    refuse_drag(
        &mut owner,
        &drag_bytes(state, -999, 2, &[(10, Some((41, 6)))], None, false),
        InventoryRefusal::DragPhase,
    )?;
    owner.trusted_payload(0x13, &[0]).map_err(show)?;
    drain(&mut owner);
    assert_eq!(owner.host().cursor(), None);
    assert_eq!(
        owner.host().actor().map_err(show)?.inventory.slots()[0].map(|value| value.count()),
        Some(6)
    );
    conserved(&owner, 8)
}

#[test]
fn quick_move_preencoded_output_failure_never_publishes_model_or_history() -> Result<(), String> {
    let mut reference = fixture(limits())?;
    let mut tight = limits();
    tight.inventory.maximum_payload_bytes = drain(&mut reference)[0].as_bytes().len();
    let mut owner = fixture(tight)?;
    drain(&mut owner);
    for _ in 0..127 {
        click(&mut owner, 11, 0, 0)?;
    }
    let actor_revision = owner.host().actor().map_err(show)?.revision;
    let session_revision = owner.host().inventory_session_revision();
    let bytes = quick_move_bytes(127, 36, 0, &[(36, None), (9, Some((41, 8)))], None, false);
    for _attempt in 0..2 {
        assert!(matches!(
            owner.trusted_payload(0x12, &bytes),
            Err(GameplaySliceError::Inventory(_))
        ));
        assert_eq!(owner.inventory_state(), 127);
        assert_eq!(owner.accepted_inputs(), 127);
        assert_eq!(owner.host().actor().map_err(show)?.revision, actor_revision);
        assert_eq!(owner.host().inventory_session_revision(), session_revision);
        assert_eq!(
            owner.host().actor().map_err(show)?.inventory.slots()[0].map(|value| value.count()),
            Some(8)
        );
        assert_eq!(
            owner.host().actor().map_err(show)?.inventory.slots()[9],
            None
        );
        assert_eq!(owner.host().cursor(), None);
        assert_eq!(owner.inventory_refusals(), 0);
        assert_eq!(owner.queued_outputs(), 0);
        conserved(&owner, 8)?;
    }
    Ok(())
}

fn collect_drag(
    owner: &mut GameplaySlice,
    state: i32,
    slot: i16,
    button: u8,
    targets: u8,
) -> Result<(), String> {
    let actor = owner.host().actor().map_err(show)?;
    let slots = actor.inventory.slots().to_vec();
    let revision = actor.revision;
    let session_revision = owner.host().inventory_session_revision();
    let cursor = owner.host().cursor();
    let wire_state = owner.inventory_state();
    let bytes = drag_bytes(
        state,
        slot,
        button,
        &[],
        cursor.map(|value| (41, value.count())),
        false,
    );
    assert!(matches!(owner.trusted_payload(0x12, &bytes).map_err(show)?,
        GameplayReport::InventoryDragCollected { targets: actual } if actual == targets));
    assert_eq!(owner.inventory_state(), wire_state);
    assert_eq!(owner.host().actor().map_err(show)?.revision, revision);
    assert_eq!(owner.host().inventory_session_revision(), session_revision);
    assert_eq!(owner.host().actor().map_err(show)?.inventory.slots(), slots);
    assert_eq!(owner.host().cursor(), cursor);
    assert_eq!(owner.queued_outputs(), 0);
    conserved(owner, 8)
}
fn offhand_swap_bytes(
    state: i32,
    slot: i16,
    changes: &[(i16, Option<(i32, u32)>)],
    carried: Option<(i32, u32)>,
    opaque: bool,
) -> Vec<u8> {
    let mut bytes = predicted_click(state, slot, 40, changes, carried, opaque);
    let (_, length) = ironleaf_wire::primitive::encode_varint(state);
    bytes[4 + length] = 2;
    bytes
}

#[test]
fn owned_inputs_offhand_drag_swap_quick_move_and_close_project_every_role() -> Result<(), String> {
    let mut owner = custody_fixture(limits())?;
    drain(&mut owner);
    assert_eq!(
        owner.host().actor().map_err(show)?.inventory.slots().len(),
        41
    );
    click(&mut owner, 36, 0, 0)?;
    collect_drag(&mut owner, 0, -999, 4, 0)?;
    for (count, slot) in [1, 2, 3, 4, 45].into_iter().enumerate() {
        collect_drag(&mut owner, 0, slot, 5, count as u8 + 1)?;
    }
    predicted_apply(
        &mut owner,
        &drag_bytes(
            0,
            -999,
            6,
            &[
                (1, Some((41, 1))),
                (2, Some((41, 1))),
                (3, Some((41, 1))),
                (4, Some((41, 1))),
                (45, Some((41, 1))),
            ],
            Some((41, 3)),
            false,
        ),
    )?;
    click(&mut owner, 1, 1, 0)?; // Input1=2, offhand1, cursor2.
    let state = owner.inventory_state();
    predicted_apply(
        &mut owner,
        &offhand_swap_bytes(
            state,
            1,
            &[(1, Some((41, 1))), (45, Some((41, 2)))],
            Some((41, 2)),
            false,
        ),
    )?;
    click(&mut owner, 2, 2, 2)?; // Input2 -> hotbar2; cursor unchanged.
    let state = owner.inventory_state();
    predicted_apply(
        &mut owner,
        &quick_move_bytes(
            state,
            3,
            0,
            &[(3, None), (38, Some((41, 2)))],
            Some((41, 2)),
            false,
        ),
    )?;
    owner.trusted_payload(0x13, &[0]).map_err(show)?;
    let packets = drain(&mut owner);
    let packet = packets.first().ok_or("close output")?;
    let InventoryPayload::Content(content) =
        decode_inventory_payload(packet.id, packet.as_bytes(), limits().inventory).map_err(show)?
    else {
        return Err("close snapshot".into());
    };
    for slot in 0..=8 {
        assert_eq!(content.slots[slot], None);
    }
    assert_eq!(content.slots[45].map(|value| value.count), Some(2));
    assert_eq!(content.slots[36].map(|value| value.count), Some(4));
    assert_eq!(content.slots[38].map(|value| value.count), Some(2));
    assert_eq!(content.slots[9], None);
    assert_eq!(content.carried, None);
    assert_eq!(owner.host().cursor(), None);
    assert_eq!(owner.inventory_refusals(), 0);
    conserved(&owner, 8)
}

#[test]
fn auxiliary_and_offhand_swap_full_cycle_replays_cannot_move_items_again() -> Result<(), String> {
    let mut owner = custody_fixture(limits())?;
    drain(&mut owner);
    let swap = offhand_swap_bytes(0, 36, &[(36, None), (45, Some((41, 8)))], None, false);
    predicted_apply(&mut owner, &swap)?;
    predicted_apply(
        &mut owner,
        &offhand_swap_bytes(0, 36, &[(36, Some((41, 8))), (45, None)], None, false),
    )?;
    refuse_drag(&mut owner, &swap, InventoryRefusal::Replay)?;
    click(&mut owner, 36, 0, 0)?;
    let base = owner.inventory_state();
    let place = predicted_click(base, 1, 0, &[(1, Some((41, 8)))], None, false);
    predicted_apply(&mut owner, &place)?;
    for bytes in [
        predicted_click(base, 1, 0, &[(1, None)], Some((41, 8)), false),
        predicted_click(base, 45, 0, &[(45, Some((41, 8)))], None, false),
        predicted_click(base, 45, 0, &[(45, None)], Some((41, 8)), false),
    ] {
        predicted_apply(&mut owner, &bytes)?;
    }
    refuse_drag(&mut owner, &place, InventoryRefusal::Replay)
}

#[test]
fn reserved_roles_legacy_auxiliary_and_unverified_offhand_swaps_are_refused() -> Result<(), String>
{
    for custody in [false, true] {
        for slot in [0, 5, 6, 7, 8, -999] {
            let mut owner = if custody {
                custody_fixture(limits())?
            } else {
                fixture(limits())?
            };
            drain(&mut owner);
            refuse_drag(
                &mut owner,
                &click_bytes(0, slot, 0, 0),
                InventoryRefusal::UnsupportedSlot,
            )?;
        }
    }
    let mut legacy = fixture(limits())?;
    drain(&mut legacy);
    for slot in [1, 2, 3, 4, 45] {
        let state = legacy.inventory_state();
        refuse_drag(
            &mut legacy,
            &click_bytes(state, slot, 0, 0),
            InventoryRefusal::UnsupportedSlot,
        )?;
    }
    let state = legacy.inventory_state();
    refuse_drag(
        &mut legacy,
        &offhand_swap_bytes(state, 36, &[], None, false),
        InventoryRefusal::UnsupportedMode,
    )?;
    for (changes, carried, opaque, reason) in [
        (vec![], None, false, InventoryRefusal::PredictionMismatch),
        (
            vec![(36, None), (45, Some((41, 7)))],
            None,
            false,
            InventoryRefusal::PredictionMismatch,
        ),
        (
            vec![(36, None), (45, Some((41, 8)))],
            Some((41, 1)),
            false,
            InventoryRefusal::PredictionMismatch,
        ),
        (
            vec![(36, None), (45, Some((41, 8)))],
            None,
            true,
            InventoryRefusal::UnsupportedComponents,
        ),
    ] {
        let mut owner = custody_fixture(limits())?;
        drain(&mut owner);
        refuse_drag(
            &mut owner,
            &offhand_swap_bytes(0, 36, &changes, carried, opaque),
            reason,
        )?;
    }
    Ok(())
}

#[test]
fn auxiliary_close_and_swap_output_failures_keep_live_slots_cursor_revisions_and_history()
-> Result<(), String> {
    for close in [false, true] {
        let mut reference = custody_fixture(limits())?;
        let mut tight = limits();
        tight.inventory.maximum_payload_bytes = drain(&mut reference)[0].as_bytes().len();
        let mut owner = custody_fixture(tight)?;
        drain(&mut owner);
        if close {
            click(&mut owner, 36, 0, 0)?;
            click(&mut owner, 1, 0, 0)?;
        }
        while owner.inventory_state() < 127 {
            click(&mut owner, 4, 0, 0)?;
        }
        let actor = owner.host().actor().map_err(show)?;
        let slots = actor.inventory.slots().to_vec();
        let revision = actor.revision;
        let session = owner.host().inventory_session_revision();
        let cursor = owner.host().cursor();
        let inputs = owner.accepted_inputs();
        let swap = offhand_swap_bytes(127, 36, &[(36, None), (45, Some((41, 8)))], None, false);
        for _attempt in 0..2 {
            let result = if close {
                owner.trusted_payload(0x13, &[0])
            } else {
                owner.trusted_payload(0x12, &swap)
            };
            assert!(matches!(result, Err(GameplaySliceError::Inventory(_))));
            assert_eq!(owner.host().actor().map_err(show)?.inventory.slots(), slots);
            assert_eq!(owner.host().actor().map_err(show)?.revision, revision);
            assert_eq!(owner.host().inventory_session_revision(), session);
            assert_eq!(owner.host().cursor(), cursor);
            assert_eq!(
                (
                    owner.inventory_state(),
                    owner.accepted_inputs(),
                    owner.inventory_refusals(),
                    owner.queued_outputs()
                ),
                (127, inputs, 0, 0)
            );
            conserved(&owner, 8)?;
        }
    }
    Ok(())
}

#[test]
fn custody_does_not_authorize_offhand_placement_or_item_effects() -> Result<(), String> {
    let mut owner = custody_fixture(limits())?;
    drain(&mut owner);
    predicted_apply(
        &mut owner,
        &offhand_swap_bytes(0, 36, &[(36, None), (45, Some((41, 8)))], None, false),
    )?;
    let actor_revision = owner.host().actor().map_err(show)?.revision;
    let world_revision = owner.host().editor().revision();
    let report = send(
        &mut owner,
        ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
            hand: 1,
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
            result: Err(ActionRefusal::UnsupportedHand),
            ..
        }
    ));
    let corrections = drain(&mut owner);
    let inventory = corrections.last().ok_or("offhand correction")?;
    let InventoryPayload::Content(content) =
        decode_inventory_payload(inventory.id, inventory.as_bytes(), limits().inventory)
            .map_err(show)?
    else {
        return Err("offhand use must reconcile all owned slots".into());
    };
    assert_eq!(content.slots[45].map(|value| value.count), Some(8));
    assert_eq!(content.slots[36], None);
    let report = send(
        &mut owner,
        ServerboundGameplay::UseItem(UseItem {
            hand: 1,
            sequence: 2,
            rotation: [0.0; 2],
        }),
    )?;
    assert!(matches!(
        report,
        GameplayReport::Action {
            result: Err(ActionRefusal::UnsupportedItemUse),
            ..
        }
    ));
    drain(&mut owner);
    assert_eq!(owner.host().actor().map_err(show)?.revision, actor_revision);
    assert_eq!(owner.host().editor().revision(), world_revision);
    assert_eq!(
        owner.host().actor().map_err(show)?.inventory.slots()[40].map(|value| value.count()),
        Some(8)
    );
    conserved(&owner, 8)
}
fn refuse_drag(
    owner: &mut GameplaySlice,
    bytes: &[u8],
    reason: InventoryRefusal,
) -> Result<(), String> {
    let actor = owner.host().actor().map_err(show)?;
    let slots = actor.inventory.slots().to_vec();
    let revision = actor.revision;
    let session_revision = owner.host().inventory_session_revision();
    let cursor = owner.host().cursor();
    assert!(matches!(owner.trusted_payload(0x12, bytes).map_err(show)?,
        GameplayReport::InventoryRefused { reason: actual, .. } if actual == reason));
    assert_eq!(owner.host().actor().map_err(show)?.inventory.slots(), slots);
    assert_eq!(owner.host().actor().map_err(show)?.revision, revision);
    assert_eq!(owner.host().inventory_session_revision(), session_revision);
    assert_eq!(owner.host().cursor(), cursor);
    assert_eq!(drain(owner).len(), 1);
    conserved(owner, 8)
}
#[test]
fn drag_one_and_two_target_payload_shapes_accept_sentinel_and_recent_base() -> Result<(), String> {
    for target_count in [1, 2] {
        let mut owner = fixture(limits())?;
        drain(&mut owner);
        click(&mut owner, 36, 0, 0)?;
        assert_eq!(drag_bytes(0, -999, 0, &[], Some((41, 8)), false).len(), 12);
        collect_drag(&mut owner, 0, -999, 0, 0)?;
        collect_drag(&mut owner, 0, 9, 1, 1)?;
        collect_drag(&mut owner, 0, 9, 1, 1)?; // Duplicate destination adds no share.
        let mut changes = vec![(9, Some((41, 8)))];
        if target_count == 2 {
            collect_drag(&mut owner, 0, 10, 1, 2)?;
            changes = vec![(9, Some((41, 4))), (10, Some((41, 4)))];
        }
        let end = drag_bytes(0, -999, 2, &changes, None, false);
        assert_eq!(end.len(), if target_count == 1 { 15 } else { 22 });
        predicted_apply(&mut owner, &end)?;
        assert_eq!(owner.inventory_state(), 2);
        assert_eq!(owner.inventory_refusals(), 0);
        assert_eq!(owner.host().cursor(), None);
        assert_eq!(
            owner.host().actor().map_err(show)?.inventory.slots()[9].map(|value| value.count()),
            Some(8 / target_count)
        );
    }
    Ok(())
}

#[test]
fn drag_even_remainder_right_one_each_and_existing_partial_stack_are_authoritative()
-> Result<(), String> {
    for (start, add, end, placed, remaining) in [(0, 1, 2, 2, 2), (4, 5, 6, 1, 5)] {
        let mut owner = fixture(limits())?;
        drain(&mut owner);
        click(&mut owner, 36, 0, 0)?;
        let state = owner.inventory_state();
        collect_drag(&mut owner, state, 0, start, 0)?; // Start scalar selects no target.
        for (count, slot) in [9, 10, 11].into_iter().enumerate() {
            collect_drag(&mut owner, state, slot, add, count as u8 + 1)?;
        }
        predicted_apply(
            &mut owner,
            &drag_bytes(
                state,
                45,
                end,
                &[
                    (9, Some((41, placed))),
                    (10, Some((41, placed))),
                    (11, Some((41, placed))),
                ],
                Some((41, remaining)),
                false,
            ),
        )?;
        assert_eq!(
            owner.host().cursor().map(|value| value.count()),
            Some(remaining)
        );
    }
    let mut owner = fixture(limits())?;
    drain(&mut owner);
    click(&mut owner, 36, 0, 0)?;
    click(&mut owner, 9, 1, 0)?;
    click(&mut owner, 9, 1, 0)?; // Existing2, carried6.
    let state = owner.inventory_state();
    collect_drag(&mut owner, state, -999, 0, 0)?;
    collect_drag(&mut owner, state, 9, 1, 1)?;
    collect_drag(&mut owner, state, 10, 1, 2)?;
    predicted_apply(
        &mut owner,
        &drag_bytes(
            state,
            -999,
            2,
            &[(9, Some((41, 5))), (10, Some((41, 3)))],
            None,
            false,
        ),
    )?;
    Ok(())
}

#[test]
fn drag_end_replay_after_a_full_distribution_cycle_does_not_execute_twice() -> Result<(), String> {
    let mut owner = fixture(limits())?;
    drain(&mut owner);
    click(&mut owner, 36, 0, 0)?;
    let base = owner.inventory_state();
    collect_drag(&mut owner, base, -999, 0, 0)?;
    collect_drag(&mut owner, base, 9, 1, 1)?;
    let end = drag_bytes(base, -999, 2, &[(9, Some((41, 8)))], None, false);
    predicted_apply(&mut owner, &end)?;
    for bytes in [
        predicted_click(base, 9, 0, &[(9, None)], Some((41, 8)), false),
        predicted_click(base, 36, 0, &[(36, Some((41, 8)))], None, false),
        predicted_click(base, 36, 0, &[(36, None)], Some((41, 8)), false),
    ] {
        predicted_apply(&mut owner, &bytes)?;
    }
    collect_drag(&mut owner, base, -999, 0, 0)?;
    collect_drag(&mut owner, base, 9, 1, 1)?;
    refuse_drag(&mut owner, &end, InventoryRefusal::Replay)?;
    let state = owner.inventory_state();
    // An end without an active start cannot become a second transaction.
    refuse_drag(
        &mut owner,
        &drag_bytes(state, -999, 2, &[(9, Some((41, 8)))], None, false),
        InventoryRefusal::DragPhase,
    )
}

#[test]
fn drag_invalid_phase_target_future_and_unknown_state_never_move_items() -> Result<(), String> {
    for (button, slot, reason, start) in [
        (1, 9, InventoryRefusal::DragPhase, false),
        (2, -999, InventoryRefusal::DragPhase, false),
        (8, -999, InventoryRefusal::UnsupportedMode, false),
        (0, -999, InventoryRefusal::DragPhase, true),
        (5, 9, InventoryRefusal::DragInterrupted, true),
        (1, -999, InventoryRefusal::DragTarget, true),
        (1, 0, InventoryRefusal::DragTarget, true),
        (1, 45, InventoryRefusal::DragTarget, true),
        (2, -999, InventoryRefusal::DragTarget, true),
    ] {
        let mut owner = fixture(limits())?;
        drain(&mut owner);
        click(&mut owner, 36, 0, 0)?;
        let state = owner.inventory_state();
        if start {
            collect_drag(&mut owner, state, -999, 0, 0)?;
        }
        refuse_drag(
            &mut owner,
            &drag_bytes(state, slot, button, &[], Some((41, 8)), false),
            reason,
        )?;
    }
    let mut owner = fixture(limits())?;
    drain(&mut owner);
    click(&mut owner, 36, 0, 0)?;
    refuse_drag(
        &mut owner,
        &drag_bytes(999, -999, 0, &[], Some((41, 8)), false),
        InventoryRefusal::FutureState,
    )?;
    refuse_drag(
        &mut owner,
        &drag_bytes(0, -999, 0, &[], Some((41, 8)), false),
        InventoryRefusal::UnknownOrExpiredState,
    )?;
    let state = owner.inventory_state();
    refuse_drag(
        &mut owner,
        &drag_bytes(state, -999, 0, &[], Some((41, 8)), true),
        InventoryRefusal::UnsupportedComponents,
    )
}

#[test]
fn drag_current_end_requires_complete_exact_predictions_and_start_add_stay_unchanged()
-> Result<(), String> {
    for (changes, carried) in [
        (vec![], None),
        (vec![(9, Some((41, 7)))], None),
        (vec![(10, Some((41, 8)))], None),
        (vec![(9, Some((41, 8))), (45, None)], None),
        (vec![(9, Some((99, 8)))], None),
        (vec![(9, Some((41, 8)))], Some((41, 1))),
    ] {
        let mut owner = fixture(limits())?;
        drain(&mut owner);
        click(&mut owner, 36, 0, 0)?;
        let state = owner.inventory_state();
        collect_drag(&mut owner, state, -999, 0, 0)?;
        collect_drag(&mut owner, state, 9, 1, 1)?;
        refuse_drag(
            &mut owner,
            &drag_bytes(state, -999, 2, &changes, carried, false),
            InventoryRefusal::PredictionMismatch,
        )?;
    }
    for (phase, changes, carried, reason) in [
        (0, vec![], Some((41, 7)), InventoryRefusal::DragPhase),
        (
            0,
            vec![(9, None)],
            Some((41, 8)),
            InventoryRefusal::DragPhase,
        ),
        (
            1,
            vec![(9, Some((41, 1)))],
            Some((41, 7)),
            InventoryRefusal::PredictionMismatch,
        ),
    ] {
        let mut owner = fixture(limits())?;
        drain(&mut owner);
        click(&mut owner, 36, 0, 0)?;
        let state = owner.inventory_state();
        if phase == 1 {
            collect_drag(&mut owner, state, -999, 0, 0)?;
        }
        refuse_drag(
            &mut owner,
            &drag_bytes(state, 9, phase, &changes, carried, false),
            reason,
        )?;
    }
    Ok(())
}

#[test]
fn drag_end_output_failure_and_malformed_prefixes_preserve_phase_history_and_owners()
-> Result<(), String> {
    let mut reference = fixture(limits())?;
    let mut tight = limits();
    tight.inventory.maximum_payload_bytes = drain(&mut reference)[0].as_bytes().len();
    let mut owner = fixture(tight)?;
    drain(&mut owner);
    click(&mut owner, 36, 0, 0)?;
    collect_drag(&mut owner, 0, -999, 4, 0)?;
    let add = drag_bytes(0, 9, 5, &[], Some((41, 8)), false);
    let revision = owner.host().actor().map_err(show)?.revision;
    let session_revision = owner.host().inventory_session_revision();
    let state = owner.inventory_state();
    let inputs = owner.accepted_inputs();
    for length in 0..add.len() {
        assert!(matches!(
            owner.trusted_payload(0x12, &add[..length]),
            Err(GameplaySliceError::InventoryRequest(_))
        ));
        assert_eq!(owner.accepted_inputs(), inputs);
        assert_eq!(owner.queued_outputs(), 0);
    }
    collect_drag(&mut owner, 0, 9, 5, 1)?;
    let inputs = owner.accepted_inputs();
    let end = drag_bytes(0, -999, 6, &[(9, Some((41, 1)))], Some((41, 7)), false);
    for _attempt in 0..2 {
        assert!(matches!(
            owner.trusted_payload(0x12, &end),
            Err(GameplaySliceError::Inventory(_))
        ));
        assert_eq!(owner.host().actor().map_err(show)?.revision, revision);
        assert_eq!(owner.host().inventory_session_revision(), session_revision);
        assert_eq!(
            (
                owner.inventory_state(),
                owner.accepted_inputs(),
                owner.inventory_refusals(),
                owner.queued_outputs()
            ),
            (state, inputs, 0, 0)
        );
        assert_eq!(owner.host().cursor().map(|value| value.count()), Some(8));
        conserved(&owner, 8)?;
    }
    // Duplicate add still sees the same active gesture after both output failures.
    collect_drag(&mut owner, 0, 9, 5, 1)
}

#[test]
fn drag_intent_is_interrupted_by_close_selection_correction_and_timeout() -> Result<(), String> {
    for interruption in ["close", "selection", "correction", "timeout"] {
        let mut owner = fixture(limits())?;
        drain(&mut owner);
        click(&mut owner, 36, 0, 0)?;
        let state = owner.inventory_state();
        collect_drag(&mut owner, state, -999, 0, 0)?;
        collect_drag(&mut owner, state, 9, 1, 1)?;
        match interruption {
            "close" => {
                owner.trusted_payload(0x13, &[0]).map_err(show)?;
                drain(&mut owner);
                assert_eq!(owner.host().cursor(), None);
            }
            "selection" => {
                send(&mut owner, ServerboundGameplay::SelectedSlot(2))?;
                drain(&mut owner);
            }
            "correction" => {
                send(
                    &mut owner,
                    ServerboundGameplay::Move(gameplay::Movement {
                        position: Some([100.0, 1.0, 8.0]),
                        rotation: None,
                        flags: 0,
                    }),
                )?;
                drain(&mut owner);
                let pending = owner.pending_teleport().ok_or("correction")?;
                let end = drag_bytes(state, -999, 2, &[(9, Some((41, 8)))], None, false);
                assert!(matches!(
                    owner.trusted_payload(0x12, &end),
                    Err(GameplaySliceError::PendingPosition)
                ));
                let payload = ironleaf_java::teleport::encode_accept(
                    ironleaf_java::teleport::TeleportAccept {
                        id: pending.id(),
                        position: owner.host().position(),
                        yaw: owner.rotation()[0],
                        pitch: owner.rotation()[1],
                    },
                    ironleaf_java::teleport::TeleportLimits {
                        maximum_payload_bytes: 80,
                    },
                )
                .map_err(show)?;
                owner
                    .trusted_payload(ironleaf_java::teleport::ACCEPT_ID, payload.as_bytes())
                    .map_err(show)?;
                drain(&mut owner);
            }
            "timeout" => {
                for _ in 0..=MAXIMUM_INVENTORY_DRAG_TICKS {
                    owner.tick().map_err(show)?;
                }
            }
            _ => return Err("unknown fixture interruption".into()),
        }
        let state = owner.inventory_state();
        refuse_drag(
            &mut owner,
            &drag_bytes(state, -999, 2, &[(9, Some((41, 8)))], None, false),
            if interruption == "timeout" {
                InventoryRefusal::DragInterrupted
            } else {
                InventoryRefusal::DragPhase
            },
        )?;
    }
    Ok(())
}

#[test]
fn drag_target_count_cannot_exceed_authoritative_cursor_and_opaque_end_cannot_commit()
-> Result<(), String> {
    // Seven ordinary single placements leave exactly one carried item.
    let mut owner = fixture(limits())?;
    drain(&mut owner);
    click(&mut owner, 36, 0, 0)?;
    for _ in 0..7 {
        click(&mut owner, 9, 1, 0)?;
    }
    let state = owner.inventory_state();
    collect_drag(&mut owner, state, -999, 4, 0)?;
    collect_drag(&mut owner, state, 10, 5, 1)?;
    refuse_drag(
        &mut owner,
        &drag_bytes(state, 11, 5, &[], Some((41, 1)), false),
        InventoryRefusal::DragTarget,
    )?;
    let state = owner.inventory_state();
    collect_drag(&mut owner, state, -999, 4, 0)?;
    collect_drag(&mut owner, state, 10, 5, 1)?;
    refuse_drag(
        &mut owner,
        &drag_bytes(state, -999, 6, &[(10, Some((41, 1)))], None, true),
        InventoryRefusal::UnsupportedComponents,
    )
}

#[test]
fn completed_and_unfinished_drag_disconnect_roundtrip_keeps_exact_cursor_and_storage()
-> Result<(), String> {
    use ironleaf_host::session_custody::{LIMITS, SessionCustody};
    for complete in [false, true] {
        let mut owner = fixture(limits())?;
        drain(&mut owner);
        click(&mut owner, 36, 0, 0)?;
        let state = owner.inventory_state();
        collect_drag(&mut owner, state, -999, 0, 0)?;
        for (targets, slot) in [9, 10, 11].into_iter().enumerate() {
            collect_drag(&mut owner, state, slot, 1, targets as u8 + 1)?;
        }
        if complete {
            predicted_apply(
                &mut owner,
                &drag_bytes(
                    state,
                    -999,
                    2,
                    &[(9, Some((41, 2))), (10, Some((41, 2))), (11, Some((41, 2)))],
                    Some((41, 2)),
                    false,
                ),
            )?;
        }
        let expected_slots = owner
            .host()
            .actor()
            .map_err(show)?
            .inventory
            .slots()
            .to_vec();
        let expected_cursor = owner.host().cursor();
        let ironleaf_integration::fractional_survival::FractionalSessionParts {
            editor,
            actor,
            cursor,
            motion,
            resources: _,
        } = owner.into_session_parts().map_err(show)?;
        assert!(motion.is_none());
        // Fictional trusted handback identity is not authentication evidence.
        let custody = SessionCustody::from_parts(editor, actor, cursor, [7; 16]);
        let record = custody.record([4; 16]).map_err(show)?;
        let bytes =
            ironleaf_storage::playable::encode_playable_record(&record, LIMITS).map_err(show)?;
        let decoded =
            ironleaf_storage::playable::decode_playable_record(&bytes, LIMITS).map_err(show)?;
        let restored = SessionCustody::from_record(&decoded, 1).map_err(show)?;
        assert_eq!(restored.actor().inventory.slots(), expected_slots);
        assert_eq!(restored.cursor().cursor(), expected_cursor);
        assert_eq!(restored.item_count(), 8);
    }
    Ok(())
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
