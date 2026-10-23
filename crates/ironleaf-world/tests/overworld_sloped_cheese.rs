//! Authored arithmetic/custody and accepted-kernel delegation, not Java outputs.
use ironleaf_world::{
    blended_noise::{Base3dCredits, Base3dError, NormalOverworldBase3d},
    density_program::{DensityError, DensityNode as N, DensityProgram},
    overworld_shape::{NormalOverworldShape, NormalShapeField as Shape, normal_jagged_noise},
    overworld_sloped_cheese::{NormalOverworldSlopedCheese, SlopedCheeseBuildError},
    overworld_terrain::{NormalOverworldTerrain, NormalTerrainField as Terrain},
    unadjusted_normal_construction::ConstructionCredits,
    world_random_state::{DimensionScope, StateError, WorkCredits, WorldRandomState},
};
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn base_work() -> Base3dCredits {
    Base3dCredits {
        root_draws: 2,
        resource_hashes: 1,
        terrain_draws: 100000,
    }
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
fn state(seed: i64) -> Result<WorldRandomState, String> {
    WorldRandomState::new(seed, DimensionScope::Overworld, false, vec![], 0).map_err(show)
}

#[test]
fn sloped_cheese_ordered_quarter_and_constant_multiply_preserve_float_seams() -> Result<(), String>
{
    let mut state = state(0)?;
    let mut credits = work(0);
    for (value, expected) in [
        (-8.0, -8.0_f32),
        (2.0, 8.0),
        (-0.0, -0.0),
        (0.0, 0.0),
        (-f32::from_bits(1), -0.0),
    ] {
        let p = DensityProgram::new(
            &[
                N::Constant(value),
                N::QuarterNegative { input: 0 },
                N::ConstantMultiply {
                    input: 1,
                    factor: 4.0,
                },
            ],
            2,
        )
        .map_err(show)?;
        let mut bound = p.bind(&mut state, &mut credits).map_err(show)?;
        let result = bound.sample([0; 3], 3).map_err(show)?;
        assert_eq!(
            (result.value.to_bits(), result.node_visits),
            (expected.to_bits(), 3)
        );
        assert_eq!(bound.sample([0; 3], 2), Err(DensityError::NodeVisitLimit));
    }
    // Rounding quarter-negative first discards a negative subnormal. Replacing
    // both operations with a single identity on negatives would retain it.
    assert_ne!((-f32::from_bits(1)).to_bits(), (-0.0_f32).to_bits());
    let nodes = [
        N::Constant(-0.0),
        N::Constant(f32::MAX),
        N::Add { left: 1, right: 1 },
        N::Multiply { left: 0, right: 2 },
        N::QuarterNegative { input: 3 },
        N::ConstantMultiply {
            input: 4,
            factor: 4.0,
        },
        N::ConstantMultiply {
            input: 2,
            factor: 0.0,
        },
    ];
    let p = DensityProgram::new(&nodes, 5).map_err(show)?;
    let result = p
        .bind(&mut state, &mut credits)
        .map_err(show)?
        .sample([0; 3], 4)
        .map_err(show)?;
    assert_eq!((result.value.to_bits(), result.node_visits), (0, 4));
    // ConstMul with zero still visits its overflowing child. General Multiply's
    // left-zero shortcut above correctly skipped the same inactive Factor.
    let p = DensityProgram::new(&nodes, 6).map_err(show)?;
    assert_eq!(
        p.bind(&mut state, &mut credits)
            .map_err(show)?
            .sample([0; 3], 3),
        Err(DensityError::NonFinite { node: 2 })
    );
    let p = DensityProgram::new(
        &[
            N::Constant(f32::MAX),
            N::ConstantMultiply {
                input: 0,
                factor: 4.0,
            },
        ],
        1,
    )
    .map_err(show)?;
    assert_eq!(
        p.bind(&mut state, &mut credits)
            .map_err(show)?
            .sample([0; 3], 2),
        Err(DensityError::NonFinite { node: 1 })
    );
    Ok(())
}

#[test]
fn sloped_cheese_base_owner_preflight_precedes_noise_charges_and_reuses_scalar_kernel()
-> Result<(), String> {
    let noise = normal_jagged_noise().map_err(show)?;
    let key = noise.metadata().key;
    let mut state = WorldRandomState::new(
        42,
        DimensionScope::Overworld,
        false,
        vec![noise.into_definition()],
        0,
    )
    .map_err(show)?;
    let p = DensityProgram::new(
        &[
            N::Noise {
                key,
                xz_scale: 1.0,
                y_scale: 1.0,
            },
            N::NormalOverworldBase3d,
            N::Add { left: 0, right: 1 },
        ],
        2,
    )
    .map_err(show)?;
    let mut construction = base_work();
    let base = NormalOverworldBase3d::new(42, &mut construction).map_err(show)?;
    let mut wrong_construction = base_work();
    let wrong = NormalOverworldBase3d::new(43, &mut wrong_construction).map_err(show)?;
    let mut credits = work(1);
    let unchanged = credits;
    assert!(matches!(
        p.bind(&mut state, &mut credits),
        Err(DensityError::Base3dOwnerRequired)
    ));
    assert_eq!((state.cached_noise_count(), credits), (0, unchanged));
    assert!(matches!(
        p.bind_with_base3d(&mut state, &wrong, &mut credits),
        Err(DensityError::Base3d(Base3dError::SeedMismatch))
    ));
    assert_eq!((state.cached_noise_count(), credits), (0, unchanged));
    {
        let _bound = p
            .bind_with_base3d(&mut state, &base, &mut credits)
            .map_err(show)?;
    }
    assert_eq!(
        (state.cached_noise_count(), credits.resource_hashes),
        (1, 0)
    );
    let charged = credits;
    // Existing bind without Base3D retains its original normal-noise behavior.
    let old = DensityProgram::new(
        &[N::Noise {
            key,
            xz_scale: 1.0,
            y_scale: 1.0,
        }],
        0,
    )
    .map_err(show)?;
    for point in [[0, -64, 0], [-17, 319, 16], [-30000000, 63, 30000000]] {
        let normal = old
            .bind(&mut state, &mut credits)
            .map_err(show)?
            .sample(point, 1)
            .map_err(show)?
            .value;
        let scalar = base.sampler().sample_scalar(point, 40).map_err(show)?;
        assert!(scalar.layer_samples <= 40);
        let result = p
            .bind_with_base3d(&mut state, &base, &mut credits)
            .map_err(show)?
            .sample(point, 3)
            .map_err(show)?;
        assert_eq!(
            (result.value.to_bits(), result.node_visits),
            ((normal + scalar.value).to_bits(), 3)
        );
    }
    assert_eq!(credits, charged);
    Ok(())
}

#[test]
fn sloped_cheese_seeded_profile_composes_accepted_fields_in_order() -> Result<(), String> {
    for seed in [0, -42, i64::MIN] {
        let mut actual_construction = base_work();
        let mut actual =
            NormalOverworldSlopedCheese::new(seed, &mut actual_construction).map_err(show)?;
        let mut reference_construction = base_work();
        let base = NormalOverworldBase3d::new(seed, &mut reference_construction).map_err(show)?;
        assert_eq!(actual_construction, reference_construction);
        let construction_charged = actual_construction;
        let mut terrain = NormalOverworldTerrain::new(seed).map_err(show)?;
        let mut shape = NormalOverworldShape::new(seed).map_err(show)?;
        let mut actual_work = work(7);
        let mut terrain_work = work(6);
        let mut shape_work = work(7);
        let mut charged = None;
        for point in [
            [0, -64, 0],
            [0, 319, 0],
            [-17, 0, 16],
            [16, 63, -16],
            [16777217, 64, -16777217],
            [-30000000, 255, 30000000],
        ] {
            let depth = terrain
                .bind(Terrain::UnblendedDepth, &mut terrain_work)
                .map_err(show)?
                .sample(point, 11)
                .map_err(show)?
                .value;
            let jagged = shape
                .bind(Shape::UnblendedJaggedness, &mut shape_work)
                .map_err(show)?
                .sample(point, 12)
                .map_err(show)?
                .value;
            let factor = shape
                .bind(Shape::UnblendedFactor, &mut shape_work)
                .map_err(show)?
                .sample(point, 9)
                .map_err(show)?
                .value;
            let sum = depth + jagged;
            let product = if sum == 0.0 { 0.0 } else { sum * factor };
            let quarter = if product > 0.0 {
                product
            } else {
                product * 0.25_f32
            };
            let initial = quarter * 4.0_f32;
            let expected = initial + base.sampler().sample_scalar(point, 40).map_err(show)?.value;
            let mut bound = actual.bind(&mut actual_work).map_err(show)?;
            assert_eq!(bound.seed(), seed);
            let result = bound.sample(point, 22).map_err(show)?;
            assert_eq!(result.value.to_bits(), expected.to_bits());
            assert!(result.node_visits <= 22);
            assert_eq!(
                bound.sample(point, result.node_visits - 1),
                Err(DensityError::NodeVisitLimit)
            );
            if let Some(previous) = charged {
                assert_eq!(actual_work, previous);
            } else {
                charged = Some(actual_work);
            }
        }
        assert_eq!(
            (actual.cached_noise_count(), actual_work.resource_hashes),
            (7, 0)
        );
        assert_eq!(actual_construction, construction_charged);
    }
    Ok(())
}

#[test]
fn sloped_cheese_construction_and_partial_binding_keep_distinct_credit_transactions()
-> Result<(), String> {
    for mut budget in [
        Base3dCredits {
            root_draws: 1,
            ..base_work()
        },
        Base3dCredits {
            resource_hashes: 0,
            ..base_work()
        },
        Base3dCredits {
            terrain_draws: 0,
            ..base_work()
        },
    ] {
        let before = budget;
        assert!(matches!(
            NormalOverworldSlopedCheese::new(0, &mut budget),
            Err(SlopedCheeseBuildError::Base3d(_))
        ));
        assert_eq!(budget, before);
    }
    let mut construction = base_work();
    let mut owner = NormalOverworldSlopedCheese::new(0, &mut construction).map_err(show)?;
    let charged_construction = construction;
    assert_eq!(owner.cached_noise_count(), 0);
    let mut credits = work(6);
    assert!(matches!(
        owner.bind(&mut credits),
        Err(DensityError::State(StateError::ResourceHashLimit))
    ));
    assert_eq!(
        (owner.cached_noise_count(), credits.resource_hashes),
        (6, 0)
    );
    let after_partial = credits;
    assert!(matches!(
        owner.bind(&mut credits),
        Err(DensityError::State(StateError::ResourceHashLimit))
    ));
    assert_eq!(credits, after_partial);
    credits.resource_hashes = 1;
    {
        let _sample = owner
            .bind(&mut credits)
            .map_err(show)?
            .sample([0; 3], 22)
            .map_err(show)?;
    }
    assert_eq!(
        (owner.cached_noise_count(), credits.resource_hashes),
        (7, 0)
    );
    let charged = credits;
    {
        let _sample = owner
            .bind(&mut credits)
            .map_err(show)?
            .sample([16, 319, -16], 22)
            .map_err(show)?;
    }
    assert_eq!((credits, construction), (charged, charged_construction));
    Ok(())
}

#[test]
fn sloped_cheese_topology_finite_guards_and_point_local_base_memo_are_bounded() -> Result<(), String>
{
    for factor in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(matches!(
            DensityProgram::new(
                &[N::Constant(0.0), N::ConstantMultiply { input: 0, factor }],
                1
            ),
            Err(DensityError::InvalidParameter { node: 1 })
        ));
    }
    for node in [
        N::QuarterNegative { input: 1 },
        N::ConstantMultiply {
            input: 1,
            factor: 4.0,
        },
    ] {
        assert!(matches!(
            DensityProgram::new(&[N::Constant(0.0), node], 1),
            Err(DensityError::ForwardReference { node: 1, child: 1 })
        ));
    }
    assert!(matches!(
        DensityProgram::new(&[N::NormalOverworldBase3d; 65], 64),
        Err(DensityError::NodeLimit)
    ));
    let mut state = state(0)?;
    let mut construction = base_work();
    let base = NormalOverworldBase3d::new(0, &mut construction).map_err(show)?;
    let mut credits = work(0);
    let point = [-1, 63, 1];
    let expected = base.sampler().sample_scalar(point, 40).map_err(show)?.value;
    let p = DensityProgram::new(&[N::NormalOverworldBase3d, N::Add { left: 0, right: 0 }], 1)
        .map_err(show)?;
    let s = p
        .bind_with_base3d(&mut state, &base, &mut credits)
        .map_err(show)?
        .sample(point, 2)
        .map_err(show)?;
    assert_eq!(
        (s.value.to_bits(), s.node_visits),
        ((expected + expected).to_bits(), 2)
    );
    let p = DensityProgram::new(&[N::NormalOverworldBase3d; 64], 63).map_err(show)?;
    assert_eq!(
        p.bind_with_base3d(&mut state, &base, &mut credits)
            .map_err(show)?
            .sample(point, 1)
            .map_err(show)?
            .value
            .to_bits(),
        expected.to_bits()
    );
    let p = DensityProgram::new(
        &[
            N::Constant(0.0),
            N::NormalOverworldBase3d,
            N::Multiply { left: 0, right: 1 },
        ],
        2,
    )
    .map_err(show)?;
    let s = p
        .bind_with_base3d(&mut state, &base, &mut credits)
        .map_err(show)?
        .sample(point, 2)
        .map_err(show)?;
    assert_eq!((s.value.to_bits(), s.node_visits), (0, 2));
    Ok(())
}
