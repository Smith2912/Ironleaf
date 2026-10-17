//! Independent bounded scheduler fixture source; filesystem/test bodies never run here.
use ironleaf_integration::{
    generation_jobs::{
        GenerationJobError, GenerationJobLimits, GenerationScheduler, GenerationWorkCredits,
    },
    lifecycle::UnloadPolicy,
    movement::move_session_point,
    session::{SessionError, SessionLimits, WorldSession},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos, WorldError};
use ironleaf_sim::{
    BlockCommand, BlockOutcome,
    movement::{MotionDelta, MotionLimits},
};
use ironleaf_storage::{
    RecordLimits,
    host::{Durability, HostStore},
};
use ironleaf_world::generation::{
    GenerationError, GenerationLimits, GenerationSpec, generate_chunk,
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
const LIMITS: GenerationJobLimits = GenerationJobLimits {
    maximum_jobs: 2,
    maximum_staged_entries: 512,
    maximum_entries_per_job: 256,
    maximum_draws_per_job: 256,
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
                "ironleaf-generation-jobs-m18-{}-{stamp}-{attempt}",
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
fn open(root: &FixtureRoot) -> Result<WorldSession, String> {
    WorldSession::new(
        HostStore::open(root.path(), RECORD).map_err(show)?,
        SessionLimits {
            maximum_resident_chunks: 2,
            maximum_entries_per_chunk: 256,
            maximum_total_entries: 512,
            maximum_commands_per_step: 8,
        },
    )
    .map_err(show)
}
fn scheduler(
    root: &FixtureRoot,
    limits: GenerationJobLimits,
) -> Result<GenerationScheduler, String> {
    GenerationScheduler::new(open(root)?, limits).map_err(|failure| show(failure.error))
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
fn credits() -> GenerationWorkCredits {
    GenerationWorkCredits {
        samples: 512,
        draws: 512,
    }
}

#[test]
fn constructor_failure_returns_dirty_session_and_finish_returns_pending_owner() -> Result<(), String>
{
    let root = FixtureRoot::new()?;
    let mut session = open(&root)?;
    session.create_empty(RIGHT, BlockState(0)).map_err(show)?;
    let token = session.prepare_checkpoint(RIGHT).map_err(show)?;
    let failure = match GenerationScheduler::new(
        session,
        GenerationJobLimits {
            maximum_jobs: 0,
            ..LIMITS
        },
    ) {
        Err(failure) => failure,
        Ok(_) => return Err("invalid scheduler accepted".into()),
    };
    assert!(matches!(failure.error, GenerationJobError::InvalidLimits));
    let mut session = failure.session;
    assert_eq!(session.prepare_checkpoint(RIGHT).map_err(show)?, token);
    assert!(
        session
            .resident(RIGHT)
            .ok_or("lost dirty resident")?
            .is_dirty()
    );
    session
        .unload(RIGHT, UnloadPolicy::DiscardDirty)
        .map_err(show)?;
    let mut scheduler =
        GenerationScheduler::new(session, LIMITS).map_err(|failure| show(failure.error))?;
    let job = scheduler.admit(spec(RIGHT)).map_err(show)?;
    let mut scheduler = match scheduler.finish() {
        Err(blocked) => blocked.scheduler,
        Ok(_) => return Err("pending scheduler finish lost job".into()),
    };
    assert_eq!(scheduler.job_count(), 1);
    assert_eq!(scheduler.cancel(job).map_err(show)?.jobs, 1);
    let _store = scheduler
        .finish()
        .map_err(|_| "empty scheduler finish blocked".to_string())?;
    Ok(())
}

#[test]
fn duplicate_positions_capacity_and_cancelled_tokens_preserve_pending_work() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut scheduler = scheduler(
        &root,
        GenerationJobLimits {
            maximum_jobs: 1,
            ..LIMITS
        },
    )?;
    let first = scheduler.admit(spec(RIGHT)).map_err(show)?;
    assert!(first.id() > 0);
    assert!(matches!(
        scheduler.admit(spec(RIGHT)),
        Err(GenerationJobError::DuplicatePosition)
    ));
    assert!(matches!(
        scheduler.admit(spec(LEFT)),
        Err(GenerationJobError::JobCapacity)
    ));
    assert!(matches!(
        scheduler.commit(first),
        Err(GenerationJobError::NotStaged)
    ));
    let cancelled = scheduler.cancel(first).map_err(show)?;
    assert_eq!((cancelled.jobs, cancelled.staged_entries), (1, 0));
    assert!(matches!(
        scheduler.cancel(first),
        Err(GenerationJobError::UnknownJob)
    ));
    let replacement = scheduler.admit(spec(RIGHT)).map_err(show)?;
    assert_ne!(replacement, first);
    let mut budget = credits();
    let staged = scheduler.stage(replacement, &mut budget).map_err(show)?;
    assert!(matches!(
        scheduler.admit(spec(RIGHT)),
        Err(GenerationJobError::DuplicatePosition)
    ));
    let before = budget;
    assert!(matches!(
        scheduler.stage(replacement, &mut budget),
        Err(GenerationJobError::AlreadyStaged)
    ));
    assert_eq!(budget, before);
    assert_eq!(
        scheduler.cancel(replacement).map_err(show)?.staged_entries,
        staged.entries
    );
    assert_eq!(scheduler.staged_entries(), 0);
    assert_eq!(scheduler.session().resident_count(), 0);
    assert_eq!(scheduler.session().step(), 0);
    Ok(())
}

#[test]
fn foreign_scheduler_and_stale_tokens_reject_before_credit_mutation() -> Result<(), String> {
    let one = FixtureRoot::new()?;
    let two = FixtureRoot::new()?;
    let mut a = scheduler(&one, LIMITS)?;
    let mut b = scheduler(&two, LIMITS)?;
    let first = a.admit(spec(RIGHT)).map_err(show)?;
    let second = b.admit(spec(RIGHT)).map_err(show)?;
    assert_ne!(first, second);
    let mut budget = credits();
    let before = budget;
    assert!(matches!(
        a.stage(second, &mut budget),
        Err(GenerationJobError::UnknownJob)
    ));
    assert_eq!(budget, before);
    assert!(matches!(
        b.commit(first),
        Err(GenerationJobError::UnknownJob)
    ));
    assert!(matches!(
        b.cancel(first),
        Err(GenerationJobError::UnknownJob)
    ));
    a.cancel(first).map_err(show)?;
    assert!(matches!(
        a.stage(first, &mut budget),
        Err(GenerationJobError::UnknownJob)
    ));
    assert_eq!(budget, before);
    assert_eq!(b.job_count(), 1);
    assert_eq!(b.staged_entries(), 0);
    Ok(())
}

#[test]
fn work_preflight_is_atomic_but_invalid_generation_spends_reserved_credit() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut scheduler = scheduler(
        &root,
        GenerationJobLimits {
            maximum_draws_per_job: 512,
            ..LIMITS
        },
    )?;
    let job = scheduler
        .admit(GenerationSpec {
            minimum_y: 1,
            maximum_y: 0,
            ..spec(RIGHT)
        })
        .map_err(show)?;
    for mut budget in [
        GenerationWorkCredits {
            samples: 255,
            draws: 512,
        },
        GenerationWorkCredits {
            samples: 256,
            draws: 511,
        },
    ] {
        let before = budget;
        assert!(matches!(
            scheduler.stage(job, &mut budget),
            Err(GenerationJobError::WorkLimit)
        ));
        assert_eq!(budget, before);
        assert_eq!(scheduler.job_count(), 1);
        assert_eq!(scheduler.staged_entries(), 0);
    }
    let mut budget = GenerationWorkCredits {
        samples: 256,
        draws: 512,
    };
    assert!(matches!(
        scheduler.stage(job, &mut budget),
        Err(GenerationJobError::Generation(
            GenerationError::InvalidRange
        ))
    ));
    assert_eq!(
        budget,
        GenerationWorkCredits {
            samples: 0,
            draws: 0
        }
    );
    assert_eq!(scheduler.job_count(), 1);
    assert!(matches!(
        scheduler.commit(job),
        Err(GenerationJobError::NotStaged)
    ));
    assert_eq!(scheduler.session().resident_count(), 0);
    scheduler.cancel(job).map_err(show)?;
    let valid = scheduler
        .admit(GenerationSpec {
            fill_state: BlockState(0),
            ..spec(RIGHT)
        })
        .map_err(show)?;
    let mut budget = GenerationWorkCredits {
        samples: 256,
        draws: 512,
    };
    let report = scheduler.stage(valid, &mut budget).map_err(show)?;
    assert_eq!(report.draws, 256);
    assert_eq!(
        budget,
        GenerationWorkCredits {
            samples: 0,
            draws: 0
        }
    );
    Ok(())
}

#[test]
fn staged_aggregate_capacity_is_released_by_cancel_and_not_published_early() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let count = generate_chunk(
        spec(RIGHT),
        GenerationLimits {
            maximum_samples: 256,
            maximum_draws: 256,
            maximum_entries: 256,
        },
    )
    .map_err(show)?
    .snapshot
    .entries
    .len();
    assert!(count > 0);
    let mut scheduler = scheduler(
        &root,
        GenerationJobLimits {
            maximum_staged_entries: count,
            ..LIMITS
        },
    )?;
    let right = scheduler.admit(spec(RIGHT)).map_err(show)?;
    // At LEFT's global(-16,0), seed496 + x*31 =0, so mix0 guarantees height1.
    let left = scheduler
        .admit(GenerationSpec {
            seed: 496,
            ..spec(LEFT)
        })
        .map_err(show)?;
    let mut budget = credits();
    let report = scheduler.stage(right, &mut budget).map_err(show)?;
    assert_eq!(report.entries, count);
    assert_eq!(scheduler.staged_entries(), count);
    assert_eq!(scheduler.session().resident_count(), 0);
    assert_eq!(
        scheduler.session().block(BlockPos { x: 0, y: 0, z: 0 }),
        Err(WorldError::Unavailable)
    );
    let start = BlockPos { x: 0, y: 1, z: 0 };
    let mut actor = start;
    assert!(matches!(
        move_session_point(
            scheduler.session(),
            &mut actor,
            MotionDelta { x: 0, y: -1, z: 0 },
            MotionLimits {
                maximum_distance_cells: 1,
                maximum_queries: 2
            },
            |_| false
        ),
        Err(ironleaf_sim::movement::MotionError::World(
            WorldError::Unavailable
        ))
    ));
    assert_eq!(actor, start);
    assert!(matches!(
        scheduler.stage(left, &mut budget),
        Err(GenerationJobError::EntryCapacity)
    ));
    assert_eq!(
        budget,
        GenerationWorkCredits {
            samples: 0,
            draws: 0
        }
    );
    assert_eq!(scheduler.staged_entries(), count);
    assert_eq!(scheduler.job_count(), 2);
    scheduler.cancel(right).map_err(show)?;
    assert_eq!(scheduler.staged_entries(), 0);
    scheduler.cancel(left).map_err(show)?;
    let empty = scheduler
        .admit(GenerationSpec {
            fill_state: BlockState(0),
            ..spec(LEFT)
        })
        .map_err(show)?;
    let mut budget = credits();
    assert_eq!(
        scheduler.stage(empty, &mut budget).map_err(show)?.entries,
        0
    );
    assert_eq!(scheduler.commit(empty).map_err(show)?.entries, 0);
    assert!(
        scheduler
            .session()
            .resident(LEFT)
            .ok_or("lost empty owner")?
            .is_dirty()
    );
    Ok(())
}

