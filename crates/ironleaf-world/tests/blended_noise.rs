//! Original controlled/source-equation cases. None is a genuine Java oracle.
use ironleaf_model::ChunkPos;
use ironleaf_world::{
    blended_noise::{
        Base3dCredits, Base3dError, Base3dLimits, BlendedSampler, NormalOverworldBase3d,
    },
    generation::GenerationError,
    perlin_construction,
    perlin_noise::{PerlinNoise, SmearError},
    world_random_state::{DimensionScope, ResourceKey, WorldRandomState},
    xoroshiro::Xoroshiro128PlusPlus,
};
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn credits() -> Base3dCredits {
    Base3dCredits {
        root_draws: 2,
        resource_hashes: 1,
        terrain_draws: 100000,
    }
}
fn limits() -> Base3dLimits {
    Base3dLimits {
        maximum_samples: 98304,
        maximum_layer_samples: 98304 * 40,
        maximum_entries: 98304,
        maximum_storage_bytes: 4 * 1024 * 1024,
    }
}
fn terrain(seed: i64) -> Result<Xoroshiro128PlusPlus, String> {
    let world =
        WorldRandomState::new(seed, DimensionScope::Overworld, false, vec![], 0).map_err(show)?;
    let [a, b] = world.world_factory().state();
    let [x, y] = ResourceKey::new("minecraft:terrain")
        .map_err(show)?
        .seed_words();
    Ok(Xoroshiro128PlusPlus::from_state(a ^ x, b ^ y))
}
fn lerp(t: f32, a: f32, b: f32) -> f32 {
    a + t * (b - a)
}
fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}
fn wrap(v: f64) -> f64 {
    let edge = f64::from_bits(0x416f_ffff_ffff_ffff);
    if (-edge..edge).contains(&v) {
        v
    } else {
        v - (v / 33554432.0 + 0.5).floor() * 33554432.0
    }
}
fn equation(noise: &PerlinNoise, point: [f64; 3], scale: f64, volume: bool) -> f32 {
    let (permutation, offsets) = noise.parts();
    let shifted = [
        wrap(point[0]) + offsets[0],
        wrap(point[1]) + offsets[1],
        wrap(point[2]) + offsets[2],
    ];
    let cell = shifted.map(|v| v.floor() as i32);
    let raw = [
        shifted[0] - f64::from(cell[0]),
        shifted[1] - f64::from(cell[1]),
        shifted[2] - f64::from(cell[2]),
    ];
    let limit = if point[1] >= 0.0 && point[1] < raw[1] {
        point[1]
    } else {
        raw[1]
    };
    let fudge = (limit / scale + 1.0000000116860974e-7_f64).floor() * scale;
    let relative = [raw[0] as f32, (raw[1] - fudge) as f32, raw[2] as f32];
    let gradient: [[f32; 3]; 16] = [
        [1., 1., 0.],
        [-1., 1., 0.],
        [1., -1., 0.],
        [-1., -1., 0.],
        [1., 0., 1.],
        [-1., 0., 1.],
        [1., 0., -1.],
        [-1., 0., -1.],
        [0., 1., 1.],
        [0., -1., 1.],
        [0., 1., -1.],
        [0., -1., -1.],
        [1., 1., 0.],
        [0., -1., 1.],
        [-1., 1., 0.],
        [0., -1., -1.],
    ];
    let p = |i: i32| i32::from(permutation[(i & 255) as usize]);
    let mut dots = [0.0_f32; 8];
    for (i, dot) in dots.iter_mut().enumerate() {
        let x = (i & 1) as i32;
        let y = ((i >> 1) & 1) as i32;
        let z = ((i >> 2) & 1) as i32;
        let g = gradient[(p(p(p(cell[0] + x) + cell[1] + y) + cell[2] + z) & 15) as usize];
        let d = [
            relative[0] - x as f32,
            relative[1] - y as f32,
            relative[2] - z as f32,
        ];
        *dot = if volume {
            (g[0] * d[0] + g[2] * d[2]) + g[1] * d[1]
        } else {
            (g[0] * d[0] + g[1] * d[1]) + g[2] * d[2]
        };
    }
    let tx = fade(relative[0]);
    let ty = fade(raw[1] as f32);
    let tz = fade(relative[2]);
    lerp(
        tz,
        lerp(ty, lerp(tx, dots[0], dots[1]), lerp(tx, dots[2], dots[3])),
        lerp(ty, lerp(tx, dots[4], dots[5]), lerp(tx, dots[6], dots[7])),
    )
}
fn source_group(
    sampler: &BlendedSampler,
    point: [i32; 3],
    range: std::ops::Range<usize>,
    scales: [f64; 2],
    volume: bool,
) -> Result<f32, String> {
    let mut sum = 0.0_f32;
    for index in range {
        let layer = sampler.layer(index).ok_or("missing layer")?;
        let coordinates = if volume {
            [
                f64::from(point[0]) * (scales[0] * layer.frequency),
                f64::from(point[1]) * (scales[1] * layer.frequency),
                f64::from(point[2]) * (scales[0] * layer.frequency),
            ]
        } else {
            [
                (f64::from(point[0]) * scales[0]) * layer.frequency,
                (f64::from(point[1]) * scales[1]) * layer.frequency,
                (f64::from(point[2]) * scales[0]) * layer.frequency,
            ]
        };
        sum += layer.weight * equation(&layer.noise, coordinates, layer.fudge_y_scale, volume);
    }
    Ok(sum)
}
fn source_value(
    sampler: &BlendedSampler,
    point: [i32; 3],
    volume: bool,
) -> Result<(f32, f32, usize), String> {
    let xz = 684.412_f64 * 0.25;
    let y = 684.412_f64 * 0.125;
    let raw = source_group(sampler, point, 32..40, [xz / 80.0, y / 160.0], volume)? + 0.5_f32;
    let choice = raw.clamp(0.0, 1.0);
    if !volume && choice == 0.0 {
        return Ok((
            source_group(sampler, point, 0..16, [xz, y], false)?,
            choice,
            24,
        ));
    }
    if !volume && choice == 1.0 {
        return Ok((
            source_group(sampler, point, 16..32, [xz, y], false)?,
            choice,
            24,
        ));
    }
    let first = source_group(sampler, point, 0..16, [xz, y], volume)?;
    let second = source_group(sampler, point, 16..32, [xz, y], volume)?;
    Ok((
        if choice == 0.0 {
            first
        } else if choice == 1.0 {
            second
        } else {
            lerp(choice, first, second)
        },
        choice,
        40,
    ))
}

