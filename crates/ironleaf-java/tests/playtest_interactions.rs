//! Original finite scalar fixtures for pinned26.3 UseItem layout.
use ironleaf_java::gameplay::{self, GameplayLimits, ServerboundGameplay, UseItem};
fn limits() -> GameplayLimits {
    GameplayLimits {
        maximum_payload_bytes: 64,
    }
}
#[test]
fn use_item_exact_layout_both_hands_and_full_sequence() -> Result<(), String> {
    for hand in 0..=1 {
        let value = ServerboundGameplay::UseItem(UseItem {
            hand,
            sequence: i32::MAX,
            rotation: [15.25, -82.0],
        });
        let payload =
            gameplay::encode_serverbound(&value, limits()).map_err(|e| format!("{e:?}"))?;
        assert_eq!(value.id(), 0x43);
        assert_eq!(payload.as_bytes().len(), 14);
        assert_eq!(
            gameplay::decode_serverbound(0x43, payload.as_bytes(), limits()),
            Ok(value)
        );
        for n in 0..payload.as_bytes().len() {
            assert!(
                gameplay::decode_serverbound(0x43, &payload.as_bytes()[..n], limits()).is_err()
            );
        }
        let mut extra = payload.as_bytes().to_vec();
        extra.push(0);
        assert!(gameplay::decode_serverbound(0x43, &extra, limits()).is_err());
    }
    Ok(())
}
#[test]
fn use_item_invalid_scalar_and_overlong_varint_refuse() {
    for value in [
        UseItem {
            hand: 2,
            sequence: 0,
            rotation: [0.0; 2],
        },
        UseItem {
            hand: 0,
            sequence: -1,
            rotation: [0.0; 2],
        },
        UseItem {
            hand: 0,
            sequence: 0,
            rotation: [f32::INFINITY, 0.0],
        },
        UseItem {
            hand: 0,
            sequence: 0,
            rotation: [0.0, f32::NAN],
        },
    ] {
        assert!(
            gameplay::encode_serverbound(&ServerboundGameplay::UseItem(value), limits()).is_err()
        );
    }
    let mut overlong = vec![0x80, 0, 0];
    overlong.extend_from_slice(&[0; 8]);
    assert!(gameplay::decode_serverbound(0x43, &overlong, limits()).is_err());
}

