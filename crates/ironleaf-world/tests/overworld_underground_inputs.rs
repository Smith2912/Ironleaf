//! Authored finite/delegate/session support, not observed Java oracle values.
use ironleaf_world::{
    blended_noise::{Base3dCredits, Base3dError},
    density_program::{DensityError, DensityNode as N, DensityProgram},
    overworld_sloped_cheese::NormalOverworldSlopedCheese,
    overworld_underground_inputs::{
        NormalOverworldUndergroundInputs, NormalUndergroundInput as Field,
        NormalUndergroundNoise as Noise, UndergroundInputBuildError, normal_underground_noise,
    },
    unadjusted_normal_construction::ConstructionCredits,
    world_random_state::{DimensionScope, ResourceKey, StateError, WorkCredits, WorldRandomState},
};
fn show(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}
fn base_work() -> Base3dCredits {
    Base3dCredits {
        root_draws: 2,
        resource_hashes: 1,
        terrain_draws: 100000,
    }
}
fn work(n: usize) -> WorkCredits {
    WorkCredits {
        resource_hashes: n,
        construction: ConstructionCredits {
            parent_draws: 512,
            child_draws: 131072,
            named_hashes: 1024,
        },
    }
}
fn empty() -> Result<WorldRandomState, String> {
    WorldRandomState::new(0, DimensionScope::Overworld, false, vec![], 0).map_err(show)
}

#[test]
fn underground_inputs_five_plans_and_three_fields_match_seeded_delegates() -> Result<(), String> {
    let kinds = [
        Noise::Layer,
        Noise::Cheese,
        Noise::Pillar,
        Noise::Rareness,
        Noise::Thickness,
    ];
    for (kind, name, octave, modifiers, adjustment, span) in [
        (
            Noise::Layer,
            "minecraft:cave_layer",
            -8,
            &[1.0][..],
            1.0_f64,
            0,
        ),
        (
            Noise::Cheese,
            "minecraft:cave_cheese",
            -8,
            &[0.5, 1.0, 2.0, 1.0, 2.0, 1.0, 0.0, 2.0, 0.0][..],
            256.0 / 511.0,
            7,
        ),
        (
            Noise::Pillar,
            "minecraft:pillar",
            -7,
            &[1.0, 1.0][..],
            2.0 / 3.0,
            1,
        ),
        (
            Noise::Rareness,
            "minecraft:pillar_rareness",
            -8,
            &[1.0][..],
            1.0,
            0,
        ),
        (
            Noise::Thickness,
            "minecraft:pillar_thickness",
            -8,
            &[1.0][..],
            1.0,
            0,
        ),
    ] {
        let plan = normal_underground_noise(kind).map_err(show)?;
        let m = plan.metadata();
        assert_eq!(m.key, ResourceKey::new(name).map_err(show)?);
        assert_eq!(m.base_octave, octave);
        assert_eq!(m.modifiers, modifiers);
        assert_eq!(m.initial_adjustment.to_bits(), adjustment.to_bits());
        let deviation = 0.1_f64 * (1.0_f64 + 1.0_f64 / f64::from(span + 1));
        assert_eq!(
            m.parity_factor.to_bits(),
            ((1.0_f64 * 0.5_f64 * 0.3333333333333333_f64) / deviation).to_bits()
        );
    }
    for seed in [0, -42, i64::MIN] {
        let plans = kinds.map(normal_underground_noise);
        let mut defs = Vec::new();
        let mut keys = Vec::new();
        for plan in plans {
            let plan = plan.map_err(show)?;
            keys.push(plan.metadata().key);
            defs.push(plan.into_definition());
        }
        let mut noises =
            WorldRandomState::new(seed, DimensionScope::Overworld, false, defs, 0).map_err(show)?;
        let mut noise_work = work(5);
        let mut sloped = NormalOverworldSlopedCheese::new(seed, &mut base_work()).map_err(show)?;
        let mut sloped_work = work(7);
        let mut owner =
            NormalOverworldUndergroundInputs::new(seed, &mut base_work()).map_err(show)?;
        let mut owner_work = work(12);
        for point in [
            [0, -65, 0],
            [0, -64, 0],
            [-16, -63, -16],
            [-1, 0, 16],
            [16, 64, -1],
            [16777217, 319, -16777217],
            [-30000000, 320, 30000000],
            [0, 321, 0],
        ] {
            let mut sample = |i: usize, xz: f64, y: f64| -> Result<f32, String> {
                noises
                    .noise(keys[i], &mut noise_work)
                    .map_err(show)?
                    .sampler
                    .sample([
                        f64::from(point[0]) * xz,
                        f64::from(point[1]) * y,
                        f64::from(point[2]) * xz,
                    ])
                    .map_err(show)
            };
            let layer = sample(0, 1.0, 8.0)?;
            let cheese = sample(1, 1.0, 0.6666666666666666)?;
            let pillar = sample(2, 25.0, 0.3)?;
            let rare = sample(3, 1.0, 1.0)?;
            let thick = sample(4, 1.0, 1.0)?;
            let slope = sloped
                .bind(&mut sloped_work)
                .map_err(show)?
                .sample(point, 64)
                .map_err(show)?;
            let cavern = (layer * layer) * 4.0_f32
                + ((cheese + 0.27_f32).clamp(-1.0, 1.0)
                    + (slope.value * (-0.64_f32) + 1.5_f32).clamp(0.0, 0.5));
            let rare_gain = f32::from_bits(0xbf80_0000);
            let rare_bias = f32::from_bits(0xbf80_0000);
            let left = pillar * 2.0_f32 + (rare * rare_gain + rare_bias);
            let gain = f32::from_bits(0x3f0c_cccd);
            let mapped = thick * gain + gain;
            let raw = if left == 0.0 {
                0.0
            } else {
                left * ((mapped * mapped) * mapped)
            };
            let inside = (-1000000.0_f32..0.03_f32).contains(&raw);
            let raw_visits = if left == 0.0 { 8 } else { 13 };
            for (field, value, visits) in [
                (Field::CavernDensity, cavern, slope.node_visits + 13),
                (Field::Pillars, raw, raw_visits),
                (
                    Field::CutoffPillars,
                    if inside { -1000000.0 } else { raw },
                    raw_visits + 1 + usize::from(inside),
                ),
            ] {
                let mut bound = owner.bind(field, &mut owner_work).map_err(show)?;
                assert_eq!(bound.seed(), seed);
                let actual = bound.sample(point, visits).map_err(show)?;
                assert_eq!(
                    (actual.value.to_bits(), actual.node_visits),
                    (value.to_bits(), visits),
                    "{seed}/{point:?}/{field:?}"
                );
                assert_eq!(
                    bound.sample(point, visits - 1),
                    Err(DensityError::NodeVisitLimit)
                );
            }
        }
        assert_eq!(
            (owner.cached_noise_count(), owner_work.resource_hashes),
            (12, 0)
        );
        assert_eq!(
            (noises.cached_noise_count(), noise_work.resource_hashes),
            (5, 0)
        );
        assert_eq!(
            (sloped.cached_noise_count(), sloped_work.resource_hashes),
            (7, 0)
        );
    }
    Ok(())
}

