//! Authored scalar/delegate/custody tests; none is a genuine Java oracle.
use ironleaf_world::{
    density_program::{DensityError, DensityNode as N, DensityProgram},
    overworld_cave_entrances::{CaveEntranceNoise, normal_cave_entrance_noise},
    overworld_spaghetti2d::{
        NormalOverworldSpaghetti2d, Spaghetti2dNoise as Noise, normal_spaghetti2d_noise,
    },
    unadjusted_normal_construction::ConstructionCredits,
    world_random_state::{DimensionScope, ResourceKey, StateError, WorkCredits, WorldRandomState},
};
fn show(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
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
fn near(value: f32) -> [f32; 3] {
    if value == 0.0 {
        [-f32::from_bits(1), value, f32::from_bits(1)]
    } else if value < 0.0 {
        [
            f32::from_bits(value.to_bits() + 1),
            value,
            f32::from_bits(value.to_bits() - 1),
        ]
    } else {
        [
            f32::from_bits(value.to_bits() - 1),
            value,
            f32::from_bits(value.to_bits() + 1),
        ]
    }
}

#[test]
fn spaghetti_2d_cube_float_seams_and_both_rarity_threshold_families() -> Result<(), String> {
    let mut empty =
        WorldRandomState::new(0, DimensionScope::Overworld, false, vec![], 0).map_err(show)?;
    let mut zero = work(0);
    for (value, bits) in [
        (2.0, 8.0_f32.to_bits()),
        (-2.0, (-8.0_f32).to_bits()),
        (0.0, 0),
        (-0.0, 0x8000_0000),
        (-f32::from_bits(1), 0x8000_0000),
        (f32::from_bits(1), 0),
    ] {
        let p =
            DensityProgram::new(&[N::Constant(value), N::Cube { input: 0 }], 1).map_err(show)?;
        let mut bound = p.bind(&mut empty, &mut zero).map_err(show)?;
        let actual = bound.sample([0; 3], 2).map_err(show)?;
        assert_eq!((actual.value.to_bits(), actual.node_visits), (bits, 2));
        assert_eq!(bound.sample([0; 3], 1), Err(DensityError::NodeVisitLimit));
    }
    // Two old general products would discard the Cube's required -0 sign.
    let p = DensityProgram::new(
        &[
            N::Constant(-0.0),
            N::Multiply { left: 0, right: 0 },
            N::Multiply { left: 1, right: 0 },
        ],
        2,
    )
    .map_err(show)?;
    assert_eq!(
        p.bind(&mut empty, &mut zero)
            .map_err(show)?
            .sample([0; 3], 3)
            .map_err(show)?
            .value
            .to_bits(),
        0
    );
    let two = normal_spaghetti2d_noise(Noise::Cave).map_err(show)?;
    let three = normal_cave_entrance_noise(CaveEntranceNoise::Cave3d1).map_err(show)?;
    let keys = [two.metadata().key, three.metadata().key];
    let mut state = WorldRandomState::new(
        0,
        DimensionScope::Overworld,
        false,
        vec![two.into_definition(), three.into_definition()],
        0,
    )
    .map_err(show)?;
    let mut credits = work(2);
    for is_2d in [true, false] {
        let key = keys[usize::from(!is_2d)];
        let thresholds: Vec<(f32, f32, f32)> = if is_2d {
            vec![
                (-0.75, 0.5, 0.75),
                (-0.5, 0.75, 1.0),
                (0.5, 1.0, 2.0),
                (0.75, 2.0, 3.0),
            ]
        } else {
            vec![(-0.5, 0.75, 1.0), (0.0, 1.0, 1.5), (0.5, 1.5, 2.0)]
        };
        let mut cases = Vec::new();
        for (threshold, below, above) in thresholds {
            let n = near(threshold);
            cases.extend([(n[0], below), (n[1], above), (n[2], above)]);
        }
        cases.extend([
            (-0.0, if is_2d { 1.0 } else { 1.5 }),
            (0.0, if is_2d { 1.0 } else { 1.5 }),
        ]);
        for (selector, rarity) in cases {
            let op = if is_2d {
                N::Spaghetti2dRarityNoise { key, input: 0 }
            } else {
                N::Spaghetti3dRarityNoise { key, input: 0 }
            };
            let p = DensityProgram::new(&[N::Constant(selector), op], 1).map_err(show)?;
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
                let actual = p
                    .bind(&mut state, &mut credits)
                    .map_err(show)?
                    .sample(point, 2)
                    .map_err(show)?;
                assert_eq!(
                    (actual.value.to_bits(), actual.node_visits),
                    (expected.to_bits(), 2)
                );
            }
        }
    }
    assert_eq!(
        (state.cached_noise_count(), credits.resource_hashes),
        (2, 0)
    );
    Ok(())
}

