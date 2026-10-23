//! Original authored/source-equation cases. No genuine Java float oracle.
use ironleaf_model::ChunkPos;
use ironleaf_world::{
    blended_noise::{
        Base3dCornerError, Base3dCornerLimits, Base3dCornerVolume, Base3dCornerWork, Base3dCredits,
        Base3dError, Base3dLimits, BlendedSampler, NormalOverworldBase3d,
    },
    generation::GenerationError,
    normal_corner_volume::NormalCornerError,
    perlin_noise::PerlinNoise,
};

fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn position(x: i32, z: i32) -> ChunkPos {
    ChunkPos { x, z }
}
fn limits() -> Base3dCornerLimits {
    Base3dCornerLimits {
        maximum_output_values: 1225,
        maximum_layer_samples: 49000,
        maximum_live_f32_payload_bytes: 14700,
    }
}
fn owner(seed: i64) -> Result<(NormalOverworldBase3d, Base3dCredits), String> {
    let mut credits = Base3dCredits {
        root_draws: 2,
        resource_hashes: 1,
        terrain_draws: 100000,
    };
    let value = NormalOverworldBase3d::new(seed, &mut credits).map_err(show)?;
    Ok((value, credits))
}
fn sample(owner: &NormalOverworldBase3d, x: i32, z: i32) -> Result<Base3dCornerVolume, String> {
    owner
        .sample_normal_corners(position(x, z), limits())
        .map_err(show)
}
fn assert_work(value: &Base3dCornerVolume) {
    assert_eq!(
        value.work(),
        Base3dCornerWork {
            output_values: 1225,
            layer_samples: 49000,
            parameter_sets: 40,
            peak_f32_payload_bytes: 14700,
        }
    );
    assert_eq!(core::mem::size_of_val(value.values()), 4900);
}

// Independent original equation helper is reused from the accepted authored
// tests/blended_noise.rs. It does not call any production sampling method.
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
    equations: &mut usize,
) -> Result<f32, String> {
    let mut sum = 0.0_f32;
    for index in range {
        let layer = sampler.layer(index).ok_or("missing layer")?;
        let point = [
            f64::from(point[0]) * (scales[0] * layer.frequency),
            f64::from(point[1]) * (scales[1] * layer.frequency),
            f64::from(point[2]) * (scales[0] * layer.frequency),
        ];
        sum += layer.weight * equation(&layer.noise, point, layer.fudge_y_scale, true);
        *equations += 1;
    }
    Ok(sum)
}
fn source_choice(
    sampler: &BlendedSampler,
    point: [i32; 3],
    equations: &mut usize,
) -> Result<f32, String> {
    let xz = 684.412_f64 * 0.25;
    let y = 684.412_f64 * 0.125;
    Ok(
        (source_group(sampler, point, 32..40, [xz / 80.0, y / 160.0], equations)? + 0.5_f32)
            .clamp(0.0, 1.0),
    )
}
fn source_value(
    sampler: &BlendedSampler,
    point: [i32; 3],
    equations: &mut usize,
) -> Result<f32, String> {
    let choice = source_choice(sampler, point, equations)?;
    let scales = [684.412_f64 * 0.25, 684.412_f64 * 0.125];
    let first = source_group(sampler, point, 0..16, scales, equations)?;
    let second = source_group(sampler, point, 16..32, scales, equations)?;
    Ok(if choice == 0.0 {
        first
    } else if choice == 1.0 {
        second
    } else {
        lerp(choice, first, second)
    })
}