#[test]
fn failed_commit_keeps_staged_snapshot_and_corrupt_disk_unchanged() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut scheduler = scheduler(&root, LIMITS)?;
    let job = scheduler.admit(spec(RIGHT)).map_err(show)?;
    let mut budget = credits();
    let report = scheduler.stage(job, &mut budget).map_err(show)?;
    fs::write(root.target(RIGHT), b"authored invalid stored chunk").map_err(show)?;
    assert!(matches!(
        scheduler.commit(job),
        Err(GenerationJobError::Session(SessionError::Host(_)))
    ));
    assert_eq!(scheduler.job_count(), 1);
    assert_eq!(scheduler.staged_entries(), report.entries);
    assert_eq!(scheduler.session().resident_count(), 0);
    assert_eq!(
        fs::read(root.target(RIGHT)).map_err(show)?,
        b"authored invalid stored chunk"
    );
    let before = budget;
    assert!(matches!(
        scheduler.stage(job, &mut budget),
        Err(GenerationJobError::AlreadyStaged)
    ));
    assert_eq!(budget, before);
    assert_eq!(
        scheduler.cancel(job).map_err(show)?.staged_entries,
        report.entries
    );
    assert_eq!(scheduler.staged_entries(), 0);
    Ok(())
}

#[test]
fn mutable_session_access_cancels_every_token_before_resident_mutation() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut scheduler = scheduler(&root, LIMITS)?;
    let staged = scheduler.admit(spec(RIGHT)).map_err(show)?;
    let pending = scheduler.admit(spec(LEFT)).map_err(show)?;
    let mut budget = credits();
    let report = scheduler.stage(staged, &mut budget).map_err(show)?;
    {
        let access = scheduler.cancel_all_and_session();
        assert_eq!(
            (access.cancellation.jobs, access.cancellation.staged_entries),
            (2, report.entries)
        );
        access
            .session
            .create_empty(RIGHT, BlockState(7))
            .map_err(show)?;
    }
    assert_eq!(scheduler.job_count(), 0);
    assert_eq!(scheduler.staged_entries(), 0);
    assert!(matches!(
        scheduler.commit(staged),
        Err(GenerationJobError::UnknownJob)
    ));
    assert!(matches!(
        scheduler.cancel(pending),
        Err(GenerationJobError::UnknownJob)
    ));
    assert_eq!(
        scheduler.session().block(BlockPos { x: 0, y: 0, z: 0 }),
        Ok(BlockState(7))
    );
    assert!(matches!(
        scheduler.admit(spec(RIGHT)),
        Err(GenerationJobError::Session(SessionError::AlreadyResident))
    ));
    Ok(())
}

