//! Original synthetic vectors from finite pinned 26.3 field facts and local caps.
//! These are not captured client bytes, runtime validation, registry datasets,
//! item authority, or claims about moving-item physics and pickup animation.
use ironleaf_java::{
    gameplay_inventory::{
        ContainerSlot, InventoryCodecError, InventoryLimits, InventoryPayload, InventoryStack,
        decode_inventory_payload, encode_inventory_payload,
    },
    item_entities::{self, EntityCodecError, ItemEntityPacket},
    play_inventory_request::{self as request, InventoryRequestError, PredictedStack},
};
use ironleaf_wire::primitive::encode_varint;

fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn limits(maximum_payload_bytes: usize) -> InventoryLimits {
    InventoryLimits {
        maximum_payload_bytes,
    }
}
fn append_varint(out: &mut Vec<u8>, value: i32) {
    let (bytes, count) = encode_varint(value);
    out.extend_from_slice(&bytes[..count]);
}
fn worn(damage: u32) -> InventoryPayload {
    InventoryPayload::Slot(ContainerSlot {
        state_id: 128,
        slot: 37,
        stack: Some(InventoryStack {
            count: 1,
            item_id: 777,
            damage: Some(damage),
        }),
    })
}
// One carried prediction, no changed slots. This is an untrusted request only.
fn carried_request(stack: &[u8]) -> Vec<u8> {
    let mut out = vec![0, 2, 0, 36, 0, 0, 0];
    out.extend_from_slice(stack);
    out
}
fn hashed(count: i32, additions: &[(i32, u32)], removals: &[i32]) -> Vec<u8> {
    let mut out = vec![1];
    append_varint(&mut out, 777);
    append_varint(&mut out, count);
    append_varint(&mut out, additions.len() as i32);
    for &(id, hash) in additions {
        append_varint(&mut out, id);
        out.extend_from_slice(&hash.to_be_bytes());
    }
    append_varint(&mut out, removals.len() as i32);
    for &id in removals {
        append_varint(&mut out, id);
    }
    out
}

#[test]
fn stationary_spawn_has_uuid_be_position_zero_lp_rotations_and_data_in_exact_order()
-> Result<(), String> {
    let packet = ItemEntityPacket::Spawn {
        id: 300,
        uuid: [
            0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd,
            0xee, 0xff,
        ],
        position: [1.0, -2.0, 0.5],
    };
    let literal = [
        0xac, 0x02, 0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc,
        0xdd, 0xee, 0xff, 72, 0x3f, 0xf0, 0, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0, 0x3f, 0xe0,
        0, 0, 0, 0, 0, 0,
        0, // LP zero occupies one byte, not three historical velocity shorts.
        0, 0, 0, // X rotation, Y rotation, head rotation.
        0, // Additional spawn data VarInt.
    ];
    assert_eq!(packet.id(), 0x01);
    assert_eq!(
        item_entities::encode(packet, literal.len()).map_err(show)?,
        literal
    );
    assert_eq!(
        item_entities::encode(packet, literal.len() - 1),
        Err(EntityCodecError::Limit)
    );
    Ok(())
}

#[test]
fn item_metadata_explicitly_sets_no_gravity_before_optional_stack_and_terminator()
-> Result<(), String> {
    let packet = ItemEntityPacket::Stack {
        id: 300,
        stack: InventoryStack {
            count: 8,
            item_id: 303,
            damage: None,
        },
    };
    let literal = [0xac, 2, 5, 8, 1, 8, 7, 8, 0xaf, 2, 0, 0, 0xff];
    assert_eq!(packet.id(), 0x65);
    assert_eq!(
        item_entities::encode(packet, literal.len()).map_err(show)?,
        literal
    );
    assert_eq!(
        item_entities::encode(packet, literal.len() - 1),
        Err(EntityCodecError::Limit)
    );
    let worn = ItemEntityPacket::Stack {
        id: 9,
        stack: InventoryStack {
            count: 1,
            item_id: 777,
            damage: Some(130),
        },
    };
    assert_eq!(
        item_entities::encode(worn, 128).map_err(show)?,
        [9, 5, 8, 1, 8, 7, 1, 0x89, 6, 1, 0, 3, 0x82, 1, 0xff]
    );
    Ok(())
}

