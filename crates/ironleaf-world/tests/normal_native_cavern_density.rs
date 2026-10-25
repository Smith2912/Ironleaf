//! Native-component decomposition only; these values are not a Java oracle.
use ironleaf_model::ChunkPos;
use ironleaf_world::{
    blended_noise::Base3dCredits,
    normal_corner_volume::NormalCornerLimits,
    normal_native_cavern_density::{
        CavernLimit, CavernWorkProvenance, NativeCavernDensityVolume, NativeCavernError,
        NativeCavernLimits,
    },
    normal_native_sloped_cheese::NativeSlopedLimits,
    normal_planar_terrain::PlanarTerrainContext as Context,
    overworld_caves::NormalOverworldSlidCaves,
    overworld_underground_inputs::{NormalUndergroundNoise, normal_underground_noise},
    unadjusted_normal_construction::ConstructionCredits,
    world_random_state::{
        DimensionScope, NoiseDefinition, ResourceKey, WorkCredits, WorldRandomState,
    },
};
const N: usize = 1225;
fn show(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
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
fn base_credits() -> Base3dCredits {
    Base3dCredits {
        root_draws: 2,
        resource_hashes: 1,
        terrain_draws: 100000,
    }
}
fn hash(v: &NativeCavernDensityVolume) -> u64 {
    v.values().iter().fold(0_u64, |a, b| {
        a.wrapping_mul(31).wrapping_add(u64::from(b.to_bits()))
    })
}
fn expected_state(seed: i64) -> Result<WorldRandomState, String> {
    let mut definitions = Vec::with_capacity(2);
    for (kind, name) in [
        (NormalUndergroundNoise::Layer, "minecraft:cave_layer"),
        (NormalUndergroundNoise::Cheese, "minecraft:cave_cheese"),
    ] {
        let plan = normal_underground_noise(kind).map_err(show)?;
        definitions.push(NoiseDefinition::new(
            ResourceKey::new(name).map_err(show)?,
            plan.plan().clone(),
        ));
    }
    let mut state = WorldRandomState::new(seed, DimensionScope::Overworld, false, definitions, 0)
        .map_err(show)?;
    let mut work = credits();
    work.resource_hashes = 2;
    work.construction.named_hashes = 16;
    for name in ["minecraft:cave_layer", "minecraft:cave_cheese"] {
        state
            .noise(ResourceKey::new(name).map_err(show)?, &mut work)
            .map_err(show)?;
    }
    assert_eq!(work.construction.named_hashes, 0);
    assert_eq!(work.resource_hashes, 0);
    assert_eq!(state.cached_noise_count(), 2);
    Ok(state)
}
fn leaf(
    state: &mut WorldRandomState,
    position: ChunkPos,
    cheese: bool,
) -> Result<ironleaf_world::normal_corner_volume::NormalNoiseLattice, String> {
    let layers = if cheese { 14 } else { 2 };
    let name = if cheese {
        "minecraft:cave_cheese"
    } else {
        "minecraft:cave_layer"
    };
    let mut work = zero();
    let value = state
        .noise(ResourceKey::new(name).map_err(show)?, &mut work)
        .map_err(show)?
        .sampler
        .sample_normal_corners(
            position,
            1.0,
            if cheese { 0.6666666666666666 } else { 8.0 },
            NormalCornerLimits {
                maximum_output_values: N,
                maximum_layer_samples: N * layers,
                maximum_parameter_sets: layers,
                maximum_coordinate_admissions: 6 * layers + 3 * N * layers,
                maximum_weighted_additions: N * layers,
                maximum_output_payload_bytes: 4900,
            },
        )
        .map_err(show)?;
    assert_eq!(work, zero());
    assert_eq!(value.work().layer_samples, N * layers);
    Ok(value)
}
fn source_clamp(v: f32, low: f32, high: f32) -> f32 {
    if v < low { low } else { v.min(high) }
}
fn expected_values(
    state: &mut WorldRandomState,
    position: ChunkPos,
    sloped: &[f32],
) -> Result<Vec<f32>, String> {
    let source = leaf(state, position, false)?;
    let mut values = Vec::with_capacity(N);
    values.extend_from_slice(source.values());
    drop(source);
    for v in &mut values {
        *v *= *v;
    }
    for v in &mut values {
        *v *= 4.0_f32;
    }
    let source = leaf(state, position, true)?;
    let mut cheese = Vec::with_capacity(N);
    cheese.extend_from_slice(source.values());
    drop(source);
    for v in &mut cheese {
        *v += 0.27_f32;
    }
    for v in &mut cheese {
        *v = source_clamp(*v, -1.0, 1.0);
    }
    let mut right = Vec::with_capacity(N);
    right.extend(sloped.iter().map(|v| *v * (-0.64_f32)));
    for v in &mut right {
        *v += 1.5_f32;
    }
    for v in &mut right {
        *v = source_clamp(*v, 0.0, 0.5);
    }
    for (v, r) in cheese.iter_mut().zip(right) {
        *v += r;
    }
    for (v, r) in values.iter_mut().zip(cheese) {
        *v += r;
    }
    Ok(values)
}
#[test]
fn normal_native_cavern_density_three_seed_native_decomposition() -> Result<(), String> {
    for seed in [0, -42, i64::MIN] {
        let mut base = base_credits();
        let mut owner = NormalOverworldSlidCaves::new(seed, &mut base).map_err(show)?;
        let base_after = base;
        let mut expected = expected_state(seed)?;
        let mut work = credits();
        for position in [ChunkPos { x: -1, z: -1 }, ChunkPos { x: 0, z: 0 }] {
            let mut provider = owner
                .bind_native_cavern_density(
                    position,
                    Context::UnblendedCacheEnabled,
                    &mut work,
                    NativeCavernLimits::maximum().map_err(show)?,
                )
                .map_err(show)?;
            let binding = provider.binding_work();
            assert_eq!(binding.cache_entries_after, 23);
            let credits_after_bind = work;
            let first = provider.fill_main().map_err(show)?;
            let before = provider.work();
            let second = provider.fill_main().map_err(show)?;
            let after = provider.work();
            assert_eq!(
                (
                    after.completed_requests,
                    after.returned_values,
                    after.leaf_calls,
                    after.sloped_calls
                ),
                (2, 2450, 4, 2)
            );
            assert_eq!(before.operator_values, [N; 9]);
            assert_eq!(after.operator_values, [2 * N; 9]);
            assert_eq!(after.leaf_copy_values, 4900);
            assert_eq!(after.semantic_values, 26950);
            assert_eq!(
                (
                    after.total_layer_reservation,
                    after.leaf_layer_reservation,
                    after.vector_reservation
                ),
                (90100, 39200, 55)
            );
            assert_eq!(
                after.inputs.provenance,
                CavernWorkProvenance::CanonicalNativeComposite
            );
            assert_eq!(after.inputs.synthetic_modeled_layer_points, 0);
            assert_eq!(before.inputs.completed_owner_hits, 2);
            assert_eq!(after.inputs.completed_owner_hits, 4);
            for (i, layers) in [2, 14].into_iter().enumerate() {
                let a = before.inputs.leaves[i];
                let b = after.inputs.leaves[i];
                assert_eq!(a.layer_samples, N * layers);
                assert_eq!(b.layer_samples, 2 * N * layers);
                assert_eq!(b.parameter_sets, 2 * layers);
                assert_eq!(b.coordinate_admissions, 2 * layers * (3 * N + 6));
                assert_eq!(b.weighted_additions, 2 * N * layers);
            }
            let a = before.inputs.nested.ok_or("nested before")?;
            let b = after.inputs.nested.ok_or("nested after")?;
            assert_eq!(a.inputs, b.inputs);
            assert_eq!(a.operator_values, b.operator_values);
            assert_eq!(
                (b.completed_requests, b.cache_fills, b.cache_hits),
                (2, 1, 1)
            );
            assert_eq!(b.copied_values, 2450);
            assert!(after.inputs.canonical_layer_points <= 90100);
            assert_eq!(
                after.inputs.canonical_layer_points,
                b.inputs.canonical_layer_points + 39200
            );
            assert!(after.source_bound_vector_attempts() <= 55);
            assert_eq!(after.charged_float_peak, 65880);
            assert!(!provider.failed());
            let memory = provider.memory_plan();
            assert_eq!(memory.existing_owner, 654304);
            assert!(memory.private_metadata_upper <= 32768);
            assert_eq!(
                memory.logical_resident_upper,
                654304 + memory.private_metadata_upper + 65880
            );
            assert!(memory.logical_resident_upper <= 752952);
            let auxiliary = memory.logical_resident_upper + 654304 + 16 * 4900 + 32768;
            assert!(auxiliary <= 2097152);
            eprintln!(
                "native cavern sizeof: {memory:?}; canonical auxiliary logical upper: {auxiliary}"
            );
            assert_eq!(provider.seed(), seed);
            assert_eq!(provider.position(), position);
            assert_eq!(
                first.phase(),
                "ironleaf:overworld/native_unblended_cavern_density_pre_subtractions"
            );
            assert_eq!(first.origin(), [position.x * 16, -64, position.z * 16]);
            assert_eq!(first.sizes(), [5, 49, 5]);
            assert_eq!(first.steps(), [4, 8, 4]);
            assert_eq!(
                first.inclusive_max(),
                [position.x * 16 + 19, 327, position.z * 16 + 19]
            );
            assert_ne!(first.values().as_ptr(), second.values().as_ptr());
            let old = hash(&first);
            drop(provider);
            assert_eq!(work, credits_after_bind);
            assert_eq!(owner.cached_noise_count(), 23);
            let mut empty = zero();
            let mut nested = owner
                .bind_native_sloped_cheese(
                    position,
                    Context::UnblendedCacheEnabled,
                    &mut empty,
                    NativeSlopedLimits::maximum().map_err(show)?,
                )
                .map_err(show)?;
            let left = nested.fill_main().map_err(show)?;
            let right = nested.fill_main().map_err(show)?;
            assert_eq!(nested.work().cache_hits, 1);
            drop(nested);
            assert_eq!(empty, zero());
            let values = expected_values(&mut expected, position, left.values())?;
            for (actual, want) in first.values().iter().zip(&values) {
                assert_eq!(actual.to_bits(), want.to_bits());
            }
            drop(values);
            let values = expected_values(&mut expected, position, right.values())?;
            for (actual, want) in second.values().iter().zip(&values) {
                assert_eq!(actual.to_bits(), want.to_bits());
            }
            for (x, y, z, index) in [
                (0, 0, 0, 0),
                (0, 48, 0, 48),
                (1, 0, 0, 49),
                (0, 0, 1, 245),
                (4, 48, 4, 1224),
            ] {
                assert_eq!(
                    first.value(x, y, z).ok_or("value")?.to_bits(),
                    first.values()[index].to_bits()
                );
                assert_eq!(
                    first.coordinate(x, y, z).ok_or("coordinate")?,
                    [
                        position.x * 16 + i32::from(x) * 4,
                        -64 + i32::from(y) * 8,
                        position.z * 16 + i32::from(z) * 4
                    ]
                );
            }
            assert_eq!(first.coordinate(5, 0, 0), None);
            assert_eq!(first.value(0, 49, 0), None);
            assert_eq!(hash(&first), old);
            assert_eq!(base, base_after);
            assert_eq!(expected.cached_noise_count(), 2);
        }
    }
    Ok(())
}
#[test]
fn normal_native_cavern_density_owner_scope_and_failure_custody() -> Result<(), String> {
    let mut base = base_credits();
    let mut owner = NormalOverworldSlidCaves::new(-42, &mut base).map_err(show)?;
    let base_after = base;
    let mut work = credits();
    let before = work;
    for context in [Context::BlendingRequested, Context::UncachedRequested] {
        assert_eq!(
            owner
                .bind_native_cavern_density(
                    ChunkPos { x: 0, z: 0 },
                    context,
                    &mut work,
                    NativeCavernLimits::maximum().map_err(show)?
                )
                .err(),
            Some(NativeCavernError::Context)
        );
    }
    for position in [
        ChunkPos { x: i32::MIN, z: 0 },
        ChunkPos { x: i32::MAX, z: 0 },
        ChunkPos { x: 0, z: i32::MIN },
        ChunkPos { x: 0, z: i32::MAX },
    ] {
        assert!(
            owner
                .bind_native_cavern_density(
                    position,
                    Context::UnblendedCacheEnabled,
                    &mut work,
                    NativeCavernLimits::maximum().map_err(show)?
                )
                .is_err()
        );
    }
    let mut bad = NativeCavernLimits::maximum().map_err(show)?;
    bad.maximum_requests = 0;
    assert_eq!(
        owner
            .bind_native_cavern_density(
                ChunkPos { x: 0, z: 0 },
                Context::UnblendedCacheEnabled,
                &mut work,
                bad
            )
            .err(),
        Some(NativeCavernError::InvalidLimit(CavernLimit::Requests))
    );
    assert_eq!(work, before);
    assert_eq!(owner.cached_noise_count(), 0);
    let mut prior: Option<[NativeCavernDensityVolume; 2]> = None;
    for position in [ChunkPos { x: 0, z: 0 }, ChunkPos { x: -1, z: -1 }] {
        let old = prior.as_ref().map(|p| [hash(&p[0]), hash(&p[1])]);
        let mut provider = owner
            .bind_native_cavern_density(
                position,
                Context::UnblendedCacheEnabled,
                &mut work,
                NativeCavernLimits::maximum().map_err(show)?,
            )
            .map_err(show)?;
        let first = provider.fill_main().map_err(show)?;
        let second = provider.fill_main().map_err(show)?;
        let before = provider.work();
        assert_eq!(
            (
                before.completed_requests,
                before.leaf_calls,
                before.sloped_calls
            ),
            (2, 4, 2)
        );
        assert_eq!(before.inputs.nested.ok_or("nested")?.cache_hits, 1);
        assert_eq!(
            provider.fill_main().err(),
            Some(NativeCavernError::Budget(CavernLimit::Requests))
        );
        let stopped = provider.work();
        assert!(provider.failed());
        assert_eq!(
            provider.fill_main().err(),
            Some(NativeCavernError::FailedCarrier)
        );
        assert_eq!(provider.work(), stopped);
        let auxiliary = provider.memory_plan().logical_resident_upper + 4 * 4900 + 32768;
        assert!(auxiliary <= 2097152);
        drop(provider);
        if let (Some(previous), Some(hashes)) = (&prior, old) {
            assert_eq!([hash(&previous[0]), hash(&previous[1])], hashes);
        }
        assert!(first.values().iter().all(|v| v.is_finite()));
        assert!(second.values().iter().all(|v| v.is_finite()));
        prior = Some([first, second]);
    }
    let warm = work;
    for position in [
        ChunkPos {
            x: -134217728,
            z: 0,
        },
        ChunkPos { x: 134217726, z: 0 },
        ChunkPos {
            x: 0,
            z: -134217728,
        },
        ChunkPos { x: 0, z: 134217726 },
    ] {
        let mut empty = zero();
        let provider = owner
            .bind_native_cavern_density(
                position,
                Context::UnblendedCacheEnabled,
                &mut empty,
                NativeCavernLimits::maximum().map_err(show)?,
            )
            .map_err(show)?;
        assert_eq!(provider.work().own_vector_attempts, 0);
        assert_eq!(provider.work().leaf_calls, 0);
        assert_eq!(provider.work().inputs.canonical_layer_points, 0);
        drop(provider);
        assert_eq!(empty, zero());
    }
    assert_eq!(owner.cached_noise_count(), 23);
    assert_eq!(work, warm);
    assert_eq!(base, base_after);
    Ok(())
}
