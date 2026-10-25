//! Original source/delegation expectations. No independent Java oracle.
use ironleaf_model::ChunkPos;
use ironleaf_world::{
    blended_noise::Base3dCredits,
    normal_corner_coordinates::{
        CornerCoordinateError, CornerCoordinateLimits, NormalCornerCoordinate as C,
    },
    normal_corner_volume::NormalCornerError,
    normal_spline_volume::{
        NativeSplineVolumeError, NativeSplineVolumeLimits, NormalRawSplineField as F,
        SplineVolumeLimit, SplineWorkProvenance,
    },
    overworld_caves::NormalOverworldSlidCaves,
    terrain_offset::{NormalTerrainOffsetSpline, TerrainCoordinate, unblended_offset},
    terrain_shape::{NormalTerrainShapeKind, NormalTerrainShapeSpline},
    unadjusted_normal_construction::ConstructionCredits,
    world_random_state::WorkCredits,
};
const N: usize = 1225;
const FIELDS: [F; 3] = [
    F::RawOffsetSpline,
    F::RawFactorSpline,
    F::RawUnscaledJaggednessSpline,
];
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn base() -> Base3dCredits {
    Base3dCredits {
        root_draws: 2,
        resource_hashes: 1,
        terrain_draws: 100000,
    }
}
fn credits() -> WorkCredits {
    WorkCredits {
        resource_hashes: 23,
        construction: ConstructionCredits {
            parent_draws: 512,
            child_draws: 131072,
            named_hashes: 1024,
        },
    }
}
fn zero() -> WorkCredits {
    WorkCredits {
        resource_hashes: 0,
        construction: ConstructionCredits {
            parent_draws: 0,
            child_draws: 0,
            named_hashes: 0,
        },
    }
}

