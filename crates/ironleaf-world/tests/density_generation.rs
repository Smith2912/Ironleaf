//! Authored component/composition cases; no genuine vanilla numeric oracle.
use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_world::{
    density_program::{DensityError, DensityNode as N, DensityProgram},
    generation::{
        DensityGenerationError as E, DensityGenerationLimits, GenerationError, GenerationSpec,
        generate_density_chunk,
    },
    unadjusted_normal_construction::ConstructionCredits,
    unadjusted_normalization::UnadjustedNormalizationPlan,
    world_random_state::{
        DimensionScope, NoiseDefinition, ResourceKey, StateError, WorkCredits, WorldRandomState,
    },
};

fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn key(name: &str) -> Result<ResourceKey, String> {
    ResourceKey::new(name).map_err(show)
}
fn credits() -> WorkCredits {
    WorkCredits {
        resource_hashes: 16,
        construction: ConstructionCredits {
            parent_draws: 128,
            child_draws: 32768,
            named_hashes: 128,
        },
    }
}
fn state(seed: i64, with_noise: bool) -> Result<WorldRandomState, String> {
    let definitions = if with_noise {
        vec![NoiseDefinition::new(
            key("ironleaf:terrain")?,
            UnadjustedNormalizationPlan::from_bounded_parameters(1.0, -3, 3, &[1.0, 0.0, 0.5])
                .map_err(show)?,
        )]
    } else {
        vec![]
    };
    WorldRandomState::new(seed, DimensionScope::Overworld, false, definitions, 0).map_err(show)
}
fn spec(x: i32) -> GenerationSpec {
    GenerationSpec {
        position: ChunkPos { x, z: -1 },
        seed: -7,
        minimum_y: -1,
        maximum_y: 1,
        default_state: BlockState(0),
        fill_state: BlockState(1),
    }
}
fn limits() -> DensityGenerationLimits {
    DensityGenerationLimits {
        maximum_samples: 98304,
        maximum_node_visits: 98304 * 64,
        maximum_entries: 98304,
        maximum_storage_bytes: 4 * 1024 * 1024,
    }
}

#[test]
fn graph_admission_refuses_cycles_nonfinite_parameters_and_limits() {
    assert!(matches!(
        DensityProgram::new(&[], 0),
        Err(DensityError::EmptyProgram)
    ));
    assert!(matches!(
        DensityProgram::new(&[N::Constant(1.0); 65], 0),
        Err(DensityError::NodeLimit)
    ));
    assert!(matches!(
        DensityProgram::new(&[N::Constant(1.0)], 1),
        Err(DensityError::InvalidRoot)
    ));
    for nodes in [
        vec![N::Add { left: 0, right: 0 }],
        vec![N::Constant(f32::NAN)],
        vec![N::YGradient {
            from_y: 1,
            to_y: 1,
            from_value: 0.0,
            to_value: 1.0,
        }],
        vec![
            N::Constant(1.0),
            N::Clamp {
                input: 0,
                minimum: 2.0,
                maximum: 1.0,
            },
        ],
    ] {
        assert!(DensityProgram::new(&nodes, nodes.len() - 1).is_err());
    }
}

#[test]
fn maximum_depth_and_full_vertical_domain_remain_explicitly_bounded() -> Result<(), String> {
    let mut nodes = vec![N::Constant(0.0)];
    for index in 1..64 {
        nodes.push(N::Add {
            left: index - 1,
            right: 0,
        });
    }
    let program = DensityProgram::new(&nodes, 63).map_err(show)?;
    let mut state = state(-7, false)?;
    let mut work = credits();
    {
        let mut bound = program.bind(&mut state, &mut work).map_err(show)?;
        assert_eq!(bound.sample([0; 3], 64).map_err(show)?.node_visits, 64);
        assert_eq!(bound.sample([0; 3], 63), Err(DensityError::NodeVisitLimit));
    }
    let program = DensityProgram::new(&[N::Constant(0.0)], 0).map_err(show)?;
    let mut bound = program.bind(&mut state, &mut work).map_err(show)?;
    let output = generate_density_chunk(
        GenerationSpec {
            minimum_y: -64,
            maximum_y: 320,
            ..spec(0)
        },
        &mut bound,
        DensityGenerationLimits {
            maximum_entries: 0,
            ..limits()
        },
    )
    .map_err(show)?;
    assert_eq!(
        (
            output.samples,
            output.node_visits,
            output.snapshot.entries.len()
        ),
        (98304, 98304, 0)
    );
    Ok(())
}

