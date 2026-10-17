use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_world::snapshot::{CodecError, SnapshotLimits, decode_snapshot, encode_snapshot};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

fn limits() -> SnapshotLimits {
    SnapshotLimits {
        maximum_bytes: 1024,
        maximum_entries: 16,
    }
}

fn local(x: u8, y: i32, z: u8) -> LocalBlockPos {
    LocalBlockPos { x, y, z }
}

fn sample() -> ChunkSnapshot {
    ChunkSnapshot {
        position: ChunkPos {
            x: i32::MIN,
            z: i32::MAX,
        },
        default_state: BlockState(5),
        entries: vec![
            (local(0, i32::MIN, 15), BlockState(0)),
            (local(0, -1, 0), BlockState(u32::MAX)),
            (local(0, i32::MAX, 1), BlockState(3)),
            (local(15, 0, 15), BlockState(4)),
        ],
    }
}

#[test]
fn full_domains_round_trip_in_signed_tuple_order() -> Result<(), CodecError> {
    let input = sample();
    let bytes = encode_snapshot(&input, limits())?;
    assert_eq!(bytes.len(), 64);
    assert_eq!(decode_snapshot(&bytes, limits())?, input);
    assert_eq!(&bytes[25..29], &i32::MIN.to_be_bytes());
    assert_eq!(&bytes[40..44], &u32::MAX.to_be_bytes());
    Ok(())
}

#[test]
fn empty_snapshot_has_exact_original_header() -> Result<(), CodecError> {
    let input = ChunkSnapshot {
        position: ChunkPos { x: -1, z: 16 },
        default_state: BlockState(u32::MAX),
        entries: vec![],
    };
    let exact = SnapshotLimits {
        maximum_bytes: 24,
        maximum_entries: 0,
    };
    let bytes = encode_snapshot(&input, exact)?;
    let expected = [
        b'I', b'L', b'C', b'S', 0, 1, 0, 0, 255, 255, 255, 255, 0, 0, 0, 16, 255, 255, 255, 255, 0,
        0, 0, 0,
    ];
    assert_eq!(bytes, expected);
    assert_eq!(decode_snapshot(&expected, exact)?, input);
    Ok(())
}

#[test]
fn all_truncated_prefixes_and_trailing_bytes_are_rejected() -> Result<(), CodecError> {
    let bytes = encode_snapshot(&sample(), limits())?;
    for end in 0..bytes.len() {
        let expected = if end < 24 {
            CodecError::Truncated
        } else {
            CodecError::LengthMismatch {
                expected: 64,
                actual: end,
            }
        };
        assert_eq!(decode_snapshot(&bytes[..end], limits()), Err(expected));
    }
    let mut trailing = bytes.clone();
    trailing.push(0);
    assert_eq!(
        decode_snapshot(&trailing, limits()),
        Err(CodecError::LengthMismatch {
            expected: 64,
            actual: 65
        })
    );
    let mut changed_count = bytes;
    changed_count[20..24].copy_from_slice(&3_u32.to_be_bytes());
    assert_eq!(
        decode_snapshot(&changed_count, limits()),
        Err(CodecError::LengthMismatch {
            expected: 54,
            actual: 64
        })
    );
    Ok(())
}

#[test]
fn unknown_header_identifiers_are_rejected() -> Result<(), CodecError> {
    let bytes = encode_snapshot(&sample(), limits())?;
    let mut magic = bytes.clone();
    magic[0] = b'X';
    assert_eq!(
        decode_snapshot(&magic, limits()),
        Err(CodecError::InvalidMagic)
    );
    let mut version = bytes.clone();
    version[4..6].copy_from_slice(&2_u16.to_be_bytes());
    assert_eq!(
        decode_snapshot(&version, limits()),
        Err(CodecError::UnsupportedVersion { version: 2 })
    );
    let mut flags = bytes;
    flags[6..8].copy_from_slice(&1_u16.to_be_bytes());
    assert_eq!(
        decode_snapshot(&flags, limits()),
        Err(CodecError::UnsupportedFlags { flags: 1 })
    );
    Ok(())
}