#[test]
fn committed_job_connects_collision_cas_dirty_checkpoint_and_retained_finish_owner()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut scheduler = scheduler(&root, LIMITS)?;
    let job = scheduler.admit(spec(RIGHT)).map_err(show)?;
    let mut budget = credits();
    let report = scheduler.stage(job, &mut budget).map_err(show)?;
    assert_eq!(scheduler.commit(job).map_err(show)?, report);
    assert_eq!(scheduler.job_count(), 0);
    assert_eq!(scheduler.staged_entries(), 0);
    assert!(matches!(
        scheduler.cancel(job),
        Err(GenerationJobError::UnknownJob)
    ));
    assert_eq!(scheduler.session().total_entries(), report.entries);
    let ground = BlockPos { x: 0, y: 0, z: 0 };
    assert_eq!(scheduler.session().block(ground), Ok(BlockState(1)));
    let mut actor = BlockPos { y: 1, ..ground };
    let motion = move_session_point(
        scheduler.session(),
        &mut actor,
        MotionDelta { x: 0, y: -1, z: 0 },
        MotionLimits {
            maximum_distance_cells: 1,
            maximum_queries: 2,
        },
        |state| state == BlockState(1),
    )
    .map_err(show)?;
    assert_eq!(motion.blocked_axes, [false, true, false]);
    assert_eq!(actor.y, 1);
    {
        let access = scheduler.cancel_all_and_session();
        assert_eq!(access.cancellation.jobs, 0);
        let results = access
            .session
            .apply_step(&[BlockCommand {
                position: ground,
                expected: BlockState(1),
                replacement: BlockState(0),
            }])
            .map_err(show)?;
        assert!(
            matches!(&results[0].result, Ok(event) if event.outcome == BlockOutcome::Applied { previous: BlockState(1), current: BlockState(0) })
        );
    }
    let token = scheduler
        .session()
        .prepare_checkpoint(RIGHT)
        .map_err(show)?;
    assert_eq!(token.revision(), 1);
    assert_eq!(scheduler.session().step(), 1);
    let mut scheduler = match scheduler.finish() {
        Err(blocked) => blocked.scheduler,
        Ok(_) => return Err("dirty committed owner lost".into()),
    };
    assert_eq!(
        scheduler
            .session()
            .prepare_checkpoint(RIGHT)
            .map_err(show)?,
        token
    );
    let access = scheduler.cancel_all_and_session();
    let saved = access.session.checkpoint(RIGHT, &token).map_err(show)?;
    assert_eq!(saved.generation, 1);
    if saved.durability == Durability::DirectoryUnconfirmed {
        assert!(matches!(
            access.session.unload(RIGHT, UnloadPolicy::RequireClean),
            Err(SessionError::DirtyResident)
        ));
        access
            .session
            .unload(RIGHT, UnloadPolicy::DiscardDirty)
            .map_err(show)?;
    } else {
        access
            .session
            .unload(RIGHT, UnloadPolicy::RequireClean)
            .map_err(show)?;
    }
    access.session.load(RIGHT).map_err(show)?;
    assert!(
        !access
            .session
            .resident(RIGHT)
            .ok_or("lost reloaded owner")?
            .is_dirty()
    );
    assert_eq!(access.session.block(ground), Ok(BlockState(0)));
    Ok(())
}