#[test]
fn bundle_take_and_remove_payloads_are_distinct_from_framing_and_packet_ids() -> Result<(), String>
{
    let bundle = ItemEntityPacket::Bundle;
    assert_eq!(bundle.id(), 0);
    assert_eq!(item_entities::encode(bundle, 0).map_err(show)?, []);
    let take = ItemEntityPacket::Collect {
        id: 300,
        collector: 500,
        amount: 8,
    };
    assert_eq!(take.id(), 0x7f);
    assert_eq!(
        item_entities::encode(take, 5).map_err(show)?,
        [0xac, 2, 0xf4, 3, 8]
    );
    assert_eq!(item_entities::encode(take, 4), Err(EntityCodecError::Limit));
    let remove = ItemEntityPacket::Remove { id: 300 };
    assert_eq!(remove.id(), 0x4e);
    assert_eq!(
        item_entities::encode(remove, 3).map_err(show)?,
        [1, 0xac, 2]
    );
    assert_eq!(
        item_entities::encode(remove, 2),
        Err(EntityCodecError::Limit)
    );
    // This verifies only independent payloads, not transmission or full pickup order.
    Ok(())
}

#[test]
fn stationary_entity_profile_refuses_invalid_identity_position_amount_and_caps()
-> Result<(), String> {
    for id in [i32::MIN, -1, 0] {
        for packet in [
            ItemEntityPacket::Spawn {
                id,
                uuid: [1; 16],
                position: [0.0; 3],
            },
            ItemEntityPacket::Stack {
                id,
                stack: InventoryStack {
                    count: 1,
                    item_id: 7,
                    damage: None,
                },
            },
            ItemEntityPacket::Collect {
                id,
                collector: 2,
                amount: 1,
            },
            ItemEntityPacket::Remove { id },
        ] {
            assert_eq!(
                item_entities::encode(packet, 128),
                Err(EntityCodecError::Identity)
            );
        }
    }
    assert_eq!(
        item_entities::encode(
            ItemEntityPacket::Spawn {
                id: 1,
                uuid: [0; 16],
                position: [0.0; 3],
            },
            128
        ),
        Err(EntityCodecError::Identity)
    );
    for bad in [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        30_000_000.5,
        -30_000_000.5,
    ] {
        for axis in 0..3 {
            let mut position = [0.0; 3];
            position[axis] = bad;
            assert_eq!(
                item_entities::encode(
                    ItemEntityPacket::Spawn {
                        id: 1,
                        uuid: [1; 16],
                        position,
                    },
                    128
                ),
                Err(EntityCodecError::Position)
            );
        }
    }
    for position in [[30_000_000.0, -30_000_000.0, -0.0], [0.0; 3]] {
        assert!(
            item_entities::encode(
                ItemEntityPacket::Spawn {
                    id: i32::MAX,
                    uuid: [1; 16],
                    position,
                },
                128
            )
            .is_ok()
        );
    }
    for collector in [0, -1, 2] {
        assert_eq!(
            item_entities::encode(
                ItemEntityPacket::Collect {
                    id: 2,
                    collector,
                    amount: 1,
                },
                128
            ),
            Err(EntityCodecError::Identity)
        );
    }
    for amount in [0, 65, u8::MAX] {
        assert_eq!(
            item_entities::encode(
                ItemEntityPacket::Collect {
                    id: 1,
                    collector: 2,
                    amount,
                },
                128
            ),
            Err(EntityCodecError::Amount)
        );
    }
    for (stack, error) in [
        (
            InventoryStack {
                count: 0,
                item_id: 7,
                damage: None,
            },
            InventoryCodecError::StackCount,
        ),
        (
            InventoryStack {
                count: 65,
                item_id: 7,
                damage: None,
            },
            InventoryCodecError::StackCount,
        ),
        (
            InventoryStack {
                count: 1,
                item_id: -1,
                damage: None,
            },
            InventoryCodecError::ItemId,
        ),
    ] {
        assert_eq!(
            item_entities::encode(ItemEntityPacket::Stack { id: 1, stack }, 128),
            Err(EntityCodecError::Stack(error))
        );
    }
    assert_eq!(
        item_entities::encode(ItemEntityPacket::Bundle, 129),
        Err(EntityCodecError::Limit)
    );
    assert_eq!(
        item_entities::encode(ItemEntityPacket::Remove { id: i32::MAX }, 6).map_err(show)?,
        [1, 0xff, 0xff, 0xff, 0xff, 7]
    );
    Ok(())
}

