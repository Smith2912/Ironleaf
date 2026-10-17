//! Original bounded projection-to-palette assertions; no game wire or reference process.
use ironleaf_integration::{
    section_palette::*,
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
const CHUNK: ChunkPos = ChunkPos { x: 0, z: 0 };
static NEXT_ROOT: AtomicU64 = AtomicU64::new(1);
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
            let path = parent.join(format!("ironleaf-palette-m43-{}-{id}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path, parent }),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(show(error)),
            }
        }
        Err("owned fixture acquisition exhausted".into())
    }
    fn session(&self) -> Result<WorldSession, String> {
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
        session.create_empty(CHUNK, BlockState(0)).map_err(show)?;
        Ok(session)
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        if let Ok(path) = fs::canonicalize(&self.path) {
            if path.parent() == Some(self.parent.as_path())
                && path
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with("ironleaf-palette-m43-"))
            {
                let _ = fs::remove_dir_all(path);
            }
        }
    }
}
fn position(index: usize) -> BlockPos {
    BlockPos {
        x: (index % 16) as i32,
        y: (index / 256) as i32,
        z: ((index / 16) % 16) as i32,
    }
}
fn command(index: usize, state: u32) -> BlockCommand {
    BlockCommand {
        position: position(index),
        expected: BlockState(0),
        replacement: BlockState(state),
    }
}
fn mapping(entries: &[StateMapping]) -> Result<StateRegistryMap, String> {
    StateRegistryMap::new(
        entries,
        MapLimits {
            maximum_entries: 4096,
        },
    )
    .map_err(show)
}
fn projection_limits() -> ProjectionLimits {
    ProjectionLimits {
        maximum_cells: 4096,
        maximum_comparisons: 16_777_216,
    }
}
fn projection_credits() -> ProjectionCredits {
    ProjectionCredits {
        cells: 4096,
        comparisons: 16_777_216,
    }
}
fn limits() -> PaletteLimits {
    PaletteLimits {
        maximum_cells: 4096,
        maximum_palette_entries: 4096,
        maximum_words: 820,
        maximum_comparisons: 16_777_216,
    }
}
fn credits() -> PaletteCredits {
    PaletteCredits {
        cells: 4096,
        comparisons: 16_777_216,
        words: 820,
    }
}

#[test]
fn uniform_opaque_maximum_id_uses_one_palette_entry_and_zero_valued_words() -> Result<(), String> {
    let root = Root::new()?;
    let session = root.session()?;
    let map = mapping(&[StateMapping {
        state: BlockState(0),
        external_id: i32::MAX,
    }])?;
    let projected = project_resident_section(
        &session,
        &map,
        CHUNK,
        0,
        projection_limits(),
        &mut projection_credits(),
    )
    .map_err(show)?;
    let before = session.prepare_checkpoint(CHUNK).map_err(show)?;
    let mut work = credits();
    let packed = build_section_palette(&projected, limits(), &mut work).map_err(show)?;
    assert_eq!(
        (
            packed.bits(),
            packed.entries_per_word(),
            packed.cell_count()
        ),
        (1, 64, 4096)
    );
    assert_eq!(packed.palette().len(), 1);
    assert_eq!(packed.palette()[0].value(), i32::MAX);
    assert_eq!(packed.words(), &[0_u64; 64]);
    assert_eq!(packed.cell(0).map(ProjectedStateId::value), Some(i32::MAX));
    assert_eq!(
        packed.cell(4095).map(ProjectedStateId::value),
        Some(i32::MAX)
    );
    assert_eq!(packed.cell(4096), None);
    assert_eq!(packed.cell(usize::MAX), None);
    assert_eq!(
        work,
        PaletteCredits {
            cells: 0,
            comparisons: 0,
            words: 0
        }
    );
    assert_eq!(session.prepare_checkpoint(CHUNK).map_err(show)?, before);
    assert_eq!((session.step(), session.total_entries()), (0, 0));
    Ok(())
}

#[test]
fn first_occurrence_order_ignores_mapping_and_command_order_with_literal_word() -> Result<(), String>
{
    let root = Root::new()?;
    let mut session = root.session()?;
    session
        .apply_step(&[command(2, 2), command(1, 1)])
        .map_err(show)?;
    let map = mapping(&[
        StateMapping {
            state: BlockState(2),
            external_id: 5,
        },
        StateMapping {
            state: BlockState(0),
            external_id: 90,
        },
        StateMapping {
            state: BlockState(1),
            external_id: 70,
        },
    ])?;
    let projected = project_resident_section(
        &session,
        &map,
        CHUNK,
        0,
        projection_limits(),
        &mut projection_credits(),
    )
    .map_err(show)?;
    let packed = build_section_palette(&projected, limits(), &mut credits()).map_err(show)?;
    assert_eq!(
        packed
            .palette()
            .iter()
            .map(|id| id.value())
            .collect::<Vec<_>>(),
        [90, 70, 5]
    );
    assert_eq!(
        (
            packed.bits(),
            packed.entries_per_word(),
            packed.words().len()
        ),
        (2, 32, 128)
    );
    // Indices0,1,2 in two-bit lanes give 0 +4 +32 =36, not IDs90/70/5.
    assert_eq!(packed.words()[0], 36);
    assert!(packed.words()[1..].iter().all(|&word| word == 0));
    for index in 0..4096 {
        assert_eq!(packed.cell(index), Some(projected.cells()[index]));
    }
    Ok(())
}