#[test]
fn competing_staged_commits_recheck_aggregate_and_retain_failed_stage_and_prior_owner()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let left_spec = GenerationSpec {
        seed: 496,
        ..spec(LEFT)
    }; // global(-16,0) mix0, height1.
    let generation = GenerationLimits {
        maximum_samples: 256,
        maximum_draws: 256,
        maximum_entries: 256,
    };
    let right_count = generate_chunk(spec(RIGHT), generation)
        .map_err(show)?
        .snapshot
        .entries
        .len();
    let left_count = generate_chunk(left_spec, generation)
        .map_err(show)?
        .snapshot
        .entries
        .len();
    assert!(right_count > 0 && left_count > 0);
    let session = WorldSession::new(
        HostStore::open(root.path(), RECORD).map_err(show)?,
        SessionLimits {
            maximum_resident_chunks: 2,
            maximum_entries_per_chunk: 256,
            maximum_total_entries: right_count.max(left_count),
            maximum_commands_per_step: 8,
        },
    )
    .map_err(show)?;
    let mut scheduler =
        GenerationScheduler::new(session, LIMITS).map_err(|failure| show(failure.error))?;
    let right = scheduler.admit(spec(RIGHT)).map_err(show)?;
    let left = scheduler.admit(left_spec).map_err(show)?;
    let mut budget = credits();
    scheduler.stage(right, &mut budget).map_err(show)?;
    scheduler.stage(left, &mut budget).map_err(show)?;
    assert_eq!(scheduler.staged_entries(), right_count + left_count);
    assert_eq!(scheduler.session().resident_count(), 0);
    scheduler.commit(right).map_err(show)?;
    let before = scheduler
        .session()
        .prepare_checkpoint(RIGHT)
        .map_err(show)?;
    assert!(matches!(
        scheduler.commit(left),
        Err(GenerationJobError::Session(SessionError::AggregateCapacity))
    ));
    assert_eq!(scheduler.job_count(), 1);
    assert_eq!(scheduler.staged_entries(), left_count);
    assert_eq!(scheduler.session().resident_count(), 1);
    assert_eq!(scheduler.session().total_entries(), right_count);
    assert_eq!(scheduler.session().step(), 0);
    assert_eq!(
        scheduler
            .session()
            .prepare_checkpoint(RIGHT)
            .map_err(show)?,
        before
    );
    assert!(
        scheduler
            .session()
            .resident(RIGHT)
            .ok_or("lost prior dirty commit")?
            .is_dirty()
    );
    assert!(matches!(
        scheduler.stage(left, &mut budget),
        Err(GenerationJobError::AlreadyStaged)
    ));
    assert_eq!(
        scheduler.cancel(left).map_err(show)?.staged_entries,
        left_count
    );
    assert_eq!(
        scheduler
            .session()
            .prepare_checkpoint(RIGHT)
            .map_err(show)?,
        before
    );
    Ok(())
}
