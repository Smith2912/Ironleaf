//! Independent connected point-movement fixture source; compile only, never run.
use ironleaf_integration::{
    movement::move_session_point,
    session::{SessionLimits, WorldSession},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos, WorldError};
use ironleaf_sim::{
    BlockCommand,
    movement::{MotionDelta, MotionError, MotionLimits},
};
use ironleaf_storage::{RecordLimits, host::HostStore};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const LEFT: ChunkPos = ChunkPos { x: -1, z: 0 };
const RIGHT: ChunkPos = ChunkPos { x: 0, z: 0 };
const MOTION_LIMITS: MotionLimits = MotionLimits {
    maximum_distance_cells: 32,
    maximum_queries: 33,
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
                "ironleaf-motion-m10-{}-{stamp}-{attempt}",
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
fn session(root: &FixtureRoot, right: bool) -> Result<WorldSession, String> {
    let store = HostStore::open(
        root.path(),
        RecordLimits {
            maximum_bytes: 4096,
            maximum_entries: 4,
        },
    )
    .map_err(show)?;
    let mut session = WorldSession::new(
        store,
        SessionLimits {
            maximum_resident_chunks: 2,
            maximum_entries_per_chunk: 4,
            maximum_total_entries: 8,
            maximum_commands_per_step: 4,
        },
    )
    .map_err(show)?;
    session.create_empty(LEFT, BlockState(0)).map_err(show)?;
    if right {
        session.create_empty(RIGHT, BlockState(0)).map_err(show)?;
    }
    Ok(session)
}

#[test]
fn movement_crosses_signed_resident_boundary_without_edits_or_publication() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = session(&root, true)?;
    let left = session.prepare_checkpoint(LEFT).map_err(show)?;
    let right = session.prepare_checkpoint(RIGHT).map_err(show)?;
    let mut actor = BlockPos {
        x: -2,
        y: -64,
        z: 0,
    };
    let report = move_session_point(
        &session,
        &mut actor,
        MotionDelta { x: 4, y: 0, z: 0 },
        MOTION_LIMITS,
        |state| state == BlockState(7),
    )
    .map_err(show)?;
    assert_eq!(actor, BlockPos { x: 2, y: -64, z: 0 });
    assert_eq!(report.position, actor);
    assert_eq!(report.blocked_axes, [false; 3]);
    assert_eq!(report.queries, 5);
    assert_eq!(session.step(), 0);
    assert_eq!(session.total_entries(), 0);
    assert_eq!(session.resident_count(), 2);
    assert_eq!(session.prepare_checkpoint(LEFT).map_err(show)?, left);
    assert_eq!(session.prepare_checkpoint(RIGHT).map_err(show)?, right);
    for position in [LEFT, RIGHT] {
        let editor = session.resident(position).ok_or("missing resident")?;
        assert_eq!(editor.revision(), 0);
        assert!(editor.is_dirty());
        assert_eq!(editor.persisted_generation(), None);
        assert!(!root.target(position).exists());
    }
    Ok(())
}

#[test]
fn obstacle_in_other_resident_stops_x_but_y_and_z_continue_without_world_mutation()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut session = session(&root, true)?;
    let obstacle = BlockPos { x: 0, y: 0, z: 0 };
    session
        .apply_step(&[BlockCommand {
            position: obstacle,
            expected: BlockState(0),
            replacement: BlockState(7),
        }])
        .map_err(show)?;
    let left = session.prepare_checkpoint(LEFT).map_err(show)?;
    let right = session.prepare_checkpoint(RIGHT).map_err(show)?;
    let mut actor = BlockPos { x: -1, y: 0, z: 0 };
    let report = move_session_point(
        &session,
        &mut actor,
        MotionDelta { x: 3, y: 2, z: 1 },
        MOTION_LIMITS,
        |state| state == BlockState(7),
    )
    .map_err(show)?;
    assert_eq!(actor, BlockPos { x: -1, y: 2, z: 1 });
    assert_eq!(report.position, actor);
    assert_eq!(report.blocked_axes, [true, false, false]);
    assert_eq!(report.queries, 5);
    assert_eq!(session.block(obstacle), Ok(BlockState(7)));
    assert_eq!(session.total_entries(), 1);
    assert_eq!(session.step(), 1);
    assert_eq!(session.prepare_checkpoint(LEFT).map_err(show)?, left);
    assert_eq!(session.prepare_checkpoint(RIGHT).map_err(show)?, right);
    assert_eq!(session.resident(LEFT).ok_or("missing left")?.revision(), 0);
    assert_eq!(
        session.resident(RIGHT).ok_or("missing right")?.revision(),
        1
    );
    assert!(!root.target(LEFT).exists());
    assert!(!root.target(RIGHT).exists());
    Ok(())
}

