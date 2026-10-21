use ironleaf_java::{
    menu_lifecycle::{
        CloseContainer, MAXIMUM_LITERAL_TITLE_BYTES, MenuLifecycleError as Error,
        MenuLifecycleLimits as Limits, OpenScreen, decode_close_container, decode_open_screen,
        encode_close_container, encode_open_screen,
    },
    play_disconnect::{self, DisconnectError},
};
use ironleaf_wire::WireError;

fn limits(maximum_payload_bytes: usize) -> Limits {
    Limits {
        maximum_payload_bytes,
    }
}

#[test]
fn open_screen_matches_independent_literal_fields_and_existing_component() -> Result<(), Error> {
    // Opaque fixture IDs300/130 are not assertions about native registry values.
    let screen = OpenScreen {
        container_id: 300,
        menu_type_id: 130,
        literal_title: "Crafting",
    };
    let expected = [
        0xac, 0x02, 0x82, 0x01, 8, 0, 8, b'C', b'r', b'a', b'f', b't', b'i', b'n', b'g',
    ];
    let encoded = encode_open_screen(screen, limits(15))?;
    assert_eq!(encoded, expected);
    assert_eq!(decode_open_screen(&expected, limits(15))?, screen);
    let component = play_disconnect::encode_literal("Crafting").map_err(Error::LiteralTitle)?;
    assert_eq!(&encoded[4..], component);
    // The returned title borrows the supplied body, never a second owned value.
    assert_eq!(
        decode_open_screen(&expected, limits(15))?
            .literal_title
            .as_ptr(),
        expected[7..].as_ptr()
    );
    assert_eq!(
        encode_open_screen(screen, limits(14)),
        Err(Error::PayloadLimit)
    );
    assert_eq!(
        decode_open_screen(&expected, limits(14)),
        Err(Error::PayloadLimit)
    );
    Ok(())
}

#[test]
fn both_close_directions_share_only_the_exact_container_body() -> Result<(), Error> {
    let fixtures: &[(i32, &[u8])] = &[
        (0, &[0]),
        (1, &[1]),
        (127, &[127]),
        (128, &[0x80, 1]),
        (300, &[0xac, 2]),
        (i32::MAX, &[0xff, 0xff, 0xff, 0xff, 7]),
    ];
    for &(container_id, expected) in fixtures {
        let close = CloseContainer { container_id };
        assert_eq!(encode_close_container(close, limits(5))?, expected);
        assert_eq!(decode_close_container(expected, limits(5))?, close);
        let mut trailing = expected.to_vec();
        trailing.push(0);
        assert_eq!(
            decode_close_container(&trailing, limits(512)),
            Err(Error::TrailingPayload)
        );
    }
    assert_eq!(
        decode_open_screen(&[1], limits(512)),
        Err(Error::Wire(WireError::Incomplete))
    );
    Ok(())
}

#[test]
fn maximum_ids_and_title_fit_the_exact_bounded_body() -> Result<(), Error> {
    assert_eq!(MAXIMUM_LITERAL_TITLE_BYTES, 128);
    let title = "x".repeat(128);
    let screen = OpenScreen {
        container_id: i32::MAX,
        menu_type_id: i32::MAX,
        literal_title: &title,
    };
    let encoded = encode_open_screen(screen, limits(141))?;
    assert_eq!(encoded.len(), 141);
    assert_eq!(
        &encoded[..10],
        &[0xff, 0xff, 0xff, 0xff, 7, 0xff, 0xff, 0xff, 0xff, 7]
    );
    assert_eq!(&encoded[10..13], &[8, 0, 128]);
    assert_eq!(&encoded[13..], title.as_bytes());
    assert_eq!(decode_open_screen(&encoded, limits(141))?, screen);
    assert_eq!(
        encode_open_screen(screen, limits(140)),
        Err(Error::PayloadLimit)
    );
    assert_eq!(
        decode_open_screen(&encoded, limits(140)),
        Err(Error::PayloadLimit)
    );
    assert_eq!(
        encode_open_screen(
            OpenScreen {
                container_id: 0,
                menu_type_id: 0,
                literal_title: "",
            },
            limits(5)
        )?,
        [0, 0, 8, 0, 0]
    );
    Ok(())
}

#[test]
fn signed_ids_are_refused_without_aliasing_a_real_container_or_menu() {
    let negative = [0xff, 0xff, 0xff, 0xff, 0x0f];
    let mut negative_container = negative.to_vec();
    negative_container.extend_from_slice(&[1, 8, 0, 0]);
    let mut negative_menu = vec![1];
    negative_menu.extend_from_slice(&negative);
    negative_menu.extend_from_slice(&[8, 0, 0]);
    assert_eq!(
        decode_close_container(&negative, limits(512)),
        Err(Error::ContainerId)
    );
    assert_eq!(
        decode_open_screen(&negative_container, limits(512)),
        Err(Error::ContainerId)
    );
    assert_eq!(
        decode_open_screen(&negative_menu, limits(512)),
        Err(Error::MenuTypeId)
    );
    assert_eq!(
        encode_close_container(CloseContainer { container_id: -1 }, limits(512)),
        Err(Error::ContainerId)
    );
    for (container_id, menu_type_id, expected) in
        [(-1, 1, Error::ContainerId), (1, -1, Error::MenuTypeId)]
    {
        assert_eq!(
            encode_open_screen(
                OpenScreen {
                    container_id,
                    menu_type_id,
                    literal_title: "Crafting"
                },
                limits(512)
            ),
            Err(expected)
        );
    }
}

