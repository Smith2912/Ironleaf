//! Isolated owned-host tests for the explicit partial density session entry.
use ironleaf_integration::{
    generation::{DensityGenerationSessionError as E, generate_density_session_chunk},
    lifecycle::UnloadPolicy,
    session::{SessionError, SessionLimits, WorldSession},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_storage::{RecordLimits, host::HostStore};
use ironleaf_world::{
    ChunkSnapshot,
    density_program::{DensityNode as N, DensityProgram},
    generation::{DensityGenerationLimits, GenerationSpec},
    unadjusted_normal_construction::ConstructionCredits,
    world_random_state::{DimensionScope, WorkCredits, WorldRandomState},
};
use std::{
    fs, io,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
struct FixtureRoot(PathBuf, PathBuf, PathBuf);
impl FixtureRoot {
    fn new() -> Result<Self, String> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(show)?
            .as_nanos();
        let parent = fs::canonicalize(std::env::temp_dir()).map_err(show)?;
        for attempt in 0..32 {
            let root = parent.join(format!(
                "ironleaf-density-base-{}-{stamp}-{attempt}",
                std::process::id()
            ));
            match fs::create_dir(&root) {
                Ok(()) => return Ok(Self(root.clone(), parent, root)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(show(error)),
            }
        }
        Err("owned fixture root acquisition exhausted".into())
    }
}
impl Drop for FixtureRoot {
    fn drop(&mut self) {
        let Ok(metadata) = fs::symlink_metadata(&self.0) else {
            return;
        };
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return;
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 {
                return;
            }
        }
        let Some(parent) = self.0.parent() else {
            return;
        };
        if self.0.file_name() != self.2.file_name()
            || self.2.parent() != Some(self.1.as_path())
            || fs::canonicalize(parent).ok().as_ref() != Some(&self.1)
            || fs::canonicalize(&self.0).ok().as_ref() != Some(&self.2)
        {
            return;
        }
        let _ = fs::remove_dir_all(&self.2);
    }
}
fn store(root: &FixtureRoot) -> Result<HostStore, String> {
    HostStore::open(
        &root.0,
        RecordLimits {
            maximum_bytes: 65536,
            maximum_entries: 1024,
        },
    )
    .map_err(show)
}
fn policy() -> SessionLimits {
    SessionLimits {
        maximum_resident_chunks: 2,
        maximum_entries_per_chunk: 512,
        maximum_total_entries: 1024,
        maximum_commands_per_step: 8,
    }
}
fn limits() -> DensityGenerationLimits {
    DensityGenerationLimits {
        maximum_samples: 512,
        maximum_node_visits: 512,
        maximum_entries: 512,
        maximum_storage_bytes: 65536,
    }
}
fn spec(x: i32) -> GenerationSpec {
    GenerationSpec {
        position: ChunkPos { x, z: -1 },
        seed: 42,
        minimum_y: -1,
        maximum_y: 1,
        default_state: BlockState(0),
        fill_state: BlockState(1),
    }
}
fn state() -> Result<WorldRandomState, String> {
    WorldRandomState::new(42, DimensionScope::Overworld, false, vec![], 0).map_err(show)
}

#[test]
fn slid_caves_adjacent_slide_planes_preserve_seed_and_late_failure() -> Result<(), String> {
    for altitude in [-64, -41, 239, 255] {
        let case_spec = |x| GenerationSpec {
            minimum_y: altitude,
            maximum_y: altitude + 2,
            ..spec(x)
        };
        use ironleaf_world::{
            blended_noise::Base3dCredits,
            density_program::DensityError,
            generation::{DensityGenerationError, generate_density_chunk},
            overworld_caves::NormalOverworldSlidCaves,
        };
        let root = FixtureRoot::new()?;
        let mut session = WorldSession::new(store(&root)?, policy()).map_err(show)?;
        let mut base = Base3dCredits {
            root_draws: 2,
            resource_hashes: 1,
            terrain_draws: 100000,
        };
        let mut owner = NormalOverworldSlidCaves::new(42, &mut base).map_err(show)?;
        let base_after = base;
        let mut work = WorkCredits {
            resource_hashes: 23,
            construction: ConstructionCredits {
                parent_draws: 512,
                child_draws: 131072,
                named_hashes: 1024,
            },
        };
        let sampling = DensityGenerationLimits {
            maximum_node_visits: 512 * 103,
            ..limits()
        };
        {
            let mut bound = owner.bind(&mut work).map_err(show)?;
            let charged = work;
            if altitude == -64 {
                let custody = (session.resident_count(), session.total_entries());
                assert!(matches!(
                    generate_density_session_chunk(
                        &mut session,
                        GenerationSpec {
                            minimum_y: -65,
                            maximum_y: -63,
                            ..case_spec(-1)
                        },
                        &mut bound,
                        sampling
                    ),
                    Err(E::Generation(DensityGenerationError::Geometry(
                        ironleaf_world::generation::GenerationError::InvalidRange
                    )))
                ));
                assert_eq!((session.resident_count(), session.total_entries()), custody);
                assert!(session.resident(case_spec(-1).position).is_none());
                assert!(session.resident(case_spec(0).position).is_none());
                // Eager binding is already charged. Geometry refusal neither
                // samples the field nor refunds those completed constructions.
                assert_eq!(work, charged);
            }
            let left = generate_density_chunk(case_spec(-1), &mut bound, sampling).map_err(show)?;
            let right = generate_density_chunk(case_spec(0), &mut bound, sampling).map_err(show)?;
            let report =
                generate_density_session_chunk(&mut session, case_spec(-1), &mut bound, sampling)
                    .map_err(show)?;
            assert_eq!(
                (report.samples, report.node_visits, report.entries),
                (left.samples, left.node_visits, left.snapshot.entries.len())
            );
            let before = (
                session.resident_count(),
                session.total_entries(),
                session.step(),
            );
            assert!(matches!(
                generate_density_session_chunk(
                    &mut session,
                    case_spec(0),
                    &mut bound,
                    DensityGenerationLimits {
                        maximum_node_visits: right.node_visits - 1,
                        ..sampling
                    }
                ),
                Err(E::Generation(DensityGenerationError::Program(
                    DensityError::NodeVisitLimit
                )))
            ));
            assert!(matches!(
                generate_density_session_chunk(
                    &mut session,
                    GenerationSpec {
                        seed: 43,
                        ..case_spec(0)
                    },
                    &mut bound,
                    sampling
                ),
                Err(E::Generation(DensityGenerationError::SeedMismatch))
            ));
            assert_eq!(
                (
                    session.resident_count(),
                    session.total_entries(),
                    session.step()
                ),
                before
            );
            assert!(session.resident(case_spec(0).position).is_none());
            for x in 0_u8..16 {
                for y in altitude..altitude + 2 {
                    for z in 0_u8..16 {
                        let local = ironleaf_world::LocalBlockPos { x, y, z };
                        let value = left
                            .snapshot
                            .entries
                            .iter()
                            .find(|entry| entry.0 == local)
                            .map_or(left.snapshot.default_state, |entry| entry.1);
                        assert_eq!(
                            session.block(BlockPos {
                                x: -16 + i32::from(x),
                                y,
                                z: -16 + i32::from(z)
                            }),
                            Ok(value)
                        );
                    }
                }
            }
            let report =
                generate_density_session_chunk(&mut session, case_spec(0), &mut bound, sampling)
                    .map_err(show)?;
            assert_eq!(
                (report.samples, report.node_visits, report.entries),
                (
                    right.samples,
                    right.node_visits,
                    right.snapshot.entries.len()
                )
            );
            for snapshot in [&left.snapshot, &right.snapshot] {
                for x in 0_u8..16 {
                    for y in altitude..altitude + 2 {
                        for z in 0_u8..16 {
                            let local = ironleaf_world::LocalBlockPos { x, y, z };
                            let value = snapshot
                                .entries
                                .iter()
                                .find(|entry| entry.0 == local)
                                .map_or(snapshot.default_state, |entry| entry.1);
                            assert_eq!(
                                session.block(BlockPos {
                                    x: snapshot.position.x * 16 + i32::from(x),
                                    y,
                                    z: -16 + i32::from(z)
                                }),
                                Ok(value)
                            );
                        }
                    }
                }
            }
            assert_eq!(work, charged);
        }
        assert_eq!((owner.cached_noise_count(), work.resource_hashes), (23, 0));
        for x in [-1, 0] {
            session
                .unload(case_spec(x).position, UnloadPolicy::DiscardDirty)
                .map_err(show)?;
        }
        let store = session.finish().map_err(show)?;
        for x in [-1, 0] {
            assert!(store.read(case_spec(x).position).map_err(show)?.is_none());
        }
        assert_eq!(base, base_after);
    }
    Ok(())
}

#[test]
fn full_underground_stages_adjacent_chunks_and_preserves_aggregate_late_failure()
-> Result<(), String> {
    use ironleaf_world::{
        blended_noise::Base3dCredits,
        density_program::DensityError,
        generation::{DensityGenerationError, generate_density_chunk},
        overworld_underground::NormalOverworldUnderground,
    };
    let root = FixtureRoot::new()?;
    let mut session = WorldSession::new(store(&root)?, policy()).map_err(show)?;
    let mut base = Base3dCredits {
        root_draws: 2,
        resource_hashes: 1,
        terrain_draws: 100000,
    };
    let mut owner = NormalOverworldUnderground::new(42, &mut base).map_err(show)?;
    let base_after = base;
    let mut work = WorkCredits {
        resource_hashes: 23,
        construction: ConstructionCredits {
            parent_draws: 512,
            child_draws: 131072,
            named_hashes: 1024,
        },
    };
    let sampling = DensityGenerationLimits {
        maximum_node_visits: 512 * 98,
        ..limits()
    };
    {
        let mut bound = owner.bind(&mut work).map_err(show)?;
        let charged = work;
        let left = generate_density_chunk(spec(-1), &mut bound, sampling).map_err(show)?;
        let right = generate_density_chunk(spec(0), &mut bound, sampling).map_err(show)?;
        let report = generate_density_session_chunk(&mut session, spec(-1), &mut bound, sampling)
            .map_err(show)?;
        assert_eq!(
            (report.samples, report.node_visits, report.entries),
            (left.samples, left.node_visits, left.snapshot.entries.len())
        );
        let before = (
            session.resident_count(),
            session.total_entries(),
            session.step(),
        );
        assert!(matches!(
            generate_density_session_chunk(
                &mut session,
                spec(0),
                &mut bound,
                DensityGenerationLimits {
                    maximum_node_visits: right.node_visits - 1,
                    ..sampling
                }
            ),
            Err(E::Generation(DensityGenerationError::Program(
                DensityError::NodeVisitLimit
            )))
        ));
        assert!(matches!(
            generate_density_session_chunk(
                &mut session,
                GenerationSpec {
                    seed: 43,
                    ..spec(0)
                },
                &mut bound,
                sampling
            ),
            Err(E::Generation(DensityGenerationError::SeedMismatch))
        ));
        assert_eq!(
            (
                session.resident_count(),
                session.total_entries(),
                session.step()
            ),
            before
        );
        assert!(session.resident(spec(0).position).is_none());
        for x in 0_u8..16 {
            for y in -1..1 {
                for z in 0_u8..16 {
                    let local = ironleaf_world::LocalBlockPos { x, y, z };
                    let value = left
                        .snapshot
                        .entries
                        .iter()
                        .find(|entry| entry.0 == local)
                        .map_or(left.snapshot.default_state, |entry| entry.1);
                    assert_eq!(
                        session.block(BlockPos {
                            x: -16 + i32::from(x),
                            y,
                            z: -16 + i32::from(z)
                        }),
                        Ok(value)
                    );
                }
            }
        }
        let report = generate_density_session_chunk(&mut session, spec(0), &mut bound, sampling)
            .map_err(show)?;
        assert_eq!(
            (report.samples, report.node_visits, report.entries),
            (
                right.samples,
                right.node_visits,
                right.snapshot.entries.len()
            )
        );
        for snapshot in [&left.snapshot, &right.snapshot] {
            for x in 0_u8..16 {
                for y in -1..1 {
                    for z in 0_u8..16 {
                        let local = ironleaf_world::LocalBlockPos { x, y, z };
                        let value = snapshot
                            .entries
                            .iter()
                            .find(|entry| entry.0 == local)
                            .map_or(snapshot.default_state, |entry| entry.1);
                        assert_eq!(
                            session.block(BlockPos {
                                x: snapshot.position.x * 16 + i32::from(x),
                                y,
                                z: -16 + i32::from(z)
                            }),
                            Ok(value)
                        );
                    }
                }
            }
        }
        assert_eq!(work, charged);
    }
    assert_eq!((owner.cached_noise_count(), work.resource_hashes), (23, 0));
    for x in [-1, 0] {
        session
            .unload(spec(x).position, UnloadPolicy::DiscardDirty)
            .map_err(show)?;
    }
    let store = session.finish().map_err(show)?;
    for x in [-1, 0] {
        assert!(store.read(spec(x).position).map_err(show)?.is_none());
    }
    assert_eq!(base, base_after);
    Ok(())
}

#[test]
fn underground_inputs_three_fields_stage_adjacent_chunks_and_keep_late_failure()
-> Result<(), String> {
    use ironleaf_world::{
        blended_noise::Base3dCredits,
        density_program::DensityError,
        generation::{DensityGenerationError, generate_density_chunk},
        overworld_underground_inputs::{
            NormalOverworldUndergroundInputs, NormalUndergroundInput as Field,
        },
    };
    let mut base = Base3dCredits {
        root_draws: 2,
        resource_hashes: 1,
        terrain_draws: 100000,
    };
    let mut owner = NormalOverworldUndergroundInputs::new(42, &mut base).map_err(show)?;
    let base_after = base;
    let mut work = WorkCredits {
        resource_hashes: 12,
        construction: ConstructionCredits {
            parent_draws: 512,
            child_draws: 131072,
            named_hashes: 1024,
        },
    };
    let sampling = DensityGenerationLimits {
        maximum_node_visits: 512 * 50,
        ..limits()
    };
    for field in [Field::CavernDensity, Field::Pillars, Field::CutoffPillars] {
        let root = FixtureRoot::new()?;
        let mut session = WorldSession::new(store(&root)?, policy()).map_err(show)?;
        {
            let mut bound = owner.bind(field, &mut work).map_err(show)?;
            let charged = work;
            let left = generate_density_chunk(spec(-1), &mut bound, sampling).map_err(show)?;
            let right = generate_density_chunk(spec(0), &mut bound, sampling).map_err(show)?;
            let report =
                generate_density_session_chunk(&mut session, spec(-1), &mut bound, sampling)
                    .map_err(show)?;
            assert_eq!(
                (report.samples, report.node_visits, report.entries),
                (left.samples, left.node_visits, left.snapshot.entries.len())
            );
            let before = (
                session.resident_count(),
                session.total_entries(),
                session.step(),
            );
            assert!(matches!(
                generate_density_session_chunk(
                    &mut session,
                    spec(0),
                    &mut bound,
                    DensityGenerationLimits {
                        maximum_node_visits: right.node_visits - 1,
                        ..sampling
                    }
                ),
                Err(E::Generation(DensityGenerationError::Program(
                    DensityError::NodeVisitLimit
                )))
            ));
            assert!(matches!(
                generate_density_session_chunk(
                    &mut session,
                    GenerationSpec {
                        seed: 43,
                        ..spec(0)
                    },
                    &mut bound,
                    sampling
                ),
                Err(E::Generation(DensityGenerationError::SeedMismatch))
            ));
            assert_eq!(
                (
                    session.resident_count(),
                    session.total_entries(),
                    session.step()
                ),
                before
            );
            assert!(session.resident(spec(0).position).is_none());
            for x in 0_u8..16 {
                for y in -1..1 {
                    for z in 0_u8..16 {
                        let local = ironleaf_world::LocalBlockPos { x, y, z };
                        let value = left
                            .snapshot
                            .entries
                            .iter()
                            .find(|entry| entry.0 == local)
                            .map_or(left.snapshot.default_state, |entry| entry.1);
                        assert_eq!(
                            session.block(BlockPos {
                                x: -16 + i32::from(x),
                                y,
                                z: -16 + i32::from(z)
                            }),
                            Ok(value)
                        );
                    }
                }
            }
            let report =
                generate_density_session_chunk(&mut session, spec(0), &mut bound, sampling)
                    .map_err(show)?;
            assert_eq!(
                (report.samples, report.node_visits, report.entries),
                (
                    right.samples,
                    right.node_visits,
                    right.snapshot.entries.len()
                )
            );
            for snapshot in [&left.snapshot, &right.snapshot] {
                for x in 0_u8..16 {
                    for y in -1..1 {
                        for z in 0_u8..16 {
                            let local = ironleaf_world::LocalBlockPos { x, y, z };
                            let value = snapshot
                                .entries
                                .iter()
                                .find(|entry| entry.0 == local)
                                .map_or(snapshot.default_state, |entry| entry.1);
                            assert_eq!(
                                session.block(BlockPos {
                                    x: snapshot.position.x * 16 + i32::from(x),
                                    y,
                                    z: -16 + i32::from(z)
                                }),
                                Ok(value)
                            );
                        }
                    }
                }
            }
            assert_eq!(work, charged);
        }
        assert_eq!((owner.cached_noise_count(), work.resource_hashes), (12, 0));
        for x in [-1, 0] {
            session
                .unload(spec(x).position, UnloadPolicy::DiscardDirty)
                .map_err(show)?;
        }
        let store = session.finish().map_err(show)?;
        for x in [-1, 0] {
            assert!(store.read(spec(x).position).map_err(show)?.is_none());
        }
    }
    assert_eq!(base, base_after);
    Ok(())
}

#[test]
fn spaghetti_2d_stages_adjacent_chunks_and_preserves_late_failure() -> Result<(), String> {
    use ironleaf_world::{
        density_program::DensityError,
        generation::{DensityGenerationError, generate_density_chunk},
        overworld_spaghetti2d::NormalOverworldSpaghetti2d,
    };
    let root = FixtureRoot::new()?;
    let mut session = WorldSession::new(store(&root)?, policy()).map_err(show)?;
    let mut owner = NormalOverworldSpaghetti2d::new(42).map_err(show)?;
    let mut work = WorkCredits {
        resource_hashes: 4,
        construction: ConstructionCredits {
            parent_draws: 512,
            child_draws: 131072,
            named_hashes: 1024,
        },
    };
    let sampling = DensityGenerationLimits {
        maximum_node_visits: 512 * 17,
        ..limits()
    };
    {
        let mut bound = owner.bind(&mut work).map_err(show)?;
        let charged = work;
        let left = generate_density_chunk(spec(-1), &mut bound, sampling).map_err(show)?;
        let right = generate_density_chunk(spec(0), &mut bound, sampling).map_err(show)?;
        let report = generate_density_session_chunk(&mut session, spec(-1), &mut bound, sampling)
            .map_err(show)?;
        assert_eq!(
            (report.samples, report.node_visits, report.entries),
            (left.samples, left.node_visits, left.snapshot.entries.len())
        );
        let before = (
            session.resident_count(),
            session.total_entries(),
            session.step(),
        );
        assert!(matches!(
            generate_density_session_chunk(
                &mut session,
                spec(0),
                &mut bound,
                DensityGenerationLimits {
                    maximum_node_visits: right.node_visits - 1,
                    ..sampling
                }
            ),
            Err(E::Generation(DensityGenerationError::Program(
                DensityError::NodeVisitLimit
            )))
        ));
        assert!(matches!(
            generate_density_session_chunk(
                &mut session,
                GenerationSpec {
                    seed: 43,
                    ..spec(0)
                },
                &mut bound,
                sampling
            ),
            Err(E::Generation(DensityGenerationError::SeedMismatch))
        ));
        assert_eq!(
            (
                session.resident_count(),
                session.total_entries(),
                session.step()
            ),
            before
        );
        assert!(session.resident(spec(0).position).is_none());
        for x in 0_u8..16 {
            for y in -1..1 {
                for z in 0_u8..16 {
                    let local = ironleaf_world::LocalBlockPos { x, y, z };
                    let value = left
                        .snapshot
                        .entries
                        .iter()
                        .find(|entry| entry.0 == local)
                        .map_or(left.snapshot.default_state, |entry| entry.1);
                    assert_eq!(
                        session.block(BlockPos {
                            x: -16 + i32::from(x),
                            y,
                            z: -16 + i32::from(z)
                        }),
                        Ok(value)
                    );
                }
            }
        }
        let report = generate_density_session_chunk(&mut session, spec(0), &mut bound, sampling)
            .map_err(show)?;
        assert_eq!(
            (report.samples, report.node_visits, report.entries),
            (
                right.samples,
                right.node_visits,
                right.snapshot.entries.len()
            )
        );
        for snapshot in [&left.snapshot, &right.snapshot] {
            for x in 0_u8..16 {
                for y in -1..1 {
                    for z in 0_u8..16 {
                        let local = ironleaf_world::LocalBlockPos { x, y, z };
                        let value = snapshot
                            .entries
                            .iter()
                            .find(|entry| entry.0 == local)
                            .map_or(snapshot.default_state, |entry| entry.1);
                        assert_eq!(
                            session.block(BlockPos {
                                x: snapshot.position.x * 16 + i32::from(x),
                                y,
                                z: -16 + i32::from(z)
                            }),
                            Ok(value)
                        );
                    }
                }
            }
        }
        assert_eq!(work, charged);
    }
    assert_eq!((owner.cached_noise_count(), work.resource_hashes), (4, 0));
    for x in [-1, 0] {
        session
            .unload(spec(x).position, UnloadPolicy::DiscardDirty)
            .map_err(show)?;
    }
    let store = session.finish().map_err(show)?;
    for x in [-1, 0] {
        assert!(store.read(spec(x).position).map_err(show)?.is_none());
    }
    Ok(())
}

#[test]
fn cave_entrances_fields_stage_adjacent_chunks_and_keep_late_failure_atomic() -> Result<(), String>
{
    use ironleaf_world::{
        blended_noise::Base3dCredits,
        density_program::DensityError,
        generation::{DensityGenerationError, generate_density_chunk},
        overworld_cave_entrances::{
            NormalCaveEntranceField as Field, NormalOverworldCaveEntrances,
        },
    };
    let mut construction = Base3dCredits {
        root_draws: 2,
        resource_hashes: 1,
        terrain_draws: 100000,
    };
    let mut owner = NormalOverworldCaveEntrances::new(42, &mut construction).map_err(show)?;
    let construction_charged = construction;
    let mut work = WorkCredits {
        resource_hashes: 14,
        construction: ConstructionCredits {
            parent_draws: 512,
            child_draws: 131072,
            named_hashes: 1024,
        },
    };
    let sampling = DensityGenerationLimits {
        maximum_node_visits: 512 * 50,
        ..limits()
    };
    for field in [Field::Entrances, Field::SurfaceWithEntrances] {
        let root = FixtureRoot::new()?;
        let mut session = WorldSession::new(store(&root)?, policy()).map_err(show)?;
        {
            let mut bound = owner.bind(field, &mut work).map_err(show)?;
            let charged = work;
            let left = generate_density_chunk(spec(-1), &mut bound, sampling).map_err(show)?;
            let right = generate_density_chunk(spec(0), &mut bound, sampling).map_err(show)?;
            let report =
                generate_density_session_chunk(&mut session, spec(-1), &mut bound, sampling)
                    .map_err(show)?;
            assert_eq!(
                (report.samples, report.node_visits, report.entries),
                (left.samples, left.node_visits, left.snapshot.entries.len())
            );
            let before = (
                session.resident_count(),
                session.total_entries(),
                session.step(),
            );
            assert!(matches!(
                generate_density_session_chunk(
                    &mut session,
                    spec(0),
                    &mut bound,
                    DensityGenerationLimits {
                        maximum_node_visits: right.node_visits - 1,
                        ..sampling
                    }
                ),
                Err(E::Generation(DensityGenerationError::Program(
                    DensityError::NodeVisitLimit
                )))
            ));
            assert!(matches!(
                generate_density_session_chunk(
                    &mut session,
                    GenerationSpec {
                        seed: 43,
                        ..spec(0)
                    },
                    &mut bound,
                    sampling
                ),
                Err(E::Generation(DensityGenerationError::SeedMismatch))
            ));
            assert_eq!(
                (
                    session.resident_count(),
                    session.total_entries(),
                    session.step()
                ),
                before
            );
            assert!(session.resident(spec(0).position).is_none());
            for x in 0_u8..16 {
                for y in -1..1 {
                    for z in 0_u8..16 {
                        let local = ironleaf_world::LocalBlockPos { x, y, z };
                        let value = left
                            .snapshot
                            .entries
                            .iter()
                            .find(|entry| entry.0 == local)
                            .map_or(left.snapshot.default_state, |entry| entry.1);
                        assert_eq!(
                            session.block(BlockPos {
                                x: -16 + i32::from(x),
                                y,
                                z: -16 + i32::from(z)
                            }),
                            Ok(value)
                        );
                    }
                }
            }
            let report =
                generate_density_session_chunk(&mut session, spec(0), &mut bound, sampling)
                    .map_err(show)?;
            assert_eq!(
                (report.samples, report.node_visits, report.entries),
                (
                    right.samples,
                    right.node_visits,
                    right.snapshot.entries.len()
                )
            );
            for snapshot in [&left.snapshot, &right.snapshot] {
                for x in 0_u8..16 {
                    for y in -1..1 {
                        for z in 0_u8..16 {
                            let local = ironleaf_world::LocalBlockPos { x, y, z };
                            let value = snapshot
                                .entries
                                .iter()
                                .find(|entry| entry.0 == local)
                                .map_or(snapshot.default_state, |entry| entry.1);
                            assert_eq!(
                                session.block(BlockPos {
                                    x: snapshot.position.x * 16 + i32::from(x),
                                    y,
                                    z: -16 + i32::from(z)
                                }),
                                Ok(value)
                            );
                        }
                    }
                }
            }
            assert_eq!(work, charged);
        }
        for x in [-1, 0] {
            session
                .unload(spec(x).position, UnloadPolicy::DiscardDirty)
                .map_err(show)?;
        }
        let store = session.finish().map_err(show)?;
        for x in [-1, 0] {
            assert!(store.read(spec(x).position).map_err(show)?.is_none());
        }
    }
    assert_eq!((owner.cached_noise_count(), work.resource_hashes), (14, 0));
    assert_eq!(construction, construction_charged);
    Ok(())
}

#[test]
fn sloped_cheese_adjacent_session_staging_preserves_seed_and_late_failure() -> Result<(), String> {
    use ironleaf_world::{
        blended_noise::Base3dCredits,
        density_program::DensityError,
        generation::{DensityGenerationError, generate_density_chunk},
        overworld_sloped_cheese::NormalOverworldSlopedCheese,
    };
    let root = FixtureRoot::new()?;
    let mut session = WorldSession::new(store(&root)?, policy()).map_err(show)?;
    let mut construction = Base3dCredits {
        root_draws: 2,
        resource_hashes: 1,
        terrain_draws: 100000,
    };
    let mut terrain = NormalOverworldSlopedCheese::new(42, &mut construction).map_err(show)?;
    let construction_charged = construction;
    let mut work = WorkCredits {
        resource_hashes: 7,
        construction: ConstructionCredits {
            parent_draws: 512,
            child_draws: 131072,
            named_hashes: 1024,
        },
    };
    let sampling = DensityGenerationLimits {
        maximum_node_visits: 512 * 22,
        ..limits()
    };
    {
        let mut bound = terrain.bind(&mut work).map_err(show)?;
        let charged = work;
        let left = generate_density_chunk(spec(-1), &mut bound, sampling).map_err(show)?;
        let right = generate_density_chunk(spec(0), &mut bound, sampling).map_err(show)?;
        let report = generate_density_session_chunk(&mut session, spec(-1), &mut bound, sampling)
            .map_err(show)?;
        assert_eq!(
            (report.samples, report.node_visits, report.entries),
            (left.samples, left.node_visits, left.snapshot.entries.len())
        );
        let before = (
            session.resident_count(),
            session.total_entries(),
            session.step(),
        );
        assert!(matches!(
            generate_density_session_chunk(
                &mut session,
                GenerationSpec {
                    seed: 43,
                    ..spec(0)
                },
                &mut bound,
                sampling
            ),
            Err(E::Generation(DensityGenerationError::SeedMismatch))
        ));
        assert!(matches!(
            generate_density_session_chunk(
                &mut session,
                spec(0),
                &mut bound,
                DensityGenerationLimits {
                    maximum_node_visits: right.node_visits - 1,
                    ..sampling
                }
            ),
            Err(E::Generation(DensityGenerationError::Program(
                DensityError::NodeVisitLimit
            )))
        ));
        assert_eq!(
            (
                session.resident_count(),
                session.total_entries(),
                session.step()
            ),
            before
        );
        assert!(session.resident(spec(0).position).is_none());
        for x in 0_u8..16 {
            for y in -1..1 {
                for z in 0_u8..16 {
                    let local = ironleaf_world::LocalBlockPos { x, y, z };
                    let value = left
                        .snapshot
                        .entries
                        .iter()
                        .find(|entry| entry.0 == local)
                        .map_or(left.snapshot.default_state, |entry| entry.1);
                    assert_eq!(
                        session.block(BlockPos {
                            x: -16 + i32::from(x),
                            y,
                            z: -16 + i32::from(z)
                        }),
                        Ok(value)
                    );
                }
            }
        }
        let report = generate_density_session_chunk(&mut session, spec(0), &mut bound, sampling)
            .map_err(show)?;
        assert_eq!(
            (report.samples, report.node_visits, report.entries),
            (
                right.samples,
                right.node_visits,
                right.snapshot.entries.len()
            )
        );
        for snapshot in [&left.snapshot, &right.snapshot] {
            for x in 0_u8..16 {
                for y in -1..1 {
                    for z in 0_u8..16 {
                        let local = ironleaf_world::LocalBlockPos { x, y, z };
                        let value = snapshot
                            .entries
                            .iter()
                            .find(|entry| entry.0 == local)
                            .map_or(snapshot.default_state, |entry| entry.1);
                        assert_eq!(
                            session.block(BlockPos {
                                x: snapshot.position.x * 16 + i32::from(x),
                                y,
                                z: -16 + i32::from(z)
                            }),
                            Ok(value)
                        );
                    }
                }
            }
        }
        assert_eq!(work, charged);
    }
    assert_eq!((terrain.cached_noise_count(), work.resource_hashes), (7, 0));
    assert_eq!(construction, construction_charged);
    for x in [-1, 0] {
        session
            .unload(spec(x).position, UnloadPolicy::DiscardDirty)
            .map_err(show)?;
    }
    let store = session.finish().map_err(show)?;
    for x in [-1, 0] {
        assert!(store.read(spec(x).position).map_err(show)?.is_none());
    }
    Ok(())
}

#[test]
fn terrain_shape_fields_stage_adjacent_session_chunks_and_preserve_late_failure()
-> Result<(), String> {
    use ironleaf_world::{
        density_program::DensityError,
        generation::{DensityGenerationError, generate_density_chunk},
        overworld_shape::{NormalOverworldShape, NormalShapeField as Field},
    };
    let mut shape = NormalOverworldShape::new(42).map_err(show)?;
    let mut credits = WorkCredits {
        resource_hashes: 7,
        construction: ConstructionCredits {
            parent_draws: 512,
            child_draws: 131072,
            named_hashes: 1024,
        },
    };
    let sampling = DensityGenerationLimits {
        maximum_node_visits: 512 * 12,
        ..limits()
    };
    for field in [
        Field::UnblendedFactor,
        Field::UnblendedUnscaledJaggedness,
        Field::UnblendedJaggedness,
    ] {
        let root = FixtureRoot::new()?;
        let mut session = WorldSession::new(store(&root)?, policy()).map_err(show)?;
        {
            let mut bound = shape.bind(field, &mut credits).map_err(show)?;
            let right = generate_density_chunk(spec(0), &mut bound, sampling).map_err(show)?;
            let left = generate_density_chunk(spec(-1), &mut bound, sampling).map_err(show)?;
            let report =
                generate_density_session_chunk(&mut session, spec(-1), &mut bound, sampling)
                    .map_err(show)?;
            assert_eq!(
                (report.samples, report.node_visits, report.entries),
                (left.samples, left.node_visits, left.snapshot.entries.len())
            );
            let before = (
                session.resident_count(),
                session.total_entries(),
                session.step(),
            );
            // Refuse on the final right-chunk sample, after prior samples have
            // completed, without staging any of that chunk or changing left.
            assert!(matches!(
                generate_density_session_chunk(
                    &mut session,
                    spec(0),
                    &mut bound,
                    DensityGenerationLimits {
                        maximum_node_visits: right.node_visits - 1,
                        ..sampling
                    }
                ),
                Err(E::Generation(DensityGenerationError::Program(
                    DensityError::NodeVisitLimit
                )))
            ));
            assert_eq!(
                (
                    session.resident_count(),
                    session.total_entries(),
                    session.step()
                ),
                before
            );
            assert!(session.resident(spec(0).position).is_none());
            {
                let snapshot = &left.snapshot;
                for x in 0_u8..16 {
                    for y in -1..1 {
                        for z in 0_u8..16 {
                            let local = ironleaf_world::LocalBlockPos { x, y, z };
                            let value = snapshot
                                .entries
                                .iter()
                                .find(|entry| entry.0 == local)
                                .map_or(snapshot.default_state, |entry| entry.1);
                            assert_eq!(
                                session.block(BlockPos {
                                    x: -16 + i32::from(x),
                                    y,
                                    z: -16 + i32::from(z)
                                }),
                                Ok(value)
                            );
                        }
                    }
                }
            }
            let report =
                generate_density_session_chunk(&mut session, spec(0), &mut bound, sampling)
                    .map_err(show)?;
            assert_eq!(
                (report.samples, report.node_visits, report.entries),
                (
                    right.samples,
                    right.node_visits,
                    right.snapshot.entries.len()
                )
            );
            for snapshot in [&left.snapshot, &right.snapshot] {
                for x in 0_u8..16 {
                    for y in -1..1 {
                        for z in 0_u8..16 {
                            let local = ironleaf_world::LocalBlockPos { x, y, z };
                            let value = snapshot
                                .entries
                                .iter()
                                .find(|entry| entry.0 == local)
                                .map_or(snapshot.default_state, |entry| entry.1);
                            assert_eq!(
                                session.block(BlockPos {
                                    x: snapshot.position.x * 16 + i32::from(x),
                                    y,
                                    z: -16 + i32::from(z)
                                }),
                                Ok(value)
                            );
                        }
                    }
                }
            }
        }
        for x in [-1, 0] {
            session
                .unload(spec(x).position, UnloadPolicy::DiscardDirty)
                .map_err(show)?;
        }
        let store = session.finish().map_err(show)?;
        for x in [-1, 0] {
            assert!(store.read(spec(x).position).map_err(show)?.is_none());
        }
    }
    assert_eq!(
        (shape.cached_noise_count(), credits.resource_hashes),
        (7, 0)
    );
    Ok(())
}

#[test]
fn terrain_offset_depth_stages_actual_session_and_late_budget_failure_is_atomic()
-> Result<(), String> {
    use ironleaf_world::{
        density_program::DensityError,
        generation::{DensityGenerationError, generate_density_chunk},
        overworld_terrain::{NormalOverworldTerrain, NormalTerrainField},
    };
    let root = FixtureRoot::new()?;
    let mut session = WorldSession::new(store(&root)?, policy()).map_err(show)?;
    let mut terrain = NormalOverworldTerrain::new(42).map_err(show)?;
    let mut work = WorkCredits {
        resource_hashes: 6,
        construction: ConstructionCredits {
            parent_draws: 512,
            child_draws: 131072,
            named_hashes: 1024,
        },
    };
    let local_spec = |x| GenerationSpec {
        minimum_y: -64,
        maximum_y: -62,
        ..spec(x)
    };
    let left = local_spec(-1);
    let right = local_spec(0);
    let sampling = DensityGenerationLimits {
        maximum_node_visits: 512 * 11,
        ..limits()
    };
    {
        let mut bound = terrain
            .bind(NormalTerrainField::UnblendedDepth, &mut work)
            .map_err(show)?;
        let expected = generate_density_chunk(right, &mut bound, sampling).map_err(show)?;
        assert_eq!(expected.samples, 512);
        let report = generate_density_session_chunk(&mut session, left, &mut bound, sampling)
            .map_err(show)?;
        assert_eq!(report.samples, 512);
        assert!(report.entries > 0);
        let mut retained = Vec::new();
        for x in -16..0 {
            for y in -64..-62 {
                for z in -16..0 {
                    let point = BlockPos { x, y, z };
                    retained.push((point, session.block(point).map_err(show)?));
                }
            }
        }
        let before = (
            session.resident_count(),
            session.total_entries(),
            session.step(),
        );
        // The complete right-hand work count is known from the delegated stage.
        // One visit less refuses during its final point, after earlier samples.
        assert!(matches!(
            generate_density_session_chunk(
                &mut session,
                right,
                &mut bound,
                DensityGenerationLimits {
                    maximum_node_visits: expected.node_visits - 1,
                    ..sampling
                }
            ),
            Err(E::Generation(DensityGenerationError::Program(
                DensityError::NodeVisitLimit
            )))
        ));
        assert_eq!(
            (
                session.resident_count(),
                session.total_entries(),
                session.step()
            ),
            before
        );
        assert!(session.resident(right.position).is_none());
        for (point, value) in retained {
            assert_eq!(session.block(point), Ok(value));
        }
        let report = generate_density_session_chunk(&mut session, right, &mut bound, sampling)
            .map_err(show)?;
        assert_eq!(
            (report.samples, report.node_visits, report.entries),
            (
                expected.samples,
                expected.node_visits,
                expected.snapshot.entries.len()
            )
        );
        for x in 0_u8..16 {
            for y in -64..-62 {
                for z in 0_u8..16 {
                    let local = ironleaf_world::LocalBlockPos { x, y, z };
                    let expected_state = expected
                        .snapshot
                        .entries
                        .iter()
                        .find(|entry| entry.0 == local)
                        .map_or(expected.snapshot.default_state, |entry| entry.1);
                    assert_eq!(
                        session.block(BlockPos {
                            x: i32::from(x),
                            y,
                            z: -16 + i32::from(z)
                        }),
                        Ok(expected_state)
                    );
                }
            }
        }
    }
    let charged = work;
    {
        let _bound = terrain
            .bind(NormalTerrainField::UnblendedOffset, &mut work)
            .map_err(show)?;
    }
    assert_eq!(work, charged);
    assert_eq!(terrain.cached_noise_count(), 6);
    for position in [left.position, right.position] {
        session
            .unload(position, UnloadPolicy::DiscardDirty)
            .map_err(show)?;
    }
    let stored = session.finish().map_err(show)?;
    for position in [left.position, right.position] {
        assert!(stored.read(position).map_err(show)?.is_none());
    }
    Ok(())
}
fn credits() -> WorkCredits {
    WorkCredits {
        resource_hashes: 0,
        construction: ConstructionCredits {
            parent_draws: 0,
            child_draws: 0,
            named_hashes: 0,
        },
    }
}

#[test]
fn density_snapshot_installs_in_actual_session_without_persistence_or_neighbor_aliases()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut session = WorldSession::new(store(&root)?, policy()).map_err(show)?;
    let program = DensityProgram::new(
        &[N::YGradient {
            from_y: -1,
            to_y: 1,
            from_value: 1.0,
            to_value: -1.0,
        }],
        0,
    )
    .map_err(show)?;
    let mut state = state()?;
    let mut work = credits();
    let before = work;
    {
        let mut bound = program.bind(&mut state, &mut work).map_err(show)?;
        for x in [-1, 0] {
            let report =
                generate_density_session_chunk(&mut session, spec(x), &mut bound, limits())
                    .map_err(show)?;
            assert_eq!(
                (report.samples, report.node_visits, report.entries),
                (512, 512, 256)
            );
            let editor = session
                .resident(spec(x).position)
                .ok_or("missing generated resident")?;
            assert!(editor.is_dirty());
            assert_eq!(editor.persisted_generation(), None);
        }
        assert_eq!(session.total_entries(), 512);
        assert_eq!(session.step(), 0);
        for x in [-16, -1, 0, 15] {
            assert_eq!(
                session.block(BlockPos { x, y: -1, z: -1 }),
                Ok(BlockState(1))
            );
            assert_eq!(
                session.block(BlockPos { x, y: 0, z: -1 }),
                Ok(BlockState(0))
            );
        }
        assert!(matches!(
            generate_density_session_chunk(&mut session, spec(-1), &mut bound, limits()),
            Err(E::Session(SessionError::AlreadyResident))
        ));
        assert!(matches!(
            generate_density_session_chunk(&mut session, spec(1), &mut bound, limits()),
            Err(E::Session(SessionError::ResidentCapacity))
        ));
        assert_eq!(session.total_entries(), 512);
    }
    assert_eq!(work, before);
    for x in [-1, 0] {
        session
            .unload(spec(x).position, UnloadPolicy::DiscardDirty)
            .map_err(show)?;
    }
    let store = session.finish().map_err(show)?;
    for x in [-1, 0] {
        assert!(store.read(spec(x).position).map_err(show)?.is_none());
    }
    Ok(())
}

