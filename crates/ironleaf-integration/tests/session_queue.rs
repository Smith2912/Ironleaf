//! Authored connected fixture source. Never executed under current authority.
use ironleaf_integration::{IntegrationError, enqueue_internal_session_frame};
use ironleaf_integration::{
    generation_jobs::{GenerationJobLimits, GenerationScheduler, GenerationWorkCredits},
    session::{SessionError, SessionLimits, WorldSession},
    session_queue::SessionCommandQueue,
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{BlockCommand, BlockOutcome, QueueError};
use ironleaf_storage::{RecordLimits, host::HostStore};
use ironleaf_wire::frame::FrameLimits;
use ironleaf_world::generation::GenerationSpec;
use std::{
    fs, io,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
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
                "ironleaf-session-queue-m18-{}-{stamp}-{attempt}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(show(error)),
            }
        }
        Err("fixture collision bound exhausted".into())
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
fn open(root: &FixtureRoot, maximum_commands_per_step: usize) -> Result<WorldSession, String> {
    let store = HostStore::open(
        &root.0,
        RecordLimits {
            maximum_bytes: 65536,
            maximum_entries: 512,
        },
    )
    .map_err(show)?;
    WorldSession::new(
        store,
        SessionLimits {
            maximum_resident_chunks: 2,
            maximum_entries_per_chunk: 256,
            maximum_total_entries: 512,
            maximum_commands_per_step,
        },
    )
    .map_err(show)
}
const ORIGIN: ChunkPos = ChunkPos { x: 0, z: 0 };
const GROUND: BlockPos = BlockPos { x: 0, y: 0, z: 0 };
// Original internal envelope: ID0, xyz0, expected1, replacement0. Not game wire.
const FRAME: [u8; 22] = [
    21, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0,
];
const FRAMES: FrameLimits = FrameLimits {
    maximum_body_bytes: 64,
    maximum_length_prefix_bytes: 3,
};
fn command(expected: u32, replacement: u32) -> BlockCommand {
    BlockCommand {
        position: GROUND,
        expected: BlockState(expected),
        replacement: BlockState(replacement),
    }
}

#[test]
fn whole_step_rejection_retains_complete_fifo_and_dirty_token() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut session = open(&root, 1)?;
    session.create_empty(ORIGIN, BlockState(0)).map_err(show)?;
    let token = session.prepare_checkpoint(ORIGIN).map_err(show)?;
    let mut queue = SessionCommandQueue::new(2).map_err(show)?;
    queue.push(command(0, 1)).map_err(show)?;
    queue.push(command(1, 2)).map_err(show)?;
    assert!(matches!(
        queue.advance(&mut session),
        Err(SessionError::TooManyCommands)
    ));
    assert_eq!(queue.commands(), [command(0, 1), command(1, 2)]);
    assert_eq!(session.step(), 0);
    assert_eq!(session.total_entries(), 0);
    assert_eq!(session.prepare_checkpoint(ORIGIN).map_err(show)?, token);
    assert_eq!(queue.cancel_all(), 2);
    assert_eq!(queue.cancel_all(), 0);
    assert_eq!(session.step(), 0);
    Ok(())
}

#[test]
fn accepted_conflict_and_edits_consume_fifo_with_explicit_order() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut session = open(&root, 3)?;
    session.create_empty(ORIGIN, BlockState(0)).map_err(show)?;
    let mut queue = SessionCommandQueue::new(3).map_err(show)?;
    for item in [command(0, 1), command(0, 2), command(1, 3)] {
        queue.push(item).map_err(show)?;
    }
    assert!(matches!(
        queue.push(command(3, 4)),
        Err(QueueError::Full { maximum: 3 })
    ));
    let outcomes = queue.advance(&mut session).map_err(show)?;
    assert_eq!(outcomes.len(), 3);
    assert!(queue.is_empty());
    assert_eq!(queue.maximum_commands(), 3);
    assert!(
        matches!(&outcomes[1].result,Ok(event) if event.outcome==BlockOutcome::Conflict{expected:BlockState(0),actual:BlockState(1)})
    );
    assert_eq!(session.block(GROUND), Ok(BlockState(3)));
    assert_eq!(session.step(), 1);
    assert_eq!(
        session.prepare_checkpoint(ORIGIN).map_err(show)?.revision(),
        2
    );
    queue.push(command(3, 0)).map_err(show)?;
    assert_eq!(queue.cancel_all(), 1);
    assert_eq!(session.block(GROUND), Ok(BlockState(3)));
    assert_eq!(session.step(), 1);
    Ok(())
}

