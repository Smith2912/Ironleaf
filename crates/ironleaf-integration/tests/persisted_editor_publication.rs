//! Original owned-filesystem persistence to logical projection/palette; no game wire.
use ironleaf_integration::{
    actors::{ActorLimits, Actors},
    edit_owner::ChunkEditor,
    editor_section_projection::project_editor_section,
    playable_owner::{PlayableAdmission, PlayableOwner},
    section_palette::{PaletteCredits, PaletteLimits, build_editor_section_palette},
    section_projection::{
        MapLimits, ProjectionCredits, ProjectionLimits, StateMapping, StateRegistryMap,
    },
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::BlockCommand;
use ironleaf_storage::{
    RecordLimits,
    actors::ActorRecordLimits,
    host::{Durability, HostStore},
    playable::PlayableLimits,
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos, snapshot::SnapshotLimits};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
const WORLD: [u8; 16] = [13; 16];
const ACTORS: ActorLimits = ActorLimits {
    maximum_actors: 1,
    maximum_inventory_slots: 0,
    maximum_stack_count: 1,
};
const RECORD: PlayableLimits = PlayableLimits {
    maximum_bytes: 256,
    maximum_identities: 0,
    world: SnapshotLimits {
        maximum_bytes: 64,
        maximum_entries: 4,
    },
    actors: ActorRecordLimits {
        maximum_bytes: 16,
        maximum_actors: 1,
        maximum_slots_per_actor: 0,
        maximum_total_slots: 0,
    },
};
static NEXT: AtomicU64 = AtomicU64::new(0);
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
struct Root(PathBuf);
impl Root {
    fn new() -> Result<Self, String> {
        let base = std::fs::canonicalize(std::env::temp_dir()).map_err(show)?;
        let path = base.join(format!(
            "ironleaf-editor-publish-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).map_err(show)?;
        Ok(Self(path))
    }
    fn store(&self) -> Result<HostStore, String> {
        HostStore::open(
            &self.0,
            RecordLimits {
                maximum_bytes: 256,
                maximum_entries: 4,
            },
        )
        .map_err(show)
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn map() -> Result<StateRegistryMap, String> {
    StateRegistryMap::new(
        &[
            StateMapping {
                state: BlockState(0),
                external_id: 7,
            },
            StateMapping {
                state: BlockState(1),
                external_id: 17,
            },
        ],
        MapLimits { maximum_entries: 2 },
    )
    .map_err(show)
}
fn projection() -> (ProjectionLimits, ProjectionCredits) {
    (
        ProjectionLimits {
            maximum_cells: 4096,
            maximum_comparisons: 8192,
        },
        ProjectionCredits {
            cells: 4096,
            comparisons: 8192,
        },
    )
}
fn palette() -> (PaletteLimits, PaletteCredits) {
    (
        PaletteLimits {
            maximum_cells: 4096,
            maximum_palette_entries: 4096,
            maximum_words: 820,
            maximum_comparisons: 16777216,
        },
        PaletteCredits {
            cells: 4096,
            words: 820,
            comparisons: 16777216,
        },
    )
}

#[test]
fn actual_combined_save_reload_projects_known_cells_and_retains_original_palette_custody()
-> Result<(), String> {
    let root = Root::new()?;
    let editor = ChunkEditor::new(
        ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: BlockState(0),
            entries: vec![
                (LocalBlockPos { x: 1, y: 2, z: 3 }, BlockState(1)),
                (
                    LocalBlockPos {
                        x: 15,
                        y: 15,
                        z: 15,
                    },
                    BlockState(1),
                ),
            ],
        },
        4,
    )
    .map_err(show)?;
    let incoming = PlayableAdmission {
        store: root.store()?,
        editor,
        actors: Actors::new(ACTORS).map_err(show)?,
        associations: vec![],
    };
    let mut owner = PlayableOwner::create(incoming, WORLD, RECORD).map_err(show)?;
    let receipt = owner.checkpoint().map_err(show)?;
    assert_eq!(receipt.generation(), 1);
    if receipt.durability() != Durability::FileAndDirectorySynced {
        assert!(!owner.is_confirmed());
        return Ok(());
    }
    drop(owner);
    let mut owner = PlayableOwner::load(root.store()?, WORLD, 1, RECORD, ACTORS).map_err(show)?;
    let map = map()?;
    {
        let (limits, mut credits) = projection();
        let projected =
            project_editor_section(owner.editor(), &map, 0, limits, &mut credits).map_err(show)?;
        assert_eq!(projected.persisted_generation(), Some(1));
        assert_eq!(projected.chunk_revision(), 0);
        assert_eq!((credits.cells, credits.comparisons), (0, 0));
        assert_eq!(projected.cells()[561].value(), 17);
        assert_eq!(projected.cells()[4095].value(), 17);
        let (limits, mut credits) = palette();
        let packed =
            build_editor_section_palette(&projected, limits, &mut credits).map_err(show)?;
        assert_eq!(
            packed
                .palette()
                .iter()
                .map(|id| id.value())
                .collect::<Vec<_>>(),
            [7, 17]
        );
        assert_eq!(packed.bits(), 1);
        assert_eq!(packed.words().len(), 64);
        for (index, &word) in packed.words().iter().enumerate() {
            assert_eq!(
                word,
                match index {
                    8 => 1u64 << 49,
                    63 => 1u64 << 63,
                    _ => 0,
                }
            );
        }
        assert_eq!(packed.cell(561).ok_or("cell")?.value(), 17);
        assert_eq!(packed.cell(560).ok_or("cell")?.value(), 7);
        assert!(packed.cell(4096).is_none());
    }
    // The borrow-backed products have been dropped before changing live state.
    owner
        .edit(BlockCommand {
            position: BlockPos { x: 1, y: 2, z: 3 },
            expected: BlockState(1),
            replacement: BlockState(0),
        })
        .map_err(show)?;
    assert!(!owner.is_confirmed());
    let (limits, mut credits) = projection();
    let changed =
        project_editor_section(owner.editor(), &map, 0, limits, &mut credits).map_err(show)?;
    assert_eq!(changed.chunk_revision(), 1);
    assert_eq!(changed.persisted_generation(), Some(1));
    assert_eq!(changed.cells()[561].value(), 7);
    assert_eq!(changed.cells()[4095].value(), 17);
    println!("M56 confirmed save/reload projection and palette path completed");
    Ok(())
}

#[test]
fn unmapped_persisted_editor_refuses_staging_without_debit_or_metadata_change() -> Result<(), String>
{
    let root = Root::new()?;
    let editor = ChunkEditor::new(
        ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: BlockState(0),
            entries: vec![(
                LocalBlockPos {
                    x: 15,
                    y: 15,
                    z: 15,
                },
                BlockState(2),
            )],
        },
        4,
    )
    .map_err(show)?;
    let mut owner = PlayableOwner::create(
        PlayableAdmission {
            store: root.store()?,
            editor,
            actors: Actors::new(ACTORS).map_err(show)?,
            associations: vec![],
        },
        WORLD,
        RECORD,
    )
    .map_err(show)?;
    let receipt = owner.checkpoint().map_err(show)?;
    if receipt.durability() != Durability::FileAndDirectorySynced {
        return Ok(());
    }
    drop(owner);
    let owner = PlayableOwner::load(root.store()?, WORLD, 1, RECORD, ACTORS).map_err(show)?;
    let map = map()?;
    let (limits, mut credits) = projection();
    assert!(matches!(
        project_editor_section(owner.editor(), &map, 0, limits, &mut credits),
        Err(
            ironleaf_integration::section_projection::ProjectionError::UnmappedState(BlockState(2))
        )
    ));
    assert_eq!((credits.cells, credits.comparisons), (4096, 8192));
    assert_eq!(owner.generation(), Some(1));
    assert!(owner.is_confirmed());
    assert_eq!(owner.editor().revision(), 0);
    println!("M56 confirmed reload late-mapping rejection path completed");
    Ok(())
}