#[test]
fn normal_overworld_named_field_stages_and_late_budget_failure_is_atomic() -> Result<(), String> {
    use ironleaf_world::overworld_climate::{
        ClimateChannel, ClimateNoise, NormalOverworldClimate, normal_overworld_noise,
    };
    let root = FixtureRoot::new()?;
    let mut session = WorldSession::new(store(&root)?, policy()).map_err(show)?;
    let mut definitions = Vec::new();
    for kind in [
        ClimateNoise::Offset,
        ClimateNoise::Temperature,
        ClimateNoise::Vegetation,
    ] {
        definitions.push(
            normal_overworld_noise(kind)
                .map_err(show)?
                .into_definition(),
        );
    }
    let mut reference = WorldRandomState::new(42, DimensionScope::Overworld, false, definitions, 0)
        .map_err(show)?;
    let mut reference_work = WorkCredits {
        resource_hashes: 3,
        construction: ConstructionCredits {
            parent_draws: 256,
            child_draws: 65536,
            named_hashes: 256,
        },
    };
    let offset = normal_overworld_noise(ClimateNoise::Offset)
        .map_err(show)?
        .metadata()
        .key;
    let temperature = normal_overworld_noise(ClimateNoise::Temperature)
        .map_err(show)?
        .metadata()
        .key;
    let mut expected = Vec::new();
    for chunk in [-1, 0] {
        for x in 0..16 {
            for y in -1..1 {
                for z in 0..16 {
                    let position = BlockPos {
                        x: chunk * 16 + x,
                        y,
                        z: -16 + z,
                    };
                    let noise = reference.noise(offset, &mut reference_work).map_err(show)?;
                    let sx = noise
                        .sampler
                        .sample([
                            f64::from(position.x) * 0.25,
                            0.0,
                            f64::from(position.z) * 0.25,
                        ])
                        .map_err(show)?
                        * 4.0_f32;
                    let sz = noise
                        .sampler
                        .sample([
                            f64::from(position.z) * 0.25,
                            f64::from(position.x) * 0.25,
                            0.0,
                        ])
                        .map_err(show)?
                        * 4.0_f32;
                    let value = reference
                        .noise(temperature, &mut reference_work)
                        .map_err(show)?
                        .sampler
                        .sample([
                            f64::from(position.x) * 0.25 + f64::from(sx),
                            f64::from(y) * 0.0,
                            f64::from(position.z) * 0.25 + f64::from(sz),
                        ])
                        .map_err(show)?;
                    expected.push((
                        position,
                        if value > 0.0 {
                            BlockState(1)
                        } else {
                            BlockState(0)
                        },
                    ));
                }
            }
        }
    }
    // Synthetic connectivity fixture: temperature sign is deliberately supplied
    // to the explicit base stage, never selected as vanilla final terrain.
    let mut climate = NormalOverworldClimate::new(42).map_err(show)?;
    let mut work = WorkCredits {
        resource_hashes: 3,
        construction: ConstructionCredits {
            parent_draws: 256,
            child_draws: 65536,
            named_hashes: 256,
        },
    };
    let sampling_limits = DensityGenerationLimits {
        maximum_node_visits: 1536,
        ..limits()
    };
    {
        let mut bound = climate
            .bind(ClimateChannel::Temperature, &mut work)
            .map_err(show)?;
        let report =
            generate_density_session_chunk(&mut session, spec(-1), &mut bound, sampling_limits)
                .map_err(show)?;
        assert_eq!((report.samples, report.node_visits), (512, 1536));
    }
    let charged = work;
    let entries = session.total_entries();
    {
        let mut bound = climate
            .bind(ClimateChannel::Vegetation, &mut work)
            .map_err(show)?;
        // One three-node point succeeds; the next consumes its root visit and
        // refuses before another shift. No partial resident may be installed.
        assert!(matches!(
            generate_density_session_chunk(
                &mut session,
                spec(0),
                &mut bound,
                DensityGenerationLimits {
                    maximum_node_visits: 4,
                    ..limits()
                }
            ),
            Err(E::Generation(_))
        ));
    }
    assert_eq!(
        (
            session.resident_count(),
            session.total_entries(),
            session.step()
        ),
        (1, entries, 0)
    );
    assert!(session.resident(spec(0).position).is_none());
    assert_eq!(work, charged);
    {
        let mut bound = climate
            .bind(ClimateChannel::Temperature, &mut work)
            .map_err(show)?;
        let report =
            generate_density_session_chunk(&mut session, spec(0), &mut bound, sampling_limits)
                .map_err(show)?;
        assert_eq!((report.samples, report.node_visits), (512, 1536));
    }
    assert_eq!(climate.cached_noise_count(), 3);
    assert_eq!(work, charged);
    for (position, expected) in expected {
        assert_eq!(session.block(position), Ok(expected));
    }
    for x in [-1, 0] {
        session
            .unload(spec(x).position, UnloadPolicy::DiscardDirty)
            .map_err(show)?;
    }
    let store = session.finish().map_err(show)?;
    for x in [-1, 0] {
        assert!(store.read(spec(x).position).map_err(show)?.is_none());
    }
    Ok(())
}