#[test]
fn damaged_slot_uses_raw_add_and_remove_counts_then_varint_damage() -> Result<(), String> {
    let literal = [0, 0x80, 1, 0, 37, 1, 0x89, 6, 1, 0, 3, 0x82, 1];
    assert_eq!(
        encode_inventory_payload(&worn(130), limits(literal.len())).map_err(show)?,
        literal
    );
    assert_eq!(
        decode_inventory_payload(0x14, &literal, limits(512)).map_err(show)?,
        worn(130)
    );
    assert_eq!(
        encode_inventory_payload(&worn(130), limits(literal.len() - 1)),
        Err(InventoryCodecError::PayloadLimit)
    );
    assert_eq!(
        decode_inventory_payload(0x14, &literal, limits(literal.len() - 1)),
        Err(InventoryCodecError::PayloadLimit)
    );
    for end in 0..literal.len() {
        assert!(
            decode_inventory_payload(0x14, &literal[..end], limits(512)).is_err(),
            "prefix {end}"
        );
    }
    let mut trailing = literal.to_vec();
    trailing.push(0);
    assert_eq!(
        decode_inventory_payload(0x14, &trailing, limits(512)),
        Err(InventoryCodecError::TrailingPayload)
    );
    Ok(())
}

#[test]
fn raw_damage_boundaries_round_trip_without_inventing_defaults() -> Result<(), String> {
    for (damage, tail) in [
        (0, vec![0]),
        (1, vec![1]),
        (127, vec![127]),
        (128, vec![0x80, 1]),
        (130, vec![0x82, 1]),
        (i32::MAX as u32, vec![0xff, 0xff, 0xff, 0xff, 7]),
    ] {
        let mut literal = vec![0, 0x80, 1, 0, 37, 1, 0x89, 6, 1, 0, 3];
        literal.extend_from_slice(&tail);
        assert_eq!(
            encode_inventory_payload(&worn(damage), limits(512)).map_err(show)?,
            literal
        );
        assert_eq!(
            decode_inventory_payload(0x14, &literal, limits(512)).map_err(show)?,
            worn(damage)
        );
    }
    let default = InventoryPayload::Slot(ContainerSlot {
        state_id: 128,
        slot: 37,
        stack: Some(InventoryStack {
            count: 1,
            item_id: 777,
            damage: None,
        }),
    });
    assert_eq!(
        encode_inventory_payload(&default, limits(512)).map_err(show)?,
        [0, 0x80, 1, 0, 37, 1, 0x89, 6, 0, 0]
    );
    assert_ne!(default, worn(0));
    Ok(())
}

