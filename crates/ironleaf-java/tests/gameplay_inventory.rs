//! Independently authored fictional vectors, not captured item/default datasets.
use ironleaf_java::gameplay_inventory::*;
use ironleaf_wire::{WireError, primitive::encode_varint};
fn limits() -> InventoryLimits {
    InventoryLimits {
        maximum_payload_bytes: 512,
    }
}
fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn empty() -> Vec<u8> {
    let mut bytes = vec![0, 0, 46];
    bytes.extend_from_slice(&[0; 47]);
    bytes
}
fn varint(value: i32) -> Vec<u8> {
    let (bytes, count) = encode_varint(value);
    bytes[..count].to_vec()
}
fn content() -> ContainerContent {
    ContainerContent {
        state_id: 0,
        slots: [None; MENU_SLOTS],
        carried: None,
    }
}

#[test]
fn exact_46_slot_snapshot_preserves_hotbar_and_last_slot_and_empty_patch() -> Result<(), String> {
    let mut value = content();
    value.state_id = 128;
    value.slots[HOTBAR_START] = Some(InventoryStack {
        count: 8,
        item_id: 303,
        damage: None,
    });
    value.slots[44] = Some(InventoryStack {
        count: 1,
        item_id: 404,
        damage: None,
    });
    value.slots[45] = Some(InventoryStack {
        count: 2,
        item_id: 505,
        damage: None,
    });
    let packet = InventoryPayload::Content(value.clone());
    let raw = encode_inventory_payload(&packet, limits()).map_err(show)?;
    let mut literal = vec![0, 0x80, 1, 46];
    literal.extend_from_slice(&[0; 36]);
    literal.extend_from_slice(&[8, 0xaf, 2, 0, 0]);
    literal.extend_from_slice(&[0; 7]);
    literal.extend_from_slice(&[1, 0x94, 3, 0, 0, 2, 0xf9, 3, 0, 0, 0]);
    assert_eq!(raw, literal);
    assert_eq!(
        decode_inventory_payload(0x12, &literal, limits()).map_err(show)?,
        packet
    );
    assert_eq!(packet.id(), 0x12);
    for selected in 0..=8 {
        let packet = InventoryPayload::Selected(selected);
        assert_eq!(packet.id(), 0x6b);
        assert_eq!(
            encode_inventory_payload(&packet, limits()).map_err(show)?,
            [selected]
        );
        assert_eq!(
            decode_inventory_payload(0x6b, &[selected], limits()).map_err(show)?,
            packet
        );
    }
    Ok(())
}

#[test]
fn fixed_array_maximum_ids_counts_and_exact_payload_caps() -> Result<(), String> {
    let packet = InventoryPayload::Content(ContainerContent {
        state_id: i32::MAX,
        slots: [Some(InventoryStack {
            count: 8,
            item_id: i32::MAX,
            damage: None,
        }); MENU_SLOTS],
        carried: None,
    });
    let raw = encode_inventory_payload(&packet, limits()).map_err(show)?;
    assert_eq!(raw.len(), 376);
    let exact = InventoryLimits {
        maximum_payload_bytes: 376,
    };
    assert_eq!(
        decode_inventory_payload(0x12, &raw, exact).map_err(show)?,
        packet
    );
    assert_eq!(encode_inventory_payload(&packet, exact).map_err(show)?, raw);
    let short = InventoryLimits {
        maximum_payload_bytes: 375,
    };
    assert_eq!(
        encode_inventory_payload(&packet, short).err(),
        Some(InventoryCodecError::PayloadLimit)
    );
    assert_eq!(
        decode_inventory_payload(0x12, &raw, short).err(),
        Some(InventoryCodecError::PayloadLimit)
    );
    assert_eq!(
        encode_inventory_payload(
            &InventoryPayload::Selected(0),
            InventoryLimits {
                maximum_payload_bytes: 0
            }
        )
        .err(),
        Some(InventoryCodecError::PayloadLimit)
    );
    for operation in [
        encode_inventory_payload(
            &packet,
            InventoryLimits {
                maximum_payload_bytes: 513,
            },
        )
        .err(),
        decode_inventory_payload(
            0x12,
            &raw,
            InventoryLimits {
                maximum_payload_bytes: 513,
            },
        )
        .err(),
    ] {
        assert_eq!(operation, Some(InventoryCodecError::InvalidLimits));
    }
    Ok(())
}

