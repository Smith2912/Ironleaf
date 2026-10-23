//! Authored fixed-knot, arithmetic, delegate and policy tests. No Java oracle.
use ironleaf_world::{
    density_program::{DensityError, DensityNode as N, DensityProgram},
    overworld_router::{NormalOverworldInput as Input, NormalOverworldRouterInputs},
    overworld_shape::{NormalOverworldShape, NormalShapeField as Field, normal_jagged_noise},
    terrain_offset::TerrainSampleError,
    terrain_shape::{MAX_SHAPE_VISITS, NormalTerrainShapeKind as Kind, NormalTerrainShapeSpline},
    unadjusted_normal_construction::ConstructionCredits,
    world_random_state::{DimensionScope, StateError, WorkCredits, WorldRandomState},
};
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn work(hashes: usize) -> WorkCredits {
    WorkCredits {
        resource_hashes: hashes,
        construction: ConstructionCredits {
            parent_draws: 512,
            child_draws: 131072,
            named_hashes: 1024,
        },
    }
}
fn sample(spline: &NormalTerrainShapeSpline, point: [f32; 4]) -> Result<f32, String> {
    spline
        .sample(point, MAX_SHAPE_VISITS)
        .map(|s| s.value)
        .map_err(show)
}

#[test]
fn terrain_shape_factor_knots_distinguish_raw_and_folded_ridges() -> Result<(), String> {
    let spline = NormalTerrainShapeSpline::new(Kind::Factor).map_err(show)?;
    assert_eq!(
        (
            spline.curve_count(),
            spline.knot_count(),
            spline.maximum_depth()
        ),
        (25, 86, 5)
    );
    // Root ocean extrapolation is constant. Unselected invalid axes stay unused.
    let ocean = spline
        .sample([-1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY], 32)
        .map_err(show)?;
    assert_eq!(ocean.value.to_bits(), 3.95_f32.to_bits());
    assert_eq!((ocean.visits, ocean.coordinate_samples), (2, 1));
    // Root land extrapolation and low erosion isolate the two raw-ridge knots.
    for (raw, value) in [(-1.0, 6.3_f32), (-0.2, 6.3), (0.2, 4.69), (1.0, 4.69)] {
        assert_eq!(
            sample(&spline, [1.0, -1.0, raw, 0.0])?.to_bits(),
            value.to_bits()
        );
    }
    // Zero-tangent Hermite at the midpoint is the average, in binary32 order.
    let middle = 6.3_f32 + 0.5_f32 * (4.69_f32 - 6.3_f32);
    assert_eq!(
        sample(&spline, [1.0, -1.0, 0.0, 0.0])?.to_bits(),
        middle.to_bits()
    );
    for (point, value) in [
        ([-0.15, 0.45, 0.1, -0.9], 6.25_f32),
        ([-0.15, 0.45, 0.1, -0.69], 0.625),
        ([1.0, 0.4, 0.0, 0.7], 1.56),
        ([1.0, 0.55, 0.0, -0.15], 1.37),
        ([1.0, 1.0, 0.0, 0.0], 4.69),
    ] {
        assert_eq!(sample(&spline, point)?.to_bits(), value.to_bits());
    }
    assert_ne!(
        sample(&spline, [-0.15, 0.45, 0.1, -0.69])?.to_bits(),
        sample(&spline, [-0.15, 0.45, -0.69, 0.1])?.to_bits()
    );
    Ok(())
}

#[test]
fn terrain_shape_jaggedness_knots_computed_middle_and_local_work_bounds() -> Result<(), String> {
    let spline = NormalTerrainShapeSpline::new(Kind::UnscaledJaggedness).map_err(show)?;
    assert_eq!(
        (
            spline.curve_count(),
            spline.knot_count(),
            spline.maximum_depth()
        ),
        (12, 33, 5)
    );
    assert_eq!(
        sample(&spline, [-1.0, f32::NAN, f32::NAN, f32::NAN])?.to_bits(),
        0
    );
    for (point, value) in [
        ([1.0, -2.0, -0.1, 1.0], 0.63_f32),
        ([1.0, -2.0, 0.1, 1.0], 0.3),
        ([0.03, -0.78, -0.1, 1.0], 0.63_f32 * 0.5_f32),
        ([1.0, 1.0, f32::NAN, f32::NAN], 0.0),
    ] {
        assert_eq!(sample(&spline, point)?.to_bits(), value.to_bits());
    }
    let fold = |w: f32| -((w.abs() - 0.6666667_f32).abs() - 0.33333334_f32) * 3.0_f32;
    let middle = (fold(0.4) + fold(0.56666666)) / 2.0_f32;
    assert_eq!(
        sample(&spline, [1.0, -2.0, -0.1, middle])?.to_bits(),
        0.63_f32.to_bits()
    );
    assert_eq!(sample(&spline, [1.0, -2.0, -0.1, fold(0.4)])?.to_bits(), 0);
    // Both fixed trees stay within their own selected-work limit over branch
    // intersections, extrapolation and exact interior knots. No Java equality.
    let factor = NormalTerrainShapeSpline::new(Kind::Factor).map_err(show)?;
    for tree in [&spline, &factor] {
        for c in [-1.0, -0.15, 0.0, 0.03, 0.65, 1.0] {
            for e in [-1.0, -0.78, -0.5, 0.05, 0.45, 0.55, 1.0] {
                for r in [-1.0, -0.69, -0.15, middle, 1.0] {
                    let p = [c, e, 0.0, r];
                    let actual = tree.sample(p, usize::MAX).map_err(show)?;
                    assert!(actual.visits <= 32 && actual.coordinate_samples <= 4);
                    assert!(matches!(
                        tree.sample(p, actual.visits - 1),
                        Err(TerrainSampleError::VisitLimit)
                    ));
                }
            }
        }
    }
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(matches!(
            spline.sample([value, 0.0, 0.0, 0.0], 32),
            Err(TerrainSampleError::NonFinite)
        ));
        assert!(matches!(
            factor.sample([1.0, -1.0, value, 0.0], 32),
            Err(TerrainSampleError::NonFinite)
        ));
    }
    Ok(())
}

