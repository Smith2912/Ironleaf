//! Existing-native-component decomposition; no independent Java oracle.
use ironleaf_model::ChunkPos;
use ironleaf_world::{
    blended_noise::{Base3dCornerLimits, Base3dCredits, NormalOverworldBase3d},
    normal_corner_volume::NormalCornerError,
    normal_native_sloped_cheese::{
        NativeSlopedCheeseVolume, NativeSlopedError, NativeSlopedLimits, SlopedWorkProvenance,
    },
    normal_planar_terrain::{
        PlanarTerrainContext as Context, PlanarTerrainField as Field, PlanarTerrainLimits,
    },
    overworld_caves::NormalOverworldSlidCaves,
    unadjusted_normal_construction::ConstructionCredits,
    world_random_state::WorkCredits,
};
const N: usize = 1225;
fn show(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}
fn base_credits() -> Base3dCredits {
    Base3dCredits {
        root_draws: 2,
        resource_hashes: 1,
        terrain_draws: 100000,
    }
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
fn base_limits() -> Base3dCornerLimits {
    Base3dCornerLimits {
        maximum_output_values: N,
        maximum_layer_samples: 49000,
        maximum_live_f32_payload_bytes: 14700,
    }
}
fn expected(
    owner: &mut NormalOverworldSlidCaves,
    base: &NormalOverworldBase3d,
    position: ChunkPos,
) -> Result<Vec<f32>, String> {
    let mut empty = zero();
    let mut provider = owner
        .bind_planar_terrain(
            position,
            Context::UnblendedCacheEnabled,
            &mut empty,
            PlanarTerrainLimits::maximum().map_err(show)?,
        )
        .map_err(show)?;
    let offset = provider.fill_main(Field::Offset).map_err(show)?;
    let jagged = provider.fill_main(Field::Jaggedness).map_err(show)?;
    let factor = provider.fill_main(Field::Factor).map_err(show)?;
    assert!(provider.work().canonical_layer_points() <= 1900);
    drop(provider);
    assert_eq!(empty, zero());
    let mut values = Vec::with_capacity(N);
    for index in 0..N {
        values.push(1.5_f32 + ((index % 49) * 8) as f32 * (-0.0078125_f32));
    }
    for (v, right) in values.iter_mut().zip(offset.values()) {
        *v += *right;
    }
    for (v, right) in values.iter_mut().zip(jagged.values()) {
        *v += *right;
    }
    for (v, right) in values.iter_mut().zip(factor.values()) {
        *v *= *right;
    }
    for v in &mut values {
        *v = if *v > 0.0 { *v } else { *v * 0.25_f32 };
    }
    for v in &mut values {
        *v *= 4.0_f32;
    }
    let native = base
        .sample_normal_corners(position, base_limits())
        .map_err(show)?;
    assert_eq!(native.work().layer_samples, 49000);
    for (v, right) in values.iter_mut().zip(native.values()) {
        *v += *right;
    }
    Ok(values)
}
#[test]
fn normal_native_sloped_cheese_canonical_three_seed_decomposition() -> Result<(), String> {
    for seed in [0, -42, i64::MIN] {
        let mut owner = NormalOverworldSlidCaves::new(seed, &mut base_credits()).map_err(show)?;
        let expected_base = NormalOverworldBase3d::new(seed, &mut base_credits()).map_err(show)?;
        let mut work = credits();
        for position in [ChunkPos { x: -1, z: -1 }, ChunkPos { x: 0, z: 0 }] {
            let mut provider = owner
                .bind_native_sloped_cheese(
                    position,
                    Context::UnblendedCacheEnabled,
                    &mut work,
                    NativeSlopedLimits::maximum().map_err(show)?,
                )
                .map_err(show)?;
            let first = provider.fill_main().map_err(show)?;
            let before = provider.work();
            let second = provider.fill_main().map_err(show)?;
            let after = provider.work();
            assert_eq!(before.inputs, after.inputs);
            assert_eq!(before.operator_values, after.operator_values);
            assert_eq!(before.planar_requests, 3);
            assert_eq!(before.base_requests, 1);
            assert_eq!(
                (
                    after.cache_lookups,
                    after.cache_fills,
                    after.cache_hits,
                    after.returned_values,
                    after.copied_values
                ),
                (2, 1, 1, 2450, 2450)
            );
            assert_eq!(
                (
                    after.gradient_computes,
                    after.gradient_writes,
                    after.operator_values
                ),
                (49, 1225, [1225; 6])
            );
            assert_eq!(after.semantic_charges, 11025);
            assert_eq!(
                after.inputs.provenance,
                SlopedWorkProvenance::CanonicalNativeComposite
            );
            assert_eq!(after.inputs.synthetic_modeled_layer_points, 0);
            assert!(after.inputs.canonical_layer_points <= 50900);
            assert_eq!(after.inputs.base.ok_or("Base3D work")?.layer_samples, 49000);
            let p = after.inputs.planar.ok_or("planar work")?;
            assert_eq!(p.completed_requests, 3);
            assert!(
                p.cache_lookups <= 21
                    && p.cache_fills <= 9
                    && p.copied_cache_values <= 525
                    && p.vector_allocation_attempts <= 39
            );
            assert!(
                after.source_bound_vector_attempts() <= 45 && after.charged_float_peak <= 40100
            );
            assert_eq!(provider.seed(), seed);
            assert_eq!(provider.position(), position);
            assert_eq!(provider.binding_work().cache_entries_after, 23);
            let memory = provider.memory_plan();
            assert_eq!(memory.inner_residual_charge, 15600);
            assert_eq!(
                (memory.child_phase, memory.base_phase, memory.hit_phase),
                (37580, 40100, 30300)
            );
            assert_eq!(
                memory.logical_resident_upper,
                memory.existing_owner
                    + memory.private_metadata_upper
                    + memory
                        .cold_staging
                        .max(memory.child_phase)
                        .max(memory.base_phase)
                        .max(memory.hit_phase)
            );
            let auxiliary = memory.logical_resident_upper
                + memory.existing_owner
                + 9 * N * 4
                + 4 * core::mem::size_of::<NativeSlopedCheeseVolume>()
                + 20000;
            assert!(auxiliary <= 2 * 1024 * 1024);
            eprintln!(
                "native sloped sizeof: {memory:?}; canonical auxiliary logical upper: {auxiliary}"
            );
            drop(provider);
            let wanted = expected(&mut owner, &expected_base, position)?;
            for output in [&first, &second] {
                assert_eq!(output.seed(), seed);
                assert_eq!(output.position(), position);
                assert_eq!(output.sizes(), [5, 49, 5]);
                assert_eq!(output.steps(), [4, 8, 4]);
                assert_eq!(output.values().len(), N);
                assert_eq!(output.origin(), [position.x * 16, -64, position.z * 16]);
                assert_eq!(
                    output.inclusive_max(),
                    [position.x * 16 + 19, 327, position.z * 16 + 19]
                );
                assert_eq!(
                    NativeSlopedCheeseVolume::phase(),
                    "ironleaf:overworld/native_unblended_sloped_cheese_pre_caves"
                );
                for (v, reference) in output.values().iter().zip(&wanted) {
                    assert_eq!(v.to_bits(), reference.to_bits());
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
        assert_eq!(work.resource_hashes, 0);
    }
    Ok(())
}
fn hash(v: &NativeSlopedCheeseVolume) -> u64 {
    v.values().iter().fold(0_u64, |a, b| {
        a.wrapping_mul(31).wrapping_add(u64::from(b.to_bits()))
    })
}
#[test]
fn normal_native_sloped_cheese_owner_scope_and_failure_custody() -> Result<(), String> {
    let mut base_work = base_credits();
    let mut owner = NormalOverworldSlidCaves::new(-42, &mut base_work).map_err(show)?;
    let saved_base = base_work;
    let mut work = credits();
    let saved = work;
    let position = ChunkPos { x: 0, z: 0 };
    let limits = NativeSlopedLimits::maximum().map_err(show)?;
    for context in [Context::BlendingRequested, Context::UncachedRequested] {
        assert_eq!(
            owner
                .bind_native_sloped_cheese(position, context, &mut work, limits)
                .err(),
            Some(NativeSlopedError::Context)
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
                .bind_native_sloped_cheese(pos, Context::UnblendedCacheEnabled, &mut work, limits)
                .err(),
            Some(NativeSlopedError::Frame(
                NormalCornerError::CoordinateOverflow
            ))
        );
        assert_eq!(work, saved);
        assert_eq!(owner.cached_noise_count(), 0);
    }
    let invalid = NativeSlopedLimits {
        maximum_requests: 0,
        ..limits
    };
    assert!(matches!(
        owner.bind_native_sloped_cheese(
            position,
            Context::UnblendedCacheEnabled,
            &mut work,
            invalid
        ),
        Err(NativeSlopedError::InvalidLimit(_))
    ));
    assert_eq!(work, saved);
    assert_eq!(owner.cached_noise_count(), 0);
    let mut retained = Vec::with_capacity(2);
    for pos in [position, ChunkPos { x: -1, z: -1 }] {
        let prior: Vec<_> = retained.iter().map(hash).collect();
        let mut provider = owner
            .bind_native_sloped_cheese(pos, Context::UnblendedCacheEnabled, &mut work, limits)
            .map_err(show)?;
        let memory = provider.memory_plan();
        let auxiliary = memory.logical_resident_upper
            + 2 * N * 4
            + 4 * core::mem::size_of::<NativeSlopedCheeseVolume>()
            + 20000;
        assert!(auxiliary <= 2 * 1024 * 1024);
        let first = provider.fill_main().map_err(show)?;
        let before = provider.work();
        let second = provider.fill_main().map_err(show)?;
        let after = provider.work();
        assert_eq!(before.inputs, after.inputs);
        assert_eq!(before.operator_values, after.operator_values);
        assert_eq!((after.cache_fills, after.cache_hits), (1, 1));
        assert_eq!(after.inputs.base.ok_or("Base3D work")?.layer_samples, 49000);
        assert!(after.inputs.canonical_layer_points <= 50900);
        assert!(after.source_bound_vector_attempts() <= 45);
        let a = hash(&first);
        let b = hash(&second);
        assert_eq!(a, b);
        assert!(matches!(
            provider.fill_main(),
            Err(NativeSlopedError::Budget(_))
        ));
        assert!(provider.failed());
        let stopped = provider.work();
        assert_eq!(
            provider.fill_main().err(),
            Some(NativeSlopedError::FailedCarrier)
        );
        assert_eq!(provider.work(), stopped);
        assert_eq!(hash(&first), a);
        assert_eq!(hash(&second), b);
        drop(provider);
        for (v, old) in retained.iter().zip(prior) {
            assert_eq!(hash(v), old);
        }
        retained = vec![first, second];
        assert_eq!(owner.cached_noise_count(), 23);
    }
    let old: Vec<_> = retained.iter().map(hash).collect();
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
            .bind_native_sloped_cheese(pos, Context::UnblendedCacheEnabled, &mut empty, limits)
            .map_err(show)?;
        assert_eq!(provider.work().inputs.canonical_layer_points, 0);
        assert_eq!(provider.work().own_vector_attempts, 0);
        assert_eq!(provider.binding_work().resource_hashes_consumed, 0);
        drop(provider);
        assert_eq!(empty, zero());
    }
    for (v, h) in retained.iter().zip(old) {
        assert_eq!(hash(v), h);
    }
    assert_eq!(work, after);
    assert_eq!(base_work, saved_base);
    Ok(())
}
