use ironleaf_wire::{
    WireError,
    primitive::{Reader, StringLimits},
};

fn limits(bytes: usize, utf16_units: usize) -> StringLimits {
    StringLimits {
        maximum_bytes: bytes,
        maximum_utf16_units: utf16_units,
    }
}

// Independently authored examples; these are policy cases, not release captures.
#[test]
fn exact_caps_borrow_input_and_preserve_following_fields() -> Result<(), WireError> {
    // A, U+00E9, U+1F600: seven UTF-8 bytes and four UTF-16 code units.
    let input = [7, 0x41, 0xc3, 0xa9, 0xf0, 0x9f, 0x98, 0x80, 0x2a];
    let mut reader = Reader::new(&input);
    let text = reader.string_utf8(limits(7, 4))?;
    assert_eq!(text, "A\u{e9}\u{1f600}");
    assert_eq!(text.as_ptr(), input[1..].as_ptr());
    assert_eq!(reader.remaining(), &[0x2a]);
    assert_eq!(reader.varint(), Ok(42));
    Ok(())
}

#[test]
fn byte_and_utf16_caps_are_independent_and_transactional() {
    let input = [4, 0xf0, 0x9f, 0x98, 0x80];
    let mut reader = Reader::new(&input);
    assert_eq!(
        reader.string_utf8(limits(3, 2)),
        Err(WireError::LimitExceeded)
    );
    assert_eq!(reader.remaining(), input);
    assert_eq!(
        reader.string_utf8(limits(4, 1)),
        Err(WireError::LimitExceeded)
    );
    assert_eq!(reader.remaining(), input);
    assert_eq!(reader.string_utf8(limits(4, 2)), Ok("\u{1f600}"));
    assert!(reader.remaining().is_empty());

    // BMP text uses one UTF-16 unit per scalar, independent of UTF-8 byte count.
    let input = [3, 0xe4, 0xb8, 0xad];
    let mut reader = Reader::new(&input);
    assert_eq!(reader.string_utf8(limits(3, 1)), Ok("\u{4e2d}"));
}

#[test]
fn empty_text_and_unbounded_policy_do_not_overflow() {
    let mut reader = Reader::new(&[0, 42]);
    assert_eq!(reader.string_utf8(limits(0, 0)), Ok(""));
    assert_eq!(reader.remaining(), &[42]);
    let mut reader = Reader::new(&[1, b'a']);
    assert_eq!(reader.string_utf8(limits(usize::MAX, usize::MAX)), Ok("a"));
}

#[test]
fn malformed_prefixes_and_partial_body_preserve_the_entire_field() {
    let cases: &[(&[u8], WireError)] = &[
        (&[], WireError::Incomplete),
        (&[0x80], WireError::Incomplete),
        (&[0x80; 5], WireError::VarIntTooLong),
        (&[0xff, 0xff, 0xff, 0xff, 0x10], WireError::VarIntOverflow),
        (&[0xff, 0xff, 0xff, 0xff, 0x0f], WireError::NegativeLength),
        (&[3, b'a', b'b'], WireError::Incomplete),
    ];
    for &(input, error) in cases {
        let mut reader = Reader::new(input);
        assert_eq!(reader.string_utf8(limits(16, 16)), Err(error));
        assert_eq!(reader.remaining(), input);
    }
    // An over-cap declared length is rejected before waiting for missing bytes.
    let mut reader = Reader::new(&[17]);
    assert_eq!(
        reader.string_utf8(limits(16, 16)),
        Err(WireError::LimitExceeded)
    );
    assert_eq!(reader.remaining(), &[17]);
}

#[test]
fn invalid_utf8_is_rejected_without_replacement_or_consumption() {
    let cases: &[&[u8]] = &[
        &[1, 0x80],                   // Isolated continuation.
        &[2, 0xc0, 0x80],             // Overlong NUL.
        &[3, 0xed, 0xa0, 0x80],       // Surrogate U+D800.
        &[4, 0xf4, 0x90, 0x80, 0x80], // Above U+10FFFF.
        &[2, 0xe2, 0x82],             // Incomplete scalar in a complete field.
    ];
    for &input in cases {
        let mut reader = Reader::new(input);
        assert_eq!(
            reader.string_utf8(limits(4, 4)),
            Err(WireError::InvalidUtf8)
        );
        assert_eq!(reader.remaining(), input);
    }
}

#[test]
fn failure_preserves_position_after_an_earlier_field() -> Result<(), WireError> {
    let mut reader = Reader::new(&[42, 1, b'a', 9]);
    assert_eq!(reader.varint()?, 42);
    assert_eq!(
        reader.string_utf8(limits(1, 0)),
        Err(WireError::LimitExceeded)
    );
    assert_eq!(reader.remaining(), &[1, b'a', 9]);
    assert_eq!(reader.string_utf8(limits(1, 1))?, "a");
    assert_eq!(reader.remaining(), &[9]);
    Ok(())
}

#[test]
fn nonminimal_prefix_and_embedded_nul_follow_existing_primitive_policy() {
    let mut reader = Reader::new(&[0x81, 0, 0]);
    assert_eq!(reader.string_utf8(limits(1, 1)), Ok("\0"));
    assert!(reader.remaining().is_empty());
}
