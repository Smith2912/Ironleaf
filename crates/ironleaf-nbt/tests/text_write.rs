//! Independently authored writer fixtures; compile only, never execute here.
use ironleaf_nbt::text::{Mutf8Limits, ValidationMode, read_prefixed_mutf8, validate_mutf8};
use ironleaf_nbt::text_write::{
    TextWriteError, encode_mutf8, encode_prefixed_mutf8, encoded_length,
};
use ironleaf_wire::primitive::Reader;

fn limits() -> Mutf8Limits {
    Mutf8Limits {
        maximum_bytes: usize::MAX,
        maximum_utf16_units: usize::MAX,
    }
}

#[test]
fn canonical_boundaries_match_independent_byte_vectors() -> Result<(), TextWriteError> {
    let cases: &[(u16, &[u8])] = &[
        (0, &[0xc0, 0x80]),
        (1, &[1]),
        (0x7f, &[0x7f]),
        (0x80, &[0xc2, 0x80]),
        (0x7ff, &[0xdf, 0xbf]),
        (0x800, &[0xe0, 0xa0, 0x80]),
        (0xffff, &[0xef, 0xbf, 0xbf]),
        (0xd800, &[0xed, 0xa0, 0x80]),
        (0xdfff, &[0xed, 0xbf, 0xbf]),
    ];
    for &(unit, expected) in cases {
        let mut output = [0xaa; 5];
        let units = [unit];
        assert_eq!(encoded_length(&units, limits())?, expected.len());
        let written = encode_mutf8(&units, limits(), &mut output)?;
        assert_eq!(&output[..written], expected);
        assert!(output[written..].iter().all(|&byte| byte == 0xaa));
        let parsed = validate_mutf8(&output[..written], limits(), ValidationMode::Canonical);
        assert!(matches!(parsed, Ok(view) if view.units().eq(units)));
        assert_eq!(units, [unit]);
    }
    Ok(())
}

#[test]
fn mixed_units_round_trip_without_scalar_replacement() -> Result<(), TextWriteError> {
    let units = [0, b'A' as u16, 0xd83d, 0xde00, 0xd800, 0x7ff, 0xdfff];
    let before = units;
    let mut output = [0xaa; 24];
    let count = encode_mutf8(&units, limits(), &mut output)?;
    let parsed = validate_mutf8(&output[..count], limits(), ValidationMode::Canonical);
    assert!(parsed.is_ok());
    if let Ok(view) = parsed {
        assert_eq!(view.units().collect::<Vec<_>>(), units);
        let scalars = view.scalars().collect::<Vec<_>>();
        assert_eq!(scalars[0], Ok('\0'));
        assert_eq!(scalars[1], Ok('A'));
        assert_eq!(scalars[2], Ok('\u{1f600}'));
        assert!(matches!(&scalars[3], Err(error) if error.unpaired_surrogate() == 0xd800));
        assert!(matches!(&scalars[5], Err(error) if error.unpaired_surrogate() == 0xdfff));
    }
    assert_eq!(units, before);
    assert!(output[count..].iter().all(|&byte| byte == 0xaa));
    Ok(())
}

#[test]
fn exact_and_short_output_capacities_preserve_error_buffers() -> Result<(), TextWriteError> {
    let units = [0, 0x800];
    let mut exact = [0xaa; 5];
    assert_eq!(encode_mutf8(&units, limits(), &mut exact)?, 5);
    assert_eq!(exact, [0xc0, 0x80, 0xe0, 0xa0, 0x80]);
    for length in 0..5 {
        let mut output = [0xaa; 5];
        assert_eq!(
            encode_mutf8(&units, limits(), &mut output[..length]),
            Err(TextWriteError::OutputCapacity {
                required: 5,
                available: length
            })
        );
        assert_eq!(output, [0xaa; 5]);
    }
    for length in 0..7 {
        let mut output = [0xaa; 7];
        assert_eq!(
            encode_prefixed_mutf8(&units, limits(), &mut output[..length]),
            Err(TextWriteError::OutputCapacity {
                required: 7,
                available: length
            })
        );
        assert_eq!(output, [0xaa; 7]);
    }
    Ok(())
}