#[test]
fn base3d_existing_perlin_known_bits_survive_shared_kernel_extraction() -> Result<(), String> {
    let noise =
        PerlinNoise::from_parts(std::array::from_fn(|i| i as u8), [0.0; 3]).map_err(show)?;
    for (point, bits) in [
        ([0.0; 3], 0),
        ([0.5, 0., 0.], 0x3f00_0000),
        ([0.5, 0.5, 0.], 0x3e80_0000),
        ([0.5; 3], 0x3e80_0000),
        ([-0.5, 0.5, 0.], 0xbe00_0000),
        (
            [
                f64::from_bits(0x406ff80000000000),
                f64::from_bits(0xc070040000000000),
                1.125,
            ],
            0x3da8_a36d,
        ),
        (
            [f64::from_bits(0x416fffffffffffff), 0.25, -0.75],
            0xbee9_9d60,
        ),
        (
            [-f64::from_bits(0x416fffffffffffff), 0.25, -0.75],
            0xbee9_9d60,
        ),
        ([1099511627776.0, 0.125, -0.5], 0xbe85_2300),
    ] {
        assert_eq!(noise.sample(point).map_err(show)?.to_bits(), bits);
    }
    Ok(())
}

#[test]
fn base3d_controlled_smear_preserves_original_y_epsilon_fade_and_each_route() -> Result<(), String>
{
    for offsets in [[0.0; 3], [0.125, 0.375, 0.625]] {
        let noise = PerlinNoise::from_parts(
            std::array::from_fn(|i| ((i * 73 + 29) & 255) as u8),
            offsets,
        )
        .map_err(show)?;
        let edge_y = 0.5 * (1.0 - 1.0000000116860974e-7_f64) - 1.0;
        for point in [
            [0.125, 0.2, 0.375],
            [-0.125, -0.2, 0.375],
            [0.25, 0.0, -0.5],
            [0.125, -0.500000025, 0.375],
            [0.125, -0.5000001, 0.375],
            [0.125, edge_y, 0.375],
            [0.125, f64::from_bits(edge_y.to_bits() + 1), 0.375],
            [f64::from_bits(0x416fffffffffffff), -0.125, -16777216.0],
        ] {
            for scale in [0.125, 0.5, 684.412_f64 / 32768.0] {
                assert_eq!(
                    noise.sample_smeared(point, scale).map_err(show)?.to_bits(),
                    equation(&noise, point, scale, false).to_bits()
                );
                assert_eq!(
                    noise
                        .sample_smeared_volume(point, scale)
                        .map_err(show)?
                        .to_bits(),
                    equation(&noise, point, scale, true).to_bits()
                );
            }
        }
        for scale in [0.0, -1.0, f64::NAN] {
            assert_eq!(
                noise.sample_smeared([0.; 3], scale),
                Err(SmearError::InvalidScale)
            );
        }
        assert!(noise.sample_smeared([f64::INFINITY, 0., 0.], 0.5).is_err());
    }
    Ok(())
}