#[test]
fn limits_reject_before_untrusted_count_allocation() -> Result<(), CodecError> {
    let input = sample();
    let bytes = encode_snapshot(&input, limits())?;
    let short_bytes = SnapshotLimits {
        maximum_bytes: 63,
        maximum_entries: 4,
    };
    let short_entries = SnapshotLimits {
        maximum_bytes: 64,
        maximum_entries: 3,
    };
    assert_eq!(
        encode_snapshot(&input, short_bytes),
        Err(CodecError::ByteLimit)
    );
    assert_eq!(
        decode_snapshot(&bytes, short_bytes),
        Err(CodecError::ByteLimit)
    );
    assert_eq!(
        encode_snapshot(&input, short_entries),
        Err(CodecError::EntryLimit)
    );
    assert_eq!(
        decode_snapshot(&bytes, short_entries),
        Err(CodecError::EntryLimit)
    );
    let exact = SnapshotLimits {
        maximum_bytes: 64,
        maximum_entries: 4,
    };
    assert_eq!(decode_snapshot(&bytes, exact)?, input);
    let mut hostile = bytes[..24].to_vec();
    hostile[20..24].copy_from_slice(&u32::MAX.to_be_bytes());
    assert_eq!(
        decode_snapshot(&hostile, limits()),
        Err(CodecError::EntryLimit)
    );
    let zero = SnapshotLimits {
        maximum_bytes: 0,
        maximum_entries: 0,
    };
    assert_eq!(decode_snapshot(&[], zero), Err(CodecError::Truncated));
    Ok(())
}

#[test]
fn encoder_rejects_hostile_entries_without_sorting_or_mutation() {
    let mut unordered = sample();
    unordered.entries.swap(0, 1);
    let before = unordered.clone();
    assert_eq!(
        encode_snapshot(&unordered, limits()),
        Err(CodecError::NonCanonicalOrder {
            position: local(0, i32::MIN, 15)
        })
    );
    assert_eq!(unordered, before);
    let mut duplicate = sample();
    duplicate.entries[1] = duplicate.entries[0];
    assert_eq!(
        encode_snapshot(&duplicate, limits()),
        Err(CodecError::DuplicateEntry {
            position: local(0, i32::MIN, 15)
        })
    );
    for invalid in [local(16, 0, 0), local(0, 0, 255)] {
        let mut input = sample();
        input.entries[0].0 = invalid;
        assert_eq!(
            encode_snapshot(&input, limits()),
            Err(CodecError::InvalidLocalCoordinate { position: invalid })
        );
    }
    let mut redundant = sample();
    redundant.entries[0].1 = redundant.default_state;
    assert_eq!(
        encode_snapshot(&redundant, limits()),
        Err(CodecError::RedundantDefaultEntry {
            position: local(0, i32::MIN, 15)
        })
    );
}

#[test]
fn decoder_rejects_corrupted_entries_independently() -> Result<(), CodecError> {
    let bytes = encode_snapshot(&sample(), limits())?;
    let mut bad_x = bytes.clone();
    bad_x[24] = 16;
    assert_eq!(
        decode_snapshot(&bad_x, limits()),
        Err(CodecError::InvalidLocalCoordinate {
            position: local(16, i32::MIN, 15)
        })
    );
    let mut bad_z = bytes.clone();
    bad_z[29] = 16;
    assert_eq!(
        decode_snapshot(&bad_z, limits()),
        Err(CodecError::InvalidLocalCoordinate {
            position: local(0, i32::MIN, 16)
        })
    );
    let mut redundant = bytes.clone();
    redundant[30..34].copy_from_slice(&5_u32.to_be_bytes());
    assert_eq!(
        decode_snapshot(&redundant, limits()),
        Err(CodecError::RedundantDefaultEntry {
            position: local(0, i32::MIN, 15)
        })
    );
    let mut duplicate = bytes.clone();
    duplicate[34..40].copy_from_slice(&bytes[24..30]);
    assert_eq!(
        decode_snapshot(&duplicate, limits()),
        Err(CodecError::DuplicateEntry {
            position: local(0, i32::MIN, 15)
        })
    );
    let mut descending = bytes.clone();
    descending[24..34].copy_from_slice(&bytes[34..44]);
    descending[34..44].copy_from_slice(&bytes[24..34]);
    assert_eq!(
        decode_snapshot(&descending, limits()),
        Err(CodecError::NonCanonicalOrder {
            position: local(0, i32::MIN, 15)
        })
    );
    let mut nonadjacent_duplicate = bytes.clone();
    nonadjacent_duplicate[44..50].copy_from_slice(&bytes[24..30]);
    assert_eq!(
        decode_snapshot(&nonadjacent_duplicate, limits()),
        Err(CodecError::NonCanonicalOrder {
            position: local(0, i32::MIN, 15)
        })
    );
    Ok(())
}
