//! Original finite boundary vectors, not captured client or registry data.
use ironleaf_java::{
    gameplay_inventory::{
        ContainerContent, ContainerSlot, InventoryCodecError, InventoryLimits, InventoryPayload,
        InventoryStack, MENU_SLOTS, decode_inventory_payload, encode_inventory_payload,
    },
    item_entities::{self, EntityCodecError, ItemEntityPacket},
};

fn limits() -> InventoryLimits {
    InventoryLimits {
        maximum_payload_bytes: 512,
    }
}
fn show(e: impl core::fmt::Debug) -> String {
    format!("{e:?}")
}

#[test]
fn material_count_crosses_eight_through_sixty_four_with_exact_slot_and_entity_bytes()
-> Result<(), String> {
    for count in [9, 63, 64] {
        let stack = InventoryStack {
            count,
            item_id: 62,
            damage: None,
        };
        let packet = InventoryPayload::Slot(ContainerSlot {
            state_id: 0,
            slot: 36,
            stack: Some(stack),
        });
        let literal = [0, 0, 0, 36, count, 62, 0, 0];
        assert_eq!(
            encode_inventory_payload(&packet, limits()).map_err(show)?,
            literal
        );
        assert_eq!(
            decode_inventory_payload(0x14, &literal, limits()).map_err(show)?,
            packet
        );
        for end in 0..literal.len() {
            assert!(decode_inventory_payload(0x14, &literal[..end], limits()).is_err());
        }
        assert_eq!(
            item_entities::encode(
                ItemEntityPacket::Collect {
                    id: 17,
                    collector: 1,
                    amount: count,
                },
                3
            )
            .map_err(show)?,
            [17, 1, count]
        );
        assert_eq!(
            item_entities::encode(ItemEntityPacket::Stack { id: 17, stack }, 11).map_err(show)?,
            [17, 5, 8, 1, 8, 7, count, 62, 0, 0, 0xff]
        );
    }
    Ok(())
}

#[test]
fn maximum_plain_content_stays_bounded_and_overflow_or_worn_multistacks_are_refused()
-> Result<(), String> {
    let plain = InventoryStack {
        count: 64,
        item_id: i32::MAX,
        damage: None,
    };
    let packet = InventoryPayload::Content(ContainerContent {
        state_id: i32::MAX,
        slots: [Some(plain); MENU_SLOTS],
        carried: Some(plain),
    });
    let raw = encode_inventory_payload(&packet, limits()).map_err(show)?;
    assert_eq!(raw.len(), 383);
    assert_eq!(
        decode_inventory_payload(0x12, &raw, limits()).map_err(show)?,
        packet
    );
    for (count, damage, error) in [
        (65, None, InventoryCodecError::StackCount),
        (64, Some(1), InventoryCodecError::ComponentPatch),
    ] {
        let stack = InventoryStack {
            count,
            item_id: 62,
            damage,
        };
        assert_eq!(
            encode_inventory_payload(
                &InventoryPayload::Slot(ContainerSlot {
                    state_id: 0,
                    slot: 36,
                    stack: Some(stack),
                }),
                limits()
            ),
            Err(error)
        );
        assert_eq!(
            item_entities::encode(ItemEntityPacket::Stack { id: 17, stack }, 128),
            Err(EntityCodecError::Stack(error))
        );
    }
    assert_eq!(
        decode_inventory_payload(0x14, &[0, 0, 0, 36, 65, 62, 0, 0], limits()),
        Err(InventoryCodecError::StackCount)
    );
    assert_eq!(
        item_entities::encode(
            ItemEntityPacket::Collect {
                id: 17,
                collector: 1,
                amount: 65,
            },
            128
        ),
        Err(EntityCodecError::Amount)
    );
    Ok(())
}
