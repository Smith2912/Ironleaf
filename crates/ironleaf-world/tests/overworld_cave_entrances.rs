//! Authored finite-specification/delegate/custody cases, not a Java oracle.
use ironleaf_world::{
    blended_noise::{Base3dCredits, Base3dError},
    density_program::{DensityError, DensityNode as N, DensityProgram},
    overworld_cave_entrances::{
        CaveEntranceBuildError, CaveEntranceNoise as Noise, NormalCaveEntranceField as Field,
        NormalOverworldCaveEntrances, normal_cave_entrance_noise,
    },
    overworld_sloped_cheese::NormalOverworldSlopedCheese,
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
fn minimum(a: f32, b: f32) -> f32 {
    if a == 0.0 && b == 0.0 {
        f32::from_bits(a.to_bits() | b.to_bits())
    } else if a < b {
        a
    } else {
        b
    }
}
fn maximum(a: f32, b: f32) -> f32 {
    if a == 0.0 && b == 0.0 {
        f32::from_bits(a.to_bits() & b.to_bits())
    } else if a > b {
        a
    } else {
        b
    }
}

#[test]
fn cave_entrances_rarity_threshold_neighbors_and_guarded_signed_zero() -> Result<(), String> {
    let plan = normal_cave_entrance_noise(Noise::Cave3d1).map_err(show)?;
    let key = plan.metadata().key;
    let mut state = WorldRandomState::new(
        0,
        DimensionScope::Overworld,
        false,
        vec![plan.into_definition()],
        0,
    )
    .map_err(show)?;
    let mut credits = work(1);
    let cases = [
        (f32::from_bits(0xbf00_0001), 0.75_f32),
        (-0.5, 1.0),
        (f32::from_bits(0xbeff_ffff), 1.0),
        (-f32::from_bits(1), 1.0),
        (-0.0, 1.5),
        (0.0, 1.5),
        (f32::from_bits(1), 1.5),
        (f32::from_bits(0x3eff_ffff), 1.5),
        (0.5, 2.0),
        (f32::from_bits(0x3f00_0001), 2.0),
        (f32::MIN, 0.75),
        (f32::MAX, 2.0),
    ];
    for (selector, rarity) in cases {
        let p = DensityProgram::new(
            &[
                N::Constant(selector),
                N::Spaghetti3dRarityNoise { key, input: 0 },
            ],
            1,
        )
        .map_err(show)?;
        for point in [[16777217, -64, -16777217], [-30000000, 319, 30000000]] {
            let scale = 1.0_f64 / f64::from(rarity);
            let expected = (state
                .noise(key, &mut credits)
                .map_err(show)?
                .sampler
                .sample(point.map(|v| f64::from(v) * scale))
                .map_err(show)?
                * rarity)
                .abs();
            let mut bound = p.bind(&mut state, &mut credits).map_err(show)?;
            let actual = bound.sample(point, 2).map_err(show)?;
            assert_eq!(
                (actual.value.to_bits(), actual.node_visits),
                (expected.to_bits(), 2)
            );
            assert_eq!(bound.sample(point, 1), Err(DensityError::NodeVisitLimit));
        }
    }
    let mut empty =
        WorldRandomState::new(0, DimensionScope::Overworld, false, vec![], 0).map_err(show)?;
    let mut zero = work(0);
    // Equality takes the asserted-bound shortcut and preserves LEFT's zero,
    // even though Math.min/max without that shortcut would choose differently.
    for (left, is_min, bits) in [(0.0, true, 0_u32), (-0.0, false, 0x8000_0000)] {
        let op = if is_min {
            N::MinWithRightLowerBound {
                left: 0,
                right: 2,
                right_minimum: -0.0,
            }
        } else {
            N::MaxWithRightUpperBound {
                left: 0,
                right: 2,
                right_maximum: 0.0,
            }
        };
        let p = DensityProgram::new(
            &[
                N::Constant(left),
                N::Constant(f32::MAX),
                N::Add { left: 1, right: 1 },
                op,
            ],
            3,
        )
        .map_err(show)?;
        let s = p
            .bind(&mut empty, &mut zero)
            .map_err(show)?
            .sample([0; 3], 2)
            .map_err(show)?;
        assert_eq!((s.value.to_bits(), s.node_visits), (bits, 2));
    }
    for (op, bits) in [
        (
            N::MinWithRightLowerBound {
                left: 0,
                right: 1,
                right_minimum: -1.0,
            },
            0x8000_0000,
        ),
        (
            N::MaxWithRightUpperBound {
                left: 1,
                right: 0,
                right_maximum: 1.0,
            },
            0_u32,
        ),
    ] {
        let p = DensityProgram::new(&[N::Constant(0.0), N::Constant(-0.0), op], 2).map_err(show)?;
        assert_eq!(
            p.bind(&mut empty, &mut zero)
                .map_err(show)?
                .sample([0; 3], 3)
                .map_err(show)?
                .value
                .to_bits(),
            bits
        );
    }
    let p = DensityProgram::new(&[N::Constant(-0.0), N::Abs { input: 0 }], 1).map_err(show)?;
    assert_eq!(
        p.bind(&mut empty, &mut zero)
            .map_err(show)?
            .sample([0; 3], 2)
            .map_err(show)?
            .value
            .to_bits(),
        0
    );
    Ok(())
}

#[test]
fn cave_entrances_named_fields_match_noise_and_old_sloped_delegates() -> Result<(), String> {
    let kinds = [
        Noise::Roughness,
        Noise::RoughnessModulator,
        Noise::Rarity3d,
        Noise::Thickness3d,
        Noise::Cave3d1,
        Noise::Cave3d2,
        Noise::Entrance,
    ];
    for seed in [0, -42, i64::MIN] {
        let mut construction = base_work();
        let mut owner = NormalOverworldCaveEntrances::new(seed, &mut construction).map_err(show)?;
        let mut old_construction = base_work();
        let mut sloped =
            NormalOverworldSlopedCheese::new(seed, &mut old_construction).map_err(show)?;
        assert_eq!(construction, old_construction);
        let construction_charged = construction;
        let mut definitions = Vec::new();
        let mut keys = [ResourceKey::new("ironleaf:placeholder").map_err(show)?; 7];
        for (i, kind) in kinds.into_iter().enumerate() {
            let plan = normal_cave_entrance_noise(kind).map_err(show)?;
            let meta = plan.metadata();
            let octave = [-5, -8, -11, -8, -7, -7, -7][i];
            assert_eq!(meta.base_octave, octave);
            assert_eq!(
                meta.modifiers,
                if i == 6 {
                    &[0.4, 0.5, 1.0][..]
                } else {
                    &[1.0][..]
                }
            );
            keys[i] = meta.key;
            definitions.push(plan.into_definition());
        }
        let mut state =
            WorldRandomState::new(seed, DimensionScope::Overworld, false, definitions, 0)
                .map_err(show)?;
        let gradient = DensityProgram::new(
            &[N::YGradient {
                from_y: -10,
                to_y: 30,
                from_value: 0.3,
                to_value: 0.0,
            }],
            0,
        )
        .map_err(show)?;
        let mut credits = work(14);
        let mut old_work = work(7);
        let mut noise_work = work(7);
        let mut charged = None;
        for point in [
            [0, -64, 0],
            [-17, -10, 16],
            [16, 29, -16],
            [0, 30, 0],
            [16777217, 31, -16777217],
            [-30000000, 319, 30000000],
        ] {
            let mut sample = |key, scale: [f64; 2]| {
                state
                    .noise(key, &mut noise_work)
                    .map_err(show)?
                    .sampler
                    .sample([
                        f64::from(point[0]) * scale[0],
                        f64::from(point[1]) * scale[1],
                        f64::from(point[2]) * scale[0],
                    ])
                    .map_err(show)
            };
            let rough = sample(keys[0], [1.0, 1.0])?;
            let modulator = sample(keys[1], [1.0, 1.0])?;
            let selector = sample(keys[2], [2.0, 1.0])?;
            let thickness = sample(keys[3], [1.0, 1.0])?;
            let rarity = if selector < -0.5 {
                0.75_f32
            } else if selector < 0.0 {
                1.0
            } else if selector < 0.5 {
                1.5
            } else {
                2.0
            };
            let inv = 1.0_f64 / f64::from(rarity);
            let first = (sample(keys[4], [inv, inv])? * rarity).abs();
            let second = (sample(keys[5], [inv, inv])? * rarity).abs();
            let big_noise = sample(keys[6], [0.75, 0.5])?;
            // Authored coefficient bits, independently checked by the private
            // fixed-construction case; these are not observed Java outputs.
            let rough_gain = f32::from_bits(0xbd4c_cccd);
            let rough_bias = f32::from_bits(0xbd4c_cccd);
            let mapped_modulator = modulator * rough_gain + rough_bias;
            let rough_function = if mapped_modulator == 0.0 {
                0.0
            } else {
                mapped_modulator * (rough.abs() + (-0.4_f32))
            };
            let thickness_gain = f32::from_bits(0xbc3c_6a80);
            let thickness_bias = f32::from_bits(0xbd9c_ac08);
            let mapped_thickness = thickness * thickness_gain + thickness_bias;
            let spaghetti = (maximum(first, second) + mapped_thickness).clamp(-1.0, 1.0);
            let y = gradient
                .bind(&mut state, &mut noise_work)
                .map_err(show)?
                .sample(point, 1)
                .map_err(show)?
                .value;
            let big = (big_noise + 0.37_f32) + y;
            let expected = minimum(big, rough_function + spaghetti);
            let sloped_value = sloped
                .bind(&mut old_work)
                .map_err(show)?
                .sample(point, 22)
                .map_err(show)?
                .value;
            for (field, value) in [
                (Field::Entrances, expected),
                (
                    Field::SurfaceWithEntrances,
                    minimum(sloped_value, expected * 5.0_f32),
                ),
            ] {
                let mut bound = owner.bind(field, &mut credits).map_err(show)?;
                let actual = bound.sample(point, 50).map_err(show)?;
                assert_eq!(actual.value.to_bits(), value.to_bits());
                assert!(actual.node_visits <= 50);
                assert_eq!(
                    bound.sample(point, actual.node_visits - 1),
                    Err(DensityError::NodeVisitLimit)
                );
            }
            if let Some(old) = charged {
                assert_eq!(credits, old);
            } else {
                charged = Some(credits);
            }
        }
        assert_eq!(
            (owner.cached_noise_count(), credits.resource_hashes),
            (14, 0)
        );
        assert_eq!(construction, construction_charged);
    }
    Ok(())
}

#[test]
fn cave_entrances_partial_fourteen_key_binding_and_base_credits_are_distinct() -> Result<(), String>
{
    let mut bad = Base3dCredits {
        root_draws: 1,
        ..base_work()
    };
    let unchanged = bad;
    assert!(matches!(
        NormalOverworldCaveEntrances::new(0, &mut bad),
        Err(CaveEntranceBuildError::Base3d(Base3dError::RootDrawLimit))
    ));
    assert_eq!(bad, unchanged);
    let mut construction = base_work();
    let mut owner = NormalOverworldCaveEntrances::new(0, &mut construction).map_err(show)?;
    let charged_construction = construction;
    let mut credits = work(13);
    assert!(matches!(
        owner.bind(Field::Entrances, &mut credits),
        Err(DensityError::State(StateError::ResourceHashLimit))
    ));
    assert_eq!(
        (owner.cached_noise_count(), credits.resource_hashes),
        (13, 0)
    );
    let partial = credits;
    assert!(matches!(
        owner.bind(Field::SurfaceWithEntrances, &mut credits),
        Err(DensityError::State(StateError::ResourceHashLimit))
    ));
    assert_eq!(credits, partial);
    credits.resource_hashes = 1;
    {
        let _sample = owner
            .bind(Field::Entrances, &mut credits)
            .map_err(show)?
            .sample([0; 3], 50)
            .map_err(show)?;
    }
    assert_eq!(
        (owner.cached_noise_count(), credits.resource_hashes),
        (14, 0)
    );
    let charged = credits;
    {
        let _sample = owner
            .bind(Field::SurfaceWithEntrances, &mut credits)
            .map_err(show)?
            .sample([-1, 63, 1], 50)
            .map_err(show)?;
    }
    assert_eq!((credits, construction), (charged, charged_construction));
    Ok(())
}

#[test]
fn cave_entrances_new_node_topology_finite_and_asserted_bound_contracts() -> Result<(), String> {
    let key = normal_cave_entrance_noise(Noise::Cave3d1)
        .map_err(show)?
        .metadata()
        .key;
    for op in [
        N::Abs { input: 1 },
        N::Spaghetti3dRarityNoise { key, input: 1 },
        N::MinWithRightLowerBound {
            left: 0,
            right: 1,
            right_minimum: 0.0,
        },
        N::MaxWithRightUpperBound {
            left: 0,
            right: 1,
            right_maximum: 0.0,
        },
    ] {
        assert!(matches!(
            DensityProgram::new(&[N::Constant(0.0), op], 1),
            Err(DensityError::ForwardReference { node: 1, child: 1 })
        ));
    }
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for op in [
            N::MinWithRightLowerBound {
                left: 0,
                right: 0,
                right_minimum: bad,
            },
            N::MaxWithRightUpperBound {
                left: 0,
                right: 0,
                right_maximum: bad,
            },
        ] {
            assert!(matches!(
                DensityProgram::new(&[N::Constant(0.0), op], 1),
                Err(DensityError::InvalidParameter { node: 1 })
            ));
        }
    }
    assert!(matches!(
        DensityProgram::new(&[N::Constant(0.0); 65], 64),
        Err(DensityError::NodeLimit)
    ));
    let mut state =
        WorldRandomState::new(0, DimensionScope::Overworld, false, vec![], 0).map_err(show)?;
    let mut credits = work(0);
    let missing = DensityProgram::new(
        &[
            N::Constant(0.0),
            N::Spaghetti3dRarityNoise { key, input: 0 },
        ],
        1,
    )
    .map_err(show)?;
    assert!(matches!(
        missing.bind(&mut state, &mut credits),
        Err(DensityError::State(StateError::MissingDefinition(_)))
    ));
    let p = DensityProgram::new(
        &[
            N::Constant(f32::MAX),
            N::Add { left: 0, right: 0 },
            N::Abs { input: 1 },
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
    // An arbitrary caller's asserted lower bound is a sampler instruction, not
    // a certified min. The canonical owner derives its actual bounds privately.
    let p = DensityProgram::new(
        &[
            N::Constant(0.0),
            N::Constant(-1.0),
            N::MinWithRightLowerBound {
                left: 0,
                right: 1,
                right_minimum: 1.0,
            },
        ],
        2,
    )
    .map_err(show)?;
    assert_eq!(
        p.bind(&mut state, &mut credits)
            .map_err(show)?
            .sample([0; 3], 2)
            .map_err(show)?
            .value,
        0.0
    );
    Ok(())
}
