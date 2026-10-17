use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_nbt::{
    NbtError, NbtLimits, RootMode,
    views::{ValueView, view_exact},
};
use ironleaf_storage::{RecordError, RecordLimits, read_chunk_record, write_chunk_record};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

fn limits() -> RecordLimits {
    RecordLimits {
        maximum_bytes: 1024,
        maximum_entries: 8,
    }
}
fn sample() -> ChunkSnapshot {
    ChunkSnapshot {
        position: ChunkPos {
            x: i32::MIN,
            z: i32::MAX,
        },
        default_state: BlockState(7),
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
                BlockState(u32::MAX),
            ),
        ],
    }
}
fn encoded(snapshot: &ChunkSnapshot, mode: RootMode) -> Result<Vec<u8>, RecordError> {
    let mut buffer = [0xa5; 1024];
    let size = write_chunk_record(snapshot, mode, limits(), &mut buffer)?;
    Ok(buffer[..size].to_vec())
}

#[test]
fn round_trip_exact_sizes_tail_and_typed_views() -> Result<(), String> {
    let input = sample();
    for (mode, base) in [(RootMode::UnnamedNetwork, 86), (RootMode::NamedFile, 101)] {
        let mut buffer = [0xa5; 1024];
        let size = write_chunk_record(&input, mode, limits(), &mut buffer)
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(size, base + 90);
        assert!(buffer[size..].iter().all(|&byte| byte == 0xa5));
        assert_eq!(
            read_chunk_record(&buffer[..size], mode, limits()).map_err(|e| format!("{e:?}"))?,
            input
        );
        let root = view_exact(
            &buffer[..size],
            mode,
            NbtLimits {
                maximum_bytes: 1024,
                maximum_depth: 4,
                maximum_tags: 16,
                maximum_collection_length: 5,
                maximum_string_bytes: 13,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        assert_eq!(root.tag_count, 16);
        let ValueView::Compound(compound) = root.value else {
            return Err("compound expected".into());
        };
        assert_eq!(
            compound.find_unique(b"schemaVersion"),
            Ok(Some(ValueView::Int(1)))
        );
        assert_eq!(
            compound.find_unique(b"chunkX"),
            Ok(Some(ValueView::Int(i32::MIN)))
        );
        assert_eq!(
            compound.find_unique(b"defaultState"),
            Ok(Some(ValueView::Long(7)))
        );
    }
    Ok(())
}

#[test]
fn empty_records_are_valid_at_exact_zero_entry_limits() -> Result<(), RecordError> {
    let input = ChunkSnapshot {
        entries: vec![],
        ..sample()
    };
    for (mode, size) in [(RootMode::UnnamedNetwork, 86), (RootMode::NamedFile, 101)] {
        let limits = RecordLimits {
            maximum_bytes: size,
            maximum_entries: 0,
        };
        let mut output = [0xff; 101];
        assert_eq!(write_chunk_record(&input, mode, limits, &mut output)?, size);
        assert_eq!(read_chunk_record(&output[..size], mode, limits)?, input);
        assert_eq!(output[size..], vec![0xff; 101 - size]);
    }
    Ok(())
}

#[test]
fn all_truncation_prefixes_and_trailing_data_are_rejected() -> Result<(), RecordError> {
    for mode in [RootMode::NamedFile, RootMode::UnnamedNetwork] {
        let bytes = encoded(&sample(), mode)?;
        for end in 0..bytes.len() {
            assert!(read_chunk_record(&bytes[..end], mode, limits()).is_err());
        }
        let mut trailing = bytes;
        trailing.push(0);
        assert_eq!(
            read_chunk_record(&trailing, mode, limits()),
            Err(RecordError::Nbt(NbtError::TrailingData))
        );
    }
    Ok(())
}

#[test]
fn root_modes_names_and_schema_identity_are_strict() -> Result<(), RecordError> {
    let empty = ChunkSnapshot {
        entries: vec![],
        ..sample()
    };
    let bytes = encoded(&empty, RootMode::NamedFile)?;
    let mut wrong_name = bytes.clone();
    wrong_name[3] = b'X';
    assert_eq!(
        read_chunk_record(&wrong_name, RootMode::NamedFile, limits()),
        Err(RecordError::InvalidRootName)
    );
    assert!(read_chunk_record(&bytes, RootMode::UnnamedNetwork, limits()).is_err());
    let bytes = encoded(&empty, RootMode::UnnamedNetwork)?;
    assert!(read_chunk_record(&bytes, RootMode::NamedFile, limits()).is_err());
    let mut version = bytes.clone();
    version[17..21].copy_from_slice(&2_i32.to_be_bytes());
    assert_eq!(
        read_chunk_record(&version, RootMode::UnnamedNetwork, limits()),
        Err(RecordError::UnsupportedVersion)
    );
    assert_eq!(
        read_chunk_record(&[1, 0], RootMode::UnnamedNetwork, limits()),
        Err(RecordError::InvalidRoot)
    );
    Ok(())
}

#[test]
fn arbitrary_field_order_is_accepted_without_sorting_entry_order() -> Result<(), RecordError> {
    let input = ChunkSnapshot {
        entries: vec![sample().entries[0]],
        ..sample()
    };
    let bytes = encoded(&input, RootMode::UnnamedNetwork)?;
    let mut reordered = vec![10];
    reordered.extend_from_slice(&bytes[70..85]); // entries list header
    reordered.extend_from_slice(&bytes[113..129]); // entry state
    reordered.extend_from_slice(&bytes[103..113]); // localZ
    reordered.extend_from_slice(&bytes[95..103]); // y
    reordered.extend_from_slice(&bytes[85..95]); // localX
    reordered.push(0); // entry End
    reordered.extend_from_slice(&bytes[47..70]); // defaultState
    reordered.extend_from_slice(&bytes[34..47]); // chunkZ
    reordered.extend_from_slice(&bytes[21..34]); // chunkX
    reordered.extend_from_slice(&bytes[1..21]); // schemaVersion
    reordered.push(0); // root End
    assert_eq!(
        read_chunk_record(&reordered, RootMode::UnnamedNetwork, limits())?,
        input
    );
    Ok(())
}

#[test]
fn unknown_duplicate_missing_and_wrong_type_root_fields_are_rejected() -> Result<(), RecordError> {
    let empty = ChunkSnapshot {
        entries: vec![],
        ..sample()
    };
    let bytes = encoded(&empty, RootMode::UnnamedNetwork)?;
    let mut unknown = bytes.clone();
    unknown[24] = b'X'; // chunkX name, same length
    assert_eq!(
        read_chunk_record(&unknown, RootMode::UnnamedNetwork, limits()),
        Err(RecordError::UnknownField)
    );
    let mut duplicate = bytes.clone();
    duplicate[42] = b'X'; // chunkZ -> chunkX
    assert_eq!(
        read_chunk_record(&duplicate, RootMode::UnnamedNetwork, limits()),
        Err(RecordError::DuplicateField)
    );
    let mut missing = vec![10];
    missing.extend_from_slice(&bytes[21..]); // remove schemaVersion
    assert_eq!(
        read_chunk_record(&missing, RootMode::UnnamedNetwork, limits()),
        Err(RecordError::MissingField)
    );
    let mut wrong_type = bytes;
    wrong_type[21] = 5; // Float same-width chunkX
    assert_eq!(
        read_chunk_record(&wrong_type, RootMode::UnnamedNetwork, limits()),
        Err(RecordError::InvalidType)
    );
    Ok(())
}

#[test]
fn entry_fields_ranges_and_nondefault_policy_are_strict() -> Result<(), RecordError> {
    let input = ChunkSnapshot {
        entries: vec![sample().entries[0]],
        ..sample()
    };
    let bytes = encoded(&input, RootMode::UnnamedNetwork)?;
    for value in [16, 255] {
        let mut invalid = bytes.clone();
        invalid[94] = value;
        assert_eq!(
            read_chunk_record(&invalid, RootMode::UnnamedNetwork, limits()),
            Err(RecordError::InvalidLocalCoordinate)
        );
    }
    for value in [-1_i64, i64::from(u32::MAX) + 1] {
        let mut invalid = bytes.clone();
        invalid[121..129].copy_from_slice(&value.to_be_bytes());
        assert_eq!(
            read_chunk_record(&invalid, RootMode::UnnamedNetwork, limits()),
            Err(RecordError::InvalidRange)
        );
        invalid = bytes.clone();
        invalid[62..70].copy_from_slice(&value.to_be_bytes());
        assert_eq!(
            read_chunk_record(&invalid, RootMode::UnnamedNetwork, limits()),
            Err(RecordError::InvalidRange)
        );
    }
    let mut redundant = bytes.clone();
    redundant[121..129].copy_from_slice(&7_i64.to_be_bytes());
    assert_eq!(
        read_chunk_record(&redundant, RootMode::UnnamedNetwork, limits()),
        Err(RecordError::RedundantDefaultEntry)
    );
    let mut unknown = bytes.clone();
    unknown[88] = b'X';
    assert_eq!(
        read_chunk_record(&unknown, RootMode::UnnamedNetwork, limits()),
        Err(RecordError::UnknownField)
    );
    let mut duplicate = bytes.clone();
    duplicate[111] = b'X'; // localZ -> localX
    assert_eq!(
        read_chunk_record(&duplicate, RootMode::UnnamedNetwork, limits()),
        Err(RecordError::DuplicateField)
    );
    let mut missing = bytes[..113].to_vec();
    missing.extend_from_slice(&bytes[129..]);
    assert_eq!(
        read_chunk_record(&missing, RootMode::UnnamedNetwork, limits()),
        Err(RecordError::MissingField)
    );
    let mut wrong_type = bytes;
    wrong_type[95] = 5;
    assert_eq!(
        read_chunk_record(&wrong_type, RootMode::UnnamedNetwork, limits()),
        Err(RecordError::InvalidType)
    );
    Ok(())
}

#[test]
fn negative_list_count_and_wrong_element_type_are_rejected() -> Result<(), RecordError> {
    let empty = ChunkSnapshot {
        entries: vec![],
        ..sample()
    };
    let bytes = encoded(&empty, RootMode::UnnamedNetwork)?;
    let mut negative = bytes.clone();
    negative[81..85].copy_from_slice(&(-1_i32).to_be_bytes());
    assert_eq!(
        read_chunk_record(&negative, RootMode::UnnamedNetwork, limits()),
        Err(RecordError::Nbt(NbtError::NegativeLength))
    );
    let mut wrong = bytes;
    wrong[80] = 0;
    assert_eq!(
        read_chunk_record(&wrong, RootMode::UnnamedNetwork, limits()),
        Err(RecordError::InvalidType)
    );
    Ok(())
}

#[test]
fn byte_entry_and_arithmetic_limits_are_independent() -> Result<(), RecordError> {
    let input = sample();
    let bytes = encoded(&input, RootMode::UnnamedNetwork)?;
    assert_eq!(
        read_chunk_record(
            &bytes,
            RootMode::UnnamedNetwork,
            RecordLimits {
                maximum_bytes: bytes.len() - 1,
                ..limits()
            }
        ),
        Err(RecordError::ByteLimit)
    );
    // Independent entry check precedes allocation even for semantically malformed
    // empty compound elements, which fit the derived structural tag budget.
    let empty = ChunkSnapshot {
        entries: vec![],
        ..sample()
    };
    let mut too_many = encoded(&empty, RootMode::UnnamedNetwork)?;
    too_many[81..85].copy_from_slice(&2_i32.to_be_bytes());
    too_many.splice(85..85, [0, 0]);
    assert_eq!(
        read_chunk_record(
            &too_many,
            RootMode::UnnamedNetwork,
            RecordLimits {
                maximum_entries: 1,
                ..limits()
            }
        ),
        Err(RecordError::EntryLimit)
    );
    assert_eq!(
        read_chunk_record(
            &[],
            RootMode::UnnamedNetwork,
            RecordLimits {
                maximum_entries: usize::MAX,
                ..limits()
            }
        ),
        Err(RecordError::SizeOverflow)
    );
    Ok(())
}

#[test]
fn writer_errors_preserve_entire_output_buffer() {
    let input = sample();
    let mut descending = input.clone();
    descending.entries.swap(0, 1);
    let mut duplicate = input.clone();
    duplicate.entries[1] = duplicate.entries[0];
    let mut invalid = input.clone();
    invalid.entries[0].0.z = 16;
    let mut redundant = input.clone();
    redundant.entries[0].1 = redundant.default_state;
    for (snapshot, cap, expected) in [
        (
            input.clone(),
            RecordLimits {
                maximum_entries: 1,
                ..limits()
            },
            RecordError::EntryLimit,
        ),
        (
            input,
            RecordLimits {
                maximum_bytes: 175,
                ..limits()
            },
            RecordError::ByteLimit,
        ),
        (descending, limits(), RecordError::NonCanonicalOrder),
        (duplicate, limits(), RecordError::DuplicateEntry),
        (invalid, limits(), RecordError::InvalidLocalCoordinate),
        (redundant, limits(), RecordError::RedundantDefaultEntry),
    ] {
        let mut output = [0xa5; 256];
        assert_eq!(
            write_chunk_record(&snapshot, RootMode::UnnamedNetwork, cap, &mut output),
            Err(expected)
        );
        assert_eq!(output, [0xa5; 256]);
    }
    let mut too_small = [0xa5; 175];
    assert_eq!(
        write_chunk_record(
            &sample(),
            RootMode::UnnamedNetwork,
            limits(),
            &mut too_small
        ),
        Err(RecordError::OutputTooSmall {
            required: 176,
            available: 175
        })
    );
    assert_eq!(too_small, [0xa5; 175]);
}

#[test]
fn reader_rejects_descending_and_duplicate_entries() -> Result<(), RecordError> {
    let bytes = encoded(&sample(), RootMode::UnnamedNetwork)?;
    let mut descending = bytes.clone();
    descending[85..130].copy_from_slice(&bytes[130..175]);
    descending[130..175].copy_from_slice(&bytes[85..130]);
    assert_eq!(
        read_chunk_record(&descending, RootMode::UnnamedNetwork, limits()),
        Err(RecordError::NonCanonicalOrder)
    );
    let mut duplicate = bytes.clone();
    duplicate[130..175].copy_from_slice(&bytes[85..130]);
    assert_eq!(
        read_chunk_record(&duplicate, RootMode::UnnamedNetwork, limits()),
        Err(RecordError::DuplicateEntry)
    );
    Ok(())
}