#[test]
fn scalar_float_bits_preserve_operation_order_and_gradient_cast_points() -> Result<(), String> {
    let mut state = state(0, false)?;
    let mut work = credits();
    let before = work;
    let nodes = [
        N::Constant(1.0e20),
        N::Constant(-1.0e20),
        N::Constant(3.25),
        N::Add { left: 0, right: 1 },
        N::Add { left: 3, right: 2 },
        N::Add { left: 1, right: 2 },
        N::Add { left: 0, right: 5 },
    ];
    for (root, expected) in [(4, 3.25_f32.to_bits()), (6, 0_u32)] {
        let program = DensityProgram::new(&nodes, root).map_err(show)?;
        assert_eq!(
            program
                .bind(&mut state, &mut work)
                .map_err(show)?
                .sample([0; 3], 64)
                .map_err(show)?
                .value
                .to_bits(),
            expected
        );
    }
    for (from_y, to_y, from_value, to_value, expected) in
        [(0, 3, 0.0, 1.0, 0x3eaa_aaab), (3, 0, 1.0, 0.0, 0x3eaa_aaaa)]
    {
        let program = DensityProgram::new(
            &[N::YGradient {
                from_y,
                to_y,
                from_value,
                to_value,
            }],
            0,
        )
        .map_err(show)?;
        let mut bound = program.bind(&mut state, &mut work).map_err(show)?;
        assert_eq!(
            bound.sample([0, 1, 0], 1).map_err(show)?.value.to_bits(),
            expected
        );
        assert_eq!(
            bound.sample([0, -100, 0], 1).map_err(show)?.value.to_bits(),
            0
        );
        assert_eq!(
            bound.sample([0, 100, 0], 1).map_err(show)?.value.to_bits(),
            1.0_f32.to_bits()
        );
    }
    assert_eq!(work, before);
    Ok(())
}

#[test]
fn scalar_zero_clamp_and_lazy_range_edges_do_not_sample_unselected_noise() -> Result<(), String> {
    let mut state = state(0, true)?;
    let mut work = credits();
    let noise = N::Noise {
        key: key("ironleaf:terrain")?,
        xz_scale: f64::MAX,
        y_scale: 1.0,
    };
    for zero in [0.0, -0.0] {
        let program = DensityProgram::new(
            &[N::Constant(zero), noise, N::Multiply { left: 0, right: 1 }],
            2,
        )
        .map_err(show)?;
        let mut bound = program.bind(&mut state, &mut work).map_err(show)?;
        let sample = bound.sample([2, 0, 0], 2).map_err(show)?;
        assert_eq!((sample.value.to_bits(), sample.node_visits), (0, 2));
    }
    for (input, should_choose) in [(-1.0, true), (0.0, true), (1.0, false)] {
        let program = DensityProgram::new(
            &[
                N::Constant(input),
                N::Constant(7.0),
                noise,
                N::RangeChoice {
                    input: 0,
                    minimum: -1.0,
                    maximum: 1.0,
                    when_in: 1,
                    when_out: 2,
                },
            ],
            3,
        )
        .map_err(show)?;
        let mut bound = program.bind(&mut state, &mut work).map_err(show)?;
        if should_choose {
            assert_eq!(bound.sample([2, 0, 0], 3).map_err(show)?.value, 7.0);
        } else {
            assert!(matches!(
                bound.sample([2, 0, 0], 3),
                Err(DensityError::Noise(_))
            ));
        }
    }
    let program = DensityProgram::new(
        &[
            N::Constant(0.0),
            N::Clamp {
                input: 0,
                minimum: -1.0,
                maximum: -0.0,
            },
        ],
        1,
    )
    .map_err(show)?;
    assert_eq!(
        program
            .bind(&mut state, &mut work)
            .map_err(show)?
            .sample([0; 3], 2)
            .map_err(show)?
            .value
            .to_bits(),
        0x8000_0000
    );
    Ok(())
}

