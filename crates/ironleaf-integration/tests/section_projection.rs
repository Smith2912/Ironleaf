//! Original opaque-mapping projection assertions; source only, never execute here.
use ironleaf_integration::{
    section_projection::*,
    session::{SessionLimits, WorldSession},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::BlockCommand;
use ironleaf_storage::{RecordLimits, host::HostStore};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
static NEXT_ROOT: AtomicU64 = AtomicU64::new(1);
const CHUNK: ChunkPos = ChunkPos { x: -1, z: -1 };
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
struct Root {
    path: PathBuf,
    parent: PathBuf,
}
impl Root {
    fn new() -> Result<Self, String> {
        let parent = fs::canonicalize(std::env::temp_dir()).map_err(show)?;
        for _ in 0..32 {
            #[allow(deprecated, reason = "try_update requires Rust 1.95; retain MSRV 1.85")]
            let id = NEXT_ROOT
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
                .map_err(show)?;
            let path = parent.join(format!(
                "ironleaf-projection-m42-{}-{id}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path, parent }),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(show(error)),
            }
        }
        Err("fixture acquisition exhausted".into())
    }
    fn session(&self, chunk: ChunkPos, default: BlockState) -> Result<WorldSession, String> {
        let mut session = WorldSession::new(
            HostStore::open(
                &self.path,
                RecordLimits {
                    maximum_bytes: 65536,
                    maximum_entries: 8,
                },
            )
            .map_err(show)?,
            SessionLimits {
                maximum_resident_chunks: 2,
                maximum_entries_per_chunk: 8,
                maximum_total_entries: 16,
                maximum_commands_per_step: 8,
            },
        )
        .map_err(show)?;
        session.create_empty(chunk, default).map_err(show)?;
        Ok(session)
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        if let Ok(path) = fs::canonicalize(&self.path) {
            if path.parent() == Some(self.parent.as_path())
                && path.file_name().is_some_and(|name| {
                    name.to_string_lossy()
                        .starts_with("ironleaf-projection-m42-")
                })
            {
                let _ = fs::remove_dir_all(path);
            }
        }
    }
}
fn map(entries: &[StateMapping]) -> Result<StateRegistryMap, String> {
    StateRegistryMap::new(
        entries,
        MapLimits {
            maximum_entries: 4096,
        },
    )
    .map_err(show)
}
fn limits() -> ProjectionLimits {
    ProjectionLimits {
        maximum_cells: 4096,
        maximum_comparisons: 16_777_216,
    }
}
fn credits() -> ProjectionCredits {
    ProjectionCredits {
        cells: 4096,
        comparisons: 16_777_216,
    }
}
fn command(position: BlockPos, expected: BlockState, replacement: BlockState) -> BlockCommand {
    BlockCommand {
        position,
        expected,
        replacement,
    }
}

#[test]
fn negative_chunk_layout_is_x_fastest_then_z_then_y_and_preserves_owner() -> Result<(), String> {
    let root = Root::new()?;
    let default = BlockState(u32::MAX);
    let mut session = root.session(CHUNK, default)?;
    let positions = [
        BlockPos {
            x: -15,
            y: -7,
            z: -16,
        },
        BlockPos {
            x: -16,
            y: -7,
            z: -15,
        },
        BlockPos {
            x: -16,
            y: -6,
            z: -16,
        },
        BlockPos { x: -1, y: 8, z: -1 },
    ];
    let commands = positions.map(|position| command(position, default, BlockState(777)));
    session.apply_step(&commands).map_err(show)?;
    let before = session.prepare_checkpoint(CHUNK).map_err(show)?;
    let mapping = map(&[
        StateMapping {
            state: default,
            external_id: i32::MAX,
        },
        StateMapping {
            state: BlockState(777),
            external_id: 42,
        },
    ])?;
    let mut work = credits();
    let projection = project_resident_section(&session, &mapping, CHUNK, -7, limits(), &mut work)
        .map_err(show)?;
    assert_eq!(projection.cells().len(), 4096);
    for index in 0..4096 {
        let expected = if [1, 16, 256, 4095].contains(&index) {
            42
        } else {
            i32::MAX
        };
        assert_eq!(projection.cells()[index].value(), expected);
    }
    assert_eq!(
        (
            projection.chunk(),
            projection.base_y(),
            projection.world_step(),
            projection.chunk_revision()
        ),
        (CHUNK, -7, 1, 4)
    );
    assert_eq!(
        work,
        ProjectionCredits {
            cells: 0,
            comparisons: 16_777_216 - 8192
        }
    );
    assert_eq!(session.prepare_checkpoint(CHUNK).map_err(show)?, before);
    assert_eq!(session.total_entries(), 4);
    Ok(())
}

#[test]
fn explicit_mapping_is_owned_bounded_and_allows_only_caller_declared_aliases() -> Result<(), String>
{
    let mut source = [StateMapping {
        state: BlockState(7),
        external_id: 123,
    }];
    let mapping = map(&source)?;
    source[0].external_id = 999;
    assert_eq!(source[0].external_id, 999);
    let root = Root::new()?;
    let mut session = root.session(CHUNK, BlockState(7))?;
    let projected =
        project_resident_section(&session, &mapping, CHUNK, 0, limits(), &mut credits())
            .map_err(show)?;
    assert!(projected.cells().iter().all(|id| id.value() == 123));
    drop(projected);
    session
        .apply_step(&[command(
            BlockPos {
                x: -16,
                y: 0,
                z: -16,
            },
            BlockState(7),
            BlockState(8),
        )])
        .map_err(show)?;
    let aliases = map(&[
        StateMapping {
            state: BlockState(7),
            external_id: 123,
        },
        StateMapping {
            state: BlockState(8),
            external_id: 123,
        },
    ])?;
    assert_eq!(aliases.len(), 2);
    assert!(!aliases.is_empty());
    let projected =
        project_resident_section(&session, &aliases, CHUNK, 0, limits(), &mut credits())
            .map_err(show)?;
    assert!(projected.cells().iter().all(|id| id.value() == 123));
    assert_eq!(
        StateRegistryMap::new(&[source[0], source[0]], MapLimits { maximum_entries: 2 }).err(),
        Some(ProjectionError::DuplicateState(BlockState(7)))
    );
    assert_eq!(
        StateRegistryMap::new(
            &[StateMapping {
                state: BlockState(0),
                external_id: -1
            }],
            MapLimits { maximum_entries: 1 }
        )
        .err(),
        Some(ProjectionError::NegativeId(-1))
    );
    assert_eq!(
        StateRegistryMap::new(
            &[],
            MapLimits {
                maximum_entries: 4097
            }
        )
        .err(),
        Some(ProjectionError::InvalidLimits)
    );
    assert_eq!(
        StateRegistryMap::new(&source, MapLimits { maximum_entries: 0 }).err(),
        Some(ProjectionError::MappingLimit)
    );
    Ok(())
}

#[test]
fn missing_default_or_later_state_returns_no_partial_projection_without_refunds()
-> Result<(), String> {
    let root = Root::new()?;
    let mut session = root.session(CHUNK, BlockState(7))?;
    session
        .apply_step(&[command(
            BlockPos {
                x: -1,
                y: 15,
                z: -1,
            },
            BlockState(7),
            BlockState(8),
        )])
        .map_err(show)?;
    let before = session.prepare_checkpoint(CHUNK).map_err(show)?;
    let missing_default = map(&[StateMapping {
        state: BlockState(8),
        external_id: 22,
    }])?;
    let missing_later = map(&[StateMapping {
        state: BlockState(7),
        external_id: 11,
    }])?;
    for (mapping, state) in [
        (&missing_default, BlockState(7)),
        (&missing_later, BlockState(8)),
    ] {
        let mut work = credits();
        assert_eq!(
            project_resident_section(&session, mapping, CHUNK, 0, limits(), &mut work).err(),
            Some(ProjectionError::UnmappedState(state))
        );
        assert_eq!(
            work,
            ProjectionCredits {
                cells: 0,
                comparisons: 16_777_216 - 4096
            }
        );
        assert_eq!(session.prepare_checkpoint(CHUNK).map_err(show)?, before);
    }
    let empty = map(&[])?;
    assert!(empty.is_empty());
    let mut work = credits();
    assert_eq!(
        project_resident_section(&session, &empty, CHUNK, 0, limits(), &mut work).err(),
        Some(ProjectionError::UnmappedState(BlockState(7)))
    );
    assert_eq!(
        work,
        ProjectionCredits {
            cells: 0,
            comparisons: 16_777_216
        }
    );
    Ok(())
}

#[test]
fn policy_and_independent_credit_refusals_precede_debit_or_owner_reads() -> Result<(), String> {
    let root = Root::new()?;
    let session = root.session(CHUNK, BlockState(0))?;
    let mapping = map(&[StateMapping {
        state: BlockState(0),
        external_id: 1,
    }])?;
    for (policy, expected) in [
        (
            ProjectionLimits {
                maximum_cells: 4097,
                ..limits()
            },
            ProjectionError::InvalidLimits,
        ),
        (
            ProjectionLimits {
                maximum_comparisons: 16_777_217,
                ..limits()
            },
            ProjectionError::InvalidLimits,
        ),
        (
            ProjectionLimits {
                maximum_cells: 4095,
                ..limits()
            },
            ProjectionError::CellLimit,
        ),
        (
            ProjectionLimits {
                maximum_comparisons: 4095,
                ..limits()
            },
            ProjectionError::ComparisonLimit,
        ),
    ] {
        let mut work = credits();
        assert_eq!(
            project_resident_section(&session, &mapping, CHUNK, 0, policy, &mut work).err(),
            Some(expected)
        );
        assert_eq!(work, credits());
    }
    for mut work in [
        ProjectionCredits {
            cells: 4095,
            comparisons: 4096,
        },
        ProjectionCredits {
            cells: 4096,
            comparisons: 4095,
        },
    ] {
        let before = work;
        assert_eq!(
            project_resident_section(&session, &mapping, CHUNK, 0, limits(), &mut work).err(),
            Some(ProjectionError::WorkLimit)
        );
        assert_eq!(work, before);
    }
    let mut exact = ProjectionCredits {
        cells: 4096,
        comparisons: 4096,
    };
    let result = project_resident_section(
        &session,
        &mapping,
        CHUNK,
        0,
        ProjectionLimits {
            maximum_cells: 4096,
            maximum_comparisons: 4096,
        },
        &mut exact,
    )
    .map_err(show)?;
    assert!(result.cells().iter().all(|id| id.value() == 1));
    assert_eq!(
        exact,
        ProjectionCredits {
            cells: 0,
            comparisons: 0
        }
    );
    Ok(())
}

#[test]
fn unloaded_and_overflowing_sections_refuse_before_credit_debit() -> Result<(), String> {
    let root = Root::new()?;
    let session = root.session(CHUNK, BlockState(0))?;
    let mapping = map(&[StateMapping {
        state: BlockState(0),
        external_id: 1,
    }])?;
    for (chunk, y, error) in [
        (ChunkPos { x: 0, z: 0 }, 0, ProjectionError::NotLoaded),
        (
            ChunkPos { x: i32::MAX, z: 0 },
            0,
            ProjectionError::CoordinateOverflow,
        ),
        (
            ChunkPos { x: 0, z: i32::MIN },
            0,
            ProjectionError::CoordinateOverflow,
        ),
        (CHUNK, i32::MAX - 14, ProjectionError::CoordinateOverflow),
    ] {
        let mut work = credits();
        assert_eq!(
            project_resident_section(&session, &mapping, chunk, y, limits(), &mut work).err(),
            Some(error)
        );
        assert_eq!(work, credits());
    }
    assert_eq!((session.step(), session.total_entries()), (0, 0));
    Ok(())
}

#[test]
fn full_signed_cell_endpoints_are_projected_without_normalizing_states() -> Result<(), String> {
    let root = Root::new()?;
    let chunk = ChunkPos {
        x: i32::MIN / 16,
        z: i32::MAX / 16,
    };
    let session = root.session(chunk, BlockState(u32::MAX))?;
    let mapping = map(&[StateMapping {
        state: BlockState(u32::MAX),
        external_id: 0,
    }])?;
    for y in [i32::MIN, i32::MAX - 15] {
        let projected =
            project_resident_section(&session, &mapping, chunk, y, limits(), &mut credits())
                .map_err(show)?;
        assert_eq!(projected.cells().len(), 4096);
        assert!(projected.cells().iter().all(|id| id.value() == 0));
        assert_eq!(projected.base_y(), y);
        assert_eq!((projected.world_step(), projected.chunk_revision()), (0, 0));
    }
    Ok(())
}