#[test]
fn malformed_full_consumption_and_noncanonical_varints_are_refused() -> Result<(), String> {
    let raw = empty();
    assert_eq!(raw.len(), 50);
    for end in 0..raw.len() {
        assert_eq!(
            decode_inventory_payload(0x12, &raw[..end], limits()).err(),
            Some(InventoryCodecError::Wire(WireError::Incomplete))
        );
    }
    let mut trailing = raw.clone();
    trailing.push(0);
    assert_eq!(
        decode_inventory_payload(0x12, &trailing, limits()).err(),
        Some(InventoryCodecError::TrailingPayload)
    );
    // Each zero-valued field, list count, and selected index has canonical policy.
    for index in [0, 1, 2, 3, 49] {
        let mut bytes = raw.clone();
        bytes[index] |= 0x80;
        bytes.insert(index + 1, 0);
        assert_eq!(
            decode_inventory_payload(0x12, &bytes, limits()).err(),
            Some(InventoryCodecError::NonCanonical)
        );
    }
    assert_eq!(
        decode_inventory_payload(0x6b, &[0x80, 0], limits()).err(),
        Some(InventoryCodecError::NonCanonical)
    );
    for (bytes, expected) in [
        ([0x80; 5], WireError::VarIntTooLong),
        ([0xff, 0xff, 0xff, 0xff, 0x10], WireError::VarIntOverflow),
    ] {
        assert_eq!(
            decode_inventory_payload(0x6b, &bytes, limits()).err(),
            Some(InventoryCodecError::Wire(expected))
        );
    }
    assert_eq!(
        decode_inventory_payload(0x6b, &[0, 0], limits()).err(),
        Some(InventoryCodecError::TrailingPayload)
    );
    for id in [-1, 0x36, i32::MAX] {
        assert_eq!(
            decode_inventory_payload(id, &[], limits()).err(),
            Some(InventoryCodecError::UnknownPacketId(id))
        );
    }
    Ok(())
}

#[test]
fn unknown_components_and_truncated_cursor_stay_closed() {
    for tail in [
        &[1, 7, 2][..],
        &[1, 7, 0, 1][..],
        &[1, 7, 0x80, 0, 0][..],
        &[1, 7, 0, 0x80, 0][..],
    ] {
        let mut raw = vec![0, 0, 46];
        raw.extend_from_slice(tail);
        let expected = if tail.contains(&0x80) {
            InventoryCodecError::NonCanonical
        } else {
            InventoryCodecError::ComponentPatch
        };
        assert_eq!(
            decode_inventory_payload(0x12, &raw, limits()).err(),
            Some(expected)
        );
    }
    let mut raw = empty();
    raw[49] = 1;
    assert_eq!(
        decode_inventory_payload(0x12, &raw, limits()).err(),
        Some(InventoryCodecError::Wire(WireError::Incomplete))
    );
}

#[test]
fn original_container_state_stack_and_selected_policies_are_explicit() {
    for (field, value, error) in [
        (0, 1, InventoryCodecError::Container),
        (1, -1, InventoryCodecError::State),
        (2, 45, InventoryCodecError::SlotCount),
        (2, 47, InventoryCodecError::SlotCount),
        (3, 65, InventoryCodecError::StackCount),
        (3, -1, InventoryCodecError::StackCount),
    ] {
        let mut raw = empty();
        raw.splice(field..field + 1, varint(value));
        assert_eq!(
            decode_inventory_payload(0x12, &raw, limits()).err(),
            Some(error)
        );
    }
    let mut raw = vec![0, 0, 46, 1];
    raw.extend_from_slice(&varint(-1));
    assert_eq!(
        decode_inventory_payload(0x12, &raw, limits()).err(),
        Some(InventoryCodecError::ItemId)
    );
    for selected in [-1, 9, i32::MAX] {
        assert_eq!(
            decode_inventory_payload(0x6b, &varint(selected), limits()).err(),
            Some(InventoryCodecError::Selected)
        );
    }
    assert_eq!(
        encode_inventory_payload(&InventoryPayload::Selected(9), limits()).err(),
        Some(InventoryCodecError::Selected)
    );
    for stack in [
        InventoryStack {
            count: 0,
            item_id: 7,
            damage: None,
        },
        InventoryStack {
            count: 65,
            item_id: 7,
            damage: None,
        },
        InventoryStack {
            count: 1,
            item_id: -1,
            damage: None,
        },
    ] {
        let mut value = content();
        value.slots[45] = Some(stack);
        assert_eq!(
            encode_inventory_payload(&InventoryPayload::Content(value), limits()).err(),
            Some(if stack.item_id < 0 {
                InventoryCodecError::ItemId
            } else {
                InventoryCodecError::StackCount
            })
        );
    }
    let mut value = content();
    value.state_id = -1;
    assert_eq!(
        encode_inventory_payload(&InventoryPayload::Content(value), limits()).err(),
        Some(InventoryCodecError::State)
    );
}