#[test]
fn terrain_shape_lazy_density_topology_half_negative_and_zero_multiply() -> Result<(), String> {
    let mut state =
        WorldRandomState::new(0, DimensionScope::Overworld, false, vec![], 0).map_err(show)?;
    let mut credits = work(0);
    for (input, expected) in [
        (-4.0, -2.0_f32),
        (4.0, 4.0),
        (-0.0, -0.0),
        (0.0, 0.0),
        (-f32::from_bits(1), -0.0),
    ] {
        let p = DensityProgram::new(&[N::Constant(input), N::HalfNegative { input: 0 }], 1)
            .map_err(show)?;
        let mut bound = p.bind(&mut state, &mut credits).map_err(show)?;
        assert_eq!(
            bound.sample([0; 3], 2).map_err(show)?.value.to_bits(),
            expected.to_bits()
        );
        assert_eq!(bound.sample([0; 3], 1), Err(DensityError::NodeVisitLimit));
    }
    let nodes = [
        N::Constant(-1.0),
        N::Constant(f32::MAX),
        N::Add { left: 1, right: 1 },
        N::NormalTerrainFactor {
            continents: 0,
            erosion: 2,
            raw_ridges: 2,
            ridges_folded: 2,
        },
        N::NormalUnscaledJaggedness {
            continents: 0,
            erosion: 2,
            raw_ridges: 2,
            ridges_folded: 2,
        },
        N::Multiply { left: 4, right: 2 },
    ];
    let p = DensityProgram::new(&nodes, 3).map_err(show)?;
    let s = p
        .bind(&mut state, &mut credits)
        .map_err(show)?
        .sample([0; 3], 2)
        .map_err(show)?;
    assert_eq!((s.value, s.node_visits), (3.95, 2));
    let p = DensityProgram::new(&nodes, 5).map_err(show)?;
    let s = p
        .bind(&mut state, &mut credits)
        .map_err(show)?
        .sample([0; 3], 3)
        .map_err(show)?;
    assert_eq!((s.value.to_bits(), s.node_visits), (0, 3));
    let p = DensityProgram::new(&nodes, 2).map_err(show)?;
    assert_eq!(
        p.bind(&mut state, &mut credits)
            .map_err(show)?
            .sample([0; 3], 2),
        Err(DensityError::NonFinite { node: 2 })
    );
    for variant in [
        N::NormalTerrainFactor {
            continents: 0,
            erosion: 0,
            raw_ridges: 1,
            ridges_folded: 0,
        },
        N::NormalUnscaledJaggedness {
            continents: 0,
            erosion: 0,
            raw_ridges: 0,
            ridges_folded: 1,
        },
        N::HalfNegative { input: 1 },
    ] {
        assert!(matches!(
            DensityProgram::new(&[N::Constant(0.0), variant], 1),
            Err(DensityError::ForwardReference { node: 1, child: 1 })
        ));
    }
    assert!(matches!(
        DensityProgram::new(&[N::Constant(0.0); 65], 64),
        Err(DensityError::NodeLimit)
    ));
    Ok(())
}

