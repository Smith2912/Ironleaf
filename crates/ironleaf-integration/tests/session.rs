//! Independent session fixture source; compile only, never execute host I/O here.
use ironleaf_integration::{
    lifecycle::UnloadPolicy,
    session::{SessionError, SessionLimits, WorldSession},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos, WorldError};
use ironleaf_sim::{BlockCommand, BlockOutcome, WorldOperation};
use ironleaf_storage::{
    RecordLimits,
    host::{Durability, HostStore},
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const LEFT: ChunkPos = ChunkPos { x: -1, z: 0 };
const RIGHT: ChunkPos = ChunkPos { x: 0, z: 0 };
const LEFT_BLOCK: BlockPos = BlockPos {
    x: -1,
    y: -64,
    z: 0,
};
const RIGHT_BLOCK: BlockPos = BlockPos { x: 0, y: -64, z: 0 };
const RECORD_LIMITS: RecordLimits = RecordLimits {
    maximum_bytes: 4096,
    maximum_entries: 8,
};

struct FixtureRoot(PathBuf);
impl FixtureRoot {
    fn new() -> Result<Self, String> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_nanos();
        for attempt in 0..32 {
            let root = std::env::temp_dir().join(format!(
                "ironleaf-session-m9-{}-{stamp}-{attempt}",
                std::process::id()
            ));
            match fs::create_dir(&root) {
                Ok(()) => return Ok(Self(root)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error.to_string()),
            }
        }
        Err("fixture root collision bound exhausted".into())
    }
    fn path(&self) -> &Path {
        &self.0
    }
    fn target(&self, chunk: ChunkPos) -> PathBuf {
        self.0.join(format!("chunk_{}_{}.ilcf", chunk.x, chunk.z))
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
fn limits() -> SessionLimits {
    SessionLimits {
        maximum_resident_chunks: 2,
        maximum_entries_per_chunk: 2,
        maximum_total_entries: 4,
        maximum_commands_per_step: 8,
    }
}
fn open(root: &FixtureRoot, policy: SessionLimits) -> Result<WorldSession, String> {
    WorldSession::new(
        HostStore::open(root.path(), RECORD_LIMITS).map_err(show)?,
        policy,
    )
    .map_err(show)
}
fn edit(position: BlockPos, expected: u32, replacement: u32) -> BlockCommand {
    BlockCommand {
        position,
        expected: BlockState(expected),
        replacement: BlockState(replacement),
    }
}

#[test]
fn signed_chunk_boundary_aggregate_growth_conflicts_noops_and_deletion_are_ordered()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut policy = limits();
    policy.maximum_total_entries = 1;
    let mut session = open(&root, policy)?;
    session.create_empty(LEFT, BlockState(0)).map_err(show)?;
    session.create_empty(RIGHT, BlockState(0)).map_err(show)?;
    let commands = [
        edit(LEFT_BLOCK, 0, 1),
        edit(RIGHT_BLOCK, 0, 2),
        edit(LEFT_BLOCK, 1, 0),
        edit(RIGHT_BLOCK, 0, 2),
    ];
    let results = session.apply_step(&commands).map_err(show)?;
    assert_eq!(results.len(), 4);
    assert!(
        results
            .iter()
            .enumerate()
            .all(|(index, result)| result.step == 1 && result.command_index == index)
    );
    assert!(
        matches!(&results[0].result, Ok(event) if event.tick == 1 && event.outcome == BlockOutcome::Applied { previous: BlockState(0), current: BlockState(1) })
    );
    assert!(matches!(
        &results[1].result,
        Err(SessionError::AggregateCapacity)
    ));
    assert!(
        matches!(&results[2].result, Ok(event) if event.tick == 2 && event.outcome == BlockOutcome::Applied { previous: BlockState(1), current: BlockState(0) })
    );
    assert!(
        matches!(&results[3].result, Ok(event) if event.tick == 1 && event.outcome == BlockOutcome::Applied { previous: BlockState(0), current: BlockState(2) })
    );
    assert_eq!(session.total_entries(), 1);
    assert_eq!(session.block(LEFT_BLOCK), Ok(BlockState(0)));
    assert_eq!(session.block(RIGHT_BLOCK), Ok(BlockState(2)));
    let other = BlockPos {
        x: 32,
        ..RIGHT_BLOCK
    };
    let results = session
        .apply_step(&[
            edit(RIGHT_BLOCK, 0, 9),
            edit(RIGHT_BLOCK, 2, 2),
            edit(other, 0, 1),
        ])
        .map_err(show)?;
    assert!(
        matches!(&results[0].result, Ok(event) if event.outcome == BlockOutcome::Conflict { expected: BlockState(0), actual: BlockState(2) })
    );
    assert!(
        matches!(&results[1].result, Ok(event) if event.outcome == BlockOutcome::Applied { previous: BlockState(2), current: BlockState(2) })
    );
    assert!(matches!(&results[2].result, Err(SessionError::NotLoaded)));
    assert_eq!(session.block(other), Err(WorldError::Unavailable));
    assert_eq!(session.step(), 2);
    assert_eq!(session.total_entries(), 1);
    assert_eq!(session.resident(LEFT).ok_or("missing left")?.revision(), 2);
    assert_eq!(
        session.resident(RIGHT).ok_or("missing right")?.revision(),
        1
    );
    session
        .unload(LEFT, UnloadPolicy::DiscardDirty)
        .map_err(show)?;
    session
        .unload(RIGHT, UnloadPolicy::DiscardDirty)
        .map_err(show)?;
    Ok(())
}

#[test]
fn per_chunk_capacity_failure_remains_event_without_aggregate_duplication() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut policy = limits();
    policy.maximum_entries_per_chunk = 1;
    policy.maximum_total_entries = 2;
    let mut session = open(&root, policy)?;
    session.create_empty(LEFT, BlockState(0)).map_err(show)?;
    session.create_empty(RIGHT, BlockState(0)).map_err(show)?;
    let second_left = BlockPos {
        x: -2,
        ..LEFT_BLOCK
    };
    let results = session
        .apply_step(&[
            edit(LEFT_BLOCK, 0, 1),
            edit(second_left, 0, 2),
            edit(RIGHT_BLOCK, 0, 3),
        ])
        .map_err(show)?;
    assert!(
        matches!(&results[1].result, Ok(event) if event.outcome == BlockOutcome::WorldFailure { operation: WorldOperation::Write, error: WorldError::Capacity })
    );
    assert!(
        matches!(&results[2].result, Ok(event) if matches!(event.outcome, BlockOutcome::Applied { current: BlockState(3), .. }))
    );
    assert_eq!(session.total_entries(), 2);
    assert_eq!(session.block(second_left), Ok(BlockState(0)));
    assert_eq!(session.resident(LEFT).ok_or("missing left")?.revision(), 1);
    session
        .unload(LEFT, UnloadPolicy::DiscardDirty)
        .map_err(show)?;
    assert_eq!(session.total_entries(), 1);
    session
        .unload(RIGHT, UnloadPolicy::DiscardDirty)
        .map_err(show)?;
    assert_eq!(session.total_entries(), 0);
    Ok(())
}