#[test]
fn accepted_unloaded_failure_is_consumed_and_zero_queue_advances_empty_step() -> Result<(), String>
{
    let root = FixtureRoot::new()?;
    let mut session = open(&root, 1)?;
    let mut queue = SessionCommandQueue::new(1).map_err(show)?;
    queue.push(command(0, 1)).map_err(show)?;
    let outcomes = queue.advance(&mut session).map_err(show)?;
    assert!(matches!(&outcomes[0].result, Err(SessionError::NotLoaded)));
    assert_eq!(queue.len(), 0);
    assert_eq!(session.step(), 1);
    assert_eq!(session.resident_count(), 0);
    let mut empty = SessionCommandQueue::new(0).map_err(show)?;
    assert!(matches!(
        empty.push(command(0, 1)),
        Err(QueueError::Full { maximum: 0 })
    ));
    assert!(empty.advance(&mut session).map_err(show)?.is_empty());
    assert_eq!(session.step(), 2);
    Ok(())
}

#[test]
fn generated_commit_then_mutation_access_connects_queue_without_implicit_job_effects()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = open(&root, 1)?;
    let mut scheduler = GenerationScheduler::new(
        session,
        GenerationJobLimits {
            maximum_jobs: 2,
            maximum_staged_entries: 512,
            maximum_entries_per_job: 256,
            maximum_draws_per_job: 256,
        },
    )
    .map_err(show)?;
    let spec = GenerationSpec {
        position: ORIGIN,
        seed: 0,
        minimum_y: 0,
        maximum_y: 1,
        default_state: BlockState(0),
        fill_state: BlockState(1),
    };
    let token = scheduler.admit(spec).map_err(show)?;
    scheduler
        .stage(
            token,
            &mut GenerationWorkCredits {
                samples: 256,
                draws: 256,
            },
        )
        .map_err(show)?;
    scheduler.commit(token).map_err(show)?;
    let pending = scheduler
        .admit(GenerationSpec {
            position: ChunkPos { x: -1, z: 0 },
            ..spec
        })
        .map_err(show)?;
    let before = scheduler
        .session()
        .prepare_checkpoint(ORIGIN)
        .map_err(show)?;
    let mut queue = SessionCommandQueue::new(1).map_err(show)?;
    assert_eq!(
        enqueue_internal_session_frame(&FRAME, FRAMES, &mut queue),
        Ok(Some(22))
    );
    {
        let access = scheduler.cancel_all_and_session();
        assert_eq!(access.cancellation.jobs, 1);
        assert_eq!(access.cancellation.staged_entries, 0);
        let outcomes = queue.advance(access.session).map_err(show)?;
        assert_eq!(outcomes.len(), 1);
    }
    assert!(scheduler.cancel(pending).is_err());
    assert!(scheduler.cancel(token).is_err());
    assert!(queue.is_empty());
    assert_eq!(scheduler.session().block(GROUND), Ok(BlockState(0)));
    assert_eq!(scheduler.session().step(), 1);
    let after = scheduler
        .session()
        .prepare_checkpoint(ORIGIN)
        .map_err(show)?;
    assert_eq!(after.revision(), before.revision() + 1);
    assert!(
        scheduler
            .session()
            .resident(ORIGIN)
            .ok_or("missing resident")?
            .is_dirty()
    );
    Ok(())
}

#[test]
fn incomplete_malformed_and_backpressured_frames_preserve_pending_intent() -> Result<(), String> {
    let mut queue = SessionCommandQueue::new(1).map_err(show)?;
    assert_eq!(
        enqueue_internal_session_frame(&FRAME[..10], FRAMES, &mut queue),
        Ok(None)
    );
    assert!(queue.is_empty());
    let mut malformed = FRAME;
    malformed[17] = 255;
    malformed[14] = 255;
    assert_eq!(
        enqueue_internal_session_frame(&malformed, FRAMES, &mut queue),
        Err(IntegrationError::NegativeInternalState)
    );
    assert!(queue.is_empty());
    assert_eq!(
        enqueue_internal_session_frame(&FRAME, FRAMES, &mut queue),
        Ok(Some(22))
    );
    assert_eq!(queue.commands(), [command(1, 0)]);
    assert_eq!(
        enqueue_internal_session_frame(&FRAME, FRAMES, &mut queue),
        Err(IntegrationError::Queue(QueueError::Full { maximum: 1 }))
    );
    assert_eq!(queue.commands(), [command(1, 0)]);
    Ok(())
}