#[test]
fn base3d_native_volume_installs_and_late_entry_cap_preserves_session() -> Result<(), String> {
    use ironleaf_integration::generation::{Base3dSessionError, generate_base3d_session_chunk};
    use ironleaf_world::blended_noise::{
        Base3dCredits, Base3dError, Base3dLimits, NormalOverworldBase3d,
    };
    let native_limits = Base3dLimits {
        maximum_samples: 512,
        maximum_layer_samples: 512 * 40,
        maximum_entries: 512,
        maximum_storage_bytes: 65536,
    };
    let mut selected = None;
    // Deterministic bounded fixture acquisition: require an actual positive
    // right cell so the resident cap is exercised after volume computation.
    // This is not a Java oracle or a generator-parity acceptance condition.
    for seed in 0..8 {
        let mut work = Base3dCredits {
            root_draws: 2,
            resource_hashes: 1,
            terrain_draws: 100000,
        };
        let sampler = NormalOverworldBase3d::new(seed, &mut work).map_err(show)?;
        let right_spec = GenerationSpec { seed, ..spec(0) };
        let right = sampler.generate(right_spec, native_limits).map_err(show)?;
        if !right.snapshot.entries.is_empty() {
            let left = sampler
                .generate(GenerationSpec { seed, ..spec(-1) }, native_limits)
                .map_err(show)?;
            selected = Some((seed, sampler, left, right, work));
            break;
        }
    }
    let (seed, sampler, left, right, work) =
        selected.ok_or("bounded base3D fixture did not contain a positive cell")?;
    let charged = work;
    let root = FixtureRoot::new()?;
    let mut session = WorldSession::new(
        store(&root)?,
        SessionLimits {
            maximum_total_entries: left.snapshot.entries.len() + right.snapshot.entries.len() - 1,
            ..policy()
        },
    )
    .map_err(show)?;
    let left_spec = GenerationSpec { seed, ..spec(-1) };
    let right_spec = GenerationSpec { seed, ..spec(0) };
    let report = generate_base3d_session_chunk(&mut session, left_spec, &sampler, native_limits)
        .map_err(show)?;
    assert_eq!(
        (report.samples, report.layer_samples, report.entries),
        (512, 512 * 40, left.snapshot.entries.len())
    );
    assert!(
        session
            .resident(left_spec.position)
            .ok_or("missing native-volume resident")?
            .is_dirty()
    );
    let before = (
        session.resident_count(),
        session.total_entries(),
        session.step(),
    );
    assert!(matches!(
        generate_base3d_session_chunk(&mut session, right_spec, &sampler, native_limits),
        Err(Base3dSessionError::Generation(Base3dError::EntryLimit))
    ));
    assert_eq!(
        (
            session.resident_count(),
            session.total_entries(),
            session.step()
        ),
        before
    );
    assert!(session.resident(right_spec.position).is_none());
    assert_eq!(work, charged);
    for x in 0..16 {
        for y in -1..1 {
            for z in 0..16 {
                let expected = left
                    .snapshot
                    .entries
                    .iter()
                    .find(|(at, _)| at.x == x && at.y == y && at.z == z)
                    .map_or(left.snapshot.default_state, |(_, state)| *state);
                assert_eq!(
                    session.block(BlockPos {
                        x: -16 + i32::from(x),
                        y,
                        z: -16 + i32::from(z)
                    }),
                    Ok(expected)
                );
            }
        }
    }
    session
        .unload(left_spec.position, UnloadPolicy::DiscardDirty)
        .map_err(show)?;
    let store = session.finish().map_err(show)?;
    assert!(store.read(left_spec.position).map_err(show)?.is_none());
    assert!(store.read(right_spec.position).map_err(show)?.is_none());
    Ok(())
}

