//! Original connected generation fixture source; host I/O is never executed here.
use ironleaf_integration::{
    edit_owner::EditError,
    generation::{GenerationSessionError, generate_session_chunk},
    lifecycle::UnloadPolicy,
    movement::move_session_point,
    session::{SessionError, SessionLimits, WorldSession},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    BlockCommand, BlockOutcome,
    movement::{MotionDelta, MotionLimits},
};
use ironleaf_storage::{
    RecordLimits,
    host::{Durability, HostStore},
};
use ironleaf_world::{
    ChunkSnapshot, LocalBlockPos,
    generation::{GenerationError, GenerationLimits, GenerationSpec},
};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const LEFT: ChunkPos = ChunkPos { x: -1, z: 0 };
const RIGHT: ChunkPos = ChunkPos { x: 0, z: 0 };
const RECORD: RecordLimits = RecordLimits {
    maximum_bytes: 65_536,
    maximum_entries: 512,
};
const GENERATION: GenerationLimits = GenerationLimits {
    maximum_samples: 256,
    maximum_draws: 256,
    maximum_entries: 256,
};
struct FixtureRoot(PathBuf);
impl FixtureRoot {
    fn new() -> Result<Self, String> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(show)?
            .as_nanos();
        for attempt in 0..32 {
            let path = std::env::temp_dir().join(format!(
                "ironleaf-session-generation-m17-{}-{stamp}-{attempt}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(show(error)),
            }
        }
        Err("owned fixture root collision bound exhausted".into())
    }
    fn path(&self) -> &Path {
        &self.0
    }
    fn target(&self, position: ChunkPos) -> PathBuf {
        self.0
            .join(format!("chunk_{}_{}.ilcf", position.x, position.z))
    }
}
impl Drop for FixtureRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn policy() -> SessionLimits {
    SessionLimits {
        maximum_resident_chunks: 2,
        maximum_entries_per_chunk: 256,
        maximum_total_entries: 512,
        maximum_commands_per_step: 8,
    }
}
fn open(root: &FixtureRoot, limits: SessionLimits) -> Result<WorldSession, String> {
    WorldSession::new(HostStore::open(root.path(), RECORD).map_err(show)?, limits).map_err(show)
}
fn spec(position: ChunkPos) -> GenerationSpec {
    GenerationSpec {
        position,
        seed: 0,
        minimum_y: 0,
        maximum_y: 1,
        default_state: BlockState(0),
        fill_state: BlockState(1),
    }
}
fn single(position: ChunkPos) -> ChunkSnapshot {
    ChunkSnapshot {
        position,
        default_state: BlockState(0),
        entries: vec![(LocalBlockPos { x: 0, y: 0, z: 0 }, BlockState(7))],
    }
}

#[test]
fn generated_negative_boundary_connects_motion_edit_checkpoint_and_reload() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut session = open(&root, policy())?;
    let left = generate_session_chunk(&mut session, spec(LEFT), GENERATION).map_err(show)?;
    let right = generate_session_chunk(&mut session, spec(RIGHT), GENERATION).map_err(show)?;
    assert_eq!(
        (left.samples, left.draws, right.samples, right.draws),
        (256, 256, 256, 256)
    );
    assert_eq!(session.total_entries(), left.entries + right.entries);
    assert_eq!(session.step(), 0);
    for position in [LEFT, RIGHT] {
        let editor = session
            .resident(position)
            .ok_or("missing generated editor")?;
        assert!(editor.is_dirty());
        assert_eq!(editor.revision(), 0);
        assert_eq!(editor.persisted_generation(), None);
    }
    let left_token = session.prepare_checkpoint(LEFT).map_err(show)?;
    let mut actor = BlockPos { x: -1, y: 2, z: 0 };
    let motion = move_session_point(
        &session,
        &mut actor,
        MotionDelta { x: 1, y: 0, z: 0 },
        MotionLimits {
            maximum_distance_cells: 1,
            maximum_queries: 2,
        },
        |state| state == BlockState(1),
    )
    .map_err(show)?;
    assert_eq!(actor, BlockPos { x: 0, y: 2, z: 0 });
    assert_eq!(motion.blocked_axes, [false; 3]);
    let ground = BlockPos { x: 0, y: 0, z: 0 };
    assert_eq!(session.block(ground), Ok(BlockState(1)));
    let results = session
        .apply_step(&[
            BlockCommand {
                position: ground,
                expected: BlockState(0),
                replacement: BlockState(2),
            },
            BlockCommand {
                position: ground,
                expected: BlockState(1),
                replacement: BlockState(0),
            },
        ])
        .map_err(show)?;
    assert!(
        matches!(&results[0].result, Ok(event) if matches!(event.outcome, BlockOutcome::Conflict { .. }))
    );
    assert!(
        matches!(&results[1].result, Ok(event) if event.tick == 2 && event.outcome == BlockOutcome::Applied { previous: BlockState(1), current: BlockState(0) })
    );
    assert_eq!(session.step(), 1);
    assert_eq!(session.total_entries(), left.entries + right.entries - 1);
    assert_eq!(session.prepare_checkpoint(LEFT).map_err(show)?, left_token);
    let token = session.prepare_checkpoint(RIGHT).map_err(show)?;
    assert_eq!(token.revision(), 1);
    let report = session.checkpoint(RIGHT, &token).map_err(show)?;
    assert_eq!(report.generation, 1);
    if report.durability == Durability::DirectoryUnconfirmed {
        assert!(matches!(
            session.unload(RIGHT, UnloadPolicy::RequireClean),
            Err(SessionError::DirtyResident)
        ));
        session
            .unload(RIGHT, UnloadPolicy::DiscardDirty)
            .map_err(show)?;
    } else {
        session
            .unload(RIGHT, UnloadPolicy::RequireClean)
            .map_err(show)?;
    }
    session.load(RIGHT).map_err(show)?;
    let editor = session.resident(RIGHT).ok_or("missing reloaded editor")?;
    assert!(!editor.is_dirty());
    assert_eq!(editor.revision(), 0);
    assert_eq!(editor.persisted_generation(), Some(1));
    assert_eq!(session.block(ground), Ok(BlockState(0)));
    assert_eq!(
        session.prepare_checkpoint(RIGHT).map_err(show)?.snapshot(),
        token.snapshot()
    );
    Ok(())
}

