//! Independently authored byte fixtures; compile only, never execute here.
use ironleaf_nbt::text::{
    Mutf8Error, Mutf8Limits, ValidationMode, read_prefixed_mutf8, validate_mutf8,
};
use ironleaf_wire::{WireError, primitive::Reader};

fn limits() -> Mutf8Limits {
    Mutf8Limits {
        maximum_bytes: 128,
        maximum_utf16_units: 64,
    }
}

#[test]
fn canonical_unit_boundaries_preserve_borrowed_bytes() -> Result<(), Mutf8Error> {
    let fixtures: &[(&[u8], u16)] = &[
        (&[0xc0, 0x80], 0),
        (&[1], 1),
        (&[0x7f], 0x7f),
        (&[0xc2, 0x80], 0x80),
        (&[0xdf, 0xbf], 0x7ff),
        (&[0xe0, 0xa0, 0x80], 0x800),
        (&[0xef, 0xbf, 0xbf], 0xffff),
    ];
    for &(bytes, unit) in fixtures {
        for mode in [
            ValidationMode::Canonical,
            ValidationMode::DataInputCompatible,
        ] {
            for end in 1..bytes.len() {
                assert!(matches!(
                    validate_mutf8(&bytes[..end], limits(), mode),
                    Err(Mutf8Error::Truncated { offset: 0, .. })
                ));
            }
            let view = validate_mutf8(bytes, limits(), mode)?;
            assert_eq!(view.bytes(), bytes);
            assert_eq!(view.bytes().as_ptr(), bytes.as_ptr());
            assert_eq!(view.len_units(), 1);
            assert!(!view.is_empty());
            let mut units = view.units();
            assert_eq!(units.len(), 1);
            assert_eq!(units.next(), Some(unit));
            assert_eq!(units.len(), 0);
            assert_eq!(units.next(), None);
            assert_eq!(units.next(), None);
        }
    }
    Ok(())
}

#[test]
fn permissive_groups_and_canonical_encoding_are_explicit() -> Result<(), Mutf8Error> {
    let fixtures: &[(&[u8], u16)] = &[
        (&[0], 0),
        (&[0xc0, 0x81], 1),
        (&[0xc1, 0xbf], 0x7f),
        (&[0xe0, 0x80, 0x80], 0),
        (&[0xe0, 0x81, 0xbf], 0x7f),
        (&[0xe0, 0x9f, 0xbf], 0x7ff),
    ];
    for &(bytes, expected) in fixtures {
        assert!(matches!(
            validate_mutf8(bytes, limits(), ValidationMode::Canonical),
            Err(Mutf8Error::NonCanonical { offset: 0 })
        ));
        let view = validate_mutf8(bytes, limits(), ValidationMode::DataInputCompatible)?;
        assert_eq!(view.units().next(), Some(expected));
    }
    let literal = validate_mutf8(&[0], limits(), ValidationMode::DataInputCompatible)?;
    let encoded = validate_mutf8(&[0xc0, 0x80], limits(), ValidationMode::Canonical)?;
    assert!(literal.eq_units(&encoded));
    let overlong = validate_mutf8(&[0xc0, 0x81], limits(), ValidationMode::DataInputCompatible)?;
    let ascii = validate_mutf8(&[1], limits(), ValidationMode::Canonical)?;
    assert!(overlong.eq_units(&ascii));
    assert!(!ascii.eq_units(&encoded));
    Ok(())
}