#[test]
fn command_cap_rejects_whole_step_and_empty_step_is_explicit() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut policy = limits();
    policy.maximum_commands_per_step = 1;
    let mut session = open(&root, policy)?;
    session.create_empty(LEFT, BlockState(0)).map_err(show)?;
    let before = session.prepare_checkpoint(LEFT).map_err(show)?;
    assert!(matches!(
        session.apply_step(&[edit(LEFT_BLOCK, 0, 1), edit(LEFT_BLOCK, 1, 2)]),
        Err(SessionError::TooManyCommands)
    ));
    assert_eq!(session.step(), 0);
    assert_eq!(session.total_entries(), 0);
    assert_eq!(session.prepare_checkpoint(LEFT).map_err(show)?, before);
    assert!(!root.target(LEFT).exists());
    assert!(session.apply_step(&[]).map_err(show)?.is_empty());
    assert_eq!(session.step(), 1);
    let results = session
        .apply_step(&[edit(LEFT_BLOCK, 0, 1)])
        .map_err(show)?;
    assert!(matches!(&results[0].result, Ok(event) if event.tick == 1));
    session
        .unload(LEFT, UnloadPolicy::DiscardDirty)
        .map_err(show)?;
    Ok(())
}

#[test]
fn resident_capacity_precedes_corrupt_load_and_failed_load_does_not_install() -> Result<(), String>
{
    let root = FixtureRoot::new()?;
    let mut store = HostStore::open(root.path(), RECORD_LIMITS).map_err(show)?;
    let stored = ChunkSnapshot {
        position: RIGHT,
        default_state: BlockState(0),
        entries: vec![(LocalBlockPos { x: 0, y: 0, z: 0 }, BlockState(1))],
    };
    store.commit(&stored, None).map_err(show)?;
    let original = fs::read(root.target(RIGHT)).map_err(show)?;
    let mut policy = limits();
    policy.maximum_resident_chunks = 1;
    policy.maximum_total_entries = 0;
    let mut session = WorldSession::new(store, policy).map_err(show)?;
    assert!(matches!(
        session.load(RIGHT),
        Err(SessionError::AggregateCapacity)
    ));
    assert_eq!(session.resident_count(), 0);
    assert_eq!(session.total_entries(), 0);
    assert_eq!(fs::read(root.target(RIGHT)).map_err(show)?, original);
    session.create_empty(LEFT, BlockState(0)).map_err(show)?;
    let before = session.prepare_checkpoint(LEFT).map_err(show)?;
    let corrupt = ChunkPos { x: 2, z: 0 };
    let bytes = b"independently authored invalid record";
    fs::write(root.target(corrupt), bytes).map_err(show)?;
    assert!(matches!(
        session.load(corrupt),
        Err(SessionError::ResidentCapacity)
    ));
    assert!(matches!(
        session.create_empty(corrupt, BlockState(0)),
        Err(SessionError::ResidentCapacity)
    ));
    assert!(matches!(
        session.load(LEFT),
        Err(SessionError::AlreadyResident)
    ));
    assert_eq!(session.prepare_checkpoint(LEFT).map_err(show)?, before);
    assert_eq!(fs::read(root.target(corrupt)).map_err(show)?, bytes);
    session
        .unload(LEFT, UnloadPolicy::DiscardDirty)
        .map_err(show)?;
    assert!(matches!(session.load(corrupt), Err(SessionError::Host(_))));
    assert_eq!(session.resident_count(), 0);
    Ok(())
}

