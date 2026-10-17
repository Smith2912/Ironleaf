//! Original logical-light assertions, source only; never execute here.
use ironleaf_integration::{
    section_light::*,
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
const CHUNK: ChunkPos = ChunkPos { x: 0, z: 0 };
const ZERO: [u8; 256] = [0; 256];
fn show(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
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
            let path = parent.join(format!("ironleaf-light-m46-{}-{id}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path, parent }),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(show(e)),
            }
        }
        Err("owned fixture acquisition exhausted".into())
    }
    fn session(&self, chunk: ChunkPos) -> Result<WorldSession, String> {
        let mut session = WorldSession::new(
            HostStore::open(
                &self.path,
                RecordLimits {
                    maximum_bytes: 300000,
                    maximum_entries: 4096,
                },
            )
            .map_err(show)?,
            SessionLimits {
                maximum_resident_chunks: 1,
                maximum_entries_per_chunk: 4096,
                maximum_total_entries: 4096,
                maximum_commands_per_step: 4096,
            },
        )
        .map_err(show)?;
        session.create_empty(chunk, BlockState(0)).map_err(show)?;
        Ok(session)
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        if let Ok(path) = fs::canonicalize(&self.path) {
            if path.parent() == Some(self.parent.as_path())
                && path
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with("ironleaf-light-m46-"))
            {
                let _ = fs::remove_dir_all(path);
            }
        }
    }
}
fn limits() -> LightLimits {
    LightLimits {
        maximum_cells: 4096,
        maximum_comparisons: 16_777_216,
        maximum_relaxations: 393_216,
    }
}
fn credits() -> LightCredits {
    LightCredits {
        cells: 4096,
        comparisons: 16_777_216,
        relaxations: 393_216,
    }
}
fn boundary() -> BoundaryLight<'static> {
    BoundaryLight { faces: [&ZERO; 6] }
}
fn catalog(entries: &[LightMapping]) -> Result<LightCatalog, String> {
    LightCatalog::new(
        entries,
        LightCatalogLimits {
            maximum_entries: 4096,
        },
    )
    .map_err(show)
}
fn mapping(state: u32, emission: u8, attenuation: u8) -> LightMapping {
    LightMapping {
        state: BlockState(state),
        emission,
        attenuation,
    }
}
fn index(x: usize, y: usize, z: usize) -> usize {
    x + 16 * z + 256 * y
}
fn edit(session: &mut WorldSession, position: BlockPos, state: u32) -> Result<(), String> {
    let rows = session
        .apply_step(&[BlockCommand {
            position,
            expected: BlockState(0),
            replacement: BlockState(state),
        }])
        .map_err(show)?;
    for row in rows {
        row.result.map_err(show)?;
    }
    Ok(())
}

#[test]
fn explicit_zero_mapping_and_boundaries_produce_zero_without_world_changes() -> Result<(), String> {
    let root = Root::new()?;
    let session = root.session(CHUNK)?;
    let map = catalog(&[mapping(0, 0, 1)])?;
    let token = session.prepare_checkpoint(CHUNK).map_err(show)?;
    let mut work = credits();
    let light = solve_section_light(&session, &map, CHUNK, 0, boundary(), limits(), &mut work)
        .map_err(show)?;
    assert_eq!(light.cells(), [0; 4096]);
    assert_eq!(light.get(4096), None);
    assert_eq!(light.get(usize::MAX), None);
    assert_eq!(
        (
            light.chunk(),
            light.base_y(),
            light.world_step(),
            light.chunk_revision()
        ),
        (CHUNK, 0, 0, 0)
    );
    assert_eq!((light.processed_cells(), light.relaxations()), (0, 24576));
    assert_eq!(
        work,
        LightCredits {
            cells: 0,
            comparisons: 0,
            relaxations: 0
        }
    );
    drop(light);
    assert_eq!(session.step(), 0);
    assert_eq!(session.total_entries(), 0);
    assert_eq!(
        session.prepare_checkpoint(CHUNK).map_err(show)?.revision(),
        token.revision()
    );
    Ok(())
}