#[test]
fn binding_failure_retains_exact_successful_cache_charges_without_refund() -> Result<(), String> {
    let mut state = state(-7, true)?;
    let mut work = credits();
    let before = work;
    let missing = key("ironleaf:missing")?;
    let program = DensityProgram::new(
        &[
            N::Noise {
                key: key("ironleaf:terrain")?,
                xz_scale: 1.0,
                y_scale: 1.0,
            },
            N::Noise {
                key: missing,
                xz_scale: 1.0,
                y_scale: 1.0,
            },
        ],
        1,
    )
    .map_err(show)?;
    assert!(
        matches!(program.bind(&mut state, &mut work), Err(DensityError::State(StateError::MissingDefinition(found))) if found == missing)
    );
    assert_eq!(state.cached_noise_count(), 1);
    assert_eq!(work.resource_hashes, before.resource_hashes - 1);
    assert_eq!(
        work.construction.parent_draws,
        before.construction.parent_draws - 4
    );
    assert!(work.construction.child_draws < before.construction.child_draws);
    let charged = work;
    assert!(program.bind(&mut state, &mut work).is_err());
    assert_eq!(work, charged);
    Ok(())
}

#[test]
fn existing_keyed_noise_samples_use_double_scaled_global_signed_coordinates() -> Result<(), String>
{
    for seed in [0, -7, i64::MIN] {
        let mut state = state(seed, true)?;
        let mut work = credits();
        let key = key("ironleaf:terrain")?;
        let points = [
            [-17, -64, 15],
            [-16, 0, 16],
            [-1, 63, -16],
            [0, 319, -1],
            [16, -1, 0],
        ];
        let mut expected = Vec::new();
        for point in points {
            expected.push(
                state
                    .noise(key, &mut work)
                    .map_err(show)?
                    .sampler
                    .sample([
                        f64::from(point[0]) * 0.25,
                        f64::from(point[1]) * 0.5,
                        f64::from(point[2]) * 0.25,
                    ])
                    .map_err(show)?
                    .to_bits(),
            );
        }
        let charged = work;
        let program = DensityProgram::new(
            &[N::Noise {
                key,
                xz_scale: 0.25,
                y_scale: 0.5,
            }],
            0,
        )
        .map_err(show)?;
        {
            let mut bound = program.bind(&mut state, &mut work).map_err(show)?;
            for (point, expected) in points.into_iter().zip(expected) {
                assert_eq!(
                    bound.sample(point, 1).map_err(show)?.value.to_bits(),
                    expected
                );
            }
            assert_eq!(bound.sample([0; 3], 0), Err(DensityError::NodeVisitLimit));
        }
        assert_eq!(work, charged);
    }
    Ok(())
}

#[test]
fn bounded_density_snapshots_cover_adjacent_negative_chunks_in_existing_order() -> Result<(), String>
{
    let mut state = state(-7, true)?;
    let mut work = credits();
    let key = key("ironleaf:terrain")?;
    let mut expected = Vec::new();
    for chunk in [-1, 0] {
        for x in 0..16 {
            for y in -1..1 {
                for z in 0..16 {
                    let value = state
                        .noise(key, &mut work)
                        .map_err(show)?
                        .sampler
                        .sample([
                            f64::from(chunk * 16 + x) * 0.25,
                            f64::from(y) * 0.5,
                            f64::from(-16 + z) * 0.25,
                        ])
                        .map_err(show)?;
                    expected.push(value > 0.0);
                }
            }
        }
    }
    let program = DensityProgram::new(
        &[N::Noise {
            key,
            xz_scale: 0.25,
            y_scale: 0.5,
        }],
        0,
    )
    .map_err(show)?;
    let charged = work;
    {
        let mut bound = program.bind(&mut state, &mut work).map_err(show)?;
        let mut offset = 0;
        for chunk in [-1, 0] {
            let output = generate_density_chunk(spec(chunk), &mut bound, limits()).map_err(show)?;
            assert_eq!((output.samples, output.node_visits), (512, 512));
            assert!(
                output
                    .snapshot
                    .entries
                    .windows(2)
                    .all(|pair| pair[0].0 < pair[1].0)
            );
            for x in 0..16 {
                for y in -1..1 {
                    for z in 0..16 {
                        let found = output
                            .snapshot
                            .entries
                            .iter()
                            .any(|(local, _)| local.x == x && local.y == y && local.z == z);
                        assert_eq!(found, expected[offset]);
                        offset += 1;
                    }
                }
            }
        }
        for (bad, expected) in [
            (
                DensityGenerationLimits {
                    maximum_samples: 511,
                    ..limits()
                },
                E::Geometry(GenerationError::SampleLimit),
            ),
            (
                DensityGenerationLimits {
                    maximum_node_visits: 0,
                    ..limits()
                },
                E::Program(DensityError::NodeVisitLimit),
            ),
            (
                DensityGenerationLimits {
                    maximum_storage_bytes: 0,
                    ..limits()
                },
                E::StorageLimit,
            ),
        ] {
            assert_eq!(
                generate_density_chunk(spec(0), &mut bound, bad),
                Err(expected)
            );
        }
        assert_eq!(
            generate_density_chunk(GenerationSpec { seed: 0, ..spec(0) }, &mut bound, limits()),
            Err(E::SeedMismatch)
        );
        assert_eq!(
            generate_density_chunk(
                GenerationSpec {
                    minimum_y: -65,
                    ..spec(0)
                },
                &mut bound,
                limits()
            ),
            Err(E::Geometry(GenerationError::InvalidRange))
        );
        assert_eq!(
            generate_density_chunk(
                GenerationSpec {
                    position: ChunkPos { x: i32::MAX, z: 0 },
                    ..spec(0)
                },
                &mut bound,
                limits()
            ),
            Err(E::Geometry(GenerationError::CoordinateOverflow))
        );
        let empty = generate_density_chunk(
            GenerationSpec {
                maximum_y: -1,
                ..spec(0)
            },
            &mut bound,
            limits(),
        )
        .map_err(show)?;
        assert_eq!(
            (
                empty.samples,
                empty.node_visits,
                empty.snapshot.entries.len()
            ),
            (0, 0, 0)
        );
    }
    assert_eq!(work, charged);
    Ok(())
}