#[test]
fn dirty_unload_and_finish_return_all_residents_and_lock_without_publishing() -> Result<(), String>
{
    let root = FixtureRoot::new()?;
    let mut session = open(&root, limits())?;
    session.create_empty(LEFT, BlockState(0)).map_err(show)?;
    session.create_empty(RIGHT, BlockState(0)).map_err(show)?;
    session
        .apply_step(&[edit(LEFT_BLOCK, 0, 1), edit(RIGHT_BLOCK, 0, 2)])
        .map_err(show)?;
    let left = session.prepare_checkpoint(LEFT).map_err(show)?;
    let right = session.prepare_checkpoint(RIGHT).map_err(show)?;
    assert!(matches!(
        session.unload(LEFT, UnloadPolicy::RequireClean),
        Err(SessionError::DirtyResident)
    ));
    let mut session = match session.finish() {
        Err(blocked) => blocked.session,
        Ok(_) => return Err("dirty multi-resident finish unexpectedly succeeded".into()),
    };
    assert_eq!(session.resident_count(), 2);
    assert_eq!(session.total_entries(), 2);
    assert_eq!(session.step(), 1);
    assert_eq!(session.prepare_checkpoint(LEFT).map_err(show)?, left);
    assert_eq!(session.prepare_checkpoint(RIGHT).map_err(show)?, right);
    assert!(matches!(
        HostStore::open(root.path(), RECORD_LIMITS),
        Err(ironleaf_storage::host::HostError::AlreadyLocked)
    ));
    assert!(
        session
            .unload(LEFT, UnloadPolicy::DiscardDirty)
            .map_err(show)?
            .discarded_dirty
    );
    assert_eq!(session.total_entries(), 1);
    assert!(
        session
            .unload(RIGHT, UnloadPolicy::DiscardDirty)
            .map_err(show)?
            .discarded_dirty
    );
    assert_eq!(session.total_entries(), 0);
    assert!(!root.target(LEFT).exists());
    assert!(!root.target(RIGHT).exists());
    match session.finish() {
        Ok(store) => assert!(store.read(LEFT).map_err(show)?.is_none()),
        Err(blocked) => {
            let _recovered = blocked.session;
            return Err("absent finish unexpectedly blocked".into());
        }
    }
    Ok(())
}