#[test]
fn base3d_corners_source_equations() -> Result<(), String> {
    let mut equations = 0;
    for seed in [0, -42, i64::MIN] {
        let (owner, _) = owner(seed)?;
        let volume = sample(&owner, -1, -1)?;
        assert_work(&volume);
        for (local, world) in [
            ([0, 0, 0], [-16, -64, -16]),
            ([1, 8, 2], [-12, 0, -8]),
            ([4, 48, 4], [0, 320, 0]),
        ] {
            assert_eq!(volume.coordinate(local[0], local[1], local[2]), Some(world));
            assert_eq!(
                volume
                    .value(local[0], local[1], local[2])
                    .ok_or("corner")?
                    .to_bits(),
                source_value(owner.sampler(), world, &mut equations)?.to_bits()
            );
        }
    }
    assert_eq!(equations, 360);
    let mut witnesses = [None; 3];
    let mut tuples = 0;
    let survey_start = equations;
    'survey: for seed in [0, -42, i64::MIN] {
        let (owner, _) = owner(seed)?;
        for z in [-16, 0, 32] {
            for x in [-64, -16, 0, 16, 64] {
                for y in [-64, 0, 64, 312, 320] {
                    let point = [x, y, z];
                    let choice = source_choice(owner.sampler(), point, &mut equations)?;
                    let category = if choice == 0.0 {
                        0
                    } else if choice == 1.0 {
                        2
                    } else {
                        1
                    };
                    witnesses[category].get_or_insert((seed, point, choice.to_bits()));
                    tuples += 1;
                    if witnesses.iter().all(Option::is_some) {
                        break 'survey;
                    }
                }
            }
        }
    }
    assert!(tuples <= 225);
    assert_eq!(equations - survey_start, tuples * 8);
    if witnesses.iter().any(Option::is_none) {
        return Err(format!(
            "endpoint coverage gap after {tuples}/225 tuples: {witnesses:?}"
        ));
    }
    // Stable log evidence names the actual source-derived witnesses; not Java data.
    eprintln!("authored endpoint witnesses ({tuples}/225): {witnesses:?}");
    for (seed, point, _) in witnesses.into_iter().flatten() {
        let (owner, _) = owner(seed)?;
        let volume = sample(&owner, point[0] / 16, point[2] / 16)?;
        assert_work(&volume);
        let y = u8::try_from((point[1] + 64) / 8).map_err(show)?;
        assert_eq!(
            volume.value(0, y, 0).ok_or("endpoint")?.to_bits(),
            source_value(owner.sampler(), point, &mut equations)?.to_bits()
        );
    }
    assert!(equations <= 2280);
    Ok(())
}

fn faces(
    a: &Base3dCornerVolume,
    east: &Base3dCornerVolume,
    south: &Base3dCornerVolume,
) -> Result<(), String> {
    for y in 0..49 {
        for other in 0..5 {
            assert_eq!(
                a.value(4, y, other).ok_or("east")?.to_bits(),
                east.value(0, y, other).ok_or("west")?.to_bits()
            );
            assert_eq!(
                a.value(other, y, 4).ok_or("south")?.to_bits(),
                south.value(other, y, 0).ok_or("north")?.to_bits()
            );
        }
    }
    Ok(())
}

#[test]
fn base3d_corners_frame_and_adjacent_faces() -> Result<(), String> {
    let (owner, _) = owner(0)?;
    let volume = sample(&owner, -1, -1)?;
    assert!(
        volume
            .values()
            .iter()
            .any(|v| v.to_bits() != volume.values()[0].to_bits())
    );
    assert_eq!(volume.position(), position(-1, -1));
    assert_eq!(volume.origin(), [-16, -64, -16]);
    assert_eq!(volume.sizes(), [5, 49, 5]);
    assert_eq!(volume.steps(), [4, 8, 4]);
    assert_eq!(volume.inclusive_max(), [3, 327, 3]);
    for (index, local, world) in [
        (0, [0, 0, 0], [-16, -64, -16]),
        (48, [0, 48, 0], [-16, 320, -16]),
        (49, [1, 0, 0], [-12, -64, -16]),
        (245, [0, 0, 1], [-16, -64, -12]),
        (1224, [4, 48, 4], [0, 320, 0]),
    ] {
        assert_eq!(volume.coordinate(local[0], local[1], local[2]), Some(world));
        assert_eq!(
            volume.values()[index].to_bits(),
            volume
                .value(local[0], local[1], local[2])
                .ok_or("literal index")?
                .to_bits()
        );
    }
    for local in [[5, 0, 0], [0, 49, 0], [0, 0, 5], [255, 255, 255]] {
        assert_eq!(volume.coordinate(local[0], local[1], local[2]), None);
        assert_eq!(volume.value(local[0], local[1], local[2]), None);
    }
    faces(&volume, &sample(&owner, 0, -1)?, &sample(&owner, -1, 0)?)?;
    let positive = sample(&owner, 1, 1)?;
    faces(&positive, &sample(&owner, 2, 1)?, &sample(&owner, 1, 2)?)?;
    Ok(())
}