#[test]
fn base3d_forty_sequential_states_weights_draws_and_rollback_match_existing_constructor()
-> Result<(), String> {
    for seed in [0, -42, i64::MIN] {
        let start = terrain(seed)?;
        let mut actual_random = start;
        let mut remaining = 100000;
        let actual =
            BlendedSampler::from_xoroshiro(&mut actual_random, &mut remaining).map_err(show)?;
        let mut reference = start;
        let mut expected_remaining = 100000;
        let mut index = 0;
        for (count, smear, mut weight) in [
            (
                16,
                684.412_f64 * 0.125 * 8.0,
                0.9999847412109375_f64 / (65536.0 - 1.0),
            ),
            (
                16,
                684.412_f64 * 0.125 * 8.0,
                0.9999847412109375_f64 / (65536.0 - 1.0),
            ),
            (
                8,
                (684.412_f64 * 0.125 * 8.0) / 160.0,
                12.75_f64 / (256.0 - 1.0),
            ),
        ] {
            let mut frequency = 1.0_f64;
            for _ in 0..count {
                let expected =
                    perlin_construction::from_xoroshiro(&mut reference, expected_remaining)
                        .map_err(show)?;
                expected_remaining -= expected.draws;
                let layer = actual.layer(index).ok_or("missing constructed layer")?;
                assert_eq!(layer.noise.parts().0, expected.noise.parts().0);
                assert_eq!(
                    layer.noise.parts().1.map(f64::to_bits),
                    expected.noise.parts().1.map(f64::to_bits)
                );
                assert_eq!(layer.frequency.to_bits(), frequency.to_bits());
                assert_eq!(layer.fudge_y_scale.to_bits(), (smear * frequency).to_bits());
                assert_eq!(layer.weight.to_bits(), (weight as f32).to_bits());
                index += 1;
                frequency /= 2.0;
                weight *= 2.0;
            }
        }
        assert_eq!(index, 40);
        assert!(actual.layer(40).is_none());
        assert_eq!(actual_random.state(), reference.state());
        assert_eq!(remaining, expected_remaining);
        assert_eq!(actual.construction_draws(), 100000 - remaining);
        let mut failed = start;
        let mut budget = actual.construction_draws() - 1;
        let before = budget;
        assert!(BlendedSampler::from_xoroshiro(&mut failed, &mut budget).is_err());
        assert_eq!(failed.state(), start.state());
        assert_eq!(budget, before);
    }
    Ok(())
}

#[test]
fn base3d_terrain_seed_credits_and_scalar_alpha_endpoints_match_own_equations() -> Result<(), String>
{
    let mut observed = [false; 3];
    for seed in [0, -42, i64::MIN] {
        let mut work = credits();
        let normal = NormalOverworldBase3d::new(seed, &mut work).map_err(show)?;
        assert_eq!((work.root_draws, work.resource_hashes), (0, 0));
        assert_eq!(
            work.terrain_draws,
            100000 - normal.sampler().construction_draws()
        );
        let mut direct = terrain(seed)?;
        let mut budget = 100000;
        let reference = BlendedSampler::from_xoroshiro(&mut direct, &mut budget).map_err(show)?;
        for index in 0..40 {
            assert_eq!(
                normal
                    .sampler()
                    .layer(index)
                    .ok_or("missing normal layer")?
                    .noise
                    .parts(),
                reference
                    .layer(index)
                    .ok_or("missing direct layer")?
                    .noise
                    .parts()
            );
        }
        for x in [-64, -16, 0, 17, 64] {
            for y in [-64, 0, 63, 319] {
                for z in [-17, 0, 31] {
                    let point = [x, y, z];
                    let expected = source_value(&reference, point, false)?;
                    let sample = normal.sampler().sample_scalar(point, 40).map_err(show)?;
                    assert_eq!(
                        (
                            sample.value.to_bits(),
                            sample.choice.to_bits(),
                            sample.layer_samples
                        ),
                        (expected.0.to_bits(), expected.1.to_bits(), expected.2)
                    );
                    observed[if sample.choice == 0.0 {
                        0
                    } else if sample.choice == 1.0 {
                        1
                    } else {
                        2
                    }] = true;
                    assert_eq!(
                        normal
                            .sampler()
                            .sample_scalar(point, sample.layer_samples - 1),
                        Err(Base3dError::LayerSampleLimit)
                    );
                }
            }
        }
        let mut failed = credits();
        failed.terrain_draws = normal.sampler().construction_draws() - 1;
        let before = failed;
        assert!(NormalOverworldBase3d::new(seed, &mut failed).is_err());
        assert_eq!(failed, before);
    }
    assert_eq!(observed, [true; 3]);
    let mut failed = credits();
    failed.root_draws = 1;
    let before = failed;
    assert!(matches!(
        NormalOverworldBase3d::new(0, &mut failed),
        Err(Base3dError::RootDrawLimit)
    ));
    assert_eq!(failed, before);
    let mut failed = credits();
    failed.resource_hashes = 0;
    let before = failed;
    assert!(matches!(
        NormalOverworldBase3d::new(0, &mut failed),
        Err(Base3dError::ResourceHashLimit)
    ));
    assert_eq!(failed, before);
    Ok(())
}

