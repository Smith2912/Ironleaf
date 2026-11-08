//! Original one-chunk coherence fixtures; no client, reference or network execution.
use ironleaf_host::{
    candidate_bootstrap::*,
    candidate_chunk::CandidateChunkLimits,
    gameplay_slice::*,
    slice::{OperatorIntent, SliceHost},
};
use ironleaf_integration::{
    flat_initialization::FlatContext,
    section_projection::{MapLimits, ProjectionCredits, StateMapping, StateRegistryMap},
    survival_slice::initialize_survival_slice,
};
use ironleaf_java::{
    bootstrap_state::{BootstrapState, BootstrapStateLimits, decode_state},
    core_profile::CandidateCoreProfile,
    gameplay::GameplayLimits,
    gameplay_inventory::InventoryLimits,
    join::{JoinLimits, decode_join},
    level_setup::{LevelLimits, LevelSetup, decode_level},
    packed_position,
    teleport::{TeleportLimits, decode_correction},
};
use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_sim::inventory::ItemId;
use ironleaf_world::flat::{FlatCredits, FlatLimits, FlatSpec};

fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn host(chunk: ChunkPos) -> Result<SliceHost, String> {
    let context = FlatContext {
        dimension_id: 0,
        biome_id: 0,
        minimum_y: -64,
        maximum_y: 319,
    };
    let map = StateRegistryMap::new(
        &[
            StateMapping {
                state: BlockState(2),
                external_id: 0,
            },
            StateMapping {
                state: BlockState(9),
                external_id: 1,
            },
        ],
        MapLimits { maximum_entries: 2 },
    )
    .map_err(show)?;
    let pair = initialize_survival_slice(
        FlatSpec {
            position: chunk,
            base_y: 0,
            height: 1,
            default_state: BlockState(2),
            fill_state: BlockState(9),
        },
        context,
        &map,
        ItemId(23),
        FlatLimits {
            maximum_cells: 256,
            maximum_entries: 264,
        },
        &mut FlatCredits {
            cells: 256,
            entries: 256,
        },
    )
    .map_err(show)?;
    SliceHost::new(pair, context, BlockState(9), ItemId(23)).map_err(show)
}
fn bootstrap(host: SliceHost) -> Result<CandidateBootstrap, String> {
    CandidateBootstrap::new(
        host,
        GameplayMapping {
            default_state: BlockState(2),
            fill_state: BlockState(9),
            default_id: 0,
            fill_id: 1,
            item: ItemId(23),
            item_id: 1,
        },
        BootstrapSpec {
            player_id: 1,
            seed: 0,
            sea_level: 63,
        },
        BootstrapLimits {
            maximum_bytes: MAXIMUM_BOOTSTRAP_BYTES,
            chunk: CandidateChunkLimits {
                maximum_output_bytes: 131072,
                maximum_cells: 98304,
                maximum_comparisons: 196608,
            },
            gameplay: GameplaySliceLimits {
                gameplay: GameplayLimits {
                    maximum_payload_bytes: 64,
                },
                inventory: InventoryLimits {
                    maximum_payload_bytes: 512,
                },
            },
        },
        &mut ProjectionCredits {
            cells: 98304,
            comparisons: 196608,
        },
    )
    .map_err(show)
}
fn assert_coherent(
    mut owner: CandidateBootstrap,
    chunk: ChunkPos,
    position: [f64; 3],
) -> Result<(), String> {
    assert_eq!(owner.gameplay().host().editor().position(), chunk);
    assert_eq!(owner.gameplay().host().position(), position);
    assert_eq!((position[0].floor() as i32).div_euclid(16), chunk.x);
    assert_eq!((position[2].floor() as i32).div_euclid(16), chunk.z);
    let actor = owner.gameplay().host().actor().map_err(show)?.position;
    let packed = packed_position::pack(actor.x, actor.y, actor.z).map_err(show)?;
    let level = ironleaf_integration::loading_level::encode_candidate_level(
        &CandidateCoreProfile::new().map_err(show)?,
        chunk.x,
        chunk.z,
        packed,
        LevelLimits {
            maximum_payload_bytes: 256,
        },
    )
    .map_err(show)?;
    let state = ironleaf_integration::loading_state::encode_candidate_state(
        chunk.x,
        chunk.z,
        BootstrapStateLimits {
            maximum_payload_bytes: 16,
        },
    )
    .map_err(show)?;
    let mut total = 0;
    let mut columns = std::collections::BTreeSet::new();
    for id in [
        0x32, 0x0a, 0x41, 0x6b, 0x49, 0x2c, 0x73, 0x63, 0x27, 0x82, 0x83, 0x60, 0x12, 0x0c, 0x2e,
        0x2e, 0x2e, 0x2e, 0x2e, 0x2e, 0x2e, 0x2e, 0x2e, 0x0b,
    ] {
        let packet = owner.pop_output().ok_or("missing bootstrap role")?;
        assert_eq!(packet.id(), id);
        let expected = match id {
            0x0a => Some(level.difficulty.as_bytes()),
            0x2c => Some(level.border.as_bytes()),
            0x73 => Some(level.clocks.as_bytes()),
            0x63 => Some(level.default_spawn.as_bytes()),
            0x82 => Some(level.tick_rate.as_bytes()),
            0x83 => Some(level.tick_steps.as_bytes()),
            0x41 => Some(state.abilities.as_bytes()),
            0x60 => Some(state.cache.as_bytes()),
            _ => None,
        };
        if let Some(expected) = expected {
            assert_eq!(packet.as_bytes(), expected);
        }
        total += packet.as_bytes().len();
        match id {
            0x0a | 0x2c | 0x73 | 0x63 | 0x82 | 0x83 => {
                let level = decode_level(
                    id,
                    packet.as_bytes(),
                    LevelLimits {
                        maximum_payload_bytes: 256,
                    },
                )
                .map_err(show)?;
                match level {
                    LevelSetup::Difficulty { difficulty, locked } => {
                        assert_eq!(difficulty, 2);
                        assert!(!locked);
                    }
                    LevelSetup::Border(border) => {
                        assert_eq!(border.center_x, f64::from(chunk.x) * 16.0 + 8.0);
                        assert_eq!(border.center_z, f64::from(chunk.z) * 16.0 + 8.0);
                        assert_eq!((border.current_size, border.target_size), (16.0, 16.0));
                        assert_eq!(border.remaining_ticks, 0);
                        assert_eq!(border.absolute_maximum, 33554432);
                        assert_eq!((border.warning_blocks, border.warning_ticks), (0, 0));
                    }
                    LevelSetup::DefaultSpawn {
                        dimension,
                        packed_position: raw,
                        yaw,
                        pitch,
                    } => {
                        assert_eq!(dimension, "minecraft:overworld");
                        let spawn = packed_position::unpack(raw);
                        let actor = owner.gameplay().host().actor().map_err(show)?.position;
                        assert_eq!((spawn.x, spawn.y, spawn.z), (actor.x, actor.y, actor.z));
                        assert_eq!(spawn.x, position[0].floor() as i32);
                        assert_eq!(spawn.z, position[2].floor() as i32);
                        assert_eq!((yaw, pitch), (0.0, 0.0));
                    }
                    LevelSetup::Clocks { game_time, clocks } => {
                        assert_eq!(game_time, 0);
                        let profile = CandidateCoreProfile::new().map_err(show)?;
                        let registry = profile
                            .registries()
                            .iter()
                            .find(|r| r.registry == "minecraft:world_clock")
                            .ok_or("clock registry")?;
                        assert_eq!(clocks.entries().len(), registry.entries.len());
                        for (clock, entry) in clocks.entries().iter().zip(registry.entries) {
                            assert_eq!(
                                clock.id,
                                profile
                                    .id("minecraft:world_clock", entry)
                                    .map_err(show)?
                                    .wire_id()
                            );
                            assert_eq!(clock.total_ticks, 0);
                            assert_eq!((clock.partial_ticks, clock.rate), (0.0, 0.0));
                        }
                    }
                    LevelSetup::TickRate { rate, frozen } => {
                        assert_eq!(rate, 20.0);
                        assert!(!frozen);
                    }
                    LevelSetup::TickSteps(steps) => assert_eq!(steps, 0),
                }
            }
            0x32 => {
                let join = decode_join(
                    packet.as_bytes(),
                    JoinLimits {
                        maximum_payload_bytes: 1024,
                        maximum_dimensions: 4,
                        maximum_identifier_bytes: 128,
                    },
                )
                .map_err(show)?;
                assert_eq!(join.dimensions(), &["minecraft:overworld"]);
                assert_eq!(join.fields().maximum_players, 1);
                assert_eq!(join.fields().chunk_radius, 1);
                assert_eq!(join.fields().simulation_distance, 1);
                assert_eq!(join.fields().spawn.dimension_type, 0);
                assert_eq!(join.fields().spawn.dimension_key, "minecraft:overworld");
            }
            0x49 => assert_eq!(
                decode_correction(
                    packet.as_bytes(),
                    TeleportLimits {
                        maximum_payload_bytes: 80
                    }
                )
                .map_err(show)?
                .state
                .position,
                position
            ),
            0x60 => {
                assert_eq!(
                    decode_state(
                        id,
                        packet.as_bytes(),
                        BootstrapStateLimits {
                            maximum_payload_bytes: 16
                        }
                    )
                    .map_err(show)?,
                    BootstrapState::CacheCenter {
                        x: chunk.x,
                        z: chunk.z
                    }
                );
                if chunk == (ChunkPos { x: -1, z: 128 }) {
                    assert_eq!(packet.as_bytes(), &[0xff, 0xff, 0xff, 0xff, 0x0f, 0x80, 1]);
                }
            }
            0x2e => {
                let coordinates = packet.as_bytes().get(..8).ok_or("chunk coordinates")?;
                let x = i32::from_be_bytes(coordinates[..4].try_into().map_err(show)?);
                let z = i32::from_be_bytes(coordinates[4..].try_into().map_err(show)?);
                if columns.is_empty() {
                    assert_eq!((x, z), (chunk.x, chunk.z));
                }
                assert!((chunk.x - 1..=chunk.x + 1).contains(&x));
                assert!((chunk.z - 1..=chunk.z + 1).contains(&z));
                assert!(columns.insert((x, z)));
            }
            _ => {}
        }
    }
    assert_eq!(columns.len(), 9);
    assert_eq!(total, owner.initial_bytes());
    assert_eq!(owner.staged_bytes(), total + 9);
    // Join already carries radius; there is neither an initial change-event61
    // nor a health6a packet before the separately gated first loaded tick.
    assert!(owner.pop_output().is_none());
    assert!(!owner.ready_for_actions());
    Ok(())
}

