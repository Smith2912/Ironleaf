//! Internal native decomposition and legacy bridge checks, not Java fixtures.
use ironleaf_model::ChunkPos;
use ironleaf_world::{
    blended_noise::Base3dCredits,
    normal_corner_volume::{NormalCornerLimits, NormalNoiseLattice},
    normal_native_cavern_density::NativeCavernDensityVolume,
    normal_native_caves_context::NativeCavesLimits,
    normal_native_sloped_cheese::NativeSlopedCheeseVolume,
    normal_native_spaghetti_roughness::{
        NativeRoughnessError, NativeRoughnessLimits, NativeSpaghettiRoughnessVolume,
        RoughnessProvenance, RoughnessRole,
    },
    normal_planar_terrain::PlanarTerrainContext as Context,
    overworld_cave_entrances::{CaveEntranceNoise, normal_cave_entrance_noise},
    overworld_caves::NormalOverworldSlidCaves,
    unadjusted_normal_construction::ConstructionCredits,
    world_random_state::{DimensionScope, ResourceKey, WorkCredits, WorldRandomState},
};
type Outputs = (
    NativeSlopedCheeseVolume,
    NativeSpaghettiRoughnessVolume,
    NativeSlopedCheeseVolume,
    NativeCavernDensityVolume,
    NativeSpaghettiRoughnessVolume,
);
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
fn hash(v: &[f32]) -> u64 {
    v.iter().fold(0_u64, |a, b| {
        a.wrapping_mul(31).wrapping_add(u64::from(b.to_bits()))
    })
}
fn equal(a: &[f32], b: &[f32]) {
    assert_eq!(a.len(), N);
    assert_eq!(b.len(), N);
    for (a, b) in a.iter().zip(b) {
        assert_eq!(a.to_bits(), b.to_bits());
    }
}
fn expected_state(seed: i64) -> Result<WorldRandomState, String> {
    let mut definitions = Vec::with_capacity(2);
    for kind in [
        CaveEntranceNoise::RoughnessModulator,
        CaveEntranceNoise::Roughness,
    ] {
        definitions.push(
            normal_cave_entrance_noise(kind)
                .map_err(show)?
                .into_definition(),
        );
    }
    let mut state = WorldRandomState::new(seed, DimensionScope::Overworld, false, definitions, 0)
        .map_err(show)?;
    let mut work = credits();
    work.resource_hashes = 2;
    work.construction.named_hashes = 4;
    for name in [
        "minecraft:spaghetti_roughness_modulator",
        "minecraft:spaghetti_roughness",
    ] {
        state
            .noise(ResourceKey::new(name).map_err(show)?, &mut work)
            .map_err(show)?;
    }
    assert_eq!(work.resource_hashes, 0);
    assert_eq!(work.construction.named_hashes, 0);
    assert_eq!(state.cached_noise_count(), 2);
    Ok(state)
}
fn leaf(
    state: &mut WorldRandomState,
    position: ChunkPos,
    kind: CaveEntranceNoise,
) -> Result<NormalNoiseLattice, String> {
    let name = match kind {
        CaveEntranceNoise::RoughnessModulator => "minecraft:spaghetti_roughness_modulator",
        CaveEntranceNoise::Roughness => "minecraft:spaghetti_roughness",
        _ => return Err("unexpected expected-leaf kind".into()),
    };
    let key = ResourceKey::new(name).map_err(show)?;
    let mut work = zero();
    let lattice = state
        .noise(key, &mut work)
        .map_err(show)?
        .sampler
        .sample_normal_corners(
            position,
            1.0,
            1.0,
            NormalCornerLimits {
                maximum_output_values: N,
                maximum_layer_samples: 2 * N,
                maximum_parameter_sets: 2,
                maximum_coordinate_admissions: 12 + 6 * N,
                maximum_weighted_additions: 2 * N,
                maximum_output_payload_bytes: 4900,
            },
        )
        .map_err(show)?;
    assert_eq!(work, zero());
    assert_eq!(lattice.work().layer_samples, 2 * N);
    Ok(lattice)
}
fn expected(state: &mut WorldRandomState, position: ChunkPos) -> Result<Vec<f32>, String> {
    let source = leaf(state, position, CaveEntranceNoise::RoughnessModulator)?;
    let mut result = Vec::with_capacity(N);
    result.extend_from_slice(source.values());
    drop(source);
    for v in &mut result {
        *v *= -0.05_f32;
    }
    for v in &mut result {
        *v += -0.05_f32;
    }
    let source = leaf(state, position, CaveEntranceNoise::Roughness)?;
    let mut raw = Vec::with_capacity(N);
    raw.extend_from_slice(source.values());
    drop(source);
    for v in &mut raw {
        *v = v.abs();
    }
    for v in &mut raw {
        *v += -0.4_f32;
    }
    for (v, r) in result.iter_mut().zip(raw) {
        *v *= r;
    }
    Ok(result)
}

