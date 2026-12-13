use ironleaf_wire::{
    WireError,
    frame::{self, FrameLimits},
    primitive::{Reader, decode_varint, encode_varint},
    profile::{self, ProfileError, Target},
};

// Historical wiki.vg/#mcdevs published wire vectors, not captured 26.3 evidence.
#[test]
fn signed_varint_known_bytes() {
    let vectors: &[(i32, &[u8])] = &[
        (0, &[0]),
        (127, &[0x7f]),
        (128, &[0x80, 1]),
        (i32::MAX, &[0xff, 0xff, 0xff, 0xff, 7]),
        (-1, &[0xff, 0xff, 0xff, 0xff, 0x0f]),
        (i32::MIN, &[0x80, 0x80, 0x80, 0x80, 8]),
    ];
    for &(value, bytes) in vectors {
        assert_eq!(decode_varint(bytes), Ok((value, bytes.len())));
        let (encoded, used) = encode_varint(value);
        assert_eq!(&encoded[..used], bytes);
    }
}

#[test]
fn malformed_and_partial_varints_are_distinct() {
    assert_eq!(decode_varint(&[0x80]), Err(WireError::Incomplete));
    assert_eq!(decode_varint(&[0x80; 5]), Err(WireError::VarIntTooLong));
    assert_eq!(
        decode_varint(&[0xff, 0xff, 0xff, 0xff, 0x10]),
        Err(WireError::VarIntOverflow)
    );
    assert_eq!(decode_varint(&[0x80, 0]), Ok((0, 2)));
}

#[test]
fn reader_failure_is_transactional() {
    let mut reader = Reader::new(&[0x12]);
    assert_eq!(reader.u16_be(), Err(WireError::Incomplete));
    assert_eq!(reader.remaining(), &[0x12]);
    assert_eq!(reader.take(1, 0), Err(WireError::LimitExceeded));
    assert_eq!(reader.remaining(), &[0x12]);
    let mut reader = Reader::new(&[0x12, 0x34]);
    assert_eq!(reader.u16_be(), Ok(0x1234));
    let mut reader = Reader::new(&[0xff; 8]);
    assert_eq!(reader.i64_be(), Ok(-1));
}

const LIMITS: FrameLimits = FrameLimits {
    maximum_body_bytes: 16,
    maximum_length_prefix_bytes: 3,
};

#[test]
fn signed_i32_known_bytes_and_partial_reads() {
    // Independently authored big-endian signed boundary examples.
    let cases = [
        ([0, 0, 0, 0], 0),
        ([0x12, 0x34, 0x56, 0x78], 0x1234_5678),
        ([0xff, 0xff, 0xff, 0xff], -1),
        ([0x7f, 0xff, 0xff, 0xff], i32::MAX),
        ([0x80, 0, 0, 0], i32::MIN),
    ];
    for (input, expected) in cases {
        for length in 0..4 {
            let mut reader = Reader::new(&input[..length]);
            assert_eq!(reader.i32_be(), Err(WireError::Incomplete));
            assert_eq!(reader.remaining(), &input[..length]);
        }
        let mut reader = Reader::new(&input);
        assert_eq!(reader.i32_be(), Ok(expected));
        assert!(reader.remaining().is_empty());
    }
    let mut reader = Reader::new(&[0xff, 0xff, 0xff, 0xff, 42]);
    assert_eq!(reader.i32_be(), Ok(-1));
    assert_eq!(reader.remaining(), &[42]);
}

#[test]
fn fragmentation_and_coalescing_preserve_frame_boundaries() -> Result<(), WireError> {
    let bytes = [3, 1, 0xaa, 0xbb, 1, 2];
    for end in 0..4 {
        assert_eq!(frame::decode_uncompressed(&bytes[..end], LIMITS)?, None);
    }
    let first = frame::decode_uncompressed(&bytes, LIMITS)?.ok_or(WireError::Incomplete)?;
    assert_eq!(
        (first.id, first.payload, first.consumed),
        (1, &[0xaa, 0xbb][..], 4)
    );
    let second = frame::decode_uncompressed(&bytes[first.consumed..], LIMITS)?
        .ok_or(WireError::Incomplete)?;
    assert_eq!(
        (second.id, second.payload, second.consumed),
        (2, &[][..], 2)
    );
    assert_eq!(
        frame::encode_uncompressed(1, &[0xaa, 0xbb], LIMITS)?,
        bytes[..4]
    );
    Ok(())
}

#[test]
fn frame_rejects_bad_headers_before_body_allocation() {
    assert_eq!(
        frame::decode_uncompressed(&[17], LIMITS),
        Err(WireError::LimitExceeded)
    );
    assert_eq!(
        frame::decode_uncompressed(&[0], LIMITS),
        Err(WireError::EmptyFrame)
    );
    assert_eq!(
        frame::decode_uncompressed(
            &[0xff, 0xff, 0xff, 0xff, 0x0f],
            FrameLimits {
                maximum_length_prefix_bytes: 5,
                ..LIMITS
            }
        ),
        Err(WireError::NegativeLength)
    );
    assert_eq!(
        frame::decode_uncompressed(&[1, 0x80], LIMITS),
        Err(WireError::TruncatedPacketId)
    );
    assert_eq!(
        frame::decode_uncompressed(&[5, 0xff, 0xff, 0xff, 0xff, 0x0f], LIMITS),
        Err(WireError::InvalidPacketId)
    );
    assert_eq!(
        frame::encode_uncompressed(0, &[0; 16], LIMITS),
        Err(WireError::LimitExceeded)
    );
    assert_eq!(
        frame::decode_uncompressed(&[0x80; 3], LIMITS),
        Err(WireError::LimitExceeded)
    );
}

#[test]
fn resolved_profile_enforces_three_byte_framing() -> Result<(), ProfileError> {
    let limits = profile::resolve(Target::Java26_3)?.frame_limits();
    assert_eq!(limits.maximum_body_bytes, 2_097_151);
    assert_eq!(limits.maximum_length_prefix_bytes, 3);
    assert_eq!(
        frame::decode_uncompressed(&[0x80; 3], limits),
        Err(WireError::LimitExceeded)
    );
    Ok(())
}
