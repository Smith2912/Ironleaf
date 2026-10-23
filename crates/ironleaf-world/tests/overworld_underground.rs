//! Authored fixed-assembly/delegate coverage. No observed Java oracle vectors.
use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_world::{
    blended_noise::{Base3dCredits, Base3dError},
    density_program::{DensityError, DensityNode as N, DensityProgram},
    generation::{
        DensityGenerationError, DensityGenerationLimits, GenerationSpec, generate_density_chunk,
    },
    overworld_cave_entrances::{
        CaveEntranceNoise, NormalCaveEntranceField, NormalOverworldCaveEntrances,
        normal_cave_entrance_noise,
    },
    overworld_spaghetti2d::NormalOverworldSpaghetti2d,
    overworld_underground::{
        MAX_UNDERGROUND_NODE_VISITS, NormalOverworldUnderground, UndergroundBuildError,
    },
    overworld_underground_inputs::{NormalOverworldUndergroundInputs, NormalUndergroundInput},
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
struct Delegates {
    caves: NormalOverworldCaveEntrances,
    inputs: NormalOverworldUndergroundInputs,
    two: NormalOverworldSpaghetti2d,
    rough: WorldRandomState,
    keys: [ResourceKey; 2],
    cave_work: WorkCredits,
    input_work: WorkCredits,
    two_work: WorkCredits,
    rough_work: WorkCredits,
}
impl Delegates {
    fn new(seed: i64) -> Result<Self, String> {
        let a = normal_cave_entrance_noise(CaveEntranceNoise::Roughness).map_err(show)?;
        let b = normal_cave_entrance_noise(CaveEntranceNoise::RoughnessModulator).map_err(show)?;
        let keys = [a.metadata().key, b.metadata().key];
        Ok(Self {
            caves: NormalOverworldCaveEntrances::new(seed, &mut base_work()).map_err(show)?,
            inputs: NormalOverworldUndergroundInputs::new(seed, &mut base_work()).map_err(show)?,
            two: NormalOverworldSpaghetti2d::new(seed).map_err(show)?,
            rough: WorldRandomState::new(
                seed,
                DimensionScope::Overworld,
                false,
                vec![a.into_definition(), b.into_definition()],
                0,
            )
            .map_err(show)?,
            keys,
            cave_work: work(14),
            input_work: work(12),
            two_work: work(4),
            rough_work: work(2),
        })
    }
    fn sample(&mut self, p: [i32; 3]) -> Result<f32, String> {
        let cavern = self
            .inputs
            .bind(NormalUndergroundInput::CavernDensity, &mut self.input_work)
            .map_err(show)?
            .sample(p, 64)
            .map_err(show)?
            .value;
        let entrance = self
            .caves
            .bind(NormalCaveEntranceField::Entrances, &mut self.cave_work)
            .map_err(show)?
            .sample(p, 64)
            .map_err(show)?
            .value;
        let two = self
            .two
            .bind(&mut self.two_work)
            .map_err(show)?
            .sample(p, 64)
            .map_err(show)?
            .value;
        let rough = self
            .rough
            .noise(self.keys[0], &mut self.rough_work)
            .map_err(show)?
            .sampler
            .sample(p.map(f64::from))
            .map_err(show)?;
        let modulator = self
            .rough
            .noise(self.keys[1], &mut self.rough_work)
            .map_err(show)?
            .sampler
            .sample(p.map(f64::from))
            .map_err(show)?;
        let gain = f32::from_bits(0xbd4c_cccd);
        let bias = f32::from_bits(0xbd4c_cccd);
        let mapped = modulator * gain + bias;
        let rough = if mapped == 0.0 {
            0.0
        } else {
            mapped * (rough.abs() + (-0.4_f32))
        };
        let pillars = self
            .inputs
            .bind(NormalUndergroundInput::CutoffPillars, &mut self.input_work)
            .map_err(show)?
            .sample(p, 64)
            .map_err(show)?
            .value;
        Ok(maximum(
            minimum(minimum(cavern, entrance), two + rough),
            pillars,
        ))
    }
}

#[test]
fn full_underground_three_seeds_match_complete_accepted_delegate_equation() -> Result<(), String> {
    assert_eq!(MAX_UNDERGROUND_NODE_VISITS, 98);
    for seed in [0, -42, i64::MIN] {
        let mut expected = Delegates::new(seed)?;
        let mut owner = NormalOverworldUnderground::new(seed, &mut base_work()).map_err(show)?;
        let mut credits = work(23);
        let mut bound = owner.bind(&mut credits).map_err(show)?;
        let charged = credits;
        assert_eq!(bound.seed(), seed);
        for p in [
            [0, -65, 0],
            [0, -64, 0],
            [-16, -63, -16],
            [-1, 0, 16],
            [16, 64, -1],
            [16777217, 319, -16777217],
            [-30000000, 320, 30000000],
            [0, 321, 0],
        ] {
            let value = expected.sample(p)?;
            let actual = bound.sample(p, 98).map_err(show)?;
            assert_eq!(actual.value.to_bits(), value.to_bits(), "{seed}/{p:?}");
            assert!((1..=98).contains(&actual.node_visits));
            assert_eq!(bound.sample(p, actual.node_visits).map_err(show)?, actual);
            assert_eq!(
                bound.sample(p, actual.node_visits - 1),
                Err(DensityError::NodeVisitLimit)
            );
            assert_eq!(credits, charged);
        }
        assert_eq!(
            (owner.cached_noise_count(), credits.resource_hashes),
            (23, 0)
        );
    }
    Ok(())
}

#[test]
fn full_underground_ordinary_bind_refuses_context_before_any_noise_or_base_charge()
-> Result<(), String> {
    let key = ResourceKey::new("ironleaf:unavailable").map_err(show)?;
    let mut state =
        WorldRandomState::new(42, DimensionScope::Overworld, false, vec![], 0).map_err(show)?;
    let mut credits = work(23);
    let before = credits;
    for nodes in [
        vec![N::NormalOverworldUnderground],
        vec![
            N::Noise {
                key,
                xz_scale: 1.0,
                y_scale: 1.0,
            },
            N::NormalOverworldUnderground,
            N::Add { left: 0, right: 1 },
        ],
    ] {
        let program = DensityProgram::new(&nodes, nodes.len() - 1).map_err(show)?;
        assert!(matches!(
            program.bind(&mut state, &mut credits),
            Err(DensityError::UndergroundOwnerRequired)
        ));
        assert_eq!(credits, before);
        assert_eq!(state.cached_noise_count(), 0);
    }
    let mut base = Base3dCredits {
        root_draws: 1,
        resource_hashes: 1,
        terrain_draws: 100000,
    };
    let original = base;
    assert!(matches!(
        NormalOverworldUnderground::new(42, &mut base),
        Err(UndergroundBuildError::Base3d(Base3dError::RootDrawLimit))
    ));
    assert_eq!(base, original);
    let p = DensityProgram::new(
        &[
            N::Constant(-0.0),
            N::ConstantMultiply {
                input: 0,
                factor: 8.0,
            },
        ],
        1,
    )
    .map_err(show)?;
    assert_eq!(
        p.bind(&mut state, &mut credits)
            .map_err(show)?
            .sample([0; 3], 2)
            .map_err(show)?
            .value
            .to_bits(),
        0x8000_0000
    );
    assert_eq!(credits, before);
    Ok(())
}

#[test]
fn full_underground_twenty_three_key_partial_binding_keeps_no_refund_and_sample_cache()
-> Result<(), String> {
    let mut base = base_work();
    let mut owner = NormalOverworldUnderground::new(42, &mut base).map_err(show)?;
    let after_base = base;
    let mut credits = work(22);
    assert!(matches!(
        owner.bind(&mut credits),
        Err(DensityError::State(StateError::ResourceHashLimit))
    ));
    assert_eq!(
        (owner.cached_noise_count(), credits.resource_hashes),
        (22, 0)
    );
    let partial = credits;
    assert!(owner.bind(&mut credits).is_err());
    assert_eq!(credits, partial);
    credits.resource_hashes = 1;
    let mut bound = owner.bind(&mut credits).map_err(show)?;
    let charged = credits;
    let a = bound.sample([-16, 64, 16], 98).map_err(show)?;
    assert_eq!(bound.sample([0; 3], 0), Err(DensityError::NodeVisitLimit));
    bound.sample([16, -64, -16], 98).map_err(show)?;
    assert_eq!(bound.sample([-16, 64, 16], 98).map_err(show)?, a);
    assert_eq!(credits, charged);
    assert_eq!(base, after_base);
    assert_eq!(
        (owner.cached_noise_count(), credits.resource_hashes),
        (23, 0)
    );
    Ok(())
}

#[test]
fn full_underground_negative_chunk_states_match_delegates_and_aggregate_budget()
-> Result<(), String> {
    let seed = 42;
    let mut expected = Delegates::new(seed)?;
    let mut owner = NormalOverworldUnderground::new(seed, &mut base_work()).map_err(show)?;
    let mut credits = work(23);
    let mut bound = owner.bind(&mut credits).map_err(show)?;
    let charged = credits;
    let spec = GenerationSpec {
        position: ChunkPos { x: -1, z: -1 },
        seed,
        minimum_y: -1,
        maximum_y: 1,
        default_state: BlockState(0),
        fill_state: BlockState(1),
    };
    let limits = DensityGenerationLimits {
        maximum_samples: 512,
        maximum_node_visits: 512 * 98,
        maximum_entries: 512,
        maximum_storage_bytes: 65536,
    };
    let actual = generate_density_chunk(spec, &mut bound, limits).map_err(show)?;
    assert_eq!(actual.samples, 512);
    assert!(actual.node_visits > 512 && actual.node_visits <= 512 * 98);
    for x in 0_u8..16 {
        for y in -1..1 {
            for z in 0_u8..16 {
                let value = expected.sample([-16 + i32::from(x), y, -16 + i32::from(z)])?;
                let local = ironleaf_world::LocalBlockPos { x, y, z };
                let state = actual
                    .snapshot
                    .entries
                    .iter()
                    .find(|v| v.0 == local)
                    .map_or(actual.snapshot.default_state, |v| v.1);
                assert_eq!(
                    state,
                    if value > 0.0 {
                        BlockState(1)
                    } else {
                        BlockState(0)
                    }
                );
            }
        }
    }
    assert!(matches!(
        generate_density_chunk(
            spec,
            &mut bound,
            DensityGenerationLimits {
                maximum_node_visits: actual.node_visits - 1,
                ..limits
            }
        ),
        Err(DensityGenerationError::Program(
            DensityError::NodeVisitLimit
        ))
    ));
    assert!(matches!(
        generate_density_chunk(GenerationSpec { seed: 43, ..spec }, &mut bound, limits),
        Err(DensityGenerationError::SeedMismatch)
    ));
    assert_eq!(
        generate_density_chunk(spec, &mut bound, limits)
            .map_err(show)?
            .snapshot
            .entries,
        actual.snapshot.entries
    );
    assert_eq!(credits, charged);
    Ok(())
}
