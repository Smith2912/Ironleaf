use ironleaf_java::play_controls::{
    ATTACK_ID, AdvisoryControl as C, CHAT_ACK_ID, CHAT_COMMAND_ID, CHAT_COMMAND_SIGNED_ID, CHAT_ID,
    ControlError as E, PICK_ITEM_FROM_BLOCK_ID, PICK_ITEM_FROM_ENTITY_ID, PLACE_RECIPE_ID,
    RECIPE_BOOK_SEEN_RECIPE_ID, decode, discard_notification,
};
use ironleaf_wire::WireError;

#[test]
fn canonical_controls_validate_without_granting_state() {
    assert_eq!(decode(42, &[1, 1, 0], 1), Ok(C::Sprint { active: true }));
    assert_eq!(decode(42, &[1, 2, 0], 1), Ok(C::Sprint { active: false }));
    assert_eq!(decode(42, &[1, 3, 50], 1), Ok(C::OtherPlayerCommand));
    for action in [0, 4, 5, 6] {
        assert_eq!(decode(42, &[1, action, 0], 1), Ok(C::OtherPlayerCommand));
    }
    assert_eq!(
        decode(42, &[0xac, 2, 1, 0], 300),
        Ok(C::Sprint { active: true })
    );
    assert_eq!(decode(19, &[0], 1), Ok(C::CloseDefaultInventory));
    assert_eq!(decode(40, &[0], 1), Ok(C::GroundAbilities));
    assert_eq!(decode(46, &[], 1), Ok(C::Punch));
    for book in 0..4 {
        for open in 0..2 {
            for filtering in 0..2 {
                assert_eq!(
                    decode(47, &[book, open, filtering], 1),
                    Ok(C::RecipeBookSettings {
                        book,
                        open: open == 1,
                        filtering: filtering == 1
                    })
                );
            }
        }
    }
}
#[test]
fn incomplete_and_trailing_controls_are_malformed() {
    for (id, body) in [
        (42, vec![1, 1, 0]),
        (19, vec![0]),
        (40, vec![0]),
        (47, vec![0, 1, 0]),
    ] {
        for n in 0..body.len() {
            assert!(decode(id, &body[..n], 1).is_err(), "id={id} n={n}");
        }
        let mut extra = body;
        extra.push(0);
        assert_eq!(decode(id, &extra, 1), Err(E::TrailingPayload));
    }
    assert_eq!(decode(46, &[0], 1), Err(E::TrailingPayload));
}
#[test]
fn malformed_and_scoped_out_requests_remain_distinct() {
    assert_eq!(decode(42, &[1, 3, 101], 1), Err(E::InvalidCommandData));
    for action in [0, 4, 5, 6] {
        assert_eq!(decode(42, &[1, action, 1], 1), Err(E::InvalidCommandData));
    }
    for action in 7..=127 {
        assert_eq!(decode(42, &[1, action, 0], 1), Err(E::InvalidEnum));
    }
    assert_eq!(decode(42, &[2, 1, 0], 1), Err(E::InvalidEntity));
    assert_eq!(decode(42, &[1, 1, 0], -1), Err(E::InvalidEntity));
    assert_eq!(decode(42, &[1, 1, 1], 1), Err(E::InvalidCommandData));
    assert_eq!(decode(42, &[1, 0x81, 0, 0], 1), Err(E::NonCanonicalVarInt));
    assert_eq!(decode(42, &[0x81, 0, 1, 0], 1), Err(E::NonCanonicalVarInt));
    assert_eq!(decode(42, &[1, 1, 0x80, 0], 1), Err(E::NonCanonicalVarInt));
    assert_eq!(decode(19, &[0x80, 0], 1), Err(E::NonCanonicalVarInt));
    assert_eq!(decode(19, &[1], 1), Err(E::OutsideScope));
    assert_eq!(decode(40, &[2], 1), Err(E::OutsideScope));
    for flags in 1..=255 {
        if flags != 2 {
            assert_eq!(decode(40, &[flags], 1), Err(E::InvalidFlags));
        }
    }
    for book in [4, 127] {
        assert_eq!(decode(47, &[book, 0, 0], 1), Err(E::InvalidEnum));
    }
    assert_eq!(decode(47, &[0, 2, 0], 1), Err(E::InvalidBoolean));
    assert_eq!(decode(47, &[0, 0, 2], 1), Err(E::InvalidBoolean));
    for id in [-1, 0, 18, 48, 69, i32::MAX] {
        assert_eq!(decode(id, &[], 1), Err(E::UnknownPacketId(id)));
    }
}