#[test]
fn spaghetti_2d_four_plans_and_seeded_formula_match_existing_noise_and_y_kernel()
-> Result<(), String> {
    let kinds = [
        Noise::Modulator,
        Noise::Cave,
        Noise::Elevation,
        Noise::Thickness,
    ];
    let expected_names = [
        b"minecraft:spaghetti_2d_modulator".as_slice(),
        b"minecraft:spaghetti_2d".as_slice(),
        b"minecraft:spaghetti_2d_elevation".as_slice(),
        b"minecraft:spaghetti_2d_thickness".as_slice(),
    ];
    for seed in [0, -42, i64::MIN] {
        let mut owner = NormalOverworldSpaghetti2d::new(seed).map_err(show)?;
        let mut definitions = Vec::new();
        let mut keys = [ResourceKey::new("ironleaf:placeholder").map_err(show)?; 4];
        for (i, kind) in kinds.into_iter().enumerate() {
            let plan = normal_spaghetti2d_noise(kind).map_err(show)?;
            let meta = plan.metadata();
            assert_eq!(meta.key.as_bytes(), expected_names[i]);
            assert_eq!(meta.base_octave, [-11, -7, -8, -11][i]);
            assert_eq!(meta.modifiers, &[1.0]);
            assert_eq!(meta.initial_adjustment.to_bits(), 1.0_f64.to_bits());
            keys[i] = meta.key;
            definitions.push(plan.into_definition());
        }
        let mut state =
            WorldRandomState::new(seed, DimensionScope::Overworld, false, definitions, 0)
                .map_err(show)?;
        let y = DensityProgram::new(
            &[N::YGradient {
                from_y: -64,
                to_y: 320,
                from_value: 8.0,
                to_value: -40.0,
            }],
            0,
        )
        .map_err(show)?;
        let mut actual_work = work(4);
        let mut delegate_work = work(4);
        let mut charged = None;
        for point in [
            [0, -65, 0],
            [0, -64, 0],
            [-17, -63, 16],
            [16, 0, -16],
            [-1, 64, 1],
            [16777217, 319, -16777217],
            [-30000000, 320, 30000000],
            [0, 321, 0],
        ] {
            let mut sample = |key, scale: [f64; 2]| {
                state
                    .noise(key, &mut delegate_work)
                    .map_err(show)?
                    .sampler
                    .sample([
                        f64::from(point[0]) * scale[0],
                        f64::from(point[1]) * scale[1],
                        f64::from(point[2]) * scale[0],
                    ])
                    .map_err(show)
            };
            let selector = sample(keys[0], [2.0, 1.0])?;
            let rarity = if selector < -0.75 {
                0.5_f32
            } else if selector < -0.5 {
                0.75
            } else if selector < 0.5 {
                1.0
            } else if selector < 0.75 {
                2.0
            } else {
                3.0
            };
            let inv = 1.0_f64 / f64::from(rarity);
            let cave = (sample(keys[1], [inv, inv])? * rarity).abs();
            let elevation = sample(keys[2], [1.0, 0.0])? * 8.0_f32;
            let thickness_noise = sample(keys[3], [2.0, 1.0])?;
            // Independent authored coefficient bits for the selected f32 map.
            let thickness =
                thickness_noise * f32::from_bits(0xbeb3_3332) + f32::from_bits(0xbf73_3333);
            let gradient = y
                .bind(&mut state, &mut delegate_work)
                .map_err(show)?
                .sample(point, 1)
                .map_err(show)?
                .value;
            let pre = (elevation + gradient).abs() + thickness;
            let cube = pre * pre * pre;
            let left = cave + thickness * 0.083_f32;
            let maximum = if left == 0.0 && cube == 0.0 {
                f32::from_bits(left.to_bits() & cube.to_bits())
            } else if left > cube {
                left
            } else {
                cube
            };
            let expected = maximum.clamp(-1.0, 1.0);
            let mut bound = owner.bind(&mut actual_work).map_err(show)?;
            assert_eq!(bound.seed(), seed);
            let actual = bound.sample(point, 17).map_err(show)?;
            assert_eq!(actual.value.to_bits(), expected.to_bits());
            assert!(actual.node_visits <= 17);
            assert_eq!(
                bound.sample(point, actual.node_visits - 1),
                Err(DensityError::NodeVisitLimit)
            );
            if let Some(previous) = charged {
                assert_eq!(actual_work, previous);
            } else {
                charged = Some(actual_work);
            }
        }
        assert_eq!(
            (owner.cached_noise_count(), actual_work.resource_hashes),
            (4, 0)
        );
    }
    Ok(())
}