#[test]
fn normal_native_spaghetti_roughness_three_seed_canonical_composition() -> Result<(), String> {
    let mut layers = 0;
    for seed in [0, -42, i64::MIN] {
        let mut base = base_credits();
        let mut owner = NormalOverworldSlidCaves::new(seed, &mut base).map_err(show)?;
        let base_after = base;
        let mut state = expected_state(seed)?;
        let mut work = credits();
        for position in [ChunkPos { x: -1, z: -1 }, ChunkPos { x: 0, z: 0 }] {
            let mut context = owner
                .bind_native_spaghetti_roughness(
                    position,
                    Context::UnblendedCacheEnabled,
                    &mut work,
                    NativeRoughnessLimits::maximum().map_err(show)?,
                )
                .map_err(show)?;
            let credits_after = work;
            assert_eq!(context.binding_work().cache_entries_after, 23);
            let surface = context.surface_input().map_err(show)?;
            let first = context.entrance_roughness().map_err(show)?;
            let before = context.work();
            let child_before = context.inner_work();
            assert_eq!(before.completed_calls, 2);
            assert_eq!(child_before.completed_calls, 1);
            assert_eq!(before.roughness.cache_fills, 1);
            assert_eq!(before.roughness.cache_hits, 0);
            assert_eq!(before.roughness.operator_values, [N; 5]);
            assert_eq!(before.roughness.canonical_layer_points, 4900);
            assert_eq!(before.roughness.leaf_copy_values, 2 * N);
            assert_eq!(before.roughness.copied_values, N);
            assert_eq!(before.inner.sloped_fills, 1);
            assert_eq!(before.inner.sloped_hits, 0);
            let selector = context.selector_input().map_err(show)?;
            let cavern = context.cavern_density().map_err(show)?;
            let second = context.underground_roughness().map_err(show)?;
            let done = context.work();
            let inner = context.inner_work();
            assert_eq!(
                (
                    done.attempted_calls,
                    done.admitted_calls,
                    done.completed_calls,
                    done.returned_values
                ),
                (5, 5, 5, 5 * N)
            );
            assert_eq!(
                (
                    done.reserved_layers,
                    done.reserved_semantic_values,
                    done.reserved_vectors,
                    done.charged_float_peak
                ),
                (75400, 36750, 57, 80580)
            );
            assert_eq!(
                done.canonical_layer_points(),
                inner.inputs.canonical_layer_points() + 4900
            );
            assert!(done.canonical_layer_points() <= 75400);
            assert_eq!(done.modeled_layer_points(), 0);
            assert_eq!(done.vector_attempts(), inner.inputs.vector_attempts() + 6);
            assert!(done.vector_attempts() <= 57);
            assert_eq!(done.semantic_values(), 36750);
            assert_eq!(
                (
                    done.roughness.cache_lookups,
                    done.roughness.cache_fills,
                    done.roughness.cache_hits
                ),
                (2, 1, 1)
            );
            assert_eq!(
                (
                    done.roughness.leaf_calls,
                    done.roughness.own_vector_attempts
                ),
                (2, 4)
            );
            assert_eq!(done.roughness.leaves, before.roughness.leaves);
            assert_eq!(
                done.roughness.operator_values,
                before.roughness.operator_values
            );
            assert_eq!(done.roughness.copied_values, 2 * N);
            assert_eq!(done.roughness.semantic_values, 9 * N);
            assert_eq!(
                (
                    done.inner.sloped_fills,
                    done.inner.sloped_hits,
                    done.inner.sloped_copies
                ),
                (1, 2, 3 * N)
            );
            assert!(!context.failed());
            assert_eq!(done.provenance, RoughnessProvenance::CanonicalNative);
            let memory = context.memory_plan();
            assert_eq!(memory.existing_owner, 654304);
            assert!(memory.private_metadata_upper <= 24576);
            assert_eq!(memory.float_payload_upper, 80580);
            assert_eq!(memory.cold_staging, 36608);
            assert_eq!(
                memory.logical_resident_upper,
                654304 + memory.private_metadata_upper + 80580
            );
            let auxiliary = memory.logical_resident_upper + 654304 + 32 * 4900 + 32768;
            assert!(auxiliary <= 2097152);
            eprintln!(
                "native roughness sizeof: {memory:?}; canonical auxiliary logical upper: {auxiliary}"
            );
            assert_eq!(context.seed(), seed);
            assert_eq!(context.position(), position);
            assert_eq!(first.seed(), seed);
            assert_eq!(first.position(), position);
            assert_eq!(first.origin(), [position.x * 16, -64, position.z * 16]);
            assert_eq!(first.sizes(), [5, 49, 5]);
            assert_eq!(first.steps(), [4, 8, 4]);
            assert_eq!(first.provenance(), RoughnessProvenance::CanonicalNative);
            assert_eq!(
                NativeSpaghettiRoughnessVolume::phase(),
                "ironleaf:overworld/native_cached_spaghetti_roughness_pre_entrances"
            );
            equal(first.values(), second.values());
            assert_ne!(first.values().as_ptr(), second.values().as_ptr());
            for (x, y, z, index) in [
                (0, 0, 0, 0),
                (0, 48, 0, 48),
                (1, 0, 0, 49),
                (0, 0, 1, 245),
                (4, 48, 4, 1224),
            ] {
                assert_eq!(
                    first.value(x, y, z).ok_or("point")?.to_bits(),
                    first.values()[index].to_bits()
                );
            }
            assert_eq!(first.value(5, 0, 0), None);
            let old = [
                hash(surface.values()),
                hash(first.values()),
                hash(selector.values()),
                hash(cavern.values()),
                hash(second.values()),
            ];
            layers += done.canonical_layer_points();
            drop(context);
            assert_eq!(work, credits_after);
            assert_eq!(owner.cached_noise_count(), 23);
            assert_eq!(base, base_after);
            let mut empty = zero();
            let mut legacy = owner
                .bind_native_caves_context(
                    position,
                    Context::UnblendedCacheEnabled,
                    &mut empty,
                    NativeCavesLimits::maximum().map_err(show)?,
                )
                .map_err(show)?;
            let a = legacy.surface_input().map_err(show)?;
            let b = legacy.selector_input().map_err(show)?;
            let c = legacy.cavern_density().map_err(show)?;
            equal(a.values(), surface.values());
            equal(b.values(), selector.values());
            equal(c.values(), cavern.values());
            let lw = legacy.work();
            assert_eq!(lw.inputs.legacy, inner.inputs.legacy);
            assert_eq!(lw.inputs.shared, inner.inputs.shared);
            assert_eq!(lw.inputs.cavern, inner.inputs.cavern);
            layers += lw.inputs.canonical_layer_points();
            drop(legacy);
            drop(a);
            drop(b);
            drop(c);
            assert_eq!(empty, zero());
            let expected = expected(&mut state, position)?;
            layers += 4900;
            equal(first.values(), &expected);
            equal(second.values(), &expected);
            assert_eq!(
                [
                    hash(surface.values()),
                    hash(first.values()),
                    hash(selector.values()),
                    hash(cavern.values()),
                    hash(second.values())
                ],
                old
            );
            assert_eq!(state.cached_noise_count(), 2);
        }
    }
    assert!(layers <= 904800);
    Ok(())
}