#[test]
fn unloaded_cell_after_staged_movement_rolls_back_actor_without_implicit_load() -> Result<(), String>
{
    let root = FixtureRoot::new()?;
    let session = session(&root, false)?;
    let before = session.prepare_checkpoint(LEFT).map_err(show)?;
    let start = BlockPos { x: -2, y: 0, z: 0 };
    let mut actor = start;
    let mut classifications = 0;
    let result = move_session_point(
        &session,
        &mut actor,
        MotionDelta { x: 3, y: 0, z: 0 },
        MOTION_LIMITS,
        |_| {
            classifications += 1;
            false
        },
    );
    assert_eq!(result, Err(MotionError::World(WorldError::Unavailable)));
    assert_eq!(actor, start);
    assert_eq!(classifications, 2); // Start and -1 classify; unavailable 0 does not.
    assert_eq!(session.resident_count(), 1);
    assert!(session.resident(RIGHT).is_none());
    assert_eq!(
        session.block(BlockPos { x: 0, ..start }),
        Err(WorldError::Unavailable)
    );
    assert_eq!(session.step(), 0);
    assert_eq!(session.total_entries(), 0);
    assert_eq!(session.prepare_checkpoint(LEFT).map_err(show)?, before);
    assert!(!root.target(LEFT).exists());
    assert!(!root.target(RIGHT).exists());
    Ok(())
}

#[test]
fn query_budget_starting_blockage_and_zero_motion_leave_session_state_unchanged()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = session(&root, true)?;
    let left = session.prepare_checkpoint(LEFT).map_err(show)?;
    let right = session.prepare_checkpoint(RIGHT).map_err(show)?;
    let start = BlockPos { x: -2, y: 0, z: 0 };
    let mut actor = start;
    let result = move_session_point(
        &session,
        &mut actor,
        MotionDelta { x: 3, y: 0, z: 0 },
        MotionLimits {
            maximum_distance_cells: 3,
            maximum_queries: 2,
        },
        |_| false,
    );
    assert_eq!(result, Err(MotionError::QueryLimit));
    assert_eq!(actor, start);
    let mut calls = 0;
    let result = move_session_point(
        &session,
        &mut actor,
        MotionDelta { x: 1, y: 0, z: 0 },
        MOTION_LIMITS,
        |_| {
            calls += 1;
            true
        },
    );
    assert_eq!(result, Err(MotionError::StartingBlocked));
    assert_eq!(calls, 1);
    assert_eq!(actor, start);
    let report = move_session_point(
        &session,
        &mut actor,
        MotionDelta { x: 0, y: 0, z: 0 },
        MotionLimits {
            maximum_distance_cells: 0,
            maximum_queries: 1,
        },
        |_| false,
    )
    .map_err(show)?;
    assert_eq!(report.position, start);
    assert_eq!(report.queries, 1);
    assert_eq!(report.blocked_axes, [false; 3]);
    assert_eq!(session.step(), 0);
    assert_eq!(session.total_entries(), 0);
    assert_eq!(session.prepare_checkpoint(LEFT).map_err(show)?, left);
    assert_eq!(session.prepare_checkpoint(RIGHT).map_err(show)?, right);
    Ok(())
}