#[test]
fn terrain_shape_jagged_parity_plan_and_seventh_cache_transaction() -> Result<(), String> {
    let plan = normal_jagged_noise().map_err(show)?;
    let meta = plan.metadata();
    assert_eq!(meta.key.as_bytes(), b"minecraft:jagged");
    assert_eq!((meta.base_octave, meta.modifiers.len()), (-16, 16));
    assert!(meta.modifiers.iter().all(|v| *v == 1.0));
    assert_eq!(
        meta.initial_adjustment.to_bits(),
        (32768.0_f64 / 65535.0).to_bits()
    );
    let parity =
        (1.0_f64 * 0.5_f64 * 0.3333333333333333_f64) / (0.1_f64 * (1.0_f64 + 1.0_f64 / 16.0_f64));
    assert_eq!(meta.parity_factor.to_bits(), parity.to_bits());
    assert_eq!(
        meta.parity_base_amplitude.to_bits(),
        (parity / meta.baseline_modern_factor).to_bits()
    );
    let amplitudes = plan.plan().amplitude_plan();
    assert_eq!(amplitudes.record_count(), 16);
    let mut amplitude = meta.final_initial_amplitude;
    let mut frequency = 2.0_f64.powi(-16);
    for i in 0..16 {
        let coefficients = amplitudes
            .record(i)
            .ok_or("missing selected octave")?
            .coefficients();
        assert_eq!(
            (coefficients.0.to_bits(), coefficients.1.to_bits()),
            (frequency.to_bits(), amplitude.to_bits())
        );
        amplitude *= 0.5;
        frequency *= 2.0;
    }
    let mut shape = NormalOverworldShape::new(0).map_err(show)?;
    assert_eq!(shape.cached_noise_count(), 0);
    let mut credits = work(6);
    {
        let _bound = shape
            .bind(Field::UnblendedFactor, &mut credits)
            .map_err(show)?;
    }
    assert_eq!(
        (shape.cached_noise_count(), credits.resource_hashes),
        (6, 0)
    );
    let charged = credits;
    assert!(matches!(
        shape.bind(Field::UnblendedJaggedness, &mut credits),
        Err(DensityError::State(StateError::ResourceHashLimit))
    ));
    assert_eq!((shape.cached_noise_count(), credits), (6, charged));
    credits.resource_hashes = 1;
    {
        let _bound = shape
            .bind(Field::UnblendedJaggedness, &mut credits)
            .map_err(show)?;
    }
    assert_eq!(
        (shape.cached_noise_count(), credits.resource_hashes),
        (7, 0)
    );
    let charged = credits;
    for field in [
        Field::UnblendedFactor,
        Field::UnblendedUnscaledJaggedness,
        Field::UnblendedJaggedness,
    ] {
        let _sample = shape
            .bind(field, &mut credits)
            .map_err(show)?
            .sample([0; 3], 12)
            .map_err(show)?;
    }
    assert_eq!(credits, charged);
    Ok(())
}

#[test]
fn terrain_shape_seeded_composition_reuses_router_and_jagged_noise() -> Result<(), String> {
    let factor = NormalTerrainShapeSpline::new(Kind::Factor).map_err(show)?;
    let jagged = NormalTerrainShapeSpline::new(Kind::UnscaledJaggedness).map_err(show)?;
    for seed in [0, -42, i64::MIN] {
        let mut shape = NormalOverworldShape::new(seed).map_err(show)?;
        let mut inputs = NormalOverworldRouterInputs::new(seed).map_err(show)?;
        let plan = normal_jagged_noise().map_err(show)?;
        let key = plan.metadata().key;
        let mut noise = WorldRandomState::new(
            seed,
            DimensionScope::Overworld,
            false,
            vec![plan.into_definition()],
            0,
        )
        .map_err(show)?;
        let mut actual_work = work(7);
        let mut input_work = work(6);
        let mut noise_work = work(1);
        let mut charged = None;
        for point in [
            [0, -64, 0],
            [-1, 319, 1],
            [-17, 0, 16],
            [16, 63, -16],
            [16777217, 64, -16777217],
            [-30000000, 255, 30000000],
        ] {
            let mut axes = [0.0; 4];
            for (i, field) in [
                Input::Continents,
                Input::Erosion,
                Input::Ridges,
                Input::RidgesFolded,
            ]
            .into_iter()
            .enumerate()
            {
                axes[i] = inputs
                    .bind(field, &mut input_work)
                    .map_err(show)?
                    .sample(point, 8)
                    .map_err(show)?
                    .value;
            }
            let f = sample(&factor, axes)?;
            let j = sample(&jagged, axes)?;
            let raw = noise
                .noise(key, &mut noise_work)
                .map_err(show)?
                .sampler
                .sample([
                    f64::from(point[0]) * 1500.0,
                    0.0,
                    f64::from(point[2]) * 1500.0,
                ])
                .map_err(show)?;
            let half = if raw > 0.0 { raw } else { raw * 0.5_f32 };
            let expected = if j == 0.0 { 0.0 } else { j * half };
            for (field, value) in [
                (Field::UnblendedFactor, f),
                (Field::UnblendedUnscaledJaggedness, j),
                (Field::UnblendedJaggedness, expected),
            ] {
                let mut bound = shape.bind(field, &mut actual_work).map_err(show)?;
                let result = bound.sample(point, 12).map_err(show)?;
                assert_eq!(result.value.to_bits(), value.to_bits());
                assert_eq!(
                    bound.sample(point, result.node_visits - 1),
                    Err(DensityError::NodeVisitLimit)
                );
                assert!(result.node_visits <= 12);
            }
            if let Some(previous) = charged {
                assert_eq!(actual_work, previous);
            } else {
                charged = Some(actual_work);
            }
        }
        assert_eq!(
            (shape.cached_noise_count(), inputs.cached_noise_count()),
            (7, 6)
        );
        assert_eq!(actual_work.resource_hashes, 0);
    }
    Ok(())
}
