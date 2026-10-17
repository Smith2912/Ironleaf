//! Independent original slab fixtures, using fictional opaque state identities.
use ironleaf_model::{BlockPos, BlockState, BlockWorld, ChunkPos};
use ironleaf_world::{
    ChunkStore, LocalBlockPos,
    flat::{FlatCredits, FlatError, FlatLimits, FlatSpec, initialize_flat_chunk},
    snapshot::{SnapshotLimits, decode_snapshot, encode_snapshot},
};

const LIMITS: FlatLimits = FlatLimits {
    maximum_cells: 4096,
    maximum_entries: 4096,
};
fn spec(height: u8) -> FlatSpec {
    FlatSpec {
        position: ChunkPos { x: -1, z: 1 },
        base_y: -8,
        height,
        default_state: BlockState(u32::MAX),
        fill_state: BlockState(17),
    }
}
fn credits() -> FlatCredits {
    FlatCredits {
        cells: 4096,
        entries: 4096,
    }
}

#[test]
fn full_slab_has_exact_canonical_geometry_and_credit_debit() -> Result<(), FlatError> {
    let mut budget = credits();
    let output = initialize_flat_chunk(spec(16), LIMITS, &mut budget)?;
    assert_eq!(output.cells, 4096);
    assert_eq!(output.snapshot.position, spec(16).position);
    assert_eq!(output.snapshot.default_state, BlockState(u32::MAX));
    assert_eq!(
        budget,
        FlatCredits {
            cells: 0,
            entries: 0
        }
    );
    let entries = &output.snapshot.entries;
    assert_eq!(entries.len(), 4096);
    for x in 0..16u8 {
        for y in -8..8 {
            for z in 0..16u8 {
                let index = usize::from(x) * 256 + (y + 8) as usize * 16 + usize::from(z);
                assert_eq!(entries[index], (LocalBlockPos { x, y, z }, BlockState(17)));
            }
        }
    }
    assert!(entries.windows(2).all(|pair| pair[0].0 < pair[1].0));
    Ok(())
}

#[test]
fn empty_and_default_alias_preserve_sparse_semantics() -> Result<(), FlatError> {
    let mut budget = credits();
    let empty = initialize_flat_chunk(spec(0), LIMITS, &mut budget)?;
    assert_eq!(empty.cells, 0);
    assert!(empty.snapshot.entries.is_empty());
    assert_eq!(budget, credits());
    let mut zero = FlatCredits {
        cells: 0,
        entries: 0,
    };
    let empty_with_no_capacity = initialize_flat_chunk(
        FlatSpec {
            base_y: i32::MAX,
            ..spec(0)
        },
        FlatLimits {
            maximum_cells: 0,
            maximum_entries: 0,
        },
        &mut zero,
    )?;
    assert_eq!(empty_with_no_capacity, empty);
    assert_eq!(
        zero,
        FlatCredits {
            cells: 0,
            entries: 0
        }
    );
    let alias = FlatSpec {
        fill_state: spec(16).default_state,
        ..spec(16)
    };
    let output = initialize_flat_chunk(
        alias,
        FlatLimits {
            maximum_entries: 0,
            ..LIMITS
        },
        &mut budget,
    )?;
    assert_eq!(output.cells, 4096);
    assert!(output.snapshot.entries.is_empty());
    assert_eq!(
        budget,
        FlatCredits {
            cells: 0,
            entries: 4096
        }
    );
    Ok(())
}

#[test]
fn repeated_calls_share_finite_credits_without_partial_last_debit() -> Result<(), FlatError> {
    let mut budget = FlatCredits {
        cells: 512,
        entries: 512,
    };
    let first = initialize_flat_chunk(spec(1), LIMITS, &mut budget)?;
    assert_eq!(
        budget,
        FlatCredits {
            cells: 256,
            entries: 256
        }
    );
    assert_eq!(initialize_flat_chunk(spec(1), LIMITS, &mut budget)?, first);
    assert_eq!(
        budget,
        FlatCredits {
            cells: 0,
            entries: 0
        }
    );
    assert_eq!(
        initialize_flat_chunk(spec(1), LIMITS, &mut budget),
        Err(FlatError::WorkLimit)
    );
    assert_eq!(
        budget,
        FlatCredits {
            cells: 0,
            entries: 0
        }
    );
    Ok(())
}