#[test]
fn width_three_lanes_never_cross_words_and_both_padding_kinds_are_zero() -> Result<(), String> {
    let root = Root::new()?;
    let mut session = root.session()?;
    session
        .apply_step(&[
            command(1, 1),
            command(2, 2),
            command(3, 3),
            command(4, 4),
            command(20, 1),
            command(21, 2),
            command(22, 4),
        ])
        .map_err(show)?;
    let entries = (0..5)
        .map(|state| StateMapping {
            state: BlockState(state),
            external_id: 100 + state as i32,
        })
        .collect::<Vec<_>>();
    let map = mapping(&entries)?;
    let projected = project_resident_section(
        &session,
        &map,
        CHUNK,
        0,
        projection_limits(),
        &mut projection_credits(),
    )
    .map_err(show)?;
    let packed = build_section_palette(&projected, limits(), &mut credits()).map_err(show)?;
    assert_eq!(
        (
            packed.bits(),
            packed.entries_per_word(),
            packed.words().len()
        ),
        (3, 21, 196)
    );
    // First lanes1,2,3,4 contribute8+128+1536+16384=18056; lane20 adds1<<60.
    assert_eq!(packed.words()[0], 18056 | (1_u64 << 60));
    // Cell21 starts a fresh word at bit0; cell22 index4 begins at bit3.
    assert_eq!(packed.words()[1], 34);
    assert!(packed.words().iter().all(|&word| word >> 63 == 0));
    assert_eq!(packed.words()[195], 0); // Only final cell4095 occupies lane0.
    for index in [20, 21, 22, 4095] {
        assert_eq!(packed.cell(index), Some(projected.cells()[index]));
    }
    Ok(())
}

#[test]
fn destination_aliases_collapse_to_one_distinct_opaque_palette_id() -> Result<(), String> {
    let root = Root::new()?;
    let mut session = root.session()?;
    session.apply_step(&[command(4095, 1)]).map_err(show)?;
    let map = mapping(&[
        StateMapping {
            state: BlockState(0),
            external_id: 77,
        },
        StateMapping {
            state: BlockState(1),
            external_id: 77,
        },
    ])?;
    let projected = project_resident_section(
        &session,
        &map,
        CHUNK,
        0,
        projection_limits(),
        &mut projection_credits(),
    )
    .map_err(show)?;
    let packed = build_section_palette(&projected, limits(), &mut credits()).map_err(show)?;
    assert_eq!(packed.palette().len(), 1);
    assert_eq!(packed.bits(), 1);
    assert!(packed.words().iter().all(|&word| word == 0));
    assert_eq!(packed.cell(4095).map(ProjectedStateId::value), Some(77));
    assert_eq!(session.total_entries(), 1);
    Ok(())
}

#[test]
fn minimal_widths_one_through_twelve_and_full_palette_pack_all_cells() -> Result<(), String> {
    for bits in 1..=12 {
        let distinct = if bits == 1 {
            2
        } else {
            (1_usize << (bits - 1)) + 1
        };
        let root = Root::new()?;
        let mut session = root.session()?;
        let commands = (1..distinct)
            .map(|index| command(index, index as u32))
            .collect::<Vec<_>>();
        session.apply_step(&commands).map_err(show)?;
        let entries = (0..distinct)
            .map(|index| StateMapping {
                state: BlockState(index as u32),
                external_id: (4096 - index) as i32,
            })
            .collect::<Vec<_>>();
        let map = mapping(&entries)?;
        let projected = project_resident_section(
            &session,
            &map,
            CHUNK,
            0,
            projection_limits(),
            &mut projection_credits(),
        )
        .map_err(show)?;
        let packed = build_section_palette(&projected, limits(), &mut credits()).map_err(show)?;
        assert_eq!(packed.palette().len(), distinct);
        assert_eq!(packed.bits(), bits as u8);
        for index in 0..4096 {
            assert_eq!(packed.cell(index), Some(projected.cells()[index]));
        }
    }
    let root = Root::new()?;
    let mut session = root.session()?;
    let commands = (1..4096)
        .map(|index| command(index, index as u32))
        .collect::<Vec<_>>();
    session.apply_step(&commands).map_err(show)?;
    let entries = (0..4096)
        .map(|index| StateMapping {
            state: BlockState(index),
            external_id: index as i32,
        })
        .collect::<Vec<_>>();
    let map = mapping(&entries)?;
    let projected = project_resident_section(
        &session,
        &map,
        CHUNK,
        0,
        projection_limits(),
        &mut projection_credits(),
    )
    .map_err(show)?;
    let packed = build_section_palette(&projected, limits(), &mut credits()).map_err(show)?;
    assert_eq!(
        (
            packed.bits(),
            packed.entries_per_word(),
            packed.palette().len(),
            packed.words().len()
        ),
        (12, 5, 4096, 820)
    );
    // Last word contains only index4095 at bit0; its other four lanes and high bits stay zero.
    assert_eq!(packed.words()[819], 4095);
    assert!(packed.words().iter().all(|&word| word >> 60 == 0));
    for index in 0..4096 {
        assert_eq!(
            packed.cell(index).map(ProjectedStateId::value),
            Some(index as i32)
        );
    }
    Ok(())
}