#[test]
fn surrogate_units_remain_valid_with_fallible_scalar_iteration() -> Result<(), Mutf8Error> {
    for mode in [
        ValidationMode::Canonical,
        ValidationMode::DataInputCompatible,
    ] {
        let paired = validate_mutf8(&[0xed, 0xa0, 0xbd, 0xed, 0xb8, 0x80], limits(), mode)?;
        assert_eq!(paired.units().collect::<Vec<_>>(), [0xd83d, 0xde00]);
        assert_eq!(paired.len_units(), 2);
        assert_eq!(paired.scalars().collect::<Vec<_>>(), [Ok('\u{1f600}')]);
        assert!(matches!(
            validate_mutf8(
                paired.bytes(),
                Mutf8Limits {
                    maximum_bytes: 6,
                    maximum_utf16_units: 1
                },
                mode
            ),
            Err(Mutf8Error::UnitLimit { offset: 3 })
        ));
        for (bytes, expected) in [([0xed, 0xa0, 0x80], 0xd800), ([0xed, 0xbf, 0xbf], 0xdfff)] {
            let view = validate_mutf8(&bytes, limits(), mode)?;
            assert_eq!(view.units().next(), Some(expected));
            assert!(
                matches!(view.scalars().next(), Some(Err(error)) if error.unpaired_surrogate() == expected)
            );
        }
        let high_then_ascii = validate_mutf8(&[0xed, 0xa0, 0x80, b'A'], limits(), mode)?;
        let mut scalars = high_then_ascii.scalars();
        assert!(matches!(scalars.next(), Some(Err(error)) if error.unpaired_surrogate() == 0xd800));
        assert_eq!(scalars.next(), Some(Ok('A')));
        assert_eq!(scalars.next(), None);
    }
    Ok(())
}

#[test]
fn truncated_groups_bad_continuations_and_four_byte_forms_are_rejected() {
    for mode in [
        ValidationMode::Canonical,
        ValidationMode::DataInputCompatible,
    ] {
        for bytes in [&[0xc2][..], &[0xe0][..], &[0xe0, 0xa0][..]] {
            assert!(matches!(
                validate_mutf8(bytes, limits(), mode),
                Err(Mutf8Error::Truncated { offset: 0, .. })
            ));
        }
        for bytes in [
            &[0xc2, 0x7f][..],
            &[0xe1, 0x7f, 0x80][..],
            &[0xe1, 0x80, 0xff][..],
        ] {
            assert!(matches!(
                validate_mutf8(bytes, limits(), mode),
                Err(Mutf8Error::InvalidContinuation { .. })
            ));
        }
        for lead in [0x80, 0xbf, 0xf0, 0xf4, 0xff] {
            assert!(
                matches!(validate_mutf8(&[lead, 0x80, 0x80, 0x80], limits(), mode), Err(Mutf8Error::InvalidLead { offset: 0, byte }) if byte == lead)
            );
        }
        assert!(matches!(
            validate_mutf8(&[b'A', 0xc2], limits(), mode),
            Err(Mutf8Error::Truncated {
                offset: 1,
                expected_bytes: 2
            })
        ));
        assert!(matches!(
            validate_mutf8(&[b'A', 0xe1, 0x80, 0x7f], limits(), mode),
            Err(Mutf8Error::InvalidContinuation {
                offset: 3,
                byte: 0x7f
            })
        ));
    }
}

#[test]
fn independent_budgets_empty_input_and_unit_equality_are_bounded() -> Result<(), Mutf8Error> {
    let zero = Mutf8Limits {
        maximum_bytes: 0,
        maximum_utf16_units: 0,
    };
    let empty = validate_mutf8(&[], zero, ValidationMode::Canonical)?;
    assert!(empty.is_empty());
    assert_eq!(empty.len_units(), 0);
    assert_eq!(empty.units().next(), None);
    assert_eq!(empty.scalars().next(), None);
    assert!(empty.eq_units(&empty));
    assert!(matches!(
        validate_mutf8(&[0xff], zero, ValidationMode::Canonical),
        Err(Mutf8Error::InputLimit)
    ));
    let bytes = [0xc0, 0x80, b'A'];
    let exact = Mutf8Limits {
        maximum_bytes: 3,
        maximum_utf16_units: 2,
    };
    let view = validate_mutf8(&bytes, exact, ValidationMode::Canonical)?;
    assert_eq!(view.len_units(), 2);
    assert_eq!(view.units().collect::<Vec<_>>(), [0, 65]);
    assert!(matches!(
        validate_mutf8(
            &bytes,
            Mutf8Limits {
                maximum_bytes: 2,
                ..exact
            },
            ValidationMode::Canonical
        ),
        Err(Mutf8Error::InputLimit)
    ));
    assert!(matches!(
        validate_mutf8(
            &bytes,
            Mutf8Limits {
                maximum_utf16_units: 1,
                ..exact
            },
            ValidationMode::Canonical
        ),
        Err(Mutf8Error::UnitLimit { offset: 2 })
    ));
    assert!(matches!(
        validate_mutf8(
            &[0xff],
            Mutf8Limits {
                maximum_bytes: 1,
                maximum_utf16_units: 0
            },
            ValidationMode::Canonical
        ),
        Err(Mutf8Error::UnitLimit { offset: 0 })
    ));
    assert!(!view.eq_units(&empty));
    Ok(())
}