#[test]
fn shifted_xz_matches_promoted_asymmetric_delegate_coordinates() -> Result<(), String> {
    let shift_x = f32::from_bits(0x3eaa_aaab);
    let shift_z = f32::from_bits(0xbf33_3333);
    let points = [
        [-17, -64, 15],
        [-16, 0, 16],
        [-1, 63, -16],
        [16, -1, 0],
        [16_777_217, 1, -16_777_219],
    ];
    for seed in [0, -7, i64::MIN] {
        let mut state = state(seed, true)?;
        let mut work = credits();
        let key = key("ironleaf:terrain")?;
        let mut expected = Vec::new();
        for point in points {
            let x = f64::from(point[0]) * 0.1 + f64::from(shift_x);
            let y = f64::from(point[1]) * 0.3;
            let z = f64::from(point[2]) * 0.1 + f64::from(shift_z);
            expected.push(
                state
                    .noise(key, &mut work)
                    .map_err(show)?
                    .sampler
                    .sample([x, y, z])
                    .map_err(show)?
                    .to_bits(),
            );
        }
        let charged = work;
        let program = DensityProgram::new(
            &[
                N::Constant(shift_x),
                N::Constant(shift_z),
                N::ShiftedXzNoise {
                    key,
                    xz_scale: 0.1,
                    y_scale: 0.3,
                    shift_x: 0,
                    shift_z: 1,
                },
            ],
            2,
        )
        .map_err(show)?;
        {
            let mut bound = program.bind(&mut state, &mut work).map_err(show)?;
            for (point, bits) in points.into_iter().zip(expected) {
                assert_eq!(bound.sample(point, 3).map_err(show)?.value.to_bits(), bits);
            }
        }
        assert_eq!(work, charged);
        assert_eq!(state.cached_noise_count(), 1);
    }
    // Precision-sensitive block coordinate; expectations above still come from
    // the original delegate, not an independent Java numeric oracle.
    assert_ne!(f64::from(16_777_217_i32), f64::from(16_777_217_i32 as f32));
    Ok(())
}

