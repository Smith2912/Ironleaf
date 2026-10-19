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
        GameplayReport::InventoryRefused { state_id: 1 }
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