#[test]
fn base3d_volume_uses_own_equations_negative_neighbors_split_ranges_and_bounds()
-> Result<(), String> {
    let mut work = credits();
    let normal = NormalOverworldBase3d::new(-42, &mut work).map_err(show)?;
    let charged = work;
    let sampler = normal.sampler();
    for x in [-1, 0] {
        let position = ChunkPos { x, z: -1 };
        let whole = sampler
            .sample_volume(position, -1, 1, limits())
            .map_err(show)?;
        assert_eq!((whole.values().len(), whole.layer_samples), (512, 512 * 40));
        for y in [-1, 0] {
            let split = sampler
                .sample_volume(position, y, y + 1, limits())
                .map_err(show)?;
            for lx in 0..16 {
                for lz in 0..16 {
                    let point = [x * 16 + i32::from(lx), y, -16 + i32::from(lz)];
                    let expected = source_value(sampler, point, true)?.0.to_bits();
                    assert_eq!(
                        whole
                            .value(lx, y, lz)
                            .ok_or("missing whole cell")?
                            .to_bits(),
                        expected
                    );
                    assert_eq!(
                        split
                            .value(lx, y, lz)
                            .ok_or("missing split cell")?
                            .to_bits(),
                        expected
                    );
                }
            }
        }
        assert!(whole.value(16, 0, 0).is_none());
        assert!(whole.value(0, 1, 0).is_none());
    }
    for y in [-64, 319] {
        let slab = sampler
            .sample_volume(ChunkPos { x: 0, z: 0 }, y, y + 1, limits())
            .map_err(show)?;
        for (x, z) in [(0, 0), (15, 15)] {
            assert_eq!(
                slab.value(x, y, z).ok_or("missing edge cell")?.to_bits(),
                source_value(sampler, [i32::from(x), y, i32::from(z)], true)?
                    .0
                    .to_bits()
            );
        }
    }
    let full = sampler
        .sample_volume(ChunkPos { x: -1, z: 1 }, -64, 320, limits())
        .map_err(show)?;
    assert_eq!(
        (full.values().len(), full.layer_samples),
        (98304, 98304 * 40)
    );
    assert!(full.values().iter().all(|value| value.is_finite()));
    for (x, y, z) in [
        (0, -64, 0),
        (15, -64, 15),
        (3, 0, 7),
        (9, 127, 2),
        (0, 319, 15),
        (15, 319, 0),
    ] {
        let expected = source_value(sampler, [-16 + i32::from(x), y, 16 + i32::from(z)], true)?
            .0
            .to_bits();
        assert_eq!(
            full.value(x, y, z)
                .ok_or("missing full-height cell")?
                .to_bits(),
            expected
        );
    }
    assert_eq!(work, charged);
    assert!(matches!(
        sampler.sample_volume(
            ChunkPos { x: 0, z: 0 },
            -64,
            320,
            Base3dLimits {
                maximum_layer_samples: 98304 * 40 - 1,
                ..limits()
            }
        ),
        Err(Base3dError::LayerSampleLimit)
    ));
    assert!(matches!(
        sampler.sample_volume(
            ChunkPos { x: 0, z: 0 },
            -64,
            320,
            Base3dLimits {
                maximum_samples: 98303,
                ..limits()
            }
        ),
        Err(Base3dError::SampleLimit)
    ));
    assert!(matches!(
        sampler.sample_volume(
            ChunkPos { x: 0, z: 0 },
            0,
            1,
            Base3dLimits {
                maximum_storage_bytes: 0,
                ..limits()
            }
        ),
        Err(Base3dError::StorageLimit)
    ));
    assert!(matches!(
        sampler.sample_volume(ChunkPos { x: i32::MAX, z: 0 }, 0, 1, limits()),
        Err(Base3dError::Geometry(GenerationError::CoordinateOverflow))
    ));
    assert!(matches!(
        sampler.sample_volume(ChunkPos { x: 0, z: 0 }, -65, 0, limits()),
        Err(Base3dError::Geometry(GenerationError::InvalidRange))
    ));
    assert!(
        sampler
            .sample_volume(ChunkPos { x: 0, z: 0 }, 0, 0, limits())
            .map_err(show)?
            .values()
            .is_empty()
    );
    Ok(())
}