#[test]
fn harmless_play_notifications_validate_wire_layout_and_reject_malformed() {
    let mut chat_signed_cmd = vec![2, b'h', b'i'];
    chat_signed_cmd.extend_from_slice(&0_i64.to_be_bytes());
    chat_signed_cmd.extend_from_slice(&0_i64.to_be_bytes());
    chat_signed_cmd.push(1);
    chat_signed_cmd.extend_from_slice(&[1, b'a']);
    chat_signed_cmd.extend_from_slice(&[0xaa; 256]);
    chat_signed_cmd.extend_from_slice(&[0, 0, 0, 0, 1]);

    let mut chat_msg = vec![2, b'h', b'i'];
    chat_msg.extend_from_slice(&0_i64.to_be_bytes());
    chat_msg.extend_from_slice(&0_i64.to_be_bytes());
    chat_msg.push(1);
    chat_msg.extend_from_slice(&[0xbb; 256]);
    chat_msg.extend_from_slice(&[0, 0, 0, 0, 1]);

    let mut pick_block = vec![0; 8];
    pick_block.push(1);

    let cases: [(i32, Vec<u8>); 9] = [
        (ATTACK_ID, vec![5]),
        (CHAT_ACK_ID, vec![0]),
        (CHAT_COMMAND_ID, vec![4, b'h', b'e', b'l', b'p']),
        (CHAT_COMMAND_SIGNED_ID, chat_signed_cmd),
        (CHAT_ID, chat_msg),
        (PICK_ITEM_FROM_BLOCK_ID, pick_block),
        (PICK_ITEM_FROM_ENTITY_ID, vec![7, 0]),
        (PLACE_RECIPE_ID, vec![0, 12, 1]),
        (RECIPE_BOOK_SEEN_RECIPE_ID, vec![12]),
    ];

    for (id, body) in cases {
        assert_eq!(discard_notification(id, &body), Ok(()), "id={id}");
        for n in 0..body.len() {
            assert!(
                discard_notification(id, &body[..n]).is_err(),
                "id={id} n={n}"
            );
        }
        let mut extra = body;
        extra.push(0);
        assert_eq!(
            discard_notification(id, &extra),
            Err(E::TrailingPayload),
            "id={id}"
        );
    }

    assert_eq!(
        discard_notification(CHAT_COMMAND_ID, &[0; 4096]),
        Err(E::Wire(WireError::LimitExceeded))
    );
    assert_eq!(
        discard_notification(PICK_ITEM_FROM_BLOCK_ID, &[0, 0, 0, 0, 0, 0, 0, 0, 2]),
        Err(E::InvalidBoolean)
    );
    assert_eq!(
        discard_notification(PICK_ITEM_FROM_ENTITY_ID, &[7, 2]),
        Err(E::InvalidBoolean)
    );
    assert_eq!(
        discard_notification(PLACE_RECIPE_ID, &[0, 12, 2]),
        Err(E::InvalidBoolean)
    );
    assert_eq!(
        discard_notification(PLACE_RECIPE_ID, &[0x80, 0, 12, 0]),
        Err(E::NonCanonicalVarInt)
    );
    assert_eq!(
        discard_notification(PLACE_RECIPE_ID, &[0, 0x80, 0, 0]),
        Err(E::NonCanonicalVarInt)
    );
    assert_eq!(
        discard_notification(CHAT_ID, &[0x81, 0, 0]),
        Err(E::NonCanonicalVarInt)
    );
    let mut too_many_args = vec![1, b'c'];
    too_many_args.extend_from_slice(&0_i64.to_be_bytes());
    too_many_args.extend_from_slice(&0_i64.to_be_bytes());
    too_many_args.push(9);
    assert_eq!(
        discard_notification(CHAT_COMMAND_SIGNED_ID, &too_many_args),
        Err(E::Wire(WireError::LimitExceeded))
    );
    assert_eq!(
        discard_notification(0x7f, &[]),
        Err(E::UnknownPacketId(0x7f))
    );
}
