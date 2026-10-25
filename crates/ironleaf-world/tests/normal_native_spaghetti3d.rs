//! Actual native decomposition/parent comparisons; not genuine Java fixtures.
use ironleaf_model::ChunkPos;
use ironleaf_world::{
    blended_noise::Base3dCredits,
    normal_corner_volume::NormalCornerLimits,
    normal_native_cavern_density::NativeCavernDensityVolume,
    normal_native_sloped_cheese::NativeSlopedCheeseVolume,
    normal_native_spaghetti_roughness::{NativeRoughnessLimits, NativeSpaghettiRoughnessVolume},
    normal_native_spaghetti3d::{
        Counter, NativeSpaghetti3dError, NativeSpaghetti3dLimits, NativeSpaghetti3dVolume, Role,
    },
    normal_planar_terrain::PlanarTerrainContext as Context,
    overworld_cave_entrances::{CaveEntranceNoise, normal_cave_entrance_noise},
    overworld_caves::NormalOverworldSlidCaves,
    unadjusted_normal_construction::ConstructionCredits,
    world_random_state::{DimensionScope, ResourceKey, WorkCredits, WorldRandomState},
};
const N: usize = 1225;
const NB: usize = 4900;
type Outputs = (
    NativeSlopedCheeseVolume,
    NativeSpaghettiRoughnessVolume,
    NativeSpaghetti3dVolume,
    NativeSlopedCheeseVolume,
    NativeCavernDensityVolume,
    NativeSpaghettiRoughnessVolume,
);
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
fn equal(a: &[f32], b: &[f32]) {
    assert_eq!(a.len(), N);
    assert_eq!(b.len(), N);
    for (a, b) in a.iter().zip(b) {
        assert_eq!(a.to_bits(), b.to_bits());
    }
}
fn hash(a: &[f32]) -> u64 {
    a.iter().fold(0_u64, |x, y| {
        x.wrapping_mul(31).wrapping_add(u64::from(y.to_bits()))
    })
}
fn hashes(v: &Outputs) -> [u64; 6] {
    [
        hash(v.0.values()),
        hash(v.1.values()),
        hash(v.2.values()),
        hash(v.3.values()),
        hash(v.4.values()),
        hash(v.5.values()),
    ]
}
fn expected_state(seed: i64) -> Result<WorldRandomState, String> {
    let mut definitions = Vec::with_capacity(4);
    for kind in [
        CaveEntranceNoise::Rarity3d,
        CaveEntranceNoise::Thickness3d,
        CaveEntranceNoise::Cave3d1,
        CaveEntranceNoise::Cave3d2,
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
    work.resource_hashes = 4;
    work.construction.named_hashes = 8;
    for name in [
        "minecraft:spaghetti_3d_rarity",
        "minecraft:spaghetti_3d_thickness",
        "minecraft:spaghetti_3d_1",
        "minecraft:spaghetti_3d_2",
    ] {
        state
            .noise(ResourceKey::new(name).map_err(show)?, &mut work)
            .map_err(show)?;
    }
    assert_eq!(work.resource_hashes, 0);
    assert_eq!(work.construction.named_hashes, 0);
    assert_eq!(state.cached_noise_count(), 4);
    Ok(state)
}
fn leaf(
    state: &mut WorldRandomState,
    position: ChunkPos,
    key: &str,
    xz: f64,
    y: f64,
) -> Result<Vec<f32>, String> {
    let mut work = zero();
    let input = state
        .noise(ResourceKey::new(key).map_err(show)?, &mut work)
        .map_err(show)?
        .sampler
        .sample_normal_corners(
            position,
            xz,
            y,
            NormalCornerLimits {
                maximum_output_values: N,
                maximum_layer_samples: 2 * N,
                maximum_parameter_sets: 2,
                maximum_coordinate_admissions: 12 + 6 * N,
                maximum_weighted_additions: 2 * N,
                maximum_output_payload_bytes: NB,
            },
        )
        .map_err(show)?;
    assert_eq!(work, zero());
    assert_eq!(input.work().layer_samples, 2 * N);
    let mut values = Vec::with_capacity(N);
    values.extend_from_slice(input.values());
    Ok(values)
}
fn interval_expected(
    state: &mut WorldRandomState,
    position: ChunkPos,
    key: &str,
    selector: &[f32],
) -> Result<Vec<f32>, String> {
    let factors = [0.75_f32, 1.0, 1.5, 2.0];
    let mut branches: [Vec<f32>; 4] = core::array::from_fn(|_| Vec::new());
    for (index, factor) in factors.into_iter().enumerate() {
        let scale = 1.0_f64 / f64::from(factor);
        let mut branch = leaf(state, position, key, scale, scale)?;
        for v in &mut branch {
            *v *= factor;
        }
        branches[index] = branch;
    }
    let mut result = Vec::with_capacity(N);
    for (i, s) in selector.iter().enumerate() {
        let index = if *s < -0.5 {
            0
        } else if *s < 0.0 {
            1
        } else if *s < 0.5 {
            2
        } else {
            3
        };
        result.push(branches[index][i]);
    }
    drop(branches);
    for v in &mut result {
        *v = v.abs();
    }
    Ok(result)
}
fn expected(state: &mut WorldRandomState, position: ChunkPos) -> Result<Vec<f32>, String> {
    let selector = leaf(state, position, "minecraft:spaghetti_3d_rarity", 2.0, 1.0)?;
    let mut a = interval_expected(state, position, "minecraft:spaghetti_3d_1", &selector)?;
    let b = interval_expected(state, position, "minecraft:spaghetti_3d_2", &selector)?;
    for (a, b) in a.iter_mut().zip(&b) {
        if *b > *a {
            *a = *b;
        }
    }
    drop(b);
    let mut thickness = leaf(
        state,
        position,
        "minecraft:spaghetti_3d_thickness",
        1.0,
        1.0,
    )?;
    let factor = (-0.088_f32 - (-0.065_f32)) / (1.0_f32 - (-1.0_f32));
    let bias = -0.065_f32 - (-1.0_f32 * factor);
    for v in &mut thickness {
        *v *= factor;
    }
    for v in &mut thickness {
        *v += bias;
    }
    for (v, t) in a.iter_mut().zip(&thickness) {
        *v += *t;
    }
    for v in &mut a {
        *v = if *v < -1.0 {
            -1.0
        } else if *v > 1.0 {
            1.0
        } else {
            *v
        };
    }
    assert_eq!(state.cached_noise_count(), 4);
    Ok(a)
}
fn observe(
    context: &ironleaf_world::normal_native_spaghetti3d::BoundNormalNativeSpaghetti3dContext<'_>,
) {
    let w = context.work();
    let m = context.memory_plan();
    assert_eq!(w.stage.count(Counter::Completed), 6);
    assert_eq!(w.stage.count(Counter::Returned), 6 * N);
    assert_eq!(w.stage.count(Counter::NativeCompleted), 10);
    assert_eq!(w.stage.count(Counter::CanonicalLayers), 20 * N);
    assert_eq!(w.stage.count(Counter::ModeledLayers), 0);
    assert_eq!(w.stage.count(Counter::OwnVectors), 12);
    assert_eq!(w.stage.count(Counter::RarityFills), 1);
    assert_eq!(w.stage.count(Counter::RarityHits), 1);
    assert_eq!(w.stage.count(Counter::RarityCopies), 2 * N);
    assert_eq!(w.stage.count(Counter::LeafCopies), 10 * N);
    assert_eq!(w.stage.count(Counter::LiveBranchPeak), 4);
    assert_eq!(w.stage.passes, [N; 17]);
    assert_eq!(w.canonical_layers(), w.old.values[4] + 24500);
    assert!(w.canonical_layers() <= 99900);
    assert_eq!(w.vectors(), w.old.values[7] + 22);
    assert!(w.vectors() <= 79);
    assert_eq!(w.semantic_values(), 59 * N);
    assert_eq!(w.reservations, [99900, 59 * N, 79, 90380]);
    assert_eq!(w.flags, 0);
    assert_eq!(m.existing_owner, 654304);
    assert!(m.private_metadata_upper <= 17824);
    assert!(m.private_metadata_upper <= 24576);
    assert_eq!(m.float_payload_upper, 90380);
    assert_eq!(m.cold_staging, 36608);
    assert_eq!(
        m.logical_resident_upper,
        m.existing_owner + m.private_metadata_upper + 90380
    );
    let aux = m.logical_resident_upper + 654304 + 32 * NB + 32768;
    assert!(aux <= 1613188);
    assert!(aux <= 2097152);
    eprintln!(
        "native spaghetti3d sizeof: {m:?}; canonical auxiliary logical upper: {aux}; actual layers={}; vectors={}; semantic={}; new layers={}",
        w.canonical_layers(),
        w.vectors(),
        w.semantic_values(),
        w.stage.count(Counter::CanonicalLayers)
    );
}

#[test]
fn normal_native_spaghetti3d_three_seed_canonical_composition() -> Result<(), String> {
    let mut layers = 0;
    for seed in [0, -42, i64::MIN] {
        let mut base = base_credits();
        let mut owner = NormalOverworldSlidCaves::new(seed, &mut base).map_err(show)?;
        let base_after = base;
        let mut work = credits();
        let mut expected_owner = expected_state(seed)?;
        for position in [ChunkPos { x: -1, z: -1 }, ChunkPos { x: 0, z: 0 }] {
            let mut context = owner
                .bind_native_spaghetti3d(
                    position,
                    Context::UnblendedCacheEnabled,
                    &mut work,
                    NativeSpaghetti3dLimits::maximum().map_err(show)?,
                )
                .map_err(show)?;
            let credits_after = work;
            assert_eq!(context.binding_work().cache_entries_after, 23);
            let surface = context.surface_input().map_err(show)?;
            let rough = context.entrance_roughness().map_err(show)?;
            let field = context.spaghetti3d_input().map_err(show)?;
            {
                let partial = context.work();
                let parent = context.old_work();
                assert_eq!(partial.stage.count(Counter::Completed), 3);
                assert_eq!(parent.completed_calls, 2);
                assert_eq!(partial.stage.count(Counter::RarityFills), 1);
                assert_eq!(partial.stage.count(Counter::RarityHits), 1);
                assert_eq!(partial.stage.count(Counter::Semantic), 29 * N);
            }
            let selector = context.selector_input().map_err(show)?;
            let cavern = context.cavern_density().map_err(show)?;
            let underground = context.underground_roughness().map_err(show)?;
            observe(&context);
            let old = context.old_work();
            layers += context.work().canonical_layers();
            assert!(!context.failed());
            assert_eq!(context.seed(), seed);
            assert_eq!(context.position(), position);
            assert!(field.canonical());
            assert_eq!(field.seed(), seed);
            assert_eq!(field.position(), position);
            assert_eq!(field.sizes(), [5, 49, 5]);
            assert_eq!(field.steps(), [4, 8, 4]);
            assert_eq!(field.origin(), [position.x * 16, -64, position.z * 16]);
            assert_eq!(
                NativeSpaghetti3dVolume::phase(),
                "ironleaf:overworld/native_spaghetti3d_pre_entrances"
            );
            for (x, y, z, index) in [
                (0, 0, 0, 0),
                (0, 48, 0, 48),
                (1, 0, 0, 49),
                (0, 0, 1, 245),
                (4, 48, 4, 1224),
            ] {
                assert_eq!(
                    field.value(x, y, z).ok_or("point")?.to_bits(),
                    field.values()[index].to_bits()
                );
            }
            assert_eq!(field.value(5, 0, 0), None);
            drop(context);
            assert_eq!(work, credits_after);
            assert_eq!(base, base_after);
            assert_eq!(owner.cached_noise_count(), 23);
            let mut empty = zero();
            let mut legacy = owner
                .bind_native_spaghetti_roughness(
                    position,
                    Context::UnblendedCacheEnabled,
                    &mut empty,
                    NativeRoughnessLimits::maximum().map_err(show)?,
                )
                .map_err(show)?;
            let a = legacy.surface_input().map_err(show)?;
            let b = legacy.entrance_roughness().map_err(show)?;
            let c = legacy.selector_input().map_err(show)?;
            let d = legacy.cavern_density().map_err(show)?;
            let e = legacy.underground_roughness().map_err(show)?;
            equal(a.values(), surface.values());
            equal(b.values(), rough.values());
            equal(c.values(), selector.values());
            equal(d.values(), cavern.values());
            equal(e.values(), underground.values());
            assert_eq!(legacy.work(), old);
            layers += legacy.work().canonical_layer_points();
            drop(legacy);
            drop(a);
            drop(b);
            drop(c);
            drop(d);
            drop(e);
            assert_eq!(empty, zero());
            let expected = expected(&mut expected_owner, position)?;
            layers += 24500;
            equal(field.values(), &expected);
        }
    }
    assert!(layers <= 1198800);
    Ok(())
}

#[test]
fn normal_native_spaghetti3d_scope_prior_output_custody() -> Result<(), String> {
    let mut base = base_credits();
    let mut owner = NormalOverworldSlidCaves::new(-42, &mut base).map_err(show)?;
    let base_after = base;
    let mut work = credits();
    let before = work;
    for context in [Context::BlendingRequested, Context::UncachedRequested] {
        assert_eq!(
            owner
                .bind_native_spaghetti3d(
                    ChunkPos { x: 0, z: 0 },
                    context,
                    &mut work,
                    NativeSpaghetti3dLimits::maximum().map_err(show)?
                )
                .err(),
            Some(NativeSpaghetti3dError::Context)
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
                .bind_native_spaghetti3d(
                    position,
                    Context::UnblendedCacheEnabled,
                    &mut work,
                    NativeSpaghetti3dLimits::maximum().map_err(show)?
                )
                .is_err()
        );
    }
    let mut bad = NativeSpaghetti3dLimits::maximum().map_err(show)?;
    bad.maxima[0] = 0;
    assert!(
        owner
            .bind_native_spaghetti3d(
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
        let prior_hash = prior.as_ref().map(hashes);
        let mut context = owner
            .bind_native_spaghetti3d(
                position,
                Context::UnblendedCacheEnabled,
                &mut work,
                NativeSpaghetti3dLimits::maximum().map_err(show)?,
            )
            .map_err(show)?;
        let credits_after = work;
        let surface = context.surface_input().map_err(show)?;
        let rough = context.entrance_roughness().map_err(show)?;
        let field = context.spaghetti3d_input().map_err(show)?;
        let selector = context.selector_input().map_err(show)?;
        let cavern = context.cavern_density().map_err(show)?;
        let underground = context.underground_roughness().map_err(show)?;
        observe(&context);
        let mut frozen = context.work();
        layers += frozen.canonical_layers();
        assert_eq!(
            context.spaghetti3d_input().err(),
            Some(NativeSpaghetti3dError::Order {
                expected: 6,
                requested: Role::Spaghetti3d
            })
        );
        frozen.stage.counters[Counter::Attempted as usize] += 1;
        frozen.flags |= 1;
        assert_eq!(context.work(), frozen);
        assert!(context.failed());
        assert_eq!(
            context.surface_input().err(),
            Some(NativeSpaghetti3dError::FailedCarrier)
        );
        assert_eq!(
            context.spaghetti3d_input().err(),
            Some(NativeSpaghetti3dError::FailedCarrier)
        );
        assert_eq!(context.work(), frozen);
        drop(context);
        assert_eq!(work, credits_after);
        assert_eq!(owner.cached_noise_count(), 23);
        assert_eq!(base, base_after);
        if let (Some(p), Some(h)) = (&prior, prior_hash) {
            assert_eq!(hashes(p), h);
        }
        prior = Some((surface, rough, field, selector, cavern, underground));
    }
    assert!(layers <= 199800);
    Ok(())
}