#[test]
fn occupied_and_resident_capacity_reject_before_generation_or_corrupt_disk_probe()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut session = open(
        &root,
        SessionLimits {
            maximum_resident_chunks: 1,
            ..policy()
        },
    )?;
    session.create_snapshot(single(LEFT)).map_err(show)?;
    let before = session.prepare_checkpoint(LEFT).map_err(show)?;
    fs::write(root.target(RIGHT), b"authored malformed record").map_err(show)?;
    assert!(matches!(
        session.creation_entry_capacity(LEFT),
        Err(SessionError::AlreadyResident)
    ));
    assert!(matches!(
        generate_session_chunk(&mut session, spec(LEFT), GENERATION),
        Err(GenerationSessionError::Session(
            SessionError::AlreadyResident
        ))
    ));
    assert!(matches!(
        session.creation_entry_capacity(RIGHT),
        Err(SessionError::ResidentCapacity)
    ));
    assert!(matches!(
        generate_session_chunk(&mut session, spec(RIGHT), GENERATION),
        Err(GenerationSessionError::Session(
            SessionError::ResidentCapacity
        ))
    ));
    assert!(matches!(
        session.create_snapshot(single(RIGHT)),
        Err(SessionError::ResidentCapacity)
    ));
    assert_eq!(session.step(), 0);
    assert_eq!(session.total_entries(), 1);
    assert_eq!(session.prepare_checkpoint(LEFT).map_err(show)?, before);
    assert_eq!(
        fs::read(root.target(RIGHT)).map_err(show)?,
        b"authored malformed record"
    );
    Ok(())
}

#[test]
fn invalid_snapshot_shape_and_entry_caps_preserve_ram_before_host_read() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut session = open(
        &root,
        SessionLimits {
            maximum_entries_per_chunk: 1,
            ..policy()
        },
    )?;
    fs::write(root.target(RIGHT), b"authored malformed record").map_err(show)?;
    for entries in [
        vec![(LocalBlockPos { x: 16, y: 0, z: 0 }, BlockState(7))],
        vec![(LocalBlockPos { x: 0, y: 0, z: 0 }, BlockState(0))],
        vec![(LocalBlockPos { x: 0, y: 0, z: 0 }, BlockState(7)); 2],
    ] {
        assert!(matches!(
            session.create_snapshot(ChunkSnapshot {
                position: RIGHT,
                default_state: BlockState(0),
                entries
            }),
            Err(SessionError::Edit(EditError::Restore(_)))
        ));
        assert_eq!(session.resident_count(), 0);
        assert_eq!(session.total_entries(), 0);
        assert_eq!(session.step(), 0);
    }
    assert!(matches!(
        session.create_snapshot(single(RIGHT)),
        Err(SessionError::Host(_))
    ));
    assert_eq!(session.resident_count(), 0);
    assert_eq!(
        fs::read(root.target(RIGHT)).map_err(show)?,
        b"authored malformed record"
    );
    Ok(())
}

