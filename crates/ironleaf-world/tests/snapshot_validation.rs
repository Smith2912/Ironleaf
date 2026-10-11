//! Pure validation fixtures for the original internal ILCS format.
use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_world::{
    ChunkSnapshot, LocalBlockPos,
    snapshot::{
        CodecError, SnapshotLimits, decode_snapshot, encode_snapshot, validate_encoded_snapshot,
        validate_snapshot,
    },
};
const LIMITS: SnapshotLimits = SnapshotLimits {
    maximum_bytes: 44,
    maximum_entries: 2,
};
fn snapshot() -> ChunkSnapshot {
    ChunkSnapshot {
        position: ChunkPos { x: -1, z: i32::MAX },
        default_state: BlockState(u32::MAX),
        entries: vec![
            (
                LocalBlockPos {
                    x: 0,
                    y: i32::MIN,
                    z: 15,
                },
                BlockState(0),
            ),
            (
                LocalBlockPos {
                    x: 15,
                    y: i32::MAX,
                    z: 0,
                },
                BlockState(17),
            ),
        ],
    }
}

#[test]
fn validators_agree_on_exact_sizes_and_codec_roundtrip() -> Result<(), CodecError> {
    let input = snapshot();
    assert_eq!(validate_snapshot(&input, LIMITS)?, 44);
    let bytes = encode_snapshot(&input, LIMITS)?;
    validate_encoded_snapshot(&bytes, LIMITS)?;
    assert_eq!(decode_snapshot(&bytes, LIMITS)?, input);
    let empty = ChunkSnapshot {
        entries: vec![],
        ..snapshot()
    };
    assert_eq!(validate_snapshot(&empty, LIMITS)?, 24);
    validate_encoded_snapshot(&encode_snapshot(&empty, LIMITS)?, LIMITS)?;
    Ok(())
}

#[test]
fn owned_validation_rejects_late_malformed_entries_without_mutation() {
    for (position, state, expected) in [
        (
            LocalBlockPos { x: 16, y: 0, z: 0 },
            BlockState(17),
            CodecError::InvalidLocalCoordinate {
                position: LocalBlockPos { x: 16, y: 0, z: 0 },
            },
        ),
        (
            LocalBlockPos { x: 15, y: 0, z: 0 },
            BlockState(u32::MAX),
            CodecError::RedundantDefaultEntry {
                position: LocalBlockPos { x: 15, y: 0, z: 0 },
            },
        ),
        (
            LocalBlockPos {
                x: 0,
                y: i32::MIN,
                z: 15,
            },
            BlockState(17),
            CodecError::DuplicateEntry {
                position: LocalBlockPos {
                    x: 0,
                    y: i32::MIN,
                    z: 15,
                },
            },
        ),
        (
            LocalBlockPos {
                x: 0,
                y: i32::MIN,
                z: 0,
            },
            BlockState(17),
            CodecError::NonCanonicalOrder {
                position: LocalBlockPos {
                    x: 0,
                    y: i32::MIN,
                    z: 0,
                },
            },
        ),
    ] {
        let mut input = snapshot();
        input.entries[1] = (position, state);
        let before = input.clone();
        assert_eq!(validate_snapshot(&input, LIMITS), Err(expected));
        assert_eq!(encode_snapshot(&input, LIMITS), Err(expected));
        assert_eq!(input, before);
    }
}

#[test]
fn byte_validation_matches_decoder_for_late_corruption_and_all_prefixes() -> Result<(), CodecError>
{
    let bytes = encode_snapshot(&snapshot(), LIMITS)?;
    for end in 0..bytes.len() {
        assert_eq!(
            validate_encoded_snapshot(&bytes[..end], LIMITS).err(),
            decode_snapshot(&bytes[..end], LIMITS).err()
        );
        assert!(validate_encoded_snapshot(&bytes[..end], LIMITS).is_err());
    }
    let mut malformed = Vec::new();
    let mut local = bytes.clone();
    local[34] = 16;
    malformed.push(local);
    let mut redundant = bytes.clone();
    redundant[40..44].copy_from_slice(&u32::MAX.to_be_bytes());
    malformed.push(redundant);
    let mut duplicate = bytes.clone();
    duplicate[34..40].copy_from_slice(&bytes[24..30]);
    malformed.push(duplicate);
    let mut reverse = bytes.clone();
    reverse[24..34].copy_from_slice(&bytes[34..44]);
    reverse[34..44].copy_from_slice(&bytes[24..34]);
    malformed.push(reverse);
    let mut magic = bytes.clone();
    magic[0] = 0;
    malformed.push(magic);
    let mut version = bytes.clone();
    version[5] = 2;
    malformed.push(version);
    let mut flags = bytes.clone();
    flags[7] = 1;
    malformed.push(flags);
    let mut count = bytes.clone();
    count[20..24].copy_from_slice(&3u32.to_be_bytes());
    malformed.push(count);
    for input in malformed {
        let result = validate_encoded_snapshot(&input, LIMITS);
        assert!(result.is_err());
        assert_eq!(result.err(), decode_snapshot(&input, LIMITS).err());
    }
    assert_eq!(
        validate_snapshot(
            &snapshot(),
            SnapshotLimits {
                maximum_entries: 1,
                ..LIMITS
            }
        ),
        Err(CodecError::EntryLimit)
    );
    assert_eq!(
        validate_encoded_snapshot(
            &bytes,
            SnapshotLimits {
                maximum_bytes: 43,
                ..LIMITS
            }
        ),
        Err(CodecError::ByteLimit)
    );
    Ok(())
}