#[test]
fn spaghetti_2d_partial_cache_binding_remains_charged_without_refund() -> Result<(), String> {
    let mut owner = NormalOverworldSpaghetti2d::new(0).map_err(show)?;
    assert_eq!(owner.cached_noise_count(), 0);
    let mut credits = work(3);
    assert!(matches!(
        owner.bind(&mut credits),
        Err(DensityError::State(StateError::ResourceHashLimit))
    ));
    assert_eq!(
        (owner.cached_noise_count(), credits.resource_hashes),
        (3, 0)
    );
    let partial = credits;
    assert!(matches!(
        owner.bind(&mut credits),
        Err(DensityError::State(StateError::ResourceHashLimit))
    ));
    assert_eq!(credits, partial);
    credits.resource_hashes = 1;
    {
        let _sample = owner
            .bind(&mut credits)
            .map_err(show)?
            .sample([0; 3], 17)
            .map_err(show)?;
    }
    assert_eq!(
        (owner.cached_noise_count(), credits.resource_hashes),
        (4, 0)
    );
    let charged = credits;
    {
        let _sample = owner
            .bind(&mut credits)
            .map_err(show)?
            .sample([-17, 63, 16], 17)
            .map_err(show)?;
    }
    assert_eq!(credits, charged);
    Ok(())
}

#[test]
fn spaghetti_2d_new_node_guards_topology_and_overflow_are_explicit() -> Result<(), String> {
    let key = normal_spaghetti2d_noise(Noise::Cave)
        .map_err(show)?
        .metadata()
        .key;
    for op in [
        N::Cube { input: 1 },
        N::Spaghetti2dRarityNoise { key, input: 1 },
    ] {
        assert!(matches!(
            DensityProgram::new(&[N::Constant(0.0), op], 1),
            Err(DensityError::ForwardReference { node: 1, child: 1 })
        ));
    }
    assert!(matches!(
        DensityProgram::new(&[N::Constant(0.0); 65], 64),
        Err(DensityError::NodeLimit)
    ));
    let mut state =
        WorldRandomState::new(0, DimensionScope::Overworld, false, vec![], 0).map_err(show)?;
    let mut credits = work(0);
    let p = DensityProgram::new(&[N::Constant(f32::MAX), N::Cube { input: 0 }], 1).map_err(show)?;
    assert_eq!(
        p.bind(&mut state, &mut credits)
            .map_err(show)?
            .sample([0; 3], 2),
        Err(DensityError::NonFinite { node: 1 })
    );
    let p = DensityProgram::new(
        &[
            N::Constant(0.0),
            N::Spaghetti2dRarityNoise { key, input: 0 },
        ],
        1,
    )
    .map_err(show)?;
    assert!(matches!(
        p.bind(&mut state, &mut credits),
        Err(DensityError::State(StateError::MissingDefinition(_)))
    ));
    Ok(())
}
