//! Original component decomposition, not independent Java fixtures.
use ironleaf_model::ChunkPos;
use ironleaf_world::{
    blended_noise::Base3dCredits,
    normal_corner_volume::{NormalCornerError, NormalCornerLayout, NormalCornerLimits},
    normal_planar_terrain::{
        PlanarTerrainContext as Context, PlanarTerrainError, PlanarTerrainField as Field,
        PlanarTerrainLimits, PlanarWorkProvenance,
    },
    normal_spline_volume::NativeSplineMemoryPlan,
    overworld_caves::NormalOverworldSlidCaves,
    overworld_router::{NormalRouterNoise, normal_router_noise},
    overworld_shape::normal_jagged_noise,
    terrain_offset::{NormalTerrainOffsetSpline, TerrainCoordinate, unblended_offset},
    terrain_shape::{NormalTerrainShapeKind, NormalTerrainShapeSpline},
    unadjusted_normal_construction::ConstructionCredits,
    world_random_state::{DimensionScope, ResourceKey, WorkCredits, WorldRandomState},
};
const P: usize = 25;
const N: usize = 1225;
const ORDER: [Field; 5] = [
    Field::Offset,
    Field::Jaggedness,
    Field::Factor,
    Field::UnscaledJaggedness,
    Field::Jaggedness,
];
fn show(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}
fn base() -> Base3dCredits {
    Base3dCredits {
        root_draws: 2,
        resource_hashes: 1,
        terrain_draws: 100000,
    }
}
fn credits(hashes: usize) -> WorkCredits {
    WorkCredits {
        resource_hashes: hashes,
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
fn key(name: &str) -> Result<ResourceKey, String> {
    ResourceKey::new(name).map_err(show)
}
fn leaf(layers: usize) -> NormalCornerLimits {
    NormalCornerLimits {
        maximum_output_values: P,
        maximum_layer_samples: P * layers,
        maximum_parameter_sets: layers,
        maximum_coordinate_admissions: 6 * layers + 3 * P * layers,
        maximum_weighted_additions: P * layers,
        maximum_output_payload_bytes: P * 4,
    }
}
fn fold(v: f32) -> f32 {
    let a = v.abs();
    let b = a + (-0.6666667_f32);
    let c = b.abs();
    let d = c + (-0.33333334_f32);
    d * (-3.0_f32)
}
fn expected_state(seed: i64) -> Result<WorldRandomState, String> {
    let mut defs = Vec::with_capacity(5);
    for kind in [
        NormalRouterNoise::Offset,
        NormalRouterNoise::Continentalness,
        NormalRouterNoise::Erosion,
        NormalRouterNoise::Ridge,
    ] {
        defs.push(normal_router_noise(kind).map_err(show)?.into_definition());
    }
    defs.push(normal_jagged_noise().map_err(show)?.into_definition());
    WorldRandomState::new(seed, DimensionScope::Overworld, false, defs, 0).map_err(show)
}
fn expected_planes(
    state: &mut WorldRandomState,
    position: ChunkPos,
    tables: (
        &NormalTerrainOffsetSpline,
        &NormalTerrainShapeSpline,
        &NormalTerrainShapeSpline,
    ),
) -> Result<[[f32; P]; 4], String> {
    // Independent assembly using existing primitives, never the new carrier.
    let mut work = zero();
    let mut shifts = [[0.0_f32; P]; 2];
    {
        let owner = state
            .noise(key("minecraft:offset")?, &mut work)
            .map_err(show)?;
        let a = owner
            .sampler
            .sample_planar_y0(position, 0.25, 0.0, leaf(6))
            .map_err(show)?;
        assert_eq!(a.layout(), NormalCornerLayout::PlanarY0);
        assert_eq!(a.sizes(), [5, 1, 5]);
        assert_eq!(a.steps(), [4, 8, 4]);
        assert_eq!(a.work().coordinate_admissions, 486);
        for (out, v) in shifts[0].iter_mut().zip(a.values()) {
            *out = *v * 4.0_f32;
        }
        let b = owner
            .sampler
            .sample_shift_b_input(position, leaf(6))
            .map_err(show)?;
        assert_eq!(b.layout(), NormalCornerLayout::ShiftBInput);
        assert_eq!(b.sizes(), [5, 5, 1]);
        assert_eq!(b.steps(), [4, 4, 1]);
        assert_eq!(b.origin(), [position.z * 16, position.x * 16, 0]);
        assert_eq!(b.work().coordinate_admissions, 486);
        // YPrime=X, XPrime=Z, so yPrime+5*xPrime == x+5*z.
        shifts[1].copy_from_slice(b.values());
    }
    let mut coordinates = [[0.0_f32; P]; 4];
    for (index, name) in [
        "minecraft:continentalness",
        "minecraft:erosion",
        "minecraft:ridge",
    ]
    .into_iter()
    .enumerate()
    {
        let owner = state.noise(key(name)?, &mut work).map_err(show)?;
        for (at, v) in coordinates[index].iter_mut().enumerate() {
            let x = position.x * 16 + (at % 5) as i32 * 4;
            let z = position.z * 16 + (at / 5) as i32 * 4;
            *v = owner
                .sampler
                .sample([
                    f64::from(x) * 0.25 + f64::from(shifts[0][at]),
                    0.0,
                    f64::from(z) * 0.25 + f64::from(shifts[1][at]),
                ])
                .map_err(show)?;
        }
    }
    let raw = coordinates[2];
    for (v, r) in coordinates[3].iter_mut().zip(raw) {
        *v = fold(r);
    }
    let mut jagged = [0.0_f32; P];
    {
        let owner = state
            .noise(key("minecraft:jagged")?, &mut work)
            .map_err(show)?;
        let noise = owner
            .sampler
            .sample_planar_y0(position, 1500.0, 0.0, leaf(32))
            .map_err(show)?;
        assert_eq!(noise.work().layer_samples, 800);
        assert_eq!(noise.work().coordinate_admissions, 2592);
        jagged.copy_from_slice(noise.values());
    }
    let mut result = [[0.0_f32; P]; 4];
    for (at, &continent) in coordinates[0].iter().enumerate() {
        result[0][at] = unblended_offset(
            tables
                .0
                .sample(
                    |axis| {
                        Ok::<_, String>(match axis {
                            TerrainCoordinate::Continents => continent,
                            TerrainCoordinate::Erosion => coordinates[1][at],
                            TerrainCoordinate::RidgesFolded => coordinates[3][at],
                        })
                    },
                    32,
                )
                .map_err(show)?
                .value,
        );
        let input = [
            continent,
            coordinates[1][at],
            coordinates[2][at],
            coordinates[3][at],
        ];
        result[1][at] = tables.1.sample(input, 32).map_err(show)?.value;
        result[2][at] = tables.2.sample(input, 32).map_err(show)?.value;
    }
    // Same separate whole-array unary and product passes, including zero left.
    for v in &mut jagged {
        *v = if *v > 0.0 { *v } else { *v * 0.5_f32 };
    }
    let unscaled = result[2];
    for ((v, left), right) in result[3].iter_mut().zip(unscaled).zip(jagged) {
        *v = left * right;
    }
    assert_eq!(work, zero());
    Ok(result)
}
#[test]
fn normal_planar_terrain_canonical_three_seed_projection() -> Result<(), String> {
    for seed in [0, -42, i64::MIN] {
        let mut owner = NormalOverworldSlidCaves::new(seed, &mut base()).map_err(show)?;
        let mut actual_work = credits(23);
        let mut expected = expected_state(seed)?;
        let mut expected_work = credits(5);
        for name in [
            "minecraft:offset",
            "minecraft:continentalness",
            "minecraft:erosion",
            "minecraft:ridge",
            "minecraft:jagged",
        ] {
            let _ = expected
                .noise(key(name)?, &mut expected_work)
                .map_err(show)?;
        }
        assert_eq!(expected.cached_noise_count(), 5);
        assert_eq!(expected_work.resource_hashes, 0);
        let offset = NormalTerrainOffsetSpline::new().map_err(show)?;
        let factor = NormalTerrainShapeSpline::new(NormalTerrainShapeKind::Factor).map_err(show)?;
        let unscaled = NormalTerrainShapeSpline::new(NormalTerrainShapeKind::UnscaledJaggedness)
            .map_err(show)?;
        for position in [ChunkPos { x: -1, z: -1 }, ChunkPos { x: 0, z: 0 }] {
            let mut provider = owner
                .bind_planar_terrain(
                    position,
                    Context::UnblendedCacheEnabled,
                    &mut actual_work,
                    PlanarTerrainLimits::maximum().map_err(show)?,
                )
                .map_err(show)?;
            let mut outputs = Vec::with_capacity(5);
            for field in ORDER {
                outputs.push(provider.fill_main(field).map_err(show)?);
            }
            let work = provider.work();
            assert_eq!(
                work.provenance,
                PlanarWorkProvenance::CanonicalPlanarNativeAndScalarTarget
            );
            assert_eq!(
                (
                    work.completed_requests,
                    work.returned_values,
                    work.broadcast_values
                ),
                (5, 6125, 6125)
            );
            assert!(work.canonical_layer_points() <= 1900);
            assert_eq!(work.synthetic_modeled_layer_points, 0);
            assert_eq!(
                work.jagged_leaf_work,
                ironleaf_world::normal_corner_volume::NormalCornerWork {
                    output_values: 25,
                    layer_samples: 800,
                    parameter_sets: 32,
                    coordinate_admissions: 2592,
                    weighted_additions: 800
                }
            );
            assert_eq!(work.metadata_owner_attempts, 4);
            assert_eq!(work.metadata_owner_hits, 4);
            assert_eq!(work.sampling_owner_attempts, work.sampling_owner_hits);
            assert!(
                work.sampling_owner_attempts <= 6
                    && work.cache_lookups <= 23
                    && work.cache_fills <= 9
                    && work.copied_cache_values <= 575
            );
            assert!(
                work.vector_allocation_attempts <= 43
                    && work.charged_float_peak <= 26500
                    && work.scratch_plane_peak <= 11
                    && work.semantic_values <= 7725
            );
            assert!(
                work.spline_points <= 75
                    && work.spline_visits <= 2400
                    && work.spline_callbacks <= 275
                    && work.coordinate_array_requests <= 11
            );
            assert_eq!(provider.binding_work().cache_entries_after, 23);
            assert_eq!(provider.seed(), seed);
            assert_eq!(provider.position(), position);
            let memory = provider.memory_plan();
            assert_eq!(
                memory.logical_resident_upper,
                memory.existing_owner
                    + memory.private_metadata_upper
                    + memory
                        .cold_staging
                        .max(memory.float_payload_upper + memory.coefficient_scratch)
            );
            let old = NativeSplineMemoryPlan::normal_overworld().map_err(show)?;
            let aux = memory.logical_resident_upper
                + 5 * old.exact_noise_entry_bytes
                + core::mem::size_of::<WorldRandomState>()
                + old.table_payload_upper
                + 3 * core::mem::size_of::<NormalTerrainShapeSpline>()
                + 5 * core::mem::size_of::<
                    ironleaf_world::normal_planar_terrain::NormalSlicedTerrainVolume,
                >()
                + 20000
                + old.binding_staging_upper;
            assert!(aux <= 2 * 1024 * 1024);
            eprintln!("planar native sizeof: {memory:?}; canonical auxiliary logical upper: {aux}");
            drop(provider);
            let expected_fields =
                expected_planes(&mut expected, position, (&offset, &factor, &unscaled))?;
            for output in &outputs {
                assert_eq!(output.seed(), seed);
                assert_eq!(output.position(), position);
                assert_eq!(output.sizes(), [5, 49, 5]);
                assert_eq!(output.steps(), [4, 8, 4]);
                assert_eq!(output.values().len(), N);
                assert_eq!(output.source_sizes(), [5, 1, 5]);
                assert_eq!(output.source_steps(), [4, 8, 4]);
                assert_eq!(output.origin(), [position.x * 16, -64, position.z * 16]);
                assert_eq!(
                    output.source_origin(),
                    [position.x * 16, 0, position.z * 16]
                );
                assert_eq!(
                    output.inclusive_max(),
                    [position.x * 16 + 19, 327, position.z * 16 + 19]
                );
                assert_eq!(
                    output.source_inclusive_max(),
                    [position.x * 16 + 19, 7, position.z * 16 + 19]
                );
                let index = match output.field() {
                    Field::Offset => 0,
                    Field::Factor => 1,
                    Field::UnscaledJaggedness => 2,
                    Field::Jaggedness => 3,
                };
                for (column, plane) in output.values().chunks_exact(49).zip(expected_fields[index])
                {
                    for value in column {
                        assert_eq!(value.to_bits(), plane.to_bits());
                    }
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
        }
        assert_eq!(owner.cached_noise_count(), 23);
        assert_eq!(actual_work.resource_hashes, 0);
    }
    Ok(())
}
fn hash(v: &ironleaf_world::normal_planar_terrain::NormalSlicedTerrainVolume) -> u64 {
    v.values().iter().fold(0_u64, |a, b| {
        a.wrapping_mul(31).wrapping_add(u64::from(b.to_bits()))
    })
}
#[test]
fn normal_planar_terrain_owner_context_cache_and_custody() -> Result<(), String> {
    let mut base_work = base();
    let mut owner = NormalOverworldSlidCaves::new(-42, &mut base_work).map_err(show)?;
    let saved_base = base_work;
    let mut work = credits(23);
    let saved = work;
    let limits = PlanarTerrainLimits::maximum().map_err(show)?;
    let position = ChunkPos { x: 0, z: 0 };
    for context in [Context::BlendingRequested, Context::UncachedRequested] {
        assert_eq!(
            owner
                .bind_planar_terrain(position, context, &mut work, limits)
                .err(),
            Some(PlanarTerrainError::Context)
        );
        assert_eq!(work, saved);
        assert_eq!(owner.cached_noise_count(), 0);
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
        assert_eq!(
            owner
                .bind_planar_terrain(pos, Context::UnblendedCacheEnabled, &mut work, limits)
                .err(),
            Some(PlanarTerrainError::Frame(
                NormalCornerError::CoordinateOverflow
            ))
        );
        assert_eq!(work, saved);
        assert_eq!(owner.cached_noise_count(), 0);
    }
    let bad = PlanarTerrainLimits {
        maximum_external_requests: 0,
        ..limits
    };
    assert!(matches!(
        owner.bind_planar_terrain(position, Context::UnblendedCacheEnabled, &mut work, bad),
        Err(PlanarTerrainError::InvalidLimit(_))
    ));
    assert_eq!(work, saved);
    assert_eq!(owner.cached_noise_count(), 0);
    let mut retained = Vec::with_capacity(5);
    for pos in [position, ChunkPos { x: -1, z: -1 }] {
        let prior: Vec<_> = retained.iter().map(hash).collect();
        let mut provider = owner
            .bind_planar_terrain(pos, Context::UnblendedCacheEnabled, &mut work, limits)
            .map_err(show)?;
        let memory = provider.memory_plan();
        let auxiliary = memory.logical_resident_upper
            + 5 * N * 4
            + 10 * core::mem::size_of::<
                ironleaf_world::normal_planar_terrain::NormalSlicedTerrainVolume,
            >()
            + 20000;
        assert!(auxiliary <= 2 * 1024 * 1024);
        let mut outputs = Vec::with_capacity(5);
        for field in ORDER[..4].iter().copied() {
            outputs.push(provider.fill_main(field).map_err(show)?);
        }
        let before = provider.work();
        outputs.push(provider.fill_main(Field::Jaggedness).map_err(show)?);
        let after = provider.work();
        assert_eq!(
            before.canonical_layer_points(),
            after.canonical_layer_points()
        );
        assert_eq!(before.spline_points, after.spline_points);
        assert_eq!(
            before.sampling_owner_attempts,
            after.sampling_owner_attempts
        );
        assert_eq!(after.cache_hits, before.cache_hits + 1);
        assert_eq!(after.cache_lookups, before.cache_lookups + 1);
        assert_eq!(after.copied_cache_values, before.copied_cache_values + 25);
        assert_eq!(after.broadcast_values, before.broadcast_values + 1225);
        assert!(after.canonical_layer_points() <= 1900);
        assert_eq!(after.jagged_leaf_work.layer_samples, 800);
        let hashes: Vec<_> = outputs.iter().map(hash).collect();
        assert!(matches!(
            provider.fill_main(Field::Offset),
            Err(PlanarTerrainError::Budget(_))
        ));
        assert!(provider.failed());
        let stopped = provider.work();
        assert_eq!(
            provider.fill_main(Field::Jaggedness).err(),
            Some(PlanarTerrainError::FailedCarrier)
        );
        assert_eq!(provider.work(), stopped);
        for (v, old) in outputs.iter().zip(hashes) {
            assert_eq!(hash(v), old);
        }
        drop(provider);
        assert_eq!(owner.cached_noise_count(), 23);
        for (v, old) in retained.iter().zip(prior) {
            assert_eq!(hash(v), old);
        }
        retained = outputs;
    }
    let retained_hashes: Vec<_> = retained.iter().map(hash).collect();
    let after = work;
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
            .bind_planar_terrain(pos, Context::UnblendedCacheEnabled, &mut empty, limits)
            .map_err(show)?;
        assert_eq!(provider.work().canonical_layer_points(), 0);
        assert_eq!(provider.work().vector_allocation_attempts, 0);
        assert_eq!(provider.binding_work().resource_hashes_consumed, 0);
        drop(provider);
        assert_eq!(empty, zero());
    }
    for (v, old) in retained.iter().zip(retained_hashes) {
        assert_eq!(hash(v), old);
    }
    assert_eq!(work, after);
    assert_eq!(base_work, saved_base);
    assert_eq!(owner.cached_noise_count(), 23);
    Ok(())
}