#[test]
fn noncanonical_partial_overflow_and_excess_varints_refuse_in_each_header_field() {
    let cases: &[(&[u8], Error)] = &[
        (&[], Error::Wire(WireError::Incomplete)),
        (&[0x80], Error::Wire(WireError::Incomplete)),
        (&[0x80, 0], Error::NonCanonical),
        (&[0x81, 0], Error::NonCanonical),
        (
            &[0xff, 0xff, 0xff, 0xff, 0x10],
            Error::Wire(WireError::VarIntOverflow),
        ),
        (
            &[0x80, 0x80, 0x80, 0x80, 0x80, 0],
            Error::Wire(WireError::VarIntTooLong),
        ),
    ];
    for &(bytes, expected) in cases {
        assert_eq!(decode_close_container(bytes, limits(512)), Err(expected));
        // The first-field case stays as supplied: adding a next field to an
        // incomplete VarInt would change the meaning of those bytes.
        assert_eq!(decode_open_screen(bytes, limits(512)), Err(expected));
        let mut second = vec![1];
        second.extend_from_slice(bytes);
        assert_eq!(decode_open_screen(&second, limits(512)), Err(expected));
    }
}

#[test]
fn arbitrary_components_and_nonprintable_or_large_titles_are_not_silently_replaced() {
    for title in ["\0", "\n", "é", "😀"] {
        assert_eq!(
            encode_open_screen(
                OpenScreen {
                    container_id: 1,
                    menu_type_id: 1,
                    literal_title: title
                },
                limits(512)
            ),
            Err(Error::LiteralTitle(DisconnectError::UnsupportedText))
        );
    }
    let long = "x".repeat(129);
    assert_eq!(
        encode_open_screen(
            OpenScreen {
                container_id: 1,
                menu_type_id: 1,
                literal_title: &long
            },
            limits(512)
        ),
        Err(Error::LiteralTitle(DisconnectError::ReasonLimit))
    );
    for component in [
        &[0][..],
        &[10, 0][..],
        &[9, 8, 0, 0, 0, 0][..],
        b"{\"text\":\"Crafting\"}",
    ] {
        let mut bytes = vec![1, 1];
        bytes.extend_from_slice(component);
        assert_eq!(
            decode_open_screen(&bytes, limits(512)),
            Err(Error::LiteralTitle(DisconnectError::RootTag))
        );
    }
    for component in [&[8, 0, 1, 0][..], &[8, 0, 2, 0xc0, 0x80][..]] {
        let mut bytes = vec![1, 1];
        bytes.extend_from_slice(component);
        assert_eq!(
            decode_open_screen(&bytes, limits(512)),
            Err(Error::LiteralTitle(DisconnectError::UnsupportedText))
        );
    }
}

#[test]
fn literal_components_require_the_complete_unnamed_root_and_no_trailing_data() {
    for component in [&[8][..], &[8, 0][..], &[8, 0, 3, b'C'][..]] {
        let mut bytes = vec![1, 1];
        bytes.extend_from_slice(component);
        assert_eq!(
            decode_open_screen(&bytes, limits(512)),
            Err(Error::LiteralTitle(DisconnectError::Truncated))
        );
    }
    // Named-root-shaped and extra-end-tag forms must not be accepted as a body.
    for component in [&[8, 0, 1, b'n', 0, 1, b'x'][..], &[8, 0, 0, 0][..]] {
        let mut bytes = vec![1, 1];
        bytes.extend_from_slice(component);
        assert_eq!(
            decode_open_screen(&bytes, limits(512)),
            Err(Error::LiteralTitle(DisconnectError::Trailing))
        );
    }
    let mut long = vec![1, 1, 8, 0, 129];
    long.extend_from_slice(&[b'x'; 129]);
    assert_eq!(
        decode_open_screen(&long, limits(512)),
        Err(Error::LiteralTitle(DisconnectError::ReasonLimit))
    );
}

#[test]
fn invalid_global_policy_and_zero_payload_quota_never_emit_a_partial_body() {
    let open = OpenScreen {
        container_id: 1,
        menu_type_id: 1,
        literal_title: "Crafting",
    };
    let close = CloseContainer { container_id: 1 };
    assert_eq!(
        encode_open_screen(open, limits(513)),
        Err(Error::InvalidLimits)
    );
    assert_eq!(
        decode_open_screen(&[], limits(513)),
        Err(Error::InvalidLimits)
    );
    assert_eq!(
        encode_close_container(close, limits(513)),
        Err(Error::InvalidLimits)
    );
    assert_eq!(
        decode_close_container(&[], limits(513)),
        Err(Error::InvalidLimits)
    );
    assert_eq!(
        encode_open_screen(open, limits(0)),
        Err(Error::PayloadLimit)
    );
    assert_eq!(
        decode_open_screen(&[1, 1, 8, 0, 0], limits(0)),
        Err(Error::PayloadLimit)
    );
    assert_eq!(
        encode_close_container(close, limits(0)),
        Err(Error::PayloadLimit)
    );
    assert_eq!(
        decode_close_container(&[1], limits(0)),
        Err(Error::PayloadLimit)
    );
    assert_eq!(encode_close_container(close, limits(1)), Ok(vec![1]));
}