#[test]
fn conservative_policy_and_independent_credits_refuse_before_debit() -> Result<(), String> {
    let root = Root::new()?;
    let session = root.session()?;
    let map = mapping(&[StateMapping {
        state: BlockState(0),
        external_id: 1,
    }])?;
    let projected = project_resident_section(
        &session,
        &map,
        CHUNK,
        0,
        projection_limits(),
        &mut projection_credits(),
    )
    .map_err(show)?;
    let before = session.prepare_checkpoint(CHUNK).map_err(show)?;
    for (policy, error) in [
        (
            PaletteLimits {
                maximum_cells: 4097,
                ..limits()
            },
            PaletteError::InvalidLimits,
        ),
        (
            PaletteLimits {
                maximum_palette_entries: 4097,
                ..limits()
            },
            PaletteError::InvalidLimits,
        ),
        (
            PaletteLimits {
                maximum_words: 821,
                ..limits()
            },
            PaletteError::InvalidLimits,
        ),
        (
            PaletteLimits {
                maximum_comparisons: 16_777_217,
                ..limits()
            },
            PaletteError::InvalidLimits,
        ),
        (
            PaletteLimits {
                maximum_cells: 4095,
                ..limits()
            },
            PaletteError::CellLimit,
        ),
        (
            PaletteLimits {
                maximum_palette_entries: 1,
                ..limits()
            },
            PaletteError::PaletteLimit,
        ),
        (
            PaletteLimits {
                maximum_words: 64,
                ..limits()
            },
            PaletteError::WordLimit,
        ),
        (
            PaletteLimits {
                maximum_comparisons: 4096,
                ..limits()
            },
            PaletteError::ComparisonLimit,
        ),
    ] {
        let mut work = credits();
        assert_eq!(
            build_section_palette(&projected, policy, &mut work).err(),
            Some(error)
        );
        assert_eq!(work, credits());
    }
    for mut work in [
        PaletteCredits {
            cells: 4095,
            ..credits()
        },
        PaletteCredits {
            comparisons: 16_777_215,
            ..credits()
        },
        PaletteCredits {
            words: 819,
            ..credits()
        },
    ] {
        let before = work;
        assert_eq!(
            build_section_palette(&projected, limits(), &mut work).err(),
            Some(PaletteError::WorkLimit)
        );
        assert_eq!(work, before);
    }
    assert_eq!(session.prepare_checkpoint(CHUNK).map_err(show)?, before);
    Ok(())
}

#[test]
fn repeated_builds_share_remaining_credits_without_refill_or_owner_changes() -> Result<(), String> {
    let root = Root::new()?;
    let session = root.session()?;
    let map = mapping(&[StateMapping {
        state: BlockState(0),
        external_id: 1,
    }])?;
    let projected = project_resident_section(
        &session,
        &map,
        CHUNK,
        0,
        projection_limits(),
        &mut projection_credits(),
    )
    .map_err(show)?;
    let before = session.prepare_checkpoint(CHUNK).map_err(show)?;
    let mut work = PaletteCredits {
        cells: 8192,
        comparisons: 33_554_432,
        words: 1640,
    };
    let first = build_section_palette(&projected, limits(), &mut work).map_err(show)?;
    assert_eq!(work, credits());
    let second = build_section_palette(&projected, limits(), &mut work).map_err(show)?;
    assert_eq!(first.words(), second.words());
    assert_eq!(
        work,
        PaletteCredits {
            cells: 0,
            comparisons: 0,
            words: 0
        }
    );
    assert_eq!(
        build_section_palette(&projected, limits(), &mut work).err(),
        Some(PaletteError::WorkLimit)
    );
    assert_eq!(
        work,
        PaletteCredits {
            cells: 0,
            comparisons: 0,
            words: 0
        }
    );
    assert_eq!(session.prepare_checkpoint(CHUNK).map_err(show)?, before);
    assert_eq!((session.step(), session.total_entries()), (0, 0));
    Ok(())
}