use ironleaf_java::play_inventory_request::{self as inventory, InventoryRequestError as E};
fn vi(v: i32, out: &mut Vec<u8>) {
    let (b, n) = ironleaf_wire::primitive::encode_varint(v);
    out.extend_from_slice(&b[..n]);
}
fn click() -> Vec<u8> {
    vec![0, 0, 0, 36, 0, 0, 0, 0]
}
fn predicted_stack(out: &mut Vec<u8>) {
    out.push(1);
    vi(123, out);
    vi(64, out); // Opaque claimed ID/count cannot mint items.
    vi(1, out);
    vi(5, out);
    out.extend_from_slice(&0x12345678u32.to_be_bytes());
    vi(1, out);
    vi(6, out);
}
#[test]
fn click_parses_entire_untrusted_prediction_without_importing_claims() -> Result<(), String> {
    let mut bytes = vec![0, 7, 0, 36, 0, 0, 1, 0, 36];
    predicted_stack(&mut bytes);
    predicted_stack(&mut bytes);
    let r = inventory::decode(&bytes).map_err(|e| format!("{e:?}"))?;
    assert_eq!((r.state_id, r.slot, r.mode, r.changed_slots), (7, 36, 0, 1));
    assert_eq!(r.changed_mask, 1u64 << 36);
    let claimed = Some(inventory::PredictedStack {
        item_id: 123,
        count: 64,
        damage_hash: None,
    });
    assert_eq!(r.predicted_slots[36], claimed);
    assert_eq!(r.carried, claimed);
    assert!(r.opaque_components);
    assert!(r.predicted_slots[..36].iter().all(Option::is_none));
    for n in 0..bytes.len() {
        assert!(inventory::decode(&bytes[..n]).is_err(), "prefix {n}");
    }
    bytes.push(0);
    assert_eq!(inventory::decode(&bytes), Err(E::TrailingPayload));
    Ok(())
}
#[test]
fn empty_component_predictions_preserve_exact_changed_set_and_carried() -> Result<(), String> {
    let bytes = [0, 0, 0, 9, 0, 0, 2, 0, 36, 0, 0, 9, 1, 41, 8, 0, 0, 0];
    let request = inventory::decode(&bytes).map_err(|e| format!("{e:?}"))?;
    assert_eq!(request.changed_mask, (1u64 << 36) | (1u64 << 9));
    assert_eq!(request.predicted_slots[36], None);
    assert_eq!(
        request.predicted_slots[9],
        Some(inventory::PredictedStack {
            item_id: 41,
            count: 8,
            damage_hash: None,
        })
    );
    assert_eq!(request.carried, None);
    assert!(!request.opaque_components);
    Ok(())
}
#[test]
fn click_exact_slot_and_component_caps_and_duplicate_refusals() -> Result<(), String> {
    let mut full = vec![0, 0, 0, 36, 0, 0, 46];
    for slot in 0i16..46 {
        full.extend_from_slice(&slot.to_be_bytes());
        full.push(0);
    }
    full.push(0);
    assert_eq!(
        inventory::decode(&full)
            .map_err(|e| format!("{e:?}"))?
            .changed_slots,
        46
    );
    full[6] = 47;
    assert_eq!(inventory::decode(&full), Err(E::ChangedSlots));
    full[6] = 46;
    full[10..12].copy_from_slice(&0i16.to_be_bytes());
    assert_eq!(inventory::decode(&full), Err(E::DuplicateSlot));
    let mut components = click();
    components.pop();
    components.extend_from_slice(&[1, 0, 1]);
    vi(256, &mut components);
    for id in 0..256 {
        vi(id, &mut components);
        components.extend_from_slice(&[0; 4]);
    }
    vi(256, &mut components);
    for id in 256..512 {
        vi(id, &mut components);
    }
    assert!(inventory::decode(&components).is_ok());
    let mut too_many = click();
    too_many.pop();
    too_many.extend_from_slice(&[1, 0, 1]);
    vi(257, &mut too_many);
    assert_eq!(inventory::decode(&too_many), Err(E::Components));
    let mut duplicate = click();
    duplicate.pop();
    duplicate.extend_from_slice(&[1, 0, 1, 2, 7]);
    duplicate.extend_from_slice(&[0; 4]);
    duplicate.push(7);
    duplicate.extend_from_slice(&[0; 4]);
    duplicate.push(0);
    assert_eq!(inventory::decode(&duplicate), Err(E::DuplicateComponent));
    assert_eq!(inventory::decode(&vec![0; 4097]), Err(E::PayloadLimit));
    Ok(())
}
#[test]
fn click_rejects_invalid_scalars_presence_noncanonical_and_foreign_menu() {
    let cases = [
        (0, 1, E::Container),
        (2, 1, E::Slot),
        (4, 255, E::Button),
        (5, 7, E::Mode),
        (7, 2, E::Presence),
    ];
    for (index, value, error) in cases {
        let mut b = click();
        b[index] = value;
        assert_eq!(inventory::decode(&b), Err(error));
    }
    let mut overlong = vec![0x80];
    overlong.extend_from_slice(&click());
    assert_eq!(inventory::decode(&overlong), Err(E::NonCanonical));
    let mut negative_state = vec![0];
    vi(-1, &mut negative_state);
    negative_state.extend_from_slice(&click()[2..]);
    assert_eq!(inventory::decode(&negative_state), Err(E::State));
    for mode in 0..=6 {
        let mut b = click();
        b[5] = mode;
        assert!(inventory::decode(&b).is_ok());
    }
    let mut outside = click();
    outside[2..4].copy_from_slice(&(-999i16).to_be_bytes());
    assert!(inventory::decode(&outside).is_ok());
}