#[test]
fn normal_native_spaghetti_roughness_scope_and_prior_output_custody() -> Result<(), String> {
    let mut base = base_credits();
    let mut owner = NormalOverworldSlidCaves::new(-42, &mut base).map_err(show)?;
    let base_after = base;
    let mut work = credits();
    let before = work;
    for context in [Context::BlendingRequested, Context::UncachedRequested] {
        assert_eq!(
            owner
                .bind_native_spaghetti_roughness(
                    ChunkPos { x: 0, z: 0 },
                    context,
                    &mut work,
                    NativeRoughnessLimits::maximum().map_err(show)?
                )
                .err(),
            Some(NativeRoughnessError::Context)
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
                .bind_native_spaghetti_roughness(
                    position,
                    Context::UnblendedCacheEnabled,
                    &mut work,
                    NativeRoughnessLimits::maximum().map_err(show)?
                )
                .is_err()
        );
    }
    let mut bad = NativeRoughnessLimits::maximum().map_err(show)?;
    bad.maxima[0] = 0;
    assert!(
        owner
            .bind_native_spaghetti_roughness(
                ChunkPos { x: 0, z: 0 },
                Context::UnblendedCacheEnabled,
                &mut work,
                bad
            )
            .is_err()
    );
    assert_eq!(work, before);
    assert_eq!(owner.cached_noise_count(), 0);
    let mut prior: Option<Outputs> = None;
    let mut layers = 0;
    for position in [ChunkPos { x: 0, z: 0 }, ChunkPos { x: -1, z: -1 }] {
        let old = prior.as_ref().map(|v| {
            [
                hash(v.0.values()),
                hash(v.1.values()),
                hash(v.2.values()),
                hash(v.3.values()),
                hash(v.4.values()),
            ]
        });
        let mut context = owner
            .bind_native_spaghetti_roughness(
                position,
                Context::UnblendedCacheEnabled,
                &mut work,
                NativeRoughnessLimits::maximum().map_err(show)?,
            )
            .map_err(show)?;
        let credits_after = work;
        let surface = context.surface_input().map_err(show)?;
        let first = context.entrance_roughness().map_err(show)?;
        let selector = context.selector_input().map_err(show)?;
        let cavern = context.cavern_density().map_err(show)?;
        let second = context.underground_roughness().map_err(show)?;
        let mut frozen = context.work();
        layers += frozen.canonical_layer_points();
        assert!(frozen.canonical_layer_points() <= 75400);
        assert_eq!(frozen.roughness.canonical_layer_points, 4900);
        assert_eq!(
            context.entrance_roughness().err(),
            Some(NativeRoughnessError::Order {
                expected: None,
                requested: RoughnessRole::EntranceRoughness
            })
        );
        frozen.attempted_calls += 1;
        assert_eq!(context.work(), frozen);
        assert!(context.failed());
        assert_eq!(
            context.surface_input().err(),
            Some(NativeRoughnessError::FailedCarrier)
        );
        assert_eq!(
            context.underground_roughness().err(),
            Some(NativeRoughnessError::FailedCarrier)
        );
        assert_eq!(context.work(), frozen);
        assert!(
            context.memory_plan().logical_resident_upper + 654304 + 32 * 4900 + 32768 <= 2097152
        );
        drop(context);
        assert_eq!(work, credits_after);
        if let (Some(v), Some(h)) = (&prior, old) {
            assert_eq!(
                [
                    hash(v.0.values()),
                    hash(v.1.values()),
                    hash(v.2.values()),
                    hash(v.3.values()),
                    hash(v.4.values())
                ],
                h
            );
        }
        prior = Some((surface, first, selector, cavern, second));
        assert_eq!(owner.cached_noise_count(), 23);
        assert_eq!(base, base_after);
    }
    assert!(layers <= 150800);
    Ok(())
}
