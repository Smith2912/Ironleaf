use ironleaf_java::play_controls::{AdvisoryControl as C, ControlError as E, decode};

#[test]
fn canonical_controls_validate_without_granting_state() {
    assert_eq!(decode(42, &[1, 1, 0], 1), Ok(C::Sprint { active: true }));
    assert_eq!(decode(42, &[1, 2, 0], 1), Ok(C::Sprint { active: false }));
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
    for action in [0, 3, 4, 5, 6] {
        assert_eq!(decode(42, &[1, action, 0], 1), Err(E::OutsideScope));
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
