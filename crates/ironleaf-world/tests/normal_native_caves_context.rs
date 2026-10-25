//! Internal component comparison only; not genuine Java fixture evidence.
use ironleaf_model::ChunkPos;
use ironleaf_world::{
    blended_noise::Base3dCredits,
    normal_native_cavern_density::{
        CavernLimit, CavernWorkProvenance, NativeCavernDensityVolume, NativeCavernError,
        NativeCavernLimits,
    },
    normal_native_caves_context::{CavesConsumer, NativeCavesError, NativeCavesLimits},
    normal_native_sloped_cheese::{
        NativeSlopedCheeseVolume, NativeSlopedError, NativeSlopedLimits, SlopedLimit,
    },
    normal_planar_terrain::PlanarTerrainContext as Context,
    overworld_caves::NormalOverworldSlidCaves,
    unadjusted_normal_construction::ConstructionCredits,
    world_random_state::WorkCredits,
};
type Outputs = (
    NativeSlopedCheeseVolume,
    NativeSlopedCheeseVolume,
    NativeCavernDensityVolume,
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
fn hash(values: &[f32]) -> u64 {
    values.iter().fold(0_u64, |a, b| {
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

#[test]
fn normal_native_caves_context_canonical_handoff_and_legacy() -> Result<(), String> {
    let mut layers = 0;
    for seed in [0, -42, i64::MIN] {
        let mut base = base_credits();
        let mut owner = NormalOverworldSlidCaves::new(seed, &mut base).map_err(show)?;
        let base_after = base;
        let mut work = credits();
        for position in [ChunkPos { x: -1, z: -1 }, ChunkPos { x: 0, z: 0 }] {
            let mut context = owner
                .bind_native_caves_context(
                    position,
                    Context::UnblendedCacheEnabled,
                    &mut work,
                    NativeCavesLimits::maximum().map_err(show)?,
                )
                .map_err(show)?;
            let binding = context.binding_work();
            assert_eq!(binding.cache_entries_after, 23);
            let credits_after = work;
            let surface = context.surface_input().map_err(show)?;
            let first = context.work();
            let legacy = first.inputs.legacy.ok_or("first legacy")?;
            assert_eq!(
                (
                    legacy.cache_fills,
                    legacy.cache_hits,
                    legacy.completed_requests
                ),
                (1, 0, 1)
            );
            let retained_vectors = legacy.source_bound_vector_attempts();
            let retained_layers = legacy.inputs.canonical_layer_points;
            assert!(retained_vectors <= 44);
            assert!(retained_layers <= 50900);
            assert_eq!(legacy.semantic_charges, 8 * N);
            assert_eq!(first.inputs.shared.handoffs, 1);
            assert_eq!(first.inputs.shared.moved_values, N);
            assert!(first.inputs.shared.cache_identity_preserved);
            let selector = context.selector_input().map_err(show)?;
            let cavern = context.cavern_density().map_err(show)?;
            let done = context.work();
            assert_eq!(
                (
                    done.attempted_calls,
                    done.admitted_calls,
                    done.completed_calls
                ),
                (3, 3, 3)
            );
            assert_eq!(
                (
                    done.reserved_layers,
                    done.reserved_semantic_values,
                    done.reserved_vectors
                ),
                (70500, 25725, 51)
            );
            assert_eq!(done.returned_values, 3 * N);
            assert_eq!(done.inputs.legacy, Some(legacy));
            assert_eq!(
                done.inputs.canonical_layer_points(),
                retained_layers + 19600
            );
            assert!(done.inputs.canonical_layer_points() <= 70500);
            assert_eq!(done.inputs.fresh_cavern_layer_points(), 19600);
            assert_eq!(done.inputs.semantic_values(), 25725);
            assert_eq!(done.inputs.vector_attempts(), retained_vectors + 7);
            assert!(done.inputs.vector_attempts() <= 51);
            assert_eq!(done.inputs.synthetic_modeled_layers, 0);
            assert_eq!(done.inputs.shared.completed_copies, 2);
            assert_eq!(done.inputs.shared.cache_lookups, 2);
            assert_eq!(done.inputs.shared.cache_hits, 2);
            assert_eq!(done.inputs.shared.copied_values, 2 * N);
            assert_eq!(done.inputs.shared.vector_attempts, 2);
            assert_eq!(done.inputs.shared.handoff_copy_values, 0);
            assert_eq!(done.inputs.shared.handoff_vector_attempts, 0);
            let cw = done.inputs.cavern;
            assert_eq!(
                cw.inputs.provenance,
                CavernWorkProvenance::SharedCanonicalContext
            );
            assert_eq!(
                (cw.completed_requests, cw.leaf_calls, cw.sloped_calls),
                (1, 2, 1)
            );
            assert_eq!(cw.operator_values, [N; 9]);
            assert_eq!(cw.leaf_copy_values, 2 * N);
            assert_eq!(cw.own_vector_attempts, 3);
            assert_eq!(cw.inputs.source_bound_vector_attempts, retained_vectors + 4);
            assert!(cw.inputs.source_bound_vector_attempts <= 48);
            assert_eq!(
                (
                    cw.total_layer_reservation,
                    cw.leaf_layer_reservation,
                    cw.vector_reservation
                ),
                (70500, 19600, 51)
            );
            assert_eq!(cw.inputs.completed_owner_hits, 2);
            let memory = context.memory_plan();
            assert_eq!(memory.existing_owner, 654304);
            assert!(memory.private_metadata_upper <= 32768);
            assert_eq!(memory.float_payload_upper, 65880);
            assert_eq!(
                memory.logical_resident_upper,
                654304 + memory.private_metadata_upper + 65880
            );
            assert!(memory.logical_resident_upper <= 752952);
            let auxiliary = memory.logical_resident_upper + 32 * 4900 + 32768;
            assert!(auxiliary <= 2097152);
            eprintln!(
                "native caves sizeof: {memory:?}; canonical auxiliary logical upper: {auxiliary}"
            );
            assert_eq!(context.seed(), seed);
            assert_eq!(context.position(), position);
            assert!(!context.failed());
            equal(surface.values(), selector.values());
            assert_ne!(surface.values().as_ptr(), selector.values().as_ptr());
            assert_eq!(surface.origin(), [position.x * 16, -64, position.z * 16]);
            assert_eq!(surface.sizes(), [5, 49, 5]);
            assert_eq!(surface.steps(), [4, 8, 4]);
            assert_eq!(cavern.origin(), surface.origin());
            assert_eq!(cavern.sizes(), surface.sizes());
            assert_eq!(cavern.steps(), surface.steps());
            assert_eq!(
                cavern.phase(),
                "ironleaf:overworld/native_unblended_cavern_density_pre_subtractions"
            );
            let old = [
                hash(surface.values()),
                hash(selector.values()),
                hash(cavern.values()),
            ];
            layers += done.inputs.canonical_layer_points();
            drop(context);
            assert_eq!(work, credits_after);
            assert_eq!(owner.cached_noise_count(), 23);

            // SAME warm owner, sequential providers: no expected-state constructor.
            let mut empty = zero();
            let mut legacy = owner
                .bind_native_sloped_cheese(
                    position,
                    Context::UnblendedCacheEnabled,
                    &mut empty,
                    NativeSlopedLimits::maximum().map_err(show)?,
                )
                .map_err(show)?;
            let a = legacy.fill_main().map_err(show)?;
            let b = legacy.fill_main().map_err(show)?;
            equal(a.values(), surface.values());
            equal(b.values(), selector.values());
            assert_eq!(
                NativeSlopedCheeseVolume::phase(),
                "ironleaf:overworld/native_unblended_sloped_cheese_pre_caves"
            );
            let before = legacy.work();
            assert_eq!(
                (
                    before.completed_requests,
                    before.cache_fills,
                    before.cache_hits
                ),
                (2, 1, 1)
            );
            layers += before.inputs.canonical_layer_points;
            assert_eq!(before.inputs.canonical_layer_points, retained_layers);
            assert!(before.inputs.canonical_layer_points <= 50900);
            assert_eq!(before.source_bound_vector_attempts(), retained_vectors + 1);
            assert_eq!(
                legacy.fill_main().err(),
                Some(NativeSlopedError::Budget(SlopedLimit::Requests))
            );
            let refused = legacy.work();
            assert_eq!(refused.inputs, before.inputs);
            assert_eq!(refused.copied_values, before.copied_values);
            assert_eq!(
                legacy.fill_main().err(),
                Some(NativeSlopedError::FailedCarrier)
            );
            assert_eq!(legacy.work(), refused);
            drop(legacy);
            drop(a);
            drop(b);

            let mut legacy = owner
                .bind_native_cavern_density(
                    position,
                    Context::UnblendedCacheEnabled,
                    &mut empty,
                    NativeCavernLimits::maximum().map_err(show)?,
                )
                .map_err(show)?;
            let a = legacy.fill_main().map_err(show)?;
            let b = legacy.fill_main().map_err(show)?;
            equal(a.values(), cavern.values());
            equal(b.values(), cavern.values());
            assert_eq!(a.phase(), cavern.phase());
            let before = legacy.work();
            assert_eq!(
                (
                    before.completed_requests,
                    before.vector_reservation,
                    before.total_layer_reservation
                ),
                (2, 55, 90100)
            );
            assert_eq!(
                before.inputs.provenance,
                CavernWorkProvenance::CanonicalNativeComposite
            );
            assert_eq!(before.inputs.nested.ok_or("legacy nested")?.cache_hits, 1);
            assert_eq!(
                NativeCavernLimits::maximum()
                    .map_err(show)?
                    .maximum_requests,
                2
            );
            assert_eq!(
                NativeCavernLimits::maximum()
                    .map_err(show)?
                    .maximum_vector_attempts,
                55
            );
            assert_eq!(before.charged_float_peak, 65880);
            assert!(legacy.memory_plan().logical_resident_upper <= 752952);
            layers += before.inputs.canonical_layer_points;
            assert_eq!(
                before.inputs.canonical_layer_points,
                retained_layers + 39200
            );
            assert!(before.inputs.canonical_layer_points <= 90100);
            assert_eq!(
                legacy.fill_main().err(),
                Some(NativeCavernError::Budget(CavernLimit::Requests))
            );
            let refused = legacy.work();
            assert_eq!(refused.inputs, before.inputs);
            assert_eq!(refused.operator_values, before.operator_values);
            assert_eq!(refused.leaf_copy_values, before.leaf_copy_values);
            assert_eq!(
                legacy.fill_main().err(),
                Some(NativeCavernError::FailedCarrier)
            );
            assert_eq!(legacy.work(), refused);
            drop(legacy);
            drop(a);
            drop(b);
            assert_eq!(empty, zero());
            assert_eq!(base, base_after);
            assert_eq!(
                [
                    hash(surface.values()),
                    hash(selector.values()),
                    hash(cavern.values())
                ],
                old
            );
        }
    }
    assert!(layers <= 1269000);
    Ok(())
}

#[test]
fn normal_native_caves_context_owner_scope_and_failure_custody() -> Result<(), String> {
    let mut base = base_credits();
    let mut owner = NormalOverworldSlidCaves::new(-42, &mut base).map_err(show)?;
    let base_after = base;
    let mut work = credits();
    let before = work;
    for context in [Context::BlendingRequested, Context::UncachedRequested] {
        assert_eq!(
            owner
                .bind_native_caves_context(
                    ChunkPos { x: 0, z: 0 },
                    context,
                    &mut work,
                    NativeCavesLimits::maximum().map_err(show)?
                )
                .err(),
            Some(NativeCavesError::Context)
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
                .bind_native_caves_context(
                    position,
                    Context::UnblendedCacheEnabled,
                    &mut work,
                    NativeCavesLimits::maximum().map_err(show)?
                )
                .is_err()
        );
    }
    let mut bad = NativeCavesLimits::maximum().map_err(show)?;
    bad.maxima[0] = 0;
    assert!(
        owner
            .bind_native_caves_context(
                ChunkPos { x: 0, z: 0 },
                Context::UnblendedCacheEnabled,
                &mut work,
                bad
            )
            .is_err()
    );
    assert_eq!(work, before);
    assert_eq!(owner.cached_noise_count(), 0);
    let mut layers = 0;
    let mut prior = None;
    for position in [ChunkPos { x: 0, z: 0 }, ChunkPos { x: -1, z: -1 }] {
        let old = prior
            .as_ref()
            .map(|v: &Outputs| [hash(v.0.values()), hash(v.1.values()), hash(v.2.values())]);
        let mut context = owner
            .bind_native_caves_context(
                position,
                Context::UnblendedCacheEnabled,
                &mut work,
                NativeCavesLimits::maximum().map_err(show)?,
            )
            .map_err(show)?;
        let credits_after = work;
        let surface = context.surface_input().map_err(show)?;
        let selector = context.selector_input().map_err(show)?;
        let cavern = context.cavern_density().map_err(show)?;
        let done = context.work();
        layers += done.inputs.canonical_layer_points();
        let retained = done.inputs.legacy.ok_or("custody legacy")?;
        assert_eq!(
            done.inputs.canonical_layer_points(),
            retained.inputs.canonical_layer_points + 19600
        );
        assert_eq!(
            done.inputs.vector_attempts(),
            retained.source_bound_vector_attempts() + 7
        );
        assert!(done.inputs.canonical_layer_points() <= 70500);
        assert!(done.inputs.vector_attempts() <= 51);
        assert_eq!(
            context.selector_input().err(),
            Some(NativeCavesError::Order {
                expected: None,
                requested: CavesConsumer::Selector
            })
        );
        let stopped = context.work();
        assert!(context.failed());
        assert_eq!(stopped.inputs, done.inputs);
        assert_eq!(
            context.surface_input().err(),
            Some(NativeCavesError::FailedCarrier)
        );
        assert_eq!(
            context.cavern_density().err(),
            Some(NativeCavesError::FailedCarrier)
        );
        assert_eq!(context.work(), stopped);
        let auxiliary = context.memory_plan().logical_resident_upper + 32 * 4900 + 32768;
        assert!(auxiliary <= 2097152);
        drop(context);
        assert_eq!(work, credits_after);
        if let (Some(v), Some(h)) = (&prior, old) {
            assert_eq!(
                [hash(v.0.values()), hash(v.1.values()), hash(v.2.values())],
                h
            );
        }
        prior = Some((surface, selector, cavern));
        assert_eq!(owner.cached_noise_count(), 23);
        assert_eq!(base, base_after);
    }
    assert!(layers <= 141000);
    Ok(())
}