#[test]
fn independent_byte_and_unit_policy_errors_are_atomic() {
    let units = [0, 1];
    for (policy, expected) in [
        (
            Mutf8Limits {
                maximum_bytes: 3,
                maximum_utf16_units: 1,
            },
            TextWriteError::UnitLimit,
        ),
        (
            Mutf8Limits {
                maximum_bytes: 2,
                maximum_utf16_units: 2,
            },
            TextWriteError::ByteLimit,
        ),
    ] {
        assert_eq!(encoded_length(&units, policy), Err(expected));
        for prefixed in [false, true] {
            let mut output = [0xaa; 10];
            let result = if prefixed {
                encode_prefixed_mutf8(&units, policy, &mut output)
            } else {
                encode_mutf8(&units, policy, &mut output)
            };
            assert_eq!(result, Err(expected));
            assert_eq!(output, [0xaa; 10]);
        }
    }
}

#[test]
fn prefixed_pair_borrows_written_body_and_preserves_tail() -> Result<(), TextWriteError> {
    let units = [0, 0xd83d, 0xde00, 0xdfff];
    let body = encoded_length(&units, limits())?;
    let policy = Mutf8Limits {
        maximum_bytes: body,
        maximum_utf16_units: units.len(),
    };
    let mut output = [0xaa; 32];
    let written = encode_prefixed_mutf8(&units, policy, &mut output)?;
    assert_eq!(&output[..2], &(body as u16).to_be_bytes());
    let mut reader = Reader::new(&output[..written + 1]);
    let parsed = read_prefixed_mutf8(&mut reader, policy, ValidationMode::Canonical);
    assert!(matches!(parsed, Ok(view) if view.units().eq(units)));
    assert_eq!(reader.remaining(), &[0xaa]);
    assert!(output[written..].iter().all(|&byte| byte == 0xaa));
    Ok(())
}

#[test]
fn prefix_body_boundary_65535_accepts_and_65536_rejects_atomically() -> Result<(), TextWriteError> {
    let mut units = vec![1; 65535];
    let mut output = vec![0xaa; 65538];
    assert_eq!(encode_prefixed_mutf8(&units, limits(), &mut output)?, 65537);
    assert_eq!(&output[..2], &[0xff, 0xff]);
    assert!(output[2..65537].iter().all(|&byte| byte == 1));
    assert_eq!(output[65537], 0xaa);
    units.push(1);
    output.fill(0xaa);
    assert_eq!(encoded_length(&units, limits())?, 65536);
    assert_eq!(
        encode_prefixed_mutf8(&units, limits(), &mut output),
        Err(TextWriteError::PrefixLength)
    );
    assert!(output.iter().all(|&byte| byte == 0xaa));
    // Prefix policy counts body bytes rather than input unit count.
    let zeros = vec![0; 32768];
    assert_eq!(
        encode_prefixed_mutf8(&zeros, limits(), &mut output),
        Err(TextWriteError::PrefixLength)
    );
    assert!(output.iter().all(|&byte| byte == 0xaa));
    Ok(())
}

#[test]
fn empty_output_and_permissive_input_canonicalization_are_explicit() -> Result<(), TextWriteError> {
    let zero = Mutf8Limits {
        maximum_bytes: 0,
        maximum_utf16_units: 0,
    };
    let mut output = [0xaa; 4];
    assert_eq!(encode_mutf8(&[], zero, &mut output)?, 0);
    assert_eq!(output, [0xaa; 4]);
    assert_eq!(encode_prefixed_mutf8(&[], zero, &mut output)?, 2);
    assert_eq!(output, [0, 0, 0xaa, 0xaa]);
    let permissive = [0, 0xc0, 0x81, 0xe0, 0x80, 0x80];
    let parsed = validate_mutf8(&permissive, limits(), ValidationMode::DataInputCompatible);
    assert!(parsed.is_ok());
    if let Ok(view) = parsed {
        let units = view.units().collect::<Vec<_>>();
        let mut output = [0xaa; 8];
        let count = encode_mutf8(&units, limits(), &mut output)?;
        assert_eq!(&output[..count], &[0xc0, 0x80, 1, 0xc0, 0x80]);
        assert_ne!(&output[..count], &permissive);
        assert!(
            matches!(validate_mutf8(&output[..count], limits(), ValidationMode::Canonical), Ok(canonical) if canonical.eq_units(&view))
        );
    }
    Ok(())
}
