//! Original literal payload vectors. Synthetic item IDs confer no native menu,
//! registry, active-container, transport or transaction authority.
use ironleaf_java::gameplay_inventory::{
    ContainerContent, ContainerContentEnvelope, InventoryCodecError as E, InventoryLimits,
    InventoryPayload, InventoryStack, decode_container_content, decode_inventory_payload,
    encode_container_content, encode_inventory_payload,
};
fn limits() -> InventoryLimits {
    InventoryLimits {
        maximum_payload_bytes: 512,
    }
}
fn empty(container_id: i32, state_id: i32) -> ContainerContentEnvelope {
    ContainerContentEnvelope {
        container_id,
        content: ContainerContent {
            state_id,
            slots: [None; 46],
            carried: None,
        },
    }
}
fn fixture(container_id: i32) -> ContainerContentEnvelope {
    let mut value = empty(container_id, 300);
    value.content.slots[0] = Some(InventoryStack {
        count: 1,
        item_id: 501,
        damage: None,
    });
    value.content.slots[45] = Some(InventoryStack {
        count: 1,
        item_id: 507,
        damage: Some(7),
    });
    value.content.carried = Some(InventoryStack {
        count: 3,
        item_id: 505,
        damage: None,
    });
    value
}
fn literal_body(prefix: &[u8]) -> Vec<u8> {
    let mut expected = prefix.to_vec();
    expected.extend_from_slice(&[0; 47]);
    expected
}
fn literal_fixture() -> Vec<u8> {
    let mut expected = vec![0x80, 0x01, 0xac, 0x02, 0x2e, 1, 0xf5, 3, 0, 0];
    expected.extend_from_slice(&[0; 44]);
    expected.extend_from_slice(&[1, 0xfb, 3, 1, 0, 3, 7, 3, 0xf9, 3, 0, 0]);
    expected
}
#[test]
fn literal_container_varint_boundaries_preserve_identity_and_exact_field_order() -> Result<(), E> {
    let cases: &[(i32, &[u8])] = &[
        (0, &[0]),
        (1, &[1]),
        (127, &[0x7f]),
        (128, &[0x80, 1]),
        (255, &[0xff, 1]),
        (256, &[0x80, 2]),
        (16383, &[0xff, 0x7f]),
        (16384, &[0x80, 0x80, 1]),
        (i32::MAX, &[0xff, 0xff, 0xff, 0xff, 7]),
    ];
    for &(id, encoded_id) in cases {
        let mut header = encoded_id.to_vec();
        header.extend_from_slice(&[0, 46]);
        let expected = literal_body(&header);
        let value = empty(id, 0);
        assert_eq!(encode_container_content(&value, limits())?, expected);
        assert_eq!(decode_container_content(&expected, limits())?, value);
    }
    let cases: &[(i32, &[u8])] = &[
        (0, &[0]),
        (127, &[0x7f]),
        (128, &[0x80, 1]),
        (i32::MAX, &[0xff, 0xff, 0xff, 0xff, 7]),
    ];
    for &(state, state_bytes) in cases {
        let mut header = vec![5];
        header.extend_from_slice(state_bytes);
        header.push(46);
        let expected = literal_body(&header);
        assert_eq!(
            encode_container_content(&empty(5, state), limits())?,
            expected
        );
        assert_eq!(
            decode_container_content(&expected, limits())?,
            empty(5, state)
        );
    }
    Ok(())
}
#[test]
fn literal_nonzero_content_keeps_last_slot_and_cursor_separate() -> Result<(), E> {
    let expected = literal_fixture();
    let value = fixture(128);
    assert_eq!(expected.len(), 66);
    assert_eq!(encode_container_content(&value, limits())?, expected);
    let decoded = decode_container_content(&expected, limits())?;
    assert_eq!(decoded, value);
    assert_eq!(decoded.container_id, 128);
    assert_eq!(decoded.content.state_id, 300);
    assert_eq!(
        decoded.content.slots[0].map(|s| (s.item_id, s.count)),
        Some((501, 1))
    );
    assert!(decoded.content.slots[1..45].iter().all(Option::is_none));
    assert_eq!(
        decoded.content.slots[45].map(|s| (s.item_id, s.count, s.damage)),
        Some((507, 1, Some(7)))
    );
    assert_eq!(
        decoded.content.carried.map(|s| (s.item_id, s.count)),
        Some((505, 3))
    );
    assert_eq!(
        decode_inventory_payload(0x12, &expected, limits()),
        Err(E::Container)
    );
    Ok(())
}
#[test]
fn legacy_zero_bytes_and_legacy_nonzero_refusal_are_unchanged() -> Result<(), E> {
    for value in [empty(0, 0), empty(0, i32::MAX), fixture(0)] {
        let legacy = InventoryPayload::Content(value.content.clone());
        let old = encode_inventory_payload(&legacy, limits())?;
        assert_eq!(encode_container_content(&value, limits())?, old);
        assert_eq!(decode_container_content(&old, limits())?, value);
        assert_eq!(decode_inventory_payload(0x12, &old, limits())?, legacy);
    }
    let literal_zero = literal_body(&[0, 0, 46]);
    assert_eq!(literal_zero.len(), 50);
    assert_eq!(
        encode_inventory_payload(&InventoryPayload::Content(empty(0, 0).content), limits())?,
        literal_zero
    );
    assert_eq!(
        encode_container_content(&empty(0, 0), limits())?,
        literal_zero
    );
    let mut nonzero = literal_zero;
    nonzero[0] = 1;
    assert_eq!(
        decode_inventory_payload(0x12, &nonzero, limits()),
        Err(E::Container)
    );
    assert_eq!(decode_container_content(&nonzero, limits())?, empty(1, 0));
    Ok(())
}
#[test]
fn every_truncation_trailing_data_and_noncanonical_header_are_refused() {
    let bytes = literal_fixture();
    for end in 0..bytes.len() {
        assert!(
            decode_container_content(&bytes[..end], limits()).is_err(),
            "prefix {end}"
        );
    }
    let mut trailing = bytes;
    trailing.push(0);
    assert_eq!(
        decode_container_content(&trailing, limits()),
        Err(E::TrailingPayload)
    );
    assert_eq!(
        decode_container_content(&literal_body(&[0x80, 0, 0, 46]), limits()),
        Err(E::NonCanonical)
    );
    assert_eq!(
        decode_container_content(&literal_body(&[0, 0x80, 0, 46]), limits()),
        Err(E::NonCanonical)
    );
    assert_eq!(
        decode_container_content(&literal_body(&[0, 0, 0xae, 0]), limits()),
        Err(E::NonCanonical)
    );
    for count in [0, 45, 47, 127] {
        assert_eq!(
            decode_container_content(&literal_body(&[1, 0, count]), limits()),
            Err(E::SlotCount)
        );
    }
    let negative = [0xff, 0xff, 0xff, 0xff, 0x0f];
    let mut header = negative.to_vec();
    header.extend_from_slice(&[0, 46]);
    assert_eq!(
        decode_container_content(&literal_body(&header), limits()),
        Err(E::Container)
    );
    let mut header = vec![1];
    header.extend_from_slice(&negative);
    header.push(46);
    assert_eq!(
        decode_container_content(&literal_body(&header), limits()),
        Err(E::State)
    );
    assert!(
        decode_container_content(
            &literal_body(&[0x80, 0x80, 0x80, 0x80, 0x80, 0, 0, 46]),
            limits()
        )
        .is_err()
    );
}
#[test]
fn complete_size_and_scalar_preflight_enforce_existing_finite_policy() -> Result<(), E> {
    let value = fixture(128);
    let before = value.clone();
    assert_eq!(
        encode_container_content(
            &value,
            InventoryLimits {
                maximum_payload_bytes: 65
            }
        ),
        Err(E::PayloadLimit)
    );
    assert_eq!(
        encode_container_content(
            &value,
            InventoryLimits {
                maximum_payload_bytes: 66
            }
        )?,
        literal_fixture()
    );
    assert_eq!(
        decode_container_content(
            &literal_fixture(),
            InventoryLimits {
                maximum_payload_bytes: 65
            }
        ),
        Err(E::PayloadLimit)
    );
    assert_eq!(
        decode_container_content(
            &literal_fixture(),
            InventoryLimits {
                maximum_payload_bytes: 66
            }
        )?,
        value
    );
    assert_eq!(
        encode_container_content(
            &value,
            InventoryLimits {
                maximum_payload_bytes: 513
            }
        ),
        Err(E::InvalidLimits)
    );
    assert_eq!(
        decode_container_content(
            &literal_fixture(),
            InventoryLimits {
                maximum_payload_bytes: 513
            }
        ),
        Err(E::InvalidLimits)
    );
    assert_eq!(
        decode_container_content(&[0; 513], limits()),
        Err(E::PayloadLimit)
    );
    assert_eq!(
        encode_container_content(
            &value,
            InventoryLimits {
                maximum_payload_bytes: 0
            }
        ),
        Err(E::PayloadLimit)
    );
    assert_eq!(value, before);
    for id in [-1, -2, i32::MIN] {
        assert_eq!(
            encode_container_content(&empty(id, 0), limits()),
            Err(E::Container)
        );
    }
    assert_eq!(
        encode_container_content(&empty(1, -1), limits()),
        Err(E::State)
    );
    let invalid = [
        (
            InventoryStack {
                count: 0,
                item_id: 501,
                damage: None,
            },
            E::StackCount,
        ),
        (
            InventoryStack {
                count: 65,
                item_id: 501,
                damage: None,
            },
            E::StackCount,
        ),
        (
            InventoryStack {
                count: 1,
                item_id: -1,
                damage: None,
            },
            E::ItemId,
        ),
        (
            InventoryStack {
                count: 2,
                item_id: 501,
                damage: Some(1),
            },
            E::ComponentPatch,
        ),
        (
            InventoryStack {
                count: 1,
                item_id: 501,
                damage: Some(u32::MAX),
            },
            E::ComponentPatch,
        ),
    ];
    for (stack, error) in invalid {
        let mut value = empty(1, 0);
        value.content.slots[45] = Some(stack);
        let before = value.clone();
        assert_eq!(encode_container_content(&value, limits()), Err(error));
        assert_eq!(value, before);
        value.content.slots[45] = None;
        value.content.carried = Some(stack);
        assert_eq!(encode_container_content(&value, limits()), Err(error));
    }
    let dense = ContainerContentEnvelope {
        container_id: i32::MAX,
        content: ContainerContent {
            state_id: i32::MAX,
            slots: [Some(InventoryStack {
                count: 1,
                item_id: i32::MAX,
                damage: Some(i32::MAX as u32),
            }); 46],
            carried: Some(InventoryStack {
                count: 1,
                item_id: i32::MAX,
                damage: Some(i32::MAX as u32),
            }),
        },
    };
    assert_eq!(
        encode_container_content(&dense, limits()),
        Err(E::PayloadLimit)
    );
    Ok(())
}
