//! Authored scalar/delegate coverage, not native-volume or genuine Java proof.
use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_world::{
    blended_noise::{Base3dCredits, Base3dError},
    density_program::{DensityError, DensityNode as N, DensityProgram},
    generation::{
        DensityGenerationError, DensityGenerationLimits, GenerationSpec, generate_density_chunk,
    },
    overworld_cave_entrances::{NormalCaveEntranceField, NormalOverworldCaveEntrances},
    overworld_caves::{MAX_SLID_CAVES_NODE_VISITS, NormalOverworldSlidCaves},
    overworld_sloped_cheese::NormalOverworldSlopedCheese,
    overworld_underground::{NormalOverworldUnderground, UndergroundBuildError},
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
fn lerp(a: f32, first: f32, second: f32) -> f32 {
    if a == 0.0 {
        first
    } else if a == 1.0 {
        second
    } else {
        first + a * (second - first)
    }
}
struct Delegates {
    sloped: NormalOverworldSlopedCheese,
    surface: NormalOverworldCaveEntrances,
    under: NormalOverworldUnderground,
    a: WorkCredits,
    b: WorkCredits,
    c: WorkCredits,
}
impl Delegates {
    fn new(seed: i64) -> Result<Self, String> {
        Ok(Self {
            sloped: NormalOverworldSlopedCheese::new(seed, &mut base_work()).map_err(show)?,
            surface: NormalOverworldCaveEntrances::new(seed, &mut base_work()).map_err(show)?,
            under: NormalOverworldUnderground::new(seed, &mut base_work()).map_err(show)?,
            a: work(7),
            b: work(14),
            c: work(23),
        })
    }
    fn sample(&mut self, p: [i32; 3]) -> Result<f32, String> {
        let bottom = 0.0_f32 + (p[1].clamp(-64, -40) + 64) as f32 * (1.0_f32 / 24.0_f32);
        if bottom == 0.0 {
            return Ok(0.1171875);
        }
        let top = 1.0_f32 + (p[1].clamp(240, 256) - 240) as f32 * ((-1.0_f32) / 16.0_f32);
        let value = if top == 0.0 {
            -0.078125
        } else {
            let s = self
                .sloped
                .bind(&mut self.a)
                .map_err(show)?
                .sample(p, 64)
                .map_err(show)?
                .value;
            let raw = if (-1000000.0_f32..1.5625_f32).contains(&s) {
                self.surface
                    .bind(NormalCaveEntranceField::SurfaceWithEntrances, &mut self.b)
                    .map_err(show)?
                    .sample(p, 64)
                    .map_err(show)?
                    .value
            } else {
                self.under
                    .bind(&mut self.c)
                    .map_err(show)?
                    .sample(p, 98)
                    .map_err(show)?
                    .value
            };
            lerp(top, -0.078125, raw)
        };
        Ok(lerp(bottom, 0.1171875, value))
    }
}
#[test]
fn slid_caves_three_seed_choice_and_slide_match_existing_scalar_delegates() -> Result<(), String> {
    assert_eq!(MAX_SLID_CAVES_NODE_VISITS, 103);
    for seed in [0, -42, i64::MIN] {
        let mut expected = Delegates::new(seed)?;
        let mut owner = NormalOverworldSlidCaves::new(seed, &mut base_work()).map_err(show)?;
        let mut credits = work(23);
        let mut b = owner.bind(&mut credits).map_err(show)?;
        let charged = credits;
        for y in [
            -65, -64, -63, -41, -40, -39, 0, 64, 239, 240, 241, 255, 256, 257, 320,
        ] {
            for [x, z] in [
                [-16, -1],
                [0, 16],
                [16777217, -16777217],
                [-30000000, 30000000],
            ] {
                let p = [x, y, z];
                let value = expected.sample(p)?;
                let actual = b.sample(p, 103).map_err(show)?;
                assert_eq!(actual.value.to_bits(), value.to_bits(), "{seed}/{p:?}");
                assert!((1..=103).contains(&actual.node_visits));
                if y <= -64 {
                    assert_eq!(actual.node_visits, 2);
                }
                if y >= 256 {
                    assert_eq!(actual.node_visits, 4);
                }
                assert_eq!(b.sample(p, actual.node_visits).map_err(show)?, actual);
                assert_eq!(
                    b.sample(p, actual.node_visits - 1),
                    Err(DensityError::NodeVisitLimit)
                );
            }
        }
        assert_eq!(credits, charged);
        assert_eq!(
            (owner.cached_noise_count(), credits.resource_hashes),
            (23, 0)
        );
    }
    Ok(())
}
#[test]
fn slid_caves_const_first_lerp_float_endpoints_lazy_failure_and_topology() -> Result<(), String> {
    let mut state =
        WorldRandomState::new(0, DimensionScope::Overworld, false, vec![], 0).map_err(show)?;
    let mut credits = work(0);
    for (a, first, second) in [
        (0.0_f32, -0.0_f32, 7.0_f32),
        (-0.0, -0.0, f32::MAX),
        (1.0, -f32::MAX, f32::MAX),
        (1.0, 1.0, -0.0),
        (f32::from_bits(1), -0.078125, 0.1171875),
        (0.5, -f32::MAX, f32::MAX),
        (2.0, 0.1171875, -0.078125),
        (-1.0, 0.1171875, -0.078125),
    ] {
        let p = DensityProgram::new(
            &[
                N::Constant(a),
                N::Constant(second),
                N::ConstFirstLerp {
                    alpha: 0,
                    first,
                    second: 1,
                },
            ],
            2,
        )
        .map_err(show)?;
        let value = lerp(a, first, second);
        let mut b = p.bind(&mut state, &mut credits).map_err(show)?;
        if value.is_finite() {
            let visits = if a == 0.0 { 2 } else { 3 };
            let actual = b.sample([0; 3], visits).map_err(show)?;
            assert_eq!(
                (actual.value.to_bits(), actual.node_visits),
                (value.to_bits(), visits)
            );
            assert_eq!(
                b.sample([0; 3], visits - 1),
                Err(DensityError::NodeVisitLimit)
            );
        } else {
            assert_eq!(
                b.sample([0; 3], 3),
                Err(DensityError::NonFinite { node: 2 })
            );
        }
    }
    let p = DensityProgram::new(
        &[
            N::Constant(-0.0),
            N::Constant(f32::MAX),
            N::Cube { input: 1 },
            N::ConstFirstLerp {
                alpha: 0,
                first: -0.0,
                second: 2,
            },
        ],
        3,
    )
    .map_err(show)?;
    let value = p
        .bind(&mut state, &mut credits)
        .map_err(show)?
        .sample([0; 3], 2)
        .map_err(show)?;
    assert_eq!((value.value.to_bits(), value.node_visits), (0x8000_0000, 2));
    assert!(
        DensityProgram::new(
            &[
                N::Constant(0.0),
                N::ConstFirstLerp {
                    alpha: 0,
                    first: f32::NAN,
                    second: 0
                }
            ],
            1
        )
        .is_err()
    );
    assert!(
        DensityProgram::new(
            &[
                N::Constant(0.0),
                N::ConstFirstLerp {
                    alpha: 1,
                    first: 0.0,
                    second: 0
                }
            ],
            1
        )
        .is_err()
    );
    assert!(
        DensityProgram::new(
            &[
                N::Constant(0.0),
                N::ConstFirstLerp {
                    alpha: 0,
                    first: 0.0,
                    second: 1
                }
            ],
            1
        )
        .is_err()
    );
    Ok(())
}
#[test]
fn slid_caves_context_preflight_partial_cache_and_base_credits_stay_separate() -> Result<(), String>
{
    let mut short = Base3dCredits {
        root_draws: 1,
        resource_hashes: 1,
        terrain_draws: 100000,
    };
    let before = short;
    assert!(matches!(
        NormalOverworldSlidCaves::new(42, &mut short),
        Err(UndergroundBuildError::Base3d(Base3dError::RootDrawLimit))
    ));
    assert_eq!(short, before);
    let key = ResourceKey::new("ironleaf:missing").map_err(show)?;
    let p = DensityProgram::new(
        &[
            N::Noise {
                key,
                xz_scale: 1.0,
                y_scale: 1.0,
            },
            N::NormalOverworldCaves,
            N::Add { left: 0, right: 1 },
        ],
        2,
    )
    .map_err(show)?;
    let mut state =
        WorldRandomState::new(42, DimensionScope::Overworld, false, vec![], 0).map_err(show)?;
    let mut credits = work(23);
    let before = credits;
    assert!(matches!(
        p.bind(&mut state, &mut credits),
        Err(DensityError::CavesOwnerRequired)
    ));
    assert_eq!(credits, before);
    assert_eq!(state.cached_noise_count(), 0);
    let mut base = base_work();
    let mut owner = NormalOverworldSlidCaves::new(42, &mut base).map_err(show)?;
    let after = base;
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
    let mut b = owner.bind(&mut credits).map_err(show)?;
    let charged = credits;
    b.sample([0, -64, 0], 2).map_err(show)?;
    b.sample([0, 256, 0], 4).map_err(show)?;
    b.sample([-16, 64, 16], 103).map_err(show)?;
    assert_eq!(credits, charged);
    assert_eq!(base, after);
    assert_eq!(
        (owner.cached_noise_count(), credits.resource_hashes),
        (23, 0)
    );
    Ok(())
}
#[test]
fn slid_caves_negative_chunk_signs_match_delegates_across_slides() -> Result<(), String> {
    let mut owner = NormalOverworldSlidCaves::new(42, &mut base_work()).map_err(show)?;
    let mut credits = work(23);
    let mut b = owner.bind(&mut credits).map_err(show)?;
    let mut expected = Delegates::new(42)?;
    let limits = DensityGenerationLimits {
        maximum_samples: 512,
        maximum_node_visits: 512 * 103,
        maximum_entries: 512,
        maximum_storage_bytes: 65536,
    };
    for altitude in [-64, 239, 255] {
        let spec = GenerationSpec {
            position: ChunkPos { x: -1, z: -1 },
            seed: 42,
            minimum_y: altitude,
            maximum_y: altitude + 2,
            default_state: BlockState(0),
            fill_state: BlockState(1),
        };
        let actual = generate_density_chunk(spec, &mut b, limits).map_err(show)?;
        assert_eq!(actual.samples, 512);
        for x in 0_u8..16 {
            for y in altitude..altitude + 2 {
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
                &mut b,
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
            generate_density_chunk(GenerationSpec { seed: 43, ..spec }, &mut b, limits),
            Err(DensityGenerationError::SeedMismatch)
        ));
    }
    Ok(())
}