#[test]
fn extracted_builders_refuse_small_payload_budgets() -> Result<(), String> {
    use ironleaf_integration::loading_level::{CandidateLevelError, encode_candidate_level};
    use ironleaf_integration::loading_state::encode_candidate_state;
    use ironleaf_java::{bootstrap_state::BootstrapStateError, level_setup::LevelError};
    let profile = CandidateCoreProfile::new().map_err(show)?;
    assert!(matches!(
        encode_candidate_level(
            &profile,
            0,
            0,
            0,
            LevelLimits {
                maximum_payload_bytes: 1
            }
        ),
        Err(CandidateLevelError::Level(LevelError::PayloadLimit))
    ));
    assert!(matches!(
        encode_candidate_state(
            0,
            0,
            BootstrapStateLimits {
                maximum_payload_bytes: 1
            }
        ),
        Err(BootstrapStateError::PayloadLimit)
    ));
    let state = encode_candidate_state(
        -1,
        128,
        BootstrapStateLimits {
            maximum_payload_bytes: 16,
        },
    )
    .map_err(show)?;
    assert_eq!(
        decode_state(
            0x6a,
            state.health.as_bytes(),
            BootstrapStateLimits {
                maximum_payload_bytes: 16
            }
        )
        .map_err(show)?,
        BootstrapState::Health {
            health: 20.0,
            food: 20,
            saturation: 5.0
        }
    );
    Ok(())
}
#[test]
fn non_origin_and_signed_extent_centers_match_owned_chunk_and_join() -> Result<(), String> {
    for chunk in [
        ChunkPos { x: 0, z: 0 },
        ChunkPos { x: 2, z: 3 },
        ChunkPos { x: -1, z: 128 },
        ChunkPos { x: -2, z: -1 },
        ChunkPos {
            x: -2097152,
            z: 2097151,
        },
    ] {
        let source = host(chunk)?;
        let position = source.position();
        assert_coherent(bootstrap(source)?, chunk, position)?;
    }
    Ok(())
}