#[test]
fn shifted_xz_zero_offsets_reuse_same_key_and_plain_noise_bits() -> Result<(), String> {
    let mut state = state(-7, true)?;
    let mut work = credits();
    let key = key("ironleaf:terrain")?;
    let nodes = [
        N::Constant(0.0),
        N::ShiftedXzNoise {
            key,
            xz_scale: 0.25,
            y_scale: 0.5,
            shift_x: 0,
            shift_z: 0,
        },
        N::Noise {
            key,
            xz_scale: 0.25,
            y_scale: 0.5,
        },
    ];
    let plain = DensityProgram::new(&nodes, 2).map_err(show)?;
    let shifted = DensityProgram::new(&nodes, 1).map_err(show)?;
    for point in [[-17, -64, 15], [-16, 0, 16], [0; 3], [16, 319, -1]] {
        let expected = plain
            .bind(&mut state, &mut work)
            .map_err(show)?
            .sample(point, 1)
            .map_err(show)?
            .value
            .to_bits();
        let charged = work;
        let actual = shifted
            .bind(&mut state, &mut work)
            .map_err(show)?
            .sample(point, 2)
            .map_err(show)?;
        assert_eq!((actual.value.to_bits(), actual.node_visits), (expected, 2));
        assert_eq!(work, charged);
    }
    assert_eq!(state.cached_noise_count(), 1);
    Ok(())
}

#[test]
fn shifted_xz_rejects_bad_children_scales_and_missing_binding() -> Result<(), String> {
    let key = key("ironleaf:terrain")?;
    for (shift_x, shift_z) in [(1, 0), (0, 1), (10, 0)] {
        assert!(matches!(
            DensityProgram::new(
                &[
                    N::Constant(0.0),
                    N::ShiftedXzNoise {
                        key,
                        xz_scale: 1.0,
                        y_scale: 1.0,
                        shift_x,
                        shift_z
                    }
                ],
                1
            ),
            Err(DensityError::ForwardReference { .. })
        ));
    }
    for (xz_scale, y_scale) in [(f64::NAN, 1.0), (1.0, f64::INFINITY)] {
        assert!(matches!(
            DensityProgram::new(
                &[
                    N::Constant(0.0),
                    N::ShiftedXzNoise {
                        key,
                        xz_scale,
                        y_scale,
                        shift_x: 0,
                        shift_z: 0
                    }
                ],
                1
            ),
            Err(DensityError::InvalidParameter { node: 1 })
        ));
    }
    let program = DensityProgram::new(
        &[
            N::Constant(0.0),
            N::ShiftedXzNoise {
                key,
                xz_scale: 1.0,
                y_scale: 1.0,
                shift_x: 0,
                shift_z: 0,
            },
        ],
        1,
    )
    .map_err(show)?;
    let mut state = state(0, false)?;
    let mut work = credits();
    let before = work;
    assert!(
        matches!(program.bind(&mut state, &mut work), Err(DensityError::State(StateError::MissingDefinition(found))) if found == key)
    );
    assert_eq!(work, before);
    assert_eq!(state.cached_noise_count(), 0);
    Ok(())
}

#[test]
fn shifted_xz_x_precedes_z_and_budget_or_nonfinite_failures_are_explicit() -> Result<(), String> {
    let mut state = state(0, true)?;
    let mut work = credits();
    let key = key("ironleaf:terrain")?;
    let nodes = [
        N::Constant(f32::MAX),
        N::Constant(2.0),
        N::Multiply { left: 0, right: 1 },
        N::Constant(f32::MAX),
        N::Constant(f32::MAX),
        N::Add { left: 3, right: 4 },
        N::ShiftedXzNoise {
            key,
            xz_scale: 1.0,
            y_scale: 1.0,
            shift_x: 2,
            shift_z: 5,
        },
    ];
    let program = DensityProgram::new(&nodes, 6).map_err(show)?;
    {
        let mut bound = program.bind(&mut state, &mut work).map_err(show)?;
        assert_eq!(
            bound.sample([0; 3], 64),
            Err(DensityError::NonFinite { node: 2 })
        );
    }
    let charged = work;
    let program = DensityProgram::new(
        &[
            N::Constant(0.25),
            N::Constant(-0.75),
            N::ShiftedXzNoise {
                key,
                xz_scale: f64::MAX,
                y_scale: 1.0,
                shift_x: 0,
                shift_z: 1,
            },
        ],
        2,
    )
    .map_err(show)?;
    {
        let mut bound = program.bind(&mut state, &mut work).map_err(show)?;
        assert_eq!(
            bound.sample([2, 0, 0], 2),
            Err(DensityError::NodeVisitLimit)
        );
        assert!(matches!(
            bound.sample([2, 0, 0], 3),
            Err(DensityError::Noise(_))
        ));
    }
    assert_eq!(work, charged);
    Ok(())
}