#[test]
fn raw_damage_rejects_unknown_removal_duplicate_negative_and_noncanonical_forms() {
    let header = [0, 0, 0, 36];
    for tail in [
        vec![1, 7, 1, 0, 4, 1], // Unknown raw added component cannot be skipped as a hash.
        vec![1, 7, 0, 1, 3],    // Removed damage is outside this raw profile.
        vec![1, 7, 2, 0, 3, 1, 3, 2],
        vec![2, 7, 1, 0, 3, 1], // Worn stack must be singular.
        vec![1, 7, 1, 0, 3, 0xff, 0xff, 0xff, 0xff, 0x0f],
    ] {
        let mut raw = header.to_vec();
        raw.extend_from_slice(&tail);
        assert_eq!(
            decode_inventory_payload(0x14, &raw, limits(512)),
            Err(InventoryCodecError::ComponentPatch)
        );
    }
    let literal = [0, 0, 0, 36, 1, 7, 1, 0, 3, 1];
    for offset in [4, 5, 6, 7, 8, 9] {
        let mut raw = literal.to_vec();
        raw[offset] |= 0x80;
        raw.insert(offset + 1, 0);
        assert_eq!(
            decode_inventory_payload(0x14, &raw, limits(512)),
            Err(InventoryCodecError::NonCanonical)
        );
    }
    for stack in [
        InventoryStack {
            count: 2,
            item_id: 777,
            damage: Some(1),
        },
        InventoryStack {
            count: 1,
            item_id: 777,
            damage: Some(i32::MAX as u32 + 1),
        },
    ] {
        let packet = InventoryPayload::Slot(ContainerSlot {
            state_id: 0,
            slot: 36,
            stack: Some(stack),
        });
        assert_eq!(
            encode_inventory_payload(&packet, limits(512)),
            Err(InventoryCodecError::ComponentPatch)
        );
        assert_eq!(
            item_entities::encode(ItemEntityPacket::Stack { id: 1, stack }, 128),
            Err(EntityCodecError::Stack(InventoryCodecError::ComponentPatch))
        );
    }
}

#[test]
fn typed_damage_hash_has_independently_pinned_scalar_vectors() {
    for (damage, hash) in [
        (0, 0x8015_7da4),
        (1, 0x5d50_d71c),
        (2, 0x3f72_5e25),
        (130, 0x6dd2_971a),
    ] {
        assert_eq!(request::damage_hash(damage), hash);
    }
}

#[test]
fn hashed_request_has_map_entries_before_removed_count_and_big_endian_hash() -> Result<(), String> {
    let literal = [
        0, 2, 0, 36, 0, 0, 0, 1, 0x89, 6, 1, 1, 3, 0x5d, 0x50, 0xd7, 0x1c, 0,
    ];
    let parsed = request::decode(&literal).map_err(show)?;
    assert_eq!(request::PACKET_ID, 0x12);
    assert_eq!(parsed.state_id, 2);
    assert_eq!(parsed.slot, 36);
    assert_eq!(parsed.changed_slots, 0);
    assert_eq!(parsed.changed_mask, 0);
    assert_eq!(
        parsed.carried,
        Some(PredictedStack {
            item_id: 777,
            count: 1,
            damage_hash: Some(0x5d50_d71c)
        })
    );
    assert!(!parsed.opaque_components);
    assert_eq!(
        literal.to_vec(),
        carried_request(&hashed(1, &[(3, 0x5d50_d71c)], &[]))
    );
    // Raw stack prefixes and hashed stack presence/map encodings are distinct.
    assert!(request::decode(&carried_request(&[1, 0x89, 6, 1, 0, 3, 1])).is_err());
    for end in 0..literal.len() {
        assert!(request::decode(&literal[..end]).is_err(), "prefix {end}");
    }
    let mut trailing = literal.to_vec();
    trailing.push(0);
    assert_eq!(
        request::decode(&trailing),
        Err(InventoryRequestError::TrailingPayload)
    );
    Ok(())
}

#[test]
fn hashed_changed_slot_and_empty_carried_remain_separate_predictions() -> Result<(), String> {
    let mut raw = vec![0, 2, 0, 36, 0, 0, 1, 0, 45];
    raw.extend_from_slice(&hashed(1, &[(3, 0x6dd2_971a)], &[]));
    raw.push(0);
    let parsed = request::decode(&raw).map_err(show)?;
    assert_eq!(parsed.changed_slots, 1);
    assert_eq!(parsed.changed_mask, 1u64 << 45);
    assert_eq!(
        parsed.predicted_slots[45],
        Some(PredictedStack {
            item_id: 777,
            count: 1,
            damage_hash: Some(0x6dd2_971a)
        })
    );
    assert!(parsed.predicted_slots[..45].iter().all(Option::is_none));
    assert_eq!(parsed.carried, None);
    assert!(!parsed.opaque_components);
    Ok(())
}