#[test]
fn unrepresentable_default_spawn_refuses_before_projection_credit_charge() -> Result<(), String> {
    for chunk in [
        ChunkPos { x: -2097153, z: 0 },
        ChunkPos { x: 2097152, z: 0 },
        ChunkPos { x: 0, z: -2097153 },
        ChunkPos { x: 0, z: 2097152 },
    ] {
        let mut credits = ProjectionCredits {
            cells: 98304,
            comparisons: 196608,
        };
        let before = credits;
        let result = CandidateBootstrap::new(
            host(chunk)?,
            GameplayMapping {
                default_state: BlockState(2),
                fill_state: BlockState(9),
                default_id: 0,
                fill_id: 1,
                item: ItemId(23),
                item_id: 1,
            },
            BootstrapSpec {
                player_id: 1,
                seed: 0,
                sea_level: 63,
            },
            BootstrapLimits {
                maximum_bytes: MAXIMUM_BOOTSTRAP_BYTES,
                chunk: CandidateChunkLimits {
                    maximum_output_bytes: 131072,
                    maximum_cells: 98304,
                    maximum_comparisons: 196608,
                },
                gameplay: GameplaySliceLimits {
                    gameplay: GameplayLimits {
                        maximum_payload_bytes: 64,
                    },
                    inventory: InventoryLimits {
                        maximum_payload_bytes: 512,
                    },
                },
            },
            &mut credits,
        );
        assert!(matches!(result, Err(BootstrapError::Context)));
        assert_eq!(credits, before);
    }
    Ok(())
}
#[test]
fn negative_fractional_moved_spawn_uses_floor_and_preserves_boundary() -> Result<(), String> {
    let chunk = ChunkPos { x: -1, z: -2 };
    let mut source = host(chunk)?;
    for step in 1..=7 {
        let position = [-8.0 + f64::from(step), 1.0, -24.0 + f64::from(step)];
        let revision = source.actor().map_err(show)?.revision;
        source
            .handle(OperatorIntent::Move {
                actor_revision: revision,
                position,
            })
            .map_err(show)?;
    }
    let position = [-0.5, 1.0, -16.5];
    let revision = source.actor().map_err(show)?.revision;
    source
        .handle(OperatorIntent::Move {
            actor_revision: revision,
            position,
        })
        .map_err(show)?;
    let revision = source.actor().map_err(show)?.revision;
    assert!(
        source
            .handle(OperatorIntent::Move {
                actor_revision: revision,
                position: [0.0, 1.0, -16.5]
            })
            .is_err()
    );
    assert_eq!(source.position(), position);
    assert_eq!(source.actor().map_err(show)?.revision, revision);
    assert_coherent(bootstrap(source)?, chunk, position)
}