#[test]
fn normal_router_geography_bundle_stages_adjacent_fields_and_keeps_failure_atomic()
-> Result<(), String> {
    use ironleaf_world::overworld_router::{
        NormalOverworldInput as F, NormalOverworldRouterInputs, NormalRouterNoise as K,
        normal_router_noise,
    };
    let root = FixtureRoot::new()?;
    let mut session = WorldSession::new(store(&root)?, policy()).map_err(show)?;
    let kinds = [
        K::Offset,
        K::Temperature,
        K::Vegetation,
        K::Continentalness,
        K::Erosion,
        K::Ridge,
    ];
    let mut definitions = Vec::new();
    for kind in kinds {
        definitions.push(normal_router_noise(kind).map_err(show)?.into_definition());
    }
    let mut reference = WorldRandomState::new(42, DimensionScope::Overworld, false, definitions, 0)
        .map_err(show)?;
    let mut reference_work = WorkCredits {
        resource_hashes: 6,
        construction: ConstructionCredits {
            parent_draws: 512,
            child_draws: 131072,
            named_hashes: 1024,
        },
    };
    let offset = normal_router_noise(K::Offset).map_err(show)?.metadata().key;
    let continents = normal_router_noise(K::Continentalness)
        .map_err(show)?
        .metadata()
        .key;
    let erosion = normal_router_noise(K::Erosion)
        .map_err(show)?
        .metadata()
        .key;
    let mut expected = Vec::new();
    for chunk in [-1, 0] {
        for x in 0..16 {
            for y in -1..1 {
                for z in 0..16 {
                    let position = BlockPos {
                        x: chunk * 16 + x,
                        y,
                        z: -16 + z,
                    };
                    let noise = reference.noise(offset, &mut reference_work).map_err(show)?;
                    let sx = noise
                        .sampler
                        .sample([
                            f64::from(position.x) * 0.25,
                            0.0,
                            f64::from(position.z) * 0.25,
                        ])
                        .map_err(show)?
                        * 4.0_f32;
                    let sz = noise
                        .sampler
                        .sample([
                            f64::from(position.z) * 0.25,
                            f64::from(position.x) * 0.25,
                            0.0,
                        ])
                        .map_err(show)?
                        * 4.0_f32;
                    let selected = if chunk == -1 { continents } else { erosion };
                    let value = reference
                        .noise(selected, &mut reference_work)
                        .map_err(show)?
                        .sampler
                        .sample([
                            f64::from(position.x) * 0.25 + f64::from(sx),
                            f64::from(y) * 0.0,
                            f64::from(position.z) * 0.25 + f64::from(sz),
                        ])
                        .map_err(show)?;
                    expected.push((
                        position,
                        if value > 0.0 {
                            BlockState(1)
                        } else {
                            BlockState(0)
                        },
                    ));
                }
            }
        }
    }
    // Synthetic connectivity only: these named inputs are not final terrain.
    let mut inputs = NormalOverworldRouterInputs::new(42).map_err(show)?;
    let mut work = WorkCredits {
        resource_hashes: 6,
        construction: ConstructionCredits {
            parent_draws: 512,
            child_draws: 131072,
            named_hashes: 1024,
        },
    };
    let sampling_limits = DensityGenerationLimits {
        maximum_node_visits: 1536,
        ..limits()
    };
    {
        let mut bound = inputs.bind(F::Continents, &mut work).map_err(show)?;
        let report =
            generate_density_session_chunk(&mut session, spec(-1), &mut bound, sampling_limits)
                .map_err(show)?;
        assert_eq!((report.samples, report.node_visits), (512, 1536));
    }
    let charged = work;
    let entries = session.total_entries();
    {
        let mut bound = inputs.bind(F::RidgesFolded, &mut work).map_err(show)?;
        assert!(matches!(
            generate_density_session_chunk(
                &mut session,
                spec(0),
                &mut bound,
                DensityGenerationLimits {
                    maximum_node_visits: 5,
                    ..limits()
                }
            ),
            Err(E::Generation(
                ironleaf_world::generation::DensityGenerationError::Program(
                    ironleaf_world::density_program::DensityError::NodeVisitLimit
                )
            ))
        ));
    }
    assert_eq!(
        (
            session.resident_count(),
            session.total_entries(),
            session.step()
        ),
        (1, entries, 0)
    );
    assert!(session.resident(spec(0).position).is_none());
    assert_eq!(work, charged);
    {
        let mut bound = inputs.bind(F::Erosion, &mut work).map_err(show)?;
        let report =
            generate_density_session_chunk(&mut session, spec(0), &mut bound, sampling_limits)
                .map_err(show)?;
        assert_eq!((report.samples, report.node_visits), (512, 1536));
    }
    assert_eq!(inputs.cached_noise_count(), 6);
    assert_eq!(work, charged);
    for (position, expected) in expected {
        assert_eq!(session.block(position), Ok(expected));
    }
    for x in [-1, 0] {
        session
            .unload(spec(x).position, UnloadPolicy::DiscardDirty)
            .map_err(show)?;
    }
    let store = session.finish().map_err(show)?;
    for x in [-1, 0] {
        assert!(store.read(spec(x).position).map_err(show)?.is_none());
    }
    Ok(())
}