#[test]
fn isolated_emitter_has_exact_manhattan_decay_and_bounded_process_work() -> Result<(), String> {
    let root = Root::new()?;
    let mut session = root.session(CHUNK)?;
    edit(&mut session, BlockPos { x: 8, y: 8, z: 8 }, 1)?;
    let map = catalog(&[mapping(0, 0, 1), mapping(1, 15, 1)])?;
    let mut work = credits();
    let light = solve_section_light(&session, &map, CHUNK, 0, boundary(), limits(), &mut work)
        .map_err(show)?;
    for y in 0_usize..16 {
        for z in 0_usize..16 {
            for x in 0_usize..16 {
                let distance = x.abs_diff(8) + y.abs_diff(8) + z.abs_diff(8);
                assert_eq!(
                    light.get(index(x, y, z)),
                    Some(15u8.saturating_sub(distance as u8))
                );
            }
        }
    }
    assert_eq!(light.get(index(8, 8, 8)), Some(15));
    assert_eq!(light.get(index(9, 8, 8)), Some(14));
    assert!(light.processed_cells() <= 61440);
    assert!(light.relaxations() <= 393216);
    assert_eq!((light.world_step(), light.chunk_revision()), (1, 1));
    Ok(())
}

#[test]
fn destination_attenuation_and_alternate_paths_determine_light() -> Result<(), String> {
    let root = Root::new()?;
    let mut session = root.session(CHUNK)?;
    edit(&mut session, BlockPos { x: 0, y: 0, z: 0 }, 1)?;
    edit(&mut session, BlockPos { x: 1, y: 0, z: 0 }, 2)?;
    let map = catalog(&[mapping(0, 0, 2), mapping(1, 15, 1), mapping(2, 0, 15)])?;
    let light = solve_section_light(
        &session,
        &map,
        CHUNK,
        0,
        boundary(),
        limits(),
        &mut credits(),
    )
    .map_err(show)?;
    assert_eq!(light.get(index(1, 0, 0)), Some(0));
    assert_eq!(light.get(index(0, 1, 0)), Some(13));
    // Four destination-attenuation-two hops via Y or Z bypass the blocked cell.
    assert_eq!(light.get(index(2, 0, 0)), Some(7));
    assert_eq!(light.get(index(0, 2, 0)), Some(11));
    Ok(())
}

#[test]
fn supplied_faces_use_original_indices_and_destination_loss_on_signed_coordinates()
-> Result<(), String> {
    let root = Root::new()?;
    let chunk = ChunkPos { x: -1, z: -2 };
    let session = root.session(chunk)?;
    let map = catalog(&[mapping(0, 0, 1)])?;
    let mut xface = ZERO;
    let mut yface = ZERO;
    let mut zface = ZERO;
    xface[4 + 16 * 5] = 15;
    yface[3 + 16 * 4] = 12;
    zface[6 + 16 * 7] = 10;
    let faces = BoundaryLight {
        faces: [&xface, &ZERO, &yface, &ZERO, &zface, &ZERO],
    };
    let light = solve_section_light(&session, &map, chunk, -16, faces, limits(), &mut credits())
        .map_err(show)?;
    assert_eq!(light.get(index(0, 5, 4)), Some(14));
    assert_eq!(light.get(index(1, 5, 4)), Some(13));
    assert_eq!(light.get(index(3, 0, 4)), Some(11));
    assert_eq!(light.get(index(6, 7, 0)), Some(9));
    assert_eq!((light.chunk(), light.base_y()), (chunk, -16));
    Ok(())
}

#[test]
fn missing_explicit_default_or_later_mapping_returns_no_output_after_charge() -> Result<(), String>
{
    let root = Root::new()?;
    let mut session = root.session(CHUNK)?;
    edit(
        &mut session,
        BlockPos {
            x: 15,
            y: 15,
            z: 15,
        },
        1,
    )?;
    let map = catalog(&[mapping(0, 0, 1)])?;
    let mut work = credits();
    assert_eq!(
        solve_section_light(&session, &map, CHUNK, 0, boundary(), limits(), &mut work).err(),
        Some(LightError::UnmappedState(BlockState(1)))
    );
    assert_eq!(
        work,
        LightCredits {
            cells: 0,
            comparisons: 0,
            relaxations: 0
        }
    );
    assert_eq!((session.step(), session.total_entries()), (1, 1));
    let empty = catalog(&[])?;
    let mut work = credits();
    assert_eq!(
        solve_section_light(&session, &empty, CHUNK, 0, boundary(), limits(), &mut work).err(),
        Some(LightError::UnmappedState(BlockState(0)))
    );
    Ok(())
}