#[test]
fn single_menu_slot_exact_literals_boundaries_and_full_consumption() -> Result<(), String> {
    let populated = InventoryPayload::Slot(ContainerSlot {
        state_id: 128,
        slot: 45,
        stack: Some(InventoryStack {
            count: 8,
            item_id: 303,
            damage: None,
        }),
    });
    let literal = [0, 0x80, 1, 0, 45, 8, 0xaf, 2, 0, 0];
    assert_eq!(populated.id(), 0x14);
    assert_eq!(
        encode_inventory_payload(&populated, limits()).map_err(show)?,
        literal
    );
    assert_eq!(
        decode_inventory_payload(0x14, &literal, limits()).map_err(show)?,
        populated
    );
    for end in 0..literal.len() {
        assert_eq!(
            decode_inventory_payload(0x14, &literal[..end], limits()).err(),
            Some(InventoryCodecError::Wire(WireError::Incomplete))
        );
    }
    let mut trailing = literal.to_vec();
    trailing.push(0);
    assert_eq!(
        decode_inventory_payload(0x14, &trailing, limits()).err(),
        Some(InventoryCodecError::TrailingPayload)
    );
    for slot in [0, 36, 44, 45] {
        let packet = InventoryPayload::Slot(ContainerSlot {
            state_id: 0,
            slot,
            stack: None,
        });
        let literal = [0, 0, 0, slot as u8, 0];
        assert_eq!(
            encode_inventory_payload(&packet, limits()).map_err(show)?,
            literal
        );
        assert_eq!(
            decode_inventory_payload(0x14, &literal, limits()).map_err(show)?,
            packet
        );
    }
    let max = InventoryPayload::Slot(ContainerSlot {
        state_id: i32::MAX,
        slot: 45,
        stack: Some(InventoryStack {
            count: 8,
            item_id: i32::MAX,
            damage: None,
        }),
    });
    let bytes = encode_inventory_payload(&max, limits()).map_err(show)?;
    assert_eq!(
        bytes,
        [
            0, 0xff, 0xff, 0xff, 0xff, 7, 0, 45, 8, 0xff, 0xff, 0xff, 0xff, 7, 0, 0
        ]
    );
    let exact = InventoryLimits {
        maximum_payload_bytes: 16,
    };
    assert_eq!(encode_inventory_payload(&max, exact).map_err(show)?, bytes);
    assert_eq!(
        decode_inventory_payload(0x14, &bytes, exact).map_err(show)?,
        max
    );
    let short = InventoryLimits {
        maximum_payload_bytes: 15,
    };
    assert_eq!(
        encode_inventory_payload(&max, short).err(),
        Some(InventoryCodecError::PayloadLimit)
    );
    assert_eq!(
        decode_inventory_payload(0x14, &bytes, short).err(),
        Some(InventoryCodecError::PayloadLimit)
    );
    Ok(())
}

#[test]
fn single_menu_slot_refuses_ranges_noncanonical_fields_and_unknown_patches() {
    for slot in [i16::MIN, -1, 46, i16::MAX] {
        let mut bytes = vec![0, 0];
        bytes.extend_from_slice(&slot.to_be_bytes());
        bytes.push(0);
        assert_eq!(
            decode_inventory_payload(0x14, &bytes, limits()).err(),
            Some(InventoryCodecError::Slot)
        );
        let packet = InventoryPayload::Slot(ContainerSlot {
            state_id: 0,
            slot,
            stack: None,
        });
        assert_eq!(
            encode_inventory_payload(&packet, limits()).err(),
            Some(InventoryCodecError::Slot)
        );
    }
    // VarInt offsets are container, state, count, item, additions and removals;
    // signed BE slot bytes are deliberately not treated as VarInts.
    let literal = [0, 0, 0, 36, 1, 7, 0, 0];
    for offset in [0, 1, 4, 5, 6, 7] {
        let mut bytes = literal.to_vec();
        bytes[offset] |= 0x80;
        bytes.insert(offset + 1, 0);
        assert_eq!(
            decode_inventory_payload(0x14, &bytes, limits()).err(),
            Some(InventoryCodecError::NonCanonical)
        );
    }
    for (offset, value, error) in [
        (0, 1, InventoryCodecError::Container),
        (1, -1, InventoryCodecError::State),
        (4, 65, InventoryCodecError::StackCount),
        (4, -1, InventoryCodecError::StackCount),
        (5, -1, InventoryCodecError::ItemId),
    ] {
        let mut bytes = literal.to_vec();
        bytes.splice(offset..offset + 1, varint(value));
        assert_eq!(
            decode_inventory_payload(0x14, &bytes, limits()).err(),
            Some(error)
        );
    }
    for tail in [&[1, 7, 2][..], &[1, 7, 0, 1][..]] {
        let mut bytes = vec![0, 0, 0, 36];
        bytes.extend_from_slice(tail);
        assert_eq!(
            decode_inventory_payload(0x14, &bytes, limits()).err(),
            Some(InventoryCodecError::ComponentPatch)
        );
    }
    for (state_id, stack, error) in [
        (-1, None, InventoryCodecError::State),
        (
            0,
            Some(InventoryStack {
                count: 0,
                item_id: 7,
                damage: None,
            }),
            InventoryCodecError::StackCount,
        ),
        (
            0,
            Some(InventoryStack {
                count: 65,
                item_id: 7,
                damage: None,
            }),
            InventoryCodecError::StackCount,
        ),
        (
            0,
            Some(InventoryStack {
                count: 1,
                item_id: -1,
                damage: None,
            }),
            InventoryCodecError::ItemId,
        ),
    ] {
        let packet = InventoryPayload::Slot(ContainerSlot {
            state_id,
            slot: 36,
            stack,
        });
        assert_eq!(
            encode_inventory_payload(&packet, limits()).err(),
            Some(error)
        );
    }
}