#[test]
fn capacity_and_late_sampling_failures_preserve_session_and_bound_credits() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut session = WorldSession::new(
        store(&root)?,
        SessionLimits {
            maximum_entries_per_chunk: 0,
            ..policy()
        },
    )
    .map_err(show)?;
    let program = DensityProgram::new(&[N::Constant(1.0)], 0).map_err(show)?;
    let mut state = state()?;
    let mut work = credits();
    let before = work;
    {
        let mut bound = program.bind(&mut state, &mut work).map_err(show)?;
        for bad in [
            limits(),
            DensityGenerationLimits {
                maximum_node_visits: 0,
                ..limits()
            },
            DensityGenerationLimits {
                maximum_storage_bytes: 0,
                ..limits()
            },
            DensityGenerationLimits {
                maximum_samples: 511,
                ..limits()
            },
        ] {
            assert!(matches!(
                generate_density_session_chunk(&mut session, spec(0), &mut bound, bad),
                Err(E::Generation(_))
            ));
            assert_eq!(
                (
                    session.resident_count(),
                    session.total_entries(),
                    session.step()
                ),
                (0, 0, 0)
            );
        }
    }
    assert_eq!(work, before);
    session.finish().map_err(show)?;
    // An arithmetic failure after one valid sample must not publish a
    // partial resident. Entry capacity is sufficient in this separate owner.
    let root = FixtureRoot::new()?;
    let mut session = WorldSession::new(store(&root)?, policy()).map_err(show)?;
    let program = DensityProgram::new(
        &[
            N::YGradient {
                from_y: -1,
                to_y: 0,
                from_value: -1.0,
                to_value: 1.0,
            },
            N::Constant(0.0),
            N::Constant(f32::MAX),
            N::Add { left: 2, right: 2 },
            N::RangeChoice {
                input: 0,
                minimum: -2.0,
                maximum: 0.0,
                when_in: 1,
                when_out: 3,
            },
        ],
        4,
    )
    .map_err(show)?;
    {
        let mut bound = program.bind(&mut state, &mut work).map_err(show)?;
        assert!(matches!(
            generate_density_session_chunk(
                &mut session,
                spec(0),
                &mut bound,
                DensityGenerationLimits {
                    maximum_node_visits: 4096,
                    ..limits()
                }
            ),
            Err(E::Generation(_))
        ));
    }
    assert_eq!(
        (
            session.resident_count(),
            session.total_entries(),
            session.step()
        ),
        (0, 0, 0)
    );
    assert_eq!(work, before);
    session.finish().map_err(show)?;
    Ok(())
}

