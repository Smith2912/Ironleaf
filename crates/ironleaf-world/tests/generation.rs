//! Original internal terrain contract fixtures; no vanilla expected chunks.
use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_world::{
    LocalBlockPos,
    generation::{GenerationError, GenerationLimits, GenerationSpec, generate_chunk},
};
const LIMITS: GenerationLimits = GenerationLimits {
    maximum_samples: 256,
    maximum_draws: 256,
    maximum_entries: 768,
};
fn spec() -> GenerationSpec {
    GenerationSpec {
        position: ChunkPos { x: 0, z: 0 },
        seed: 0,
        minimum_y: -3,
        maximum_y: 0,
        default_state: BlockState(0),
        fill_state: BlockState(7),
    }
}

#[test]
fn original_origin_column_has_manual_height_and_repeat_is_exact() -> Result<(), GenerationError> {
    let output = generate_chunk(spec(), LIMITS)?;
    assert_eq!(output.samples, 256);
    assert_eq!(output.draws, 256);
    assert_eq!(output, generate_chunk(spec(), LIMITS)?);
    // Mix(seed0,x0,z0)=0. Hand LCG state205749139540596 ->next31=1569741360.
    // Power bound4 takes its top2bits=2, so origin fills exactly y=-3,-2.
    let column = output
        .snapshot
        .entries
        .iter()
        .filter(|(position, _)| position.x == 0 && position.z == 0)
        .copied()
        .collect::<Vec<_>>();
    assert_eq!(
        column,
        [
            (LocalBlockPos { x: 0, y: -3, z: 0 }, BlockState(7)),
            (LocalBlockPos { x: 0, y: -2, z: 0 }, BlockState(7))
        ]
    );
    assert!(
        output
            .snapshot
            .entries
            .windows(2)
            .all(|pair| pair[0].0 < pair[1].0)
    );
    assert!(
        output
            .snapshot
            .entries
            .iter()
            .all(|(position, state)| position.x < 16
                && position.z < 16
                && (-3..0).contains(&position.y)
                && *state == BlockState(7))
    );
    Ok(())
}

#[test]
fn exact_and_reduced_sample_draw_entry_caps_apply_before_publication() -> Result<(), GenerationError>
{
    let output = generate_chunk(spec(), LIMITS)?;
    let count = output.snapshot.entries.len();
    assert!(count > 0);
    assert_eq!(
        generate_chunk(
            spec(),
            GenerationLimits {
                maximum_samples: 255,
                ..LIMITS
            }
        ),
        Err(GenerationError::SampleLimit)
    );
    assert_eq!(
        generate_chunk(
            spec(),
            GenerationLimits {
                maximum_draws: 255,
                ..LIMITS
            }
        ),
        Err(GenerationError::DrawLimit)
    );
    assert_eq!(
        generate_chunk(
            spec(),
            GenerationLimits {
                maximum_entries: count,
                ..LIMITS
            }
        )?,
        output
    );
    assert_eq!(
        generate_chunk(
            spec(),
            GenerationLimits {
                maximum_entries: count - 1,
                ..LIMITS
            }
        ),
        Err(GenerationError::EntryLimit)
    );
    assert_eq!(
        generate_chunk(
            spec(),
            GenerationLimits {
                maximum_entries: 0,
                ..LIMITS
            }
        ),
        Err(GenerationError::EntryLimit)
    );
    Ok(())
}

#[test]
fn empty_range_and_default_equal_fill_keep_entries_empty_but_sample_all_columns()
-> Result<(), GenerationError> {
    for original in [
        GenerationSpec {
            maximum_y: -3,
            ..spec()
        },
        GenerationSpec {
            fill_state: BlockState(0),
            ..spec()
        },
    ] {
        let output = generate_chunk(
            original,
            GenerationLimits {
                maximum_entries: 0,
                ..LIMITS
            },
        )?;
        assert_eq!(output.samples, 256);
        assert_eq!(output.draws, 256);
        assert!(output.snapshot.entries.is_empty());
        assert_eq!(output.snapshot.position, original.position);
        assert_eq!(output.snapshot.default_state, original.default_state);
    }
    Ok(())
}

#[test]
fn negative_chunks_and_vertical_extremes_keep_canonical_local_entries()
-> Result<(), GenerationError> {
    for (minimum_y, maximum_y) in [(i32::MIN, i32::MIN + 3), (-3, 0), (i32::MAX - 3, i32::MAX)] {
        let original = GenerationSpec {
            position: ChunkPos { x: -1, z: -1 },
            minimum_y,
            maximum_y,
            ..spec()
        };
        let output = generate_chunk(original, LIMITS)?;
        assert_eq!(output.snapshot.position, original.position);
        assert_eq!(output.draws, 256);
        assert!(
            output
                .snapshot
                .entries
                .windows(2)
                .all(|pair| pair[0].0 < pair[1].0)
        );
        assert!(
            output
                .snapshot
                .entries
                .iter()
                .all(|(position, state)| position.x < 16
                    && position.z < 16
                    && position.y >= minimum_y
                    && position.y < maximum_y
                    && *state != original.default_state)
        );
        assert_eq!(output, generate_chunk(original, LIMITS)?);
    }
    Ok(())
}

#[test]
fn chunk_coordinate_limits_and_invalid_y_ranges_are_conservative_preflight()
-> Result<(), GenerationError> {
    for position in [
        ChunkPos {
            x: -134_217_728,
            z: 134_217_727,
        },
        ChunkPos {
            x: 134_217_727,
            z: -134_217_728,
        },
    ] {
        let output = generate_chunk(
            GenerationSpec {
                position,
                maximum_y: -3,
                ..spec()
            },
            GenerationLimits {
                maximum_entries: 0,
                ..LIMITS
            },
        )?;
        assert_eq!(output.snapshot.position, position);
    }
    for position in [
        ChunkPos {
            x: -134_217_729,
            z: 0,
        },
        ChunkPos {
            x: 134_217_728,
            z: 0,
        },
        ChunkPos { x: 0, z: i32::MAX },
        ChunkPos { x: 0, z: i32::MIN },
    ] {
        assert_eq!(
            generate_chunk(GenerationSpec { position, ..spec() }, LIMITS),
            Err(GenerationError::CoordinateOverflow)
        );
    }
    for (minimum_y, maximum_y) in [(1, 0), (0, i32::MAX), (i32::MIN, i32::MAX)] {
        assert_eq!(
            generate_chunk(
                GenerationSpec {
                    minimum_y,
                    maximum_y,
                    ..spec()
                },
                LIMITS
            ),
            Err(GenerationError::InvalidRange)
        );
    }
    Ok(())
}