#[test]
fn sorted_independent_checkpoints_preserve_prior_success_when_later_commit_fails()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut session = open(&root, limits())?;
    // Reverse insertion must not determine checkpoint publication order.
    session.create_empty(RIGHT, BlockState(0)).map_err(show)?;
    session.create_empty(LEFT, BlockState(0)).map_err(show)?;
    session
        .apply_step(&[edit(LEFT_BLOCK, 0, 1), edit(RIGHT_BLOCK, 0, 2)])
        .map_err(show)?;
    // A caller-owned occupied temp causes the right publication to fail safely.
    let temporary = root.path().join("chunk_0_0.ilcf.tmp");
    fs::write(&temporary, b"owned fixture temp blocker").map_err(show)?;
    let results = session.checkpoint_all().map_err(show)?;
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].position, LEFT);
    assert_eq!(results[1].position, RIGHT);
    let report = match &results[0].result {
        Ok(report) => *report,
        other => return Err(format!("left checkpoint failed: {other:?}")),
    };
    assert_eq!(report.generation, 1);
    assert!(results[1].result.is_err());
    assert_eq!(
        session
            .resident(LEFT)
            .ok_or("missing left")?
            .persisted_generation(),
        Some(1)
    );
    assert_eq!(
        session.resident(LEFT).ok_or("missing left")?.is_dirty(),
        report.durability == Durability::DirectoryUnconfirmed
    );
    assert_eq!(
        session
            .resident(RIGHT)
            .ok_or("missing right")?
            .persisted_generation(),
        None
    );
    assert!(session.resident(RIGHT).ok_or("missing right")?.is_dirty());
    let left_disk = fs::read(root.target(LEFT)).map_err(show)?;
    assert!(!root.target(RIGHT).exists());
    assert_eq!(
        fs::read(&temporary).map_err(show)?,
        b"owned fixture temp blocker"
    );
    assert_eq!(fs::read(root.target(LEFT)).map_err(show)?, left_disk);
    session
        .unload(LEFT, UnloadPolicy::DiscardDirty)
        .map_err(show)?;
    session
        .unload(RIGHT, UnloadPolicy::DiscardDirty)
        .map_err(show)?;
    session.load(LEFT).map_err(show)?;
    assert!(
        !session
            .resident(LEFT)
            .ok_or("missing reloaded left")?
            .is_dirty()
    );
    assert_eq!(
        session
            .resident(LEFT)
            .ok_or("missing reloaded left")?
            .persisted_generation(),
        Some(1)
    );
    session
        .unload(LEFT, UnloadPolicy::RequireClean)
        .map_err(show)?;
    Ok(())
}