#[test]
fn existing_host_record_is_not_replaced_by_density_staging() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut store = store(&root)?;
    let saved = ChunkSnapshot {
        position: spec(0).position,
        default_state: BlockState(9),
        entries: vec![],
    };
    store.commit(&saved, None).map_err(show)?;
    let path = root.0.join("chunk_0_-1.ilcf");
    let old_bytes = fs::read(&path).map_err(show)?;
    let mut session = WorldSession::new(store, policy()).map_err(show)?;
    let program = DensityProgram::new(&[N::Constant(1.0)], 0).map_err(show)?;
    let mut state = state()?;
    let mut work = credits();
    let before = work;
    {
        let mut bound = program.bind(&mut state, &mut work).map_err(show)?;
        assert!(matches!(
            generate_density_session_chunk(&mut session, spec(0), &mut bound, limits()),
            Err(E::Session(SessionError::ExistingChunk))
        ));
    }
    assert_eq!(
        (
            session.resident_count(),
            session.total_entries(),
            session.step()
        ),
        (0, 0, 0)
    );
    assert_eq!(work, before);
    let store = session.finish().map_err(show)?;
    assert_eq!(
        store
            .read(saved.position)
            .map_err(show)?
            .ok_or("missing previous record")?
            .snapshot,
        saved
    );
    assert_eq!(fs::read(path).map_err(show)?, old_bytes);
    Ok(())
}