#[test]
fn independent_policy_credits_boundary_and_coordinate_refusals_preserve_work() -> Result<(), String>
{
    let root = Root::new()?;
    let session = root.session(CHUNK)?;
    let map = catalog(&[mapping(0, 0, 1)])?;
    for (policy, error) in [
        (
            LightLimits {
                maximum_cells: 4095,
                ..limits()
            },
            LightError::CellLimit,
        ),
        (
            LightLimits {
                maximum_comparisons: 16_777_215,
                ..limits()
            },
            LightError::ComparisonLimit,
        ),
        (
            LightLimits {
                maximum_relaxations: 393215,
                ..limits()
            },
            LightError::RelaxationLimit,
        ),
        (
            LightLimits {
                maximum_cells: 4097,
                ..limits()
            },
            LightError::InvalidLimits,
        ),
    ] {
        let mut work = credits();
        let before = work;
        assert_eq!(
            solve_section_light(&session, &map, CHUNK, 0, boundary(), policy, &mut work).err(),
            Some(error)
        );
        assert_eq!(work, before);
    }
    for mut work in [
        LightCredits {
            cells: 4095,
            ..credits()
        },
        LightCredits {
            comparisons: 16_777_215,
            ..credits()
        },
        LightCredits {
            relaxations: 393215,
            ..credits()
        },
    ] {
        let before = work;
        assert_eq!(
            solve_section_light(&session, &map, CHUNK, 0, boundary(), limits(), &mut work).err(),
            Some(LightError::WorkLimit)
        );
        assert_eq!(work, before);
    }
    let mut bad = ZERO;
    bad[255] = 16;
    let mut work = credits();
    let before = work;
    assert_eq!(
        solve_section_light(
            &session,
            &map,
            CHUNK,
            0,
            BoundaryLight {
                faces: [&bad, &ZERO, &ZERO, &ZERO, &ZERO, &ZERO]
            },
            limits(),
            &mut work
        )
        .err(),
        Some(LightError::BoundaryValue)
    );
    assert_eq!(work, before);
    assert_eq!(
        solve_section_light(
            &session,
            &map,
            CHUNK,
            i32::MAX,
            boundary(),
            limits(),
            &mut work
        )
        .err(),
        Some(LightError::CoordinateOverflow)
    );
    assert_eq!(
        solve_section_light(
            &session,
            &map,
            ChunkPos { x: i32::MIN, z: 0 },
            0,
            boundary(),
            limits(),
            &mut work
        )
        .err(),
        Some(LightError::CoordinateOverflow)
    );
    assert_eq!(
        solve_section_light(
            &session,
            &map,
            ChunkPos { x: 1, z: 0 },
            0,
            boundary(),
            limits(),
            &mut work
        )
        .err(),
        Some(LightError::NotLoaded)
    );
    assert_eq!(work, before);
    Ok(())
}

#[test]
fn catalog_validation_copies_values_and_shared_credits_never_refill() -> Result<(), String> {
    assert_eq!(
        LightCatalog::new(
            &[mapping(0, 16, 1)],
            LightCatalogLimits { maximum_entries: 1 }
        )
        .err(),
        Some(LightError::InvalidEmission)
    );
    assert_eq!(
        LightCatalog::new(
            &[mapping(0, 0, 0)],
            LightCatalogLimits { maximum_entries: 1 }
        )
        .err(),
        Some(LightError::InvalidAttenuation)
    );
    assert_eq!(
        LightCatalog::new(
            &[mapping(0, 0, 1), mapping(0, 1, 1)],
            LightCatalogLimits { maximum_entries: 2 }
        )
        .err(),
        Some(LightError::DuplicateState(BlockState(0)))
    );
    assert_eq!(
        LightCatalog::new(
            &[],
            LightCatalogLimits {
                maximum_entries: 4097
            }
        )
        .err(),
        Some(LightError::InvalidLimits)
    );
    assert_eq!(
        LightCatalog::new(
            &[mapping(0, 0, 1)],
            LightCatalogLimits { maximum_entries: 0 }
        )
        .err(),
        Some(LightError::MappingLimit)
    );
    let root = Root::new()?;
    let session = root.session(CHUNK)?;
    let mut entries = [mapping(0, 0, 1)];
    let map = catalog(&entries)?;
    entries[0].emission = 15;
    assert_eq!(entries[0].emission, 15);
    let mut work = LightCredits {
        cells: 8192,
        comparisons: 33_554_432,
        relaxations: 786_432,
    };
    for _ in 0..2 {
        let light = solve_section_light(&session, &map, CHUNK, 0, boundary(), limits(), &mut work)
            .map_err(show)?;
        assert_eq!(light.cells(), [0; 4096]);
    }
    assert_eq!(
        solve_section_light(&session, &map, CHUNK, 0, boundary(), limits(), &mut work).err(),
        Some(LightError::WorkLimit)
    );
    assert_eq!(
        work,
        LightCredits {
            cells: 0,
            comparisons: 0,
            relaxations: 0
        }
    );
    Ok(())
}