fn near(v: f32) -> [f32; 3] {
    if v < 0.0 {
        [
            f32::from_bits(v.to_bits() + 1),
            v,
            f32::from_bits(v.to_bits() - 1),
        ]
    } else {
        [
            f32::from_bits(v.to_bits() - 1),
            v,
            f32::from_bits(v.to_bits() + 1),
        ]
    }
}
#[test]
fn underground_inputs_square_and_cutoff_seams_preserve_lazy_memo_work() -> Result<(), String> {
    let mut state = empty()?;
    let mut credits = work(0);
    for v in [
        0.0_f32,
        -0.0,
        f32::from_bits(1),
        -f32::from_bits(1),
        0.5,
        -2.0,
    ] {
        let p = DensityProgram::new(
            &[
                N::Constant(v),
                N::Multiply { left: 0, right: 0 },
                N::ConstantMultiply {
                    input: 1,
                    factor: 4.0,
                },
            ],
            2,
        )
        .map_err(show)?;
        let actual = p
            .bind(&mut state, &mut credits)
            .map_err(show)?
            .sample([0; 3], 3)
            .map_err(show)?;
        assert_eq!(
            (actual.value.to_bits(), actual.node_visits),
            (((v * v) * 4.0_f32).to_bits(), 3)
        );
    }
    // Source cutoff is [minimum, maximum); the raw node is reused in when_out.
    for v in near(-1000000.0_f32)
        .into_iter()
        .chain(near(0.03_f32))
        .chain([0.0, -0.0])
    {
        let p = DensityProgram::new(
            &[
                N::Constant(v),
                N::Constant(-1000000.0),
                N::RangeChoice {
                    input: 0,
                    minimum: -1000000.0,
                    maximum: 0.03,
                    when_in: 1,
                    when_out: 0,
                },
            ],
            2,
        )
        .map_err(show)?;
        let inside = (-1000000.0_f32..0.03_f32).contains(&v);
        let visits = if inside { 3 } else { 2 };
        let mut b = p.bind(&mut state, &mut credits).map_err(show)?;
        assert_eq!(
            b.sample([0; 3], visits).map_err(show)?.value.to_bits(),
            if inside {
                (-1000000.0_f32).to_bits()
            } else {
                v.to_bits()
            }
        );
        assert_eq!(
            b.sample([0; 3], visits - 1),
            Err(DensityError::NodeVisitLimit)
        );
    }
    // A zero pillar left side skips a failing Cube branch; nonzero visits it.
    for v in [0.0_f32, -0.0, 1.0] {
        let p = DensityProgram::new(
            &[
                N::Constant(v),
                N::Constant(f32::MAX),
                N::Cube { input: 1 },
                N::Multiply { left: 0, right: 2 },
            ],
            3,
        )
        .map_err(show)?;
        let mut b = p.bind(&mut state, &mut credits).map_err(show)?;
        if v == 0.0 {
            let actual = b.sample([0; 3], 2).map_err(show)?;
            assert_eq!((actual.value.to_bits(), actual.node_visits), (0, 2));
        } else {
            assert_eq!(
                b.sample([0; 3], 4),
                Err(DensityError::NonFinite { node: 2 })
            );
        }
    }
    Ok(())
}