#[test]
fn aggregate_capacity_clips_generation_and_zero_entry_generation_is_allowed() -> Result<(), String>
{
    let root = FixtureRoot::new()?;
    let mut session = open(
        &root,
        SessionLimits {
            maximum_total_entries: 1,
            ..policy()
        },
    )?;
    session.create_snapshot(single(LEFT)).map_err(show)?;
    let before = session.prepare_checkpoint(LEFT).map_err(show)?;
    assert_eq!(session.creation_entry_capacity(RIGHT).map_err(show)?, 0);
    assert!(matches!(
        generate_session_chunk(&mut session, spec(RIGHT), GENERATION),
        Err(GenerationSessionError::Generation(
            GenerationError::EntryLimit
        ))
    ));
    assert!(matches!(
        session.create_snapshot(single(RIGHT)),
        Err(SessionError::AggregateCapacity)
    ));
    assert_eq!(session.resident_count(), 1);
    assert_eq!(session.total_entries(), 1);
    assert_eq!(session.step(), 0);
    assert_eq!(session.prepare_checkpoint(LEFT).map_err(show)?, before);
    let empty = GenerationSpec {
        fill_state: BlockState(0),
        ..spec(RIGHT)
    };
    let report = generate_session_chunk(&mut session, empty, GENERATION).map_err(show)?;
    assert_eq!(
        (report.samples, report.draws, report.entries),
        (256, 256, 0)
    );
    assert_eq!(session.total_entries(), 1);
    assert_eq!(session.resident_count(), 2);
    assert!(
        session
            .resident(RIGHT)
            .ok_or("missing empty generated editor")?
            .is_dirty()
    );
    assert!(!root.target(RIGHT).exists());
    Ok(())
}

#[test]
fn existing_stored_chunk_is_never_overwritten_by_snapshot_or_generation() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut session = open(&root, policy())?;
    session.create_snapshot(single(RIGHT)).map_err(show)?;
    let token = session.prepare_checkpoint(RIGHT).map_err(show)?;
    session.checkpoint(RIGHT, &token).map_err(show)?;
    session
        .unload(RIGHT, UnloadPolicy::DiscardDirty)
        .map_err(show)?;
    let stored = fs::read(root.target(RIGHT)).map_err(show)?;
    assert!(matches!(
        session.create_snapshot(single(RIGHT)),
        Err(SessionError::ExistingChunk)
    ));
    assert!(matches!(
        generate_session_chunk(&mut session, spec(RIGHT), GENERATION),
        Err(GenerationSessionError::Session(SessionError::ExistingChunk))
    ));
    assert_eq!(session.resident_count(), 0);
    assert_eq!(session.total_entries(), 0);
    assert_eq!(session.step(), 0);
    assert_eq!(fs::read(root.target(RIGHT)).map_err(show)?, stored);
    session.load(RIGHT).map_err(show)?;
    assert_eq!(
        session.prepare_checkpoint(RIGHT).map_err(show)?.snapshot(),
        token.snapshot()
    );
    assert_eq!(
        session
            .resident(RIGHT)
            .ok_or("missing original loaded snapshot")?
            .persisted_generation(),
        Some(1)
    );
    Ok(())
}

#[test]
fn dirty_generated_finish_returns_complete_owner_and_explicit_discard_releases_counts()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut session = open(&root, policy())?;
    generate_session_chunk(&mut session, spec(LEFT), GENERATION).map_err(show)?;
    generate_session_chunk(&mut session, spec(RIGHT), GENERATION).map_err(show)?;
    let left = session.prepare_checkpoint(LEFT).map_err(show)?;
    let right = session.prepare_checkpoint(RIGHT).map_err(show)?;
    let count = session.total_entries();
    assert!(matches!(
        session.unload(LEFT, UnloadPolicy::RequireClean),
        Err(SessionError::DirtyResident)
    ));
    let mut session = match session.finish() {
        Err(blocked) => blocked.session,
        Ok(_) => return Err("dirty generated finish lost owner".into()),
    };
    assert_eq!(session.resident_count(), 2);
    assert_eq!(session.total_entries(), count);
    assert_eq!(session.step(), 0);
    assert_eq!(session.prepare_checkpoint(LEFT).map_err(show)?, left);
    assert_eq!(session.prepare_checkpoint(RIGHT).map_err(show)?, right);
    assert!(matches!(
        HostStore::open(root.path(), RECORD),
        Err(ironleaf_storage::host::HostError::AlreadyLocked)
    ));
    for position in [LEFT, RIGHT] {
        assert!(
            session
                .unload(position, UnloadPolicy::DiscardDirty)
                .map_err(show)?
                .discarded_dirty
        );
        assert!(!root.target(position).exists());
    }
    assert_eq!(session.total_entries(), 0);
    assert_eq!(session.resident_count(), 0);
    let _store = session
        .finish()
        .map_err(|_| "empty generated finish blocked".to_string())?;
    Ok(())
}