#[test]
fn shifted_xz_actual_session_matches_spatial_offsets_and_refuses_partial_failure()
-> Result<(), String> {
    use ironleaf_world::{
        unadjusted_normalization::UnadjustedNormalizationPlan,
        world_random_state::{NoiseDefinition, ResourceKey},
    };
    let root = FixtureRoot::new()?;
    let mut session = WorldSession::new(store(&root)?, policy()).map_err(show)?;
    let key = ResourceKey::new("ironleaf:terrain").map_err(show)?;
    let definition = NoiseDefinition::new(
        key,
        UnadjustedNormalizationPlan::from_bounded_parameters(1.0, -3, 3, &[1.0, 0.0, 0.5])
            .map_err(show)?,
    );
    let mut state =
        WorldRandomState::new(42, DimensionScope::Overworld, false, vec![definition], 0)
            .map_err(show)?;
    let mut work = WorkCredits {
        resource_hashes: 16,
        construction: ConstructionCredits {
            parent_draws: 128,
            child_draws: 32768,
            named_hashes: 128,
        },
    };
    let mut expected = Vec::new();
    for chunk in [-1, 0] {
        for x in 0..16 {
            for y in -1..1 {
                for z in 0..16 {
                    let position = BlockPos {
                        x: chunk * 16 + x,
                        y,
                        z: -16 + z,
                    };
                    let offset_x = 0.25_f32 + (y + 1) as f32 * 0.25;
                    let value = state
                        .noise(key, &mut work)
                        .map_err(show)?
                        .sampler
                        .sample([
                            f64::from(position.x) * 0.25 + f64::from(offset_x),
                            f64::from(y) * 0.5,
                            f64::from(position.z) * 0.25 + f64::from(-0.125_f32),
                        ])
                        .map_err(show)?;
                    expected.push((
                        position,
                        if value > 0.0 {
                            BlockState(1)
                        } else {
                            BlockState(0)
                        },
                    ));
                }
            }
        }
    }
    let charged = work;
    let valid = DensityProgram::new(
        &[
            N::YGradient {
                from_y: -1,
                to_y: 1,
                from_value: 0.25,
                to_value: 0.75,
            },
            N::Constant(-0.125),
            N::ShiftedXzNoise {
                key,
                xz_scale: 0.25,
                y_scale: 0.5,
                shift_x: 0,
                shift_z: 1,
            },
        ],
        2,
    )
    .map_err(show)?;
    let sampling_limits = DensityGenerationLimits {
        maximum_node_visits: 512 * 3,
        ..limits()
    };
    {
        let mut bound = valid.bind(&mut state, &mut work).map_err(show)?;
        let report =
            generate_density_session_chunk(&mut session, spec(-1), &mut bound, sampling_limits)
                .map_err(show)?;
        assert_eq!((report.samples, report.node_visits), (512, 1536));
    }
    let original_entries = session.total_entries();
    let bad = DensityProgram::new(
        &[
            N::YGradient {
                from_y: -1,
                to_y: 0,
                from_value: -1.0,
                to_value: 1.0,
            },
            N::Constant(0.0),
            N::Constant(f32::MAX),
            N::Add { left: 2, right: 2 },
            N::RangeChoice {
                input: 0,
                minimum: -2.0,
                maximum: 0.0,
                when_in: 1,
                when_out: 3,
            },
            N::Constant(0.0),
            N::ShiftedXzNoise {
                key,
                xz_scale: 0.25,
                y_scale: 0.5,
                shift_x: 4,
                shift_z: 5,
            },
        ],
        6,
    )
    .map_err(show)?;
    {
        let mut bound = bad.bind(&mut state, &mut work).map_err(show)?;
        assert!(matches!(
            generate_density_session_chunk(
                &mut session,
                spec(0),
                &mut bound,
                DensityGenerationLimits {
                    maximum_node_visits: 4096,
                    ..limits()
                }
            ),
            Err(E::Generation(_))
        ));
    }
    assert_eq!(
        (
            session.resident_count(),
            session.total_entries(),
            session.step()
        ),
        (1, original_entries, 0)
    );
    assert!(session.resident(spec(0).position).is_none());
    {
        let mut bound = valid.bind(&mut state, &mut work).map_err(show)?;
        assert!(matches!(
            generate_density_session_chunk(
                &mut session,
                spec(0),
                &mut bound,
                DensityGenerationLimits {
                    maximum_node_visits: 2,
                    ..limits()
                }
            ),
            Err(E::Generation(_))
        ));
        assert_eq!(
            (session.resident_count(), session.total_entries()),
            (1, original_entries)
        );
        let report =
            generate_density_session_chunk(&mut session, spec(0), &mut bound, sampling_limits)
                .map_err(show)?;
        assert_eq!((report.samples, report.node_visits), (512, 1536));
    }
    for (position, expected) in expected {
        assert_eq!(session.block(position), Ok(expected));
    }
    assert_eq!(work, charged);
    for x in [-1, 0] {
        session
            .unload(spec(x).position, UnloadPolicy::DiscardDirty)
            .map_err(show)?;
    }
    let store = session.finish().map_err(show)?;
    for x in [-1, 0] {
        assert!(store.read(spec(x).position).map_err(show)?.is_none());
    }
    Ok(())
}