#[test]
fn base3d_corners_limits_and_failure_custody() -> Result<(), String> {
    let (owner, credits) = owner(-42)?;
    let saved_credits = credits;
    let construction_draws = owner.sampler().construction_draws();
    let layers: Vec<_> = (0..40)
        .map(|i| owner.sampler().layer(i).copied().ok_or("layer"))
        .collect::<Result<_, _>>()?;
    let volume = sample(&owner, 0, 0)?;
    assert_work(&volume);
    for (cap, error) in [
        (
            Base3dCornerLimits {
                maximum_output_values: 1224,
                ..limits()
            },
            Base3dCornerError::OutputLimit,
        ),
        (
            Base3dCornerLimits {
                maximum_layer_samples: 48999,
                ..limits()
            },
            Base3dCornerError::LayerSampleLimit,
        ),
        (
            Base3dCornerLimits {
                maximum_live_f32_payload_bytes: 14699,
                ..limits()
            },
            Base3dCornerError::StorageLimit,
        ),
        (
            Base3dCornerLimits {
                maximum_output_values: 0,
                ..limits()
            },
            Base3dCornerError::OutputLimit,
        ),
        (
            Base3dCornerLimits {
                maximum_layer_samples: 0,
                ..limits()
            },
            Base3dCornerError::LayerSampleLimit,
        ),
        (
            Base3dCornerLimits {
                maximum_live_f32_payload_bytes: 0,
                ..limits()
            },
            Base3dCornerError::StorageLimit,
        ),
    ] {
        assert_eq!(
            owner.sample_normal_corners(position(0, 0), cap).err(),
            Some(error)
        );
    }
    for point in [
        position(134217726, 0),
        position(-134217728, 0),
        position(0, 134217726),
        position(0, -134217728),
    ] {
        let edge = owner.sample_normal_corners(point, limits()).map_err(show)?;
        assert_work(&edge);
        assert!(edge.values().iter().all(|v| v.is_finite()));
    }
    for point in [
        position(134217727, 0),
        position(-134217729, 0),
        position(0, 134217727),
        position(0, -134217729),
    ] {
        assert_eq!(
            owner.sample_normal_corners(point, limits()).err(),
            Some(Base3dCornerError::Frame(
                NormalCornerError::CoordinateOverflow
            ))
        );
    }
    assert_eq!(credits, saved_credits);
    assert_eq!(owner.sampler().construction_draws(), construction_draws);
    for (index, before) in layers.iter().enumerate() {
        let after = owner.sampler().layer(index).ok_or("after layer")?;
        assert_eq!(before.frequency.to_bits(), after.frequency.to_bits());
        assert_eq!(
            before.fudge_y_scale.to_bits(),
            after.fudge_y_scale.to_bits()
        );
        assert_eq!(before.weight.to_bits(), after.weight.to_bits());
        let (a, offsets_a) = before.noise.parts();
        let (b, offsets_b) = after.noise.parts();
        assert_eq!(a, b);
        assert_eq!(offsets_a.map(f64::to_bits), offsets_b.map(f64::to_bits));
    }
    Ok(())
}

#[test]
fn base3d_corners_existing_volume_overlap() -> Result<(), String> {
    let band_limits = Base3dLimits {
        maximum_samples: 256,
        maximum_layer_samples: 10240,
        maximum_entries: 0,
        maximum_storage_bytes: 3072,
    };
    let mut equations = 0;
    for (seed, pos) in [(0, position(0, 0)), (-42, position(-1, -1))] {
        let (owner, _) = owner(seed)?;
        let corners = owner.sample_normal_corners(pos, limits()).map_err(show)?;
        for y in [-64, 0, 312] {
            for dz in 0..2 {
                for dx in 0..2 {
                    // Both local axes16 select (chunkX+1,chunkZ+1), not one neighbor.
                    let band = owner
                        .sampler()
                        .sample_volume(position(pos.x + dx, pos.z + dz), y, y + 1, band_limits)
                        .map_err(show)?;
                    for z in 0_u8..5 {
                        for x in 0_u8..5 {
                            if i32::from(x == 4) != dx || i32::from(z == 4) != dz {
                                continue;
                            }
                            let local_y = u8::try_from((y + 64) / 8).map_err(show)?;
                            assert_eq!(
                                corners.value(x, local_y, z).ok_or("corner")?.to_bits(),
                                band.value((x * 4) % 16, y, (z * 4) % 16)
                                    .ok_or("old band")?
                                    .to_bits()
                            );
                        }
                    }
                }
            }
        }
        for z in 0..5 {
            for x in 0..5 {
                let point = [
                    pos.x * 16 + i32::from(x) * 4,
                    320,
                    pos.z * 16 + i32::from(z) * 4,
                ];
                assert_eq!(
                    corners.value(x, 48, z).ok_or("Y320")?.to_bits(),
                    source_value(owner.sampler(), point, &mut equations)?.to_bits()
                );
            }
        }
        assert_eq!(
            owner
                .sampler()
                .sample_volume(pos, 320, 321, band_limits)
                .err(),
            Some(Base3dError::Geometry(GenerationError::InvalidRange))
        );
    }
    assert_eq!(equations, 2000);
    Ok(())
}