#[test]
fn normal_spline_volume_canonical_three_seed_raw_fields() -> Result<(), String> {
    for seed in [0, -42, i64::MIN] {
        let mut owner = NormalOverworldSlidCaves::new(seed, &mut base()).map_err(show)?;
        let mut work = credits();
        // Test-only old public tables, once per seed. Product borrows its
        // existing tables and does not execute these constructors again.
        let offset = NormalTerrainOffsetSpline::new().map_err(show)?;
        let factor = NormalTerrainShapeSpline::new(NormalTerrainShapeKind::Factor).map_err(show)?;
        let jagged = NormalTerrainShapeSpline::new(NormalTerrainShapeKind::UnscaledJaggedness)
            .map_err(show)?;
        for position in [ChunkPos { x: -1, z: -1 }, ChunkPos { x: 0, z: 0 }] {
            let mut provider = owner
                .bind_native_spline_volumes(
                    position,
                    &mut work,
                    NativeSplineVolumeLimits::maximum().map_err(show)?,
                )
                .map_err(show)?;
            assert_eq!(provider.seed(), seed);
            assert_eq!(provider.position(), position);
            assert_eq!(provider.binding_work().cache_entries_after, 23);
            assert_eq!(
                provider.table_counts(),
                [
                    [
                        offset.curve_count(),
                        offset.knot_count(),
                        offset.maximum_depth()
                    ],
                    [
                        factor.curve_count(),
                        factor.knot_count(),
                        factor.maximum_depth()
                    ],
                    [
                        jagged.curve_count(),
                        jagged.knot_count(),
                        jagged.maximum_depth()
                    ]
                ]
            );
            let memory = provider.memory_plan();
            assert!(memory.exact_noise_entry_bytes > 0);
            assert_eq!(
                memory.maximum_resident,
                memory.existing_owner_upper
                    + memory.inline_upper
                    + memory.binding_staging_upper.max(58800)
            );
            eprintln!("native spline sizeof plan: {memory:?}");
            let mut actual = Vec::new();
            for field in FIELDS {
                actual.push(provider.fill_raw(field).map_err(show)?);
            }
            let w = provider.work();
            assert_eq!(
                w.provenance,
                SplineWorkProvenance::CanonicalCoordinateDelegation
            );
            assert_eq!(
                (w.completed_fields, w.actual_points, w.output_values),
                (3, 3675, 3675)
            );
            assert_eq!(
                (
                    w.reserved_visits,
                    w.reserved_callbacks,
                    w.reserved_coordinate_arrays
                ),
                (117600, 13475, 11)
            );
            assert!(
                w.actual_visits <= 117600
                    && w.actual_callbacks <= 13475
                    && w.coordinate_arrays_filled <= 11
            );
            assert!(w.charged_float_peak <= 58800);
            assert!(provider.coordinate_work().admitted_requests <= 11);
            assert!(provider.coordinate_work().layer_point_work() <= 46700);
            drop(provider);
            let mut empty = zero();
            let mut expected_context = owner
                .bind_corner_coordinates(position, &mut empty, CornerCoordinateLimits::maximum())
                .map_err(show)?;
            let mut coordinates = Vec::new();
            // Expected side intentionally gathers known coordinate arrays,
            // then calls OLD public table samplers, never the new provider.
            for field in [C::Continents, C::Erosion, C::RawRidges, C::FoldedRidges] {
                coordinates.push(expected_context.fill_coordinate(field).map_err(show)?);
            }
            for (field, output) in FIELDS.into_iter().zip(&actual) {
                assert_eq!(output.seed(), seed);
                assert_eq!(output.position(), position);
                assert_eq!(output.field(), field);
                assert_eq!(output.values().len(), N);
                assert_eq!(output.origin(), [position.x * 16, -64, position.z * 16]);
                assert_eq!(output.sizes(), [5, 49, 5]);
                assert_eq!(output.steps(), [4, 8, 4]);
                assert_eq!(
                    output.inclusive_max(),
                    [position.x * 16 + 19, 327, position.z * 16 + 19]
                );
                for (at, actual) in output.values().iter().enumerate() {
                    let expected = match field {
                        F::RawOffsetSpline => {
                            offset
                                .sample(
                                    |axis| {
                                        Ok::<_, String>(
                                            coordinates[match axis {
                                                TerrainCoordinate::Continents => 0,
                                                TerrainCoordinate::Erosion => 1,
                                                TerrainCoordinate::RidgesFolded => 3,
                                            }]
                                            .values()[at],
                                        )
                                    },
                                    32,
                                )
                                .map_err(show)?
                                .value
                        }
                        F::RawFactorSpline | F::RawUnscaledJaggednessSpline => {
                            let table = if field == F::RawFactorSpline {
                                &factor
                            } else {
                                &jagged
                            };
                            table
                                .sample(
                                    [
                                        coordinates[0].values()[at],
                                        coordinates[1].values()[at],
                                        coordinates[2].values()[at],
                                        coordinates[3].values()[at],
                                    ],
                                    32,
                                )
                                .map_err(show)?
                                .value
                        }
                    };
                    assert_eq!(actual.to_bits(), expected.to_bits());
                }
                for (index, local, delta) in [
                    (0, [0, 0, 0], [0, -64, 0]),
                    (48, [0, 48, 0], [0, 320, 0]),
                    (49, [1, 0, 0], [4, -64, 0]),
                    (245, [0, 0, 1], [0, -64, 4]),
                    (1224, [4, 48, 4], [16, 320, 16]),
                ] {
                    assert_eq!(
                        output.coordinate(local[0], local[1], local[2]),
                        Some([
                            position.x * 16 + delta[0],
                            delta[1],
                            position.z * 16 + delta[2]
                        ])
                    );
                    assert_eq!(
                        output
                            .value(local[0], local[1], local[2])
                            .ok_or("index")?
                            .to_bits(),
                        output.values()[index].to_bits()
                    );
                }
                for local in [[5, 0, 0], [0, 49, 0], [0, 0, 5], [255, 255, 255]] {
                    assert!(output.coordinate(local[0], local[1], local[2]).is_none());
                    assert!(output.value(local[0], local[1], local[2]).is_none());
                }
            }
            assert!(expected_context.work().layer_point_work() <= 46700);
            drop(expected_context);
            assert_eq!(empty, zero());
        }
        assert_eq!(owner.cached_noise_count(), 23);
        assert_eq!(work.resource_hashes, 0);
    }
    Ok(())
}