#[test]
fn unknown_hashes_removals_and_non_single_damage_remain_opaque_not_item_authority()
-> Result<(), String> {
    for (count, additions, removals) in [
        (1, vec![(4, 0x0102_0304)], vec![]),
        (1, vec![], vec![3]),
        (1, vec![(3, 0x5d50_d71c), (4, 0x0102_0304)], vec![]),
        (2, vec![(3, 0x5d50_d71c)], vec![]),
    ] {
        let parsed = request::decode(&carried_request(&hashed(count, &additions, &removals)))
            .map_err(show)?;
        assert!(parsed.opaque_components);
        assert_eq!(
            parsed.carried,
            Some(PredictedStack {
                item_id: 777,
                count: count as u32,
                damage_hash: None
            })
        );
    }
    // A typed hash remains an untrusted claim even if its bytes are unexpected.
    let parsed =
        request::decode(&carried_request(&hashed(1, &[(3, 0xdead_beef)], &[]))).map_err(show)?;
    assert!(!parsed.opaque_components);
    assert_eq!(
        parsed.carried.and_then(|v| v.damage_hash),
        Some(0xdead_beef)
    );
    Ok(())
}

#[test]
fn duplicate_or_conflicting_component_ids_and_invalid_ids_are_refused() {
    for (additions, removals) in [
        (vec![(3, 1), (3, 2)], vec![]),
        (vec![], vec![4, 4]),
        (vec![(3, 1)], vec![3]),
    ] {
        assert_eq!(
            request::decode(&carried_request(&hashed(1, &additions, &removals))),
            Err(InventoryRequestError::DuplicateComponent)
        );
    }
    for (additions, removals) in [(vec![(-1, 1)], vec![]), (vec![], vec![-1])] {
        assert_eq!(
            request::decode(&carried_request(&hashed(1, &additions, &removals))),
            Err(InventoryRequestError::Components)
        );
    }
}

#[test]
fn request_component_limits_and_payload_limit_have_finite_boundaries() -> Result<(), String> {
    let additions: Vec<_> = (0..256).map(|id| (id, id as u32)).collect();
    let parsed = request::decode(&carried_request(&hashed(1, &additions, &[]))).map_err(show)?;
    assert!(parsed.opaque_components);
    let removals: Vec<_> = (0..256).collect();
    assert!(
        request::decode(&carried_request(&hashed(1, &[], &removals)))
            .map_err(show)?
            .opaque_components
    );
    for count in [-1, 257] {
        let mut stack = vec![1, 7, 1];
        append_varint(&mut stack, count);
        assert_eq!(
            request::decode(&carried_request(&stack)),
            Err(InventoryRequestError::Components)
        );
        let mut stack = vec![1, 7, 1, 0];
        append_varint(&mut stack, count);
        assert_eq!(
            request::decode(&carried_request(&stack)),
            Err(InventoryRequestError::Components)
        );
    }
    let raw = vec![0; request::MAXIMUM_PAYLOAD_BYTES + 1];
    assert_eq!(
        request::decode(&raw),
        Err(InventoryRequestError::PayloadLimit)
    );
    Ok(())
}

#[test]
fn request_scalar_presence_counts_and_canonical_fields_refuse_malformed_claims() {
    for (stack, expected) in [
        (vec![2], InventoryRequestError::Presence),
        (hashed(0, &[], &[]), InventoryRequestError::Count),
        (hashed(-1, &[], &[]), InventoryRequestError::Count),
        (
            vec![1, 0xff, 0xff, 0xff, 0xff, 0x0f],
            InventoryRequestError::Item,
        ),
    ] {
        assert_eq!(request::decode(&carried_request(&stack)), Err(expected));
    }
    let literal = carried_request(&[1, 7, 1, 1, 3, 0x5d, 0x50, 0xd7, 0x1c, 0]);
    // Presence byte and fixed-width hash are deliberately not VarInts.
    for offset in [0, 1, 5, 6, 8, 9, 10, 11, 16] {
        let mut raw = literal.clone();
        raw[offset] |= 0x80;
        raw.insert(offset + 1, 0);
        assert_eq!(
            request::decode(&raw),
            Err(InventoryRequestError::NonCanonical),
            "offset {offset}"
        );
    }
}