#[test]
fn underground_inputs_twelve_key_binding_retains_partial_credits_and_base_separation()
-> Result<(), String> {
    let mut insufficient = Base3dCredits {
        root_draws: 1,
        resource_hashes: 1,
        terrain_draws: 100000,
    };
    let before = insufficient;
    assert!(matches!(
        NormalOverworldUndergroundInputs::new(0, &mut insufficient),
        Err(UndergroundInputBuildError::Base3d(
            Base3dError::RootDrawLimit
        ))
    ));
    assert_eq!(insufficient, before);
    let mut base = base_work();
    let mut owner = NormalOverworldUndergroundInputs::new(0, &mut base).map_err(show)?;
    assert_eq!((base.root_draws, base.resource_hashes), (0, 0));
    let after_base = base;
    assert_eq!(owner.cached_noise_count(), 0);
    let mut credits = work(11);
    assert!(matches!(
        owner.bind(Field::Pillars, &mut credits),
        Err(DensityError::State(StateError::ResourceHashLimit))
    ));
    assert_eq!(
        (owner.cached_noise_count(), credits.resource_hashes),
        (11, 0)
    );
    let charged = credits;
    assert!(owner.bind(Field::Pillars, &mut credits).is_err());
    assert_eq!(credits, charged);
    credits.resource_hashes = 1;
    owner
        .bind(Field::Pillars, &mut credits)
        .map_err(show)?
        .sample([0; 3], 50)
        .map_err(show)?;
    let charged = credits;
    for field in [Field::CavernDensity, Field::Pillars, Field::CutoffPillars] {
        owner
            .bind(field, &mut credits)
            .map_err(show)?
            .sample([-16, 64, 16], 50)
            .map_err(show)?;
    }
    assert_eq!(credits, charged);
    assert_eq!(base, after_base);
    assert_eq!(
        (owner.cached_noise_count(), credits.resource_hashes),
        (12, 0)
    );
    Ok(())
}

#[test]
fn underground_inputs_ordered_arithmetic_refuses_nonfinite_and_invalid_topology()
-> Result<(), String> {
    let mut state = empty()?;
    let mut credits = work(0);
    let p = DensityProgram::new(
        &[
            N::Constant(f32::MAX),
            N::Multiply { left: 0, right: 0 },
            N::ConstantMultiply {
                input: 1,
                factor: 4.0,
            },
        ],
        2,
    )
    .map_err(show)?;
    assert_eq!(
        p.bind(&mut state, &mut credits)
            .map_err(show)?
            .sample([0; 3], 3),
        Err(DensityError::NonFinite { node: 1 })
    );
    // Left square finite, final *4 overflows: the actual finite boundary differs.
    let p = DensityProgram::new(
        &[
            N::Constant(1.0e19),
            N::Multiply { left: 0, right: 0 },
            N::ConstantMultiply {
                input: 1,
                factor: 4.0,
            },
        ],
        2,
    )
    .map_err(show)?;
    assert_eq!(
        p.bind(&mut state, &mut credits)
            .map_err(show)?
            .sample([0; 3], 3),
        Err(DensityError::NonFinite { node: 2 })
    );
    assert!(DensityProgram::new(&[N::Multiply { left: 0, right: 0 }], 0).is_err());
    assert!(DensityProgram::new(&[N::Constant(0.0); 65], 64).is_err());
    assert!(
        DensityProgram::new(
            &[
                N::Constant(0.0),
                N::RangeChoice {
                    input: 0,
                    minimum: 0.03,
                    maximum: -1000000.0,
                    when_in: 0,
                    when_out: 0
                }
            ],
            1
        )
        .is_err()
    );
    Ok(())
}