#[test]
fn normal_spline_volume_borrowed_tables_phase_and_binding_custody() -> Result<(), String> {
    let mut base_work = base();
    let mut owner = NormalOverworldSlidCaves::new(-42, &mut base_work).map_err(show)?;
    let saved_base = base_work;
    let mut work = credits();
    let saved_work = work;
    let position = ChunkPos { x: 0, z: 0 };
    let maximum = NativeSplineVolumeLimits::maximum().map_err(show)?;
    for (limits, expected) in [
        (
            NativeSplineVolumeLimits {
                maximum_logical_resident_bytes: 0,
                ..maximum
            },
            SplineVolumeLimit::Resident,
        ),
        (
            NativeSplineVolumeLimits {
                maximum_reserved_coordinate_arrays: 0,
                ..maximum
            },
            SplineVolumeLimit::CoordinateArrays,
        ),
    ] {
        assert_eq!(
            owner
                .bind_native_spline_volumes(position, &mut work, limits)
                .err(),
            Some(NativeSplineVolumeError::InvalidLimit(expected))
        );
        assert_eq!(owner.cached_noise_count(), 0);
        assert_eq!(work, saved_work);
    }
    for pos in [
        ChunkPos { x: 134217727, z: 0 },
        ChunkPos {
            x: -134217729,
            z: 0,
        },
        ChunkPos { x: 0, z: 134217727 },
        ChunkPos {
            x: 0,
            z: -134217729,
        },
    ] {
        assert!(matches!(
            owner.bind_native_spline_volumes(pos, &mut work, maximum),
            Err(NativeSplineVolumeError::Coordinate(
                CornerCoordinateError::Frame(NormalCornerError::CoordinateOverflow)
            ))
        ));
        assert_eq!(owner.cached_noise_count(), 0);
        assert_eq!(work, saved_work);
    }
    {
        let mut provider = owner
            .bind_native_spline_volumes(position, &mut work, maximum)
            .map_err(show)?;
        let counts = provider.table_counts();
        let mut values = Vec::new();
        for field in FIELDS {
            values.push(provider.fill_raw(field).map_err(show)?);
        }
        let prior: Vec<_> = values
            .iter()
            .map(|v| {
                v.values().iter().fold(0_u64, |sum, x| {
                    sum.wrapping_mul(31).wrapping_add(u64::from(x.to_bits()))
                })
            })
            .collect();
        assert_eq!(
            provider.fill_raw(FIELDS[0]).err(),
            Some(NativeSplineVolumeError::DuplicateField)
        );
        assert!(provider.failed());
        let snapshot = provider.work();
        let coordinate = provider.coordinate_work();
        assert_eq!(
            provider.fill_raw(FIELDS[2]).err(),
            Some(NativeSplineVolumeError::FailedProvider)
        );
        assert_eq!(provider.work(), snapshot);
        assert_eq!(provider.coordinate_work(), coordinate);
        assert_eq!(provider.table_counts(), counts);
        for (value, hash) in values.iter().zip(prior) {
            assert_eq!(
                hash,
                value.values().iter().fold(0_u64, |sum, x| sum
                    .wrapping_mul(31)
                    .wrapping_add(u64::from(x.to_bits())))
            );
        }
    }
    assert_eq!(owner.cached_noise_count(), 23);
    let after_cold_bind = work;
    for pos in [
        ChunkPos { x: 134217726, z: 0 },
        ChunkPos {
            x: -134217728,
            z: 0,
        },
        ChunkPos { x: 0, z: 134217726 },
        ChunkPos {
            x: 0,
            z: -134217728,
        },
    ] {
        let mut empty = zero();
        let provider = owner
            .bind_native_spline_volumes(pos, &mut empty, maximum)
            .map_err(show)?;
        assert_eq!(provider.position(), pos);
        assert_eq!(provider.work().actual_points, 0);
        assert_eq!(provider.coordinate_work().scalar_target_calls, 0);
        assert_eq!(provider.binding_work().resource_hashes_consumed, 0);
        drop(provider);
        assert_eq!(empty, zero());
    }
    {
        let mut empty = zero();
        let mut provider = owner
            .bind_native_spline_volumes(position, &mut empty, maximum)
            .map_err(show)?;
        let raw = provider.fill_raw(FIELDS[0]).map_err(show)?;
        assert_eq!(raw.field(), F::RawOffsetSpline);
        assert_ne!(
            raw.values()[0].to_bits(),
            unblended_offset(raw.values()[0]).to_bits()
        );
        assert!(provider.coordinate_work().layer_point_work() <= 46700);
        drop(provider);
        assert_eq!(empty, zero());
    }
    assert_eq!(work, after_cold_bind);
    assert_eq!(base_work, saved_base);
    Ok(())
}