#[test]
fn exact_horizontal_and_vertical_extremes_are_representable() -> Result<(), String> {
    for base_y in [i32::MIN, i32::MAX - 15] {
        let original = FlatSpec {
            position: ChunkPos {
                x: -134_217_728,
                z: 134_217_727,
            },
            base_y,
            ..spec(16)
        };
        let output = initialize_flat_chunk(original, LIMITS, &mut credits())
            .map_err(|error| format!("{error:?}"))?;
        assert_eq!(
            output
                .snapshot
                .entries
                .first()
                .ok_or("missing first cell")?
                .0
                .y,
            base_y
        );
        assert_eq!(
            output
                .snapshot
                .entries
                .last()
                .ok_or("missing last cell")?
                .0
                .y,
            base_y + 15
        );
    }
    let last_y = initialize_flat_chunk(
        FlatSpec {
            base_y: i32::MAX,
            ..spec(1)
        },
        LIMITS,
        &mut credits(),
    )
    .map_err(|error| format!("{error:?}"))?;
    assert!(
        last_y
            .snapshot
            .entries
            .iter()
            .all(|(position, _)| position.y == i32::MAX)
    );
    Ok(())
}

#[test]
fn malformed_bounds_and_insufficient_limits_leave_credits_unchanged() {
    let cases = [
        (spec(17), LIMITS, credits(), FlatError::InvalidHeight),
        (
            spec(1),
            FlatLimits {
                maximum_cells: 4097,
                ..LIMITS
            },
            credits(),
            FlatError::InvalidLimits,
        ),
        (
            spec(1),
            FlatLimits {
                maximum_entries: 4097,
                ..LIMITS
            },
            credits(),
            FlatError::InvalidLimits,
        ),
        (
            spec(1),
            FlatLimits {
                maximum_cells: 255,
                ..LIMITS
            },
            credits(),
            FlatError::CellLimit,
        ),
        (
            spec(1),
            FlatLimits {
                maximum_entries: 255,
                ..LIMITS
            },
            credits(),
            FlatError::EntryLimit,
        ),
        (
            spec(1),
            LIMITS,
            FlatCredits {
                cells: 255,
                ..credits()
            },
            FlatError::WorkLimit,
        ),
        (
            spec(1),
            LIMITS,
            FlatCredits {
                entries: 255,
                ..credits()
            },
            FlatError::WorkLimit,
        ),
        (
            FlatSpec {
                base_y: i32::MAX,
                ..spec(2)
            },
            LIMITS,
            credits(),
            FlatError::CoordinateOverflow,
        ),
        (
            FlatSpec {
                position: ChunkPos {
                    x: -134_217_729,
                    z: 0,
                },
                ..spec(0)
            },
            LIMITS,
            credits(),
            FlatError::CoordinateOverflow,
        ),
        (
            FlatSpec {
                position: ChunkPos {
                    x: 0,
                    z: 134_217_728,
                },
                ..spec(1)
            },
            LIMITS,
            credits(),
            FlatError::CoordinateOverflow,
        ),
    ];
    for (original, limits, mut budget, expected) in cases {
        let before = budget;
        assert_eq!(
            initialize_flat_chunk(original, limits, &mut budget),
            Err(expected)
        );
        assert_eq!(budget, before);
    }
}

#[test]
fn slab_roundtrips_codec_and_restores_real_negative_global_cells() -> Result<(), String> {
    let output = initialize_flat_chunk(spec(2), LIMITS, &mut credits())
        .map_err(|error| format!("{error:?}"))?;
    let codec_limits = SnapshotLimits {
        maximum_entries: 512,
        maximum_bytes: 5144,
    };
    let encoded =
        encode_snapshot(&output.snapshot, codec_limits).map_err(|error| format!("{error:?}"))?;
    let decoded = decode_snapshot(&encoded, codec_limits).map_err(|error| format!("{error:?}"))?;
    assert_eq!(decoded, output.snapshot);
    let mut store = ChunkStore::new(spec(2).default_state, 1, 512);
    store
        .restore_chunk(&decoded)
        .map_err(|error| format!("{error:?}"))?;
    for x in -16..0 {
        for z in 16..32 {
            for y in -8..-6 {
                assert_eq!(store.block(BlockPos { x, y, z }), Ok(BlockState(17)));
            }
            assert_eq!(
                store.block(BlockPos { x, y: -9, z }),
                Ok(BlockState(u32::MAX))
            );
            assert_eq!(
                store.block(BlockPos { x, y: -6, z }),
                Ok(BlockState(u32::MAX))
            );
        }
    }
    assert_eq!(
        store.snapshot_chunk(decoded.position),
        Some(decoded.clone())
    );
    // Failed later admission cannot overwrite the successfully restored owner.
    let too_large = initialize_flat_chunk(spec(3), LIMITS, &mut credits())
        .map_err(|error| format!("{error:?}"))?;
    assert!(store.restore_chunk(&too_large.snapshot).is_err());
    assert_eq!(store.snapshot_chunk(decoded.position), Some(decoded));
    Ok(())
}