#[test]
fn hard_resident_limit_and_zero_capacity_remain_explicit() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut policy = limits();
    policy.maximum_resident_chunks = 3;
    let store = HostStore::open(root.path(), RECORD_LIMITS).map_err(show)?;
    assert!(matches!(
        WorldSession::new(store, policy),
        Err(SessionError::InvalidLimits)
    ));
    // Failed construction drops only the consumed host lock; the owned fixture
    // root remains available for a valid zero-resident policy.
    policy.maximum_resident_chunks = 0;
    let mut session = open(&root, policy)?;
    assert!(matches!(
        session.create_empty(LEFT, BlockState(0)),
        Err(SessionError::ResidentCapacity)
    ));
    assert!(matches!(
        session.load(LEFT),
        Err(SessionError::ResidentCapacity)
    ));
    assert_eq!(session.resident_count(), 0);
    assert_eq!(session.total_entries(), 0);
    assert_eq!(session.block(LEFT_BLOCK), Err(WorldError::Unavailable));
    assert!(session.checkpoint_all().map_err(show)?.is_empty());
    assert!(!root.target(LEFT).exists());
    match session.finish() {
        Ok(_store) => {}
        Err(blocked) => {
            let _recovered = blocked.session;
            return Err("zero resident finish unexpectedly blocked".into());
        }
    }
    Ok(())
}

#[test]
fn original_frame_routes_to_session_and_incomplete_or_trailing_input_preserves_state()
-> Result<(), String> {
    use ironleaf_integration::{IntegrationError, SessionFrameError, apply_internal_session_frame};
    use ironleaf_wire::frame::{FrameLimits, encode_uncompressed};
    let root = FixtureRoot::new()?;
    let mut session = open(&root, limits())?;
    session.create_empty(LEFT, BlockState(0)).map_err(show)?;
    session.create_empty(RIGHT, BlockState(0)).map_err(show)?;
    let limits = FrameLimits {
        maximum_body_bytes: 64,
        maximum_length_prefix_bytes: 5,
    };
    let payload: Vec<u8> = [0_i32, -64, 0, 0, 7]
        .into_iter()
        .flat_map(i32::to_be_bytes)
        .collect();
    let frame = encode_uncompressed(0, &payload, limits).map_err(show)?;
    let before = session.prepare_checkpoint(RIGHT).map_err(show)?;
    assert!(
        apply_internal_session_frame(&frame[..frame.len() - 1], limits, &mut session)
            .map_err(show)?
            .is_none()
    );
    assert_eq!(session.step(), 0);
    assert_eq!(session.prepare_checkpoint(RIGHT).map_err(show)?, before);
    let mut invalid = payload.clone();
    invalid.push(0);
    let invalid = encode_uncompressed(0, &invalid, limits).map_err(show)?;
    assert!(matches!(
        apply_internal_session_frame(&invalid, limits, &mut session),
        Err(SessionFrameError::Decode(IntegrationError::TrailingPayload))
    ));
    assert_eq!(session.step(), 0);
    let (consumed, results) = apply_internal_session_frame(&frame, limits, &mut session)
        .map_err(show)?
        .ok_or("missing complete frame")?;
    assert_eq!(consumed, frame.len());
    assert!(
        matches!(&results[0].result, Ok(event) if event.outcome == BlockOutcome::Applied { previous: BlockState(0), current: BlockState(7) })
    );
    assert_eq!(session.total_entries(), 1);
    assert_eq!(session.block(RIGHT_BLOCK), Ok(BlockState(7)));
    assert_eq!(session.resident(LEFT).ok_or("left missing")?.revision(), 0);
    session
        .unload(LEFT, UnloadPolicy::DiscardDirty)
        .map_err(show)?;
    session
        .unload(RIGHT, UnloadPolicy::DiscardDirty)
        .map_err(show)?;
    Ok(())
}