#[test]
fn prefixed_field_success_borrows_body_and_leaves_trailing_input() -> Result<(), Mutf8Error> {
    let bytes = [0, 3, 0xc0, 0x80, b'A', 0xff];
    let mut reader = Reader::new(&bytes);
    let view = read_prefixed_mutf8(
        &mut reader,
        Mutf8Limits {
            maximum_bytes: 3,
            maximum_utf16_units: 2,
        },
        ValidationMode::Canonical,
    )?;
    assert_eq!(view.bytes(), &bytes[2..5]);
    assert_eq!(view.bytes().as_ptr(), bytes[2..].as_ptr());
    assert_eq!(view.units().collect::<Vec<_>>(), [0, 65]);
    assert_eq!(reader.remaining(), &bytes[5..]);
    let bytes = [0, 0, 0xaa];
    let mut reader = Reader::new(&bytes);
    assert!(
        read_prefixed_mutf8(
            &mut reader,
            Mutf8Limits {
                maximum_bytes: 0,
                maximum_utf16_units: 0
            },
            ValidationMode::Canonical
        )?
        .is_empty()
    );
    assert_eq!(reader.remaining(), &bytes[2..]);
    Ok(())
}

#[test]
fn prefixed_transport_and_declared_limit_errors_preserve_reader() {
    for bytes in [&[][..], &[0][..], &[0, 2, b'A'][..]] {
        let mut reader = Reader::new(bytes);
        assert!(matches!(
            read_prefixed_mutf8(&mut reader, limits(), ValidationMode::Canonical),
            Err(Mutf8Error::Wire(WireError::Incomplete))
        ));
        assert_eq!(reader.remaining(), bytes);
    }
    // Declared limit wins even when no declared body bytes are available.
    let bytes = [0, 2];
    let mut reader = Reader::new(&bytes);
    assert!(matches!(
        read_prefixed_mutf8(
            &mut reader,
            Mutf8Limits {
                maximum_bytes: 1,
                maximum_utf16_units: 1
            },
            ValidationMode::Canonical
        ),
        Err(Mutf8Error::InputLimit)
    ));
    assert_eq!(reader.remaining(), &bytes);
}

#[test]
fn prefixed_validation_and_unit_errors_preserve_reader() {
    let cases: &[(&[u8], Mutf8Error)] = &[
        (
            &[0, 1, 0xff],
            Mutf8Error::InvalidLead {
                offset: 0,
                byte: 0xff,
            },
        ),
        (&[0, 1, 0], Mutf8Error::NonCanonical { offset: 0 }),
        (
            &[0, 1, 0xc2],
            Mutf8Error::Truncated {
                offset: 0,
                expected_bytes: 2,
            },
        ),
    ];
    for &(bytes, expected) in cases {
        let mut reader = Reader::new(bytes);
        assert!(
            matches!(read_prefixed_mutf8(&mut reader, limits(), ValidationMode::Canonical), Err(error) if error == expected)
        );
        assert_eq!(reader.remaining(), bytes);
    }
    let bytes = [0, 2, b'A', b'B'];
    let mut reader = Reader::new(&bytes);
    assert!(matches!(
        read_prefixed_mutf8(
            &mut reader,
            Mutf8Limits {
                maximum_bytes: 2,
                maximum_utf16_units: 1
            },
            ValidationMode::Canonical
        ),
        Err(Mutf8Error::UnitLimit { offset: 1 })
    ));
    assert_eq!(reader.remaining(), &bytes);
}
