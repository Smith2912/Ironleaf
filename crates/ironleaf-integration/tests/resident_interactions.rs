//! Original connected interaction fixture source; no scenario is executed here.
use ironleaf_integration::{
    generation::generate_session_chunk,
    movement::move_session_point,
    resident_interactions::*,
    session::{SessionLimits, WorldSession},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    BlockCommand, BlockOutcome,
    movement::{MotionDelta, MotionLimits},
};
use ironleaf_storage::{RecordLimits, host::HostStore};
use ironleaf_world::generation::{GenerationLimits, GenerationSpec};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

const CHUNK: ChunkPos = ChunkPos { x: 0, z: 0 };
const RECORD: RecordLimits = RecordLimits {
    maximum_bytes: 65_536,
    maximum_entries: 512,
};
static NEXT_ROOT: AtomicU64 = AtomicU64::new(1);
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
struct FixtureRoot {
    path: PathBuf,
    parent: PathBuf,
}
impl FixtureRoot {
    fn new() -> Result<Self, String> {
        let parent = fs::canonicalize(std::env::temp_dir()).map_err(show)?;
        for _ in 0..32 {
            #[allow(deprecated, reason = "try_update requires Rust 1.95; retain MSRV 1.85")]
            let serial = NEXT_ROOT
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
                .map_err(show)?;
            let path = parent.join(format!(
                "ironleaf-interactions-m27-{}-{serial}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path, parent }),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(show(error)),
            }
        }
        Err("owned fixture directory acquisition exhausted".into())
    }
    fn session(&self, maximum_commands_per_step: usize) -> Result<WorldSession, String> {
        WorldSession::new(
            HostStore::open(&self.path, RECORD).map_err(show)?,
            SessionLimits {
                maximum_resident_chunks: 2,
                maximum_entries_per_chunk: 512,
                maximum_total_entries: 1024,
                maximum_commands_per_step,
            },
        )
        .map_err(show)
    }
}
impl Drop for FixtureRoot {
    fn drop(&mut self) {
        if self.path.parent() == Some(self.parent.as_path()) && self.path != self.parent {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
fn pos(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos { x, y, z }
}
fn command(position: BlockPos, expected: u32, replacement: u32) -> BlockCommand {
    BlockCommand {
        position,
        expected: BlockState(expected),
        replacement: BlockState(replacement),
    }
}
fn limits(pending: usize) -> InteractionLimits {
    InteractionLimits {
        maximum_commands_per_advance: 8,
        maximum_pending_notices: pending,
        maximum_notices_per_drain: 64,
    }
}
fn policy() -> SupportPolicy {
    SupportPolicy {
        dependent_state: BlockState(1),
        required_support_state: BlockState(9),
        replacement_state: BlockState(0),
    }
}
fn credits(count: usize) -> InteractionWorkCredits {
    InteractionWorkCredits {
        notices: count,
        queries: count * 2,
        proposals: count,
    }
}
fn empty(root: &FixtureRoot) -> Result<WorldSession, String> {
    let mut session = root.session(8)?;
    session.create_empty(CHUNK, BlockState(0)).map_err(show)?;
    Ok(session)
}

#[test]
fn only_changed_writes_publish_ordered_notices_with_duplicates() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = ResidentInteractions::new(empty(&root)?, limits(35)).map_err(show)?;
    let p = pos(2, 4, 2);
    let outcomes = owner
        .advance(&[
            command(p, 0, 1),
            command(p, 1, 1),
            command(p, 0, 8),
            command(pos(16, 4, 2), 0, 1),
            command(p, 1, 2),
        ])
        .map_err(show)?;
    assert_eq!(outcomes.len(), 5);
    assert!(matches!(
        outcomes[0].result.as_ref().map(|event| event.outcome),
        Ok(BlockOutcome::Applied {
            previous: BlockState(0),
            current: BlockState(1)
        })
    ));
    assert!(matches!(
        outcomes[1].result.as_ref().map(|event| event.outcome),
        Ok(BlockOutcome::Applied {
            previous: BlockState(1),
            current: BlockState(1)
        })
    ));
    assert!(matches!(
        outcomes[2].result.as_ref().map(|event| event.outcome),
        Ok(BlockOutcome::Conflict { .. })
    ));
    assert!(outcomes[3].result.is_err());
    let expected = [
        p,
        pos(1, 4, 2),
        pos(3, 4, 2),
        pos(2, 3, 2),
        pos(2, 5, 2),
        pos(2, 4, 1),
        pos(2, 4, 3),
    ];
    let notices: Vec<_> = owner.pending().copied().collect();
    assert_eq!(notices.len(), 14);
    for (index, notice) in notices.iter().enumerate() {
        assert_eq!(notice.position, expected[index % 7]);
        assert_eq!(notice.cause.position, p);
        assert_eq!(notice.cause.step, 1);
        assert_eq!(
            notice.cause.previous,
            BlockState(if index < 7 { 0 } else { 1 })
        );
        assert_eq!(
            notice.cause.current,
            BlockState(if index < 7 { 1 } else { 2 })
        );
    }
    assert_eq!(owner.session().step(), 1);
    assert_eq!(
        owner
            .session()
            .resident(CHUNK)
            .ok_or("missing editor")?
            .revision(),
        2
    );
    Ok(())
}

#[test]
fn fanout_boundary_and_session_preflight_preserve_pending_and_step() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = ResidentInteractions::new(empty(&root)?, limits(7)).map_err(show)?;
    let p = pos(2, 1, 2);
    owner.advance(&[command(p, 0, 1)]).map_err(show)?;
    let before: Vec<_> = owner.pending().copied().collect();
    assert!(matches!(
        owner.advance(&[command(p, 1, 1)]),
        Err(InteractionError::NoticeCapacity)
    ));
    assert_eq!(owner.pending().copied().collect::<Vec<_>>(), before);
    assert_eq!(owner.session().step(), 1);
    owner.cancel_all_and_session();
    assert!(matches!(
        owner.advance(&[command(pos(i32::MAX, 1, 2), 0, 1)]),
        Err(InteractionError::Boundary)
    ));
    assert_eq!(owner.session().step(), 1);
    assert!(matches!(
        owner.advance(&[command(p, 1, 2); 9]),
        Err(InteractionError::TooManyCommands)
    ));
    assert_eq!(owner.session().block(p), Ok(BlockState(1)));
    let recovered = owner.finish().map_err(show)?;
    let blocked = match recovered.finish() {
        Err(blocked) => blocked,
        Ok(_) => return Err("dirty owner unexpectedly finished".into()),
    };
    assert_eq!(blocked.session.resident_count(), 1);
    // A lower session step cap remains authoritative after interaction preflight.
    let second_root = FixtureRoot::new()?;
    let mut narrow = second_root.session(0)?;
    narrow.create_empty(CHUNK, BlockState(0)).map_err(show)?;
    let mut owner = ResidentInteractions::new(narrow, limits(7)).map_err(show)?;
    assert!(matches!(
        owner.advance(&[command(p, 0, 1)]),
        Err(InteractionError::Session(_))
    ));
    assert_eq!(owner.session().step(), 0);
    assert_eq!(owner.pending_count(), 0);
    Ok(())
}

#[test]
fn partial_drain_preflights_credits_and_retains_fifo_without_refunds() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = ResidentInteractions::new(empty(&root)?, limits(7)).map_err(show)?;
    owner
        .advance(&[command(pos(2, 1, 2), 0, 1)])
        .map_err(show)?;
    let before: Vec<_> = owner.pending().copied().collect();
    let mut insufficient = InteractionWorkCredits {
        notices: 2,
        queries: 3,
        proposals: 2,
    };
    assert!(matches!(
        owner.drain(2, policy(), &mut insufficient),
        Err(InteractionError::WorkLimit)
    ));
    assert_eq!(insufficient.queries, 3);
    assert_eq!(owner.pending().copied().collect::<Vec<_>>(), before);
    let mut work = credits(2);
    let report = owner.drain(2, policy(), &mut work).map_err(show)?;
    assert_eq!(report.outcomes.len(), 2);
    assert_eq!(
        (
            report.charged.notices,
            report.charged.queries,
            report.charged.proposals
        ),
        (2, 4, 2)
    );
    assert_eq!((work.notices, work.queries, work.proposals), (0, 0, 0));
    assert_eq!(report.queries, 3);
    assert_eq!(report.proposals, 1);
    assert_eq!(owner.pending().copied().collect::<Vec<_>>(), before[2..]);
    assert_eq!(owner.session().block(pos(2, 1, 2)), Ok(BlockState(1)));
    let mut untouched = credits(1);
    assert!(matches!(
        owner.drain(65, policy(), &mut untouched),
        Err(InteractionError::TooManyNotices)
    ));
    assert_eq!(untouched.queries, 2);
    let mut work = credits(5);
    let supported = owner
        .drain(
            5,
            SupportPolicy {
                dependent_state: BlockState(0),
                required_support_state: BlockState(0),
                replacement_state: BlockState(9),
            },
            &mut work,
        )
        .map_err(show)?;
    assert!(matches!(
        supported.outcomes[0].result,
        Ok(SupportEvaluation::Supported {
            state: BlockState(0),
            support: BlockState(0)
        })
    ));
    assert_eq!((supported.queries, supported.proposals), (10, 1));
    assert_eq!(owner.pending_count(), 0);
    Ok(())
}

#[test]
fn unloaded_negative_neighbor_reports_error_without_loading_or_mutation() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = ResidentInteractions::new(empty(&root)?, limits(7)).map_err(show)?;
    let p = pos(0, 1, 2);
    owner.advance(&[command(p, 0, 1)]).map_err(show)?;
    let token = owner.session().prepare_checkpoint(CHUNK).map_err(show)?;
    let mut work = credits(2);
    let report = owner.drain(2, policy(), &mut work).map_err(show)?;
    assert_eq!(report.outcomes[1].notice.position, pos(-1, 1, 2));
    assert!(
        matches!(report.outcomes[1].result,Err(SupportError::World { position, .. }) if position==pos(-1,1,2))
    );
    assert_eq!(owner.session().resident_count(), 1);
    assert_eq!(owner.session().step(), 1);
    owner
        .session()
        .resident(CHUNK)
        .ok_or("missing editor")?
        .validate_checkpoint(&token)
        .map_err(show)?;
    assert_eq!(owner.pending_count(), 5);
    owner.cancel_all_and_session();
    owner
        .advance(&[command(pos(2, i32::MIN + 1, 2), 0, 1)])
        .map_err(show)?;
    let mut work = credits(4);
    let boundary = owner
        .drain(
            4,
            SupportPolicy {
                dependent_state: BlockState(0),
                ..policy()
            },
            &mut work,
        )
        .map_err(show)?;
    assert_eq!(boundary.outcomes[3].notice.position, pos(2, i32::MIN, 2));
    assert!(matches!(
        boundary.outcomes[3].result,
        Err(SupportError::Boundary)
    ));
    assert_eq!(boundary.queries, 6);
    assert_eq!(owner.session().resident_count(), 1);
    Ok(())
}

#[test]
fn readonly_proposal_requires_later_cas_and_intervening_edit_conflicts() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = ResidentInteractions::new(empty(&root)?, limits(21)).map_err(show)?;
    let p = pos(2, 1, 2);
    owner.advance(&[command(p, 0, 1)]).map_err(show)?;
    let mut work = credits(1);
    let report = owner.drain(1, policy(), &mut work).map_err(show)?;
    let proposal = match report.outcomes[0].result {
        Ok(SupportEvaluation::Proposal(command)) => command,
        other => return Err(show(other)),
    };
    assert_eq!(proposal, command(p, 1, 0));
    assert_eq!(owner.session().block(p), Ok(BlockState(1)));
    owner.advance(&[command(p, 1, 2)]).map_err(show)?;
    let conflict = owner.advance(&[proposal]).map_err(show)?;
    assert!(matches!(
        conflict[0].result.as_ref().map(|event| event.outcome),
        Ok(BlockOutcome::Conflict {
            expected: BlockState(1),
            actual: BlockState(2)
        })
    ));
    assert_eq!(owner.pending_count(), 13);
    assert_eq!(
        owner
            .session()
            .resident(CHUNK)
            .ok_or("missing editor")?
            .revision(),
        2
    );
    Ok(())
}

#[test]
fn generated_support_change_connects_dirty_tokens_and_original_point_motion() -> Result<(), String>
{
    let root = FixtureRoot::new()?;
    let mut session = root.session(8)?;
    generate_session_chunk(
        &mut session,
        GenerationSpec {
            position: CHUNK,
            seed: 0,
            minimum_y: 0,
            maximum_y: 1,
            default_state: BlockState(0),
            fill_state: BlockState(1),
        },
        GenerationLimits {
            maximum_samples: 256,
            maximum_draws: 256,
            maximum_entries: 256,
        },
    )
    .map_err(show)?;
    let old = session.prepare_checkpoint(CHUNK).map_err(show)?;
    let mut owner = ResidentInteractions::new(session, limits(14)).map_err(show)?;
    let p = pos(0, 0, 0);
    assert_eq!(owner.session().block(p), Ok(BlockState(1)));
    owner.advance(&[command(p, 1, 2)]).map_err(show)?;
    let selected = SupportPolicy {
        dependent_state: BlockState(2),
        ..policy()
    };
    let mut work = credits(1);
    let report = owner.drain(1, selected, &mut work).map_err(show)?;
    let proposal = match report.outcomes[0].result {
        Ok(SupportEvaluation::Proposal(command)) => command,
        other => return Err(show(other)),
    };
    let mut actor = pos(0, 1, 0);
    let motion_limits = MotionLimits {
        maximum_distance_cells: 1,
        maximum_queries: 2,
    };
    let motion = move_session_point(
        owner.session(),
        &mut actor,
        MotionDelta { x: 0, y: -1, z: 0 },
        motion_limits,
        |state| state != BlockState(0),
    )
    .map_err(show)?;
    assert_eq!(motion.blocked_axes, [false, true, false]);
    assert_eq!(actor, pos(0, 1, 0));
    owner.advance(&[proposal]).map_err(show)?;
    move_session_point(
        owner.session(),
        &mut actor,
        MotionDelta { x: 0, y: -1, z: 0 },
        motion_limits,
        |state| state != BlockState(0),
    )
    .map_err(show)?;
    assert_eq!(actor, p);
    let editor = owner.session().resident(CHUNK).ok_or("missing editor")?;
    assert!(editor.is_dirty());
    assert_eq!(editor.revision(), 2);
    assert!(editor.validate_checkpoint(&old).is_err());
    let current = owner.session().prepare_checkpoint(CHUNK).map_err(show)?;
    editor.validate_checkpoint(&current).map_err(show)?;
    assert_eq!(owner.session().step(), 2);
    Ok(())
}

#[test]
fn failed_constructor_and_blocked_finish_return_complete_dirty_custody() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = empty(&root)?;
    let token = session.prepare_checkpoint(CHUNK).map_err(show)?;
    let failed = match ResidentInteractions::new(session, limits(usize::MAX)) {
        Err(error) => error,
        Ok(_) => return Err("impossible capacity accepted".into()),
    };
    assert!(matches!(failed.error, InteractionError::AllocationCapacity));
    failed
        .session
        .resident(CHUNK)
        .ok_or("missing editor")?
        .validate_checkpoint(&token)
        .map_err(show)?;
    let mut owner = ResidentInteractions::new(failed.session, limits(7)).map_err(show)?;
    owner
        .advance(&[command(pos(2, 1, 2), 0, 1)])
        .map_err(show)?;
    let blocked = match owner.finish() {
        Err(blocked) => blocked,
        Ok(_) => return Err("pending owner unexpectedly finished".into()),
    };
    let mut owner = blocked.interactions;
    assert_eq!(owner.pending_count(), 7);
    assert_eq!(owner.session().block(pos(2, 1, 2)), Ok(BlockState(1)));
    assert_eq!(owner.cancel_all_and_session().cancelled_notices, 7);
    let session = owner.finish().map_err(show)?;
    let blocked = match session.finish() {
        Err(blocked) => blocked,
        Ok(_) => return Err("dirty session unexpectedly finished".into()),
    };
    assert_eq!(blocked.session.resident_count(), 1);
    assert!(
        blocked
            .session
            .resident(CHUNK)
            .ok_or("missing editor")?
            .is_dirty()
    );
    Ok(())
}

#[test]
fn explicit_access_cancels_pending_before_mutation_and_zero_limits_allow_empty_step()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = ResidentInteractions::new(empty(&root)?, limits(7)).map_err(show)?;
    let p = pos(2, 1, 2);
    owner.advance(&[command(p, 0, 1)]).map_err(show)?;
    let access = owner.cancel_all_and_session();
    assert_eq!(access.cancelled_notices, 7);
    access
        .session
        .apply_step(&[command(p, 1, 2)])
        .map_err(show)?;
    assert_eq!(owner.pending_count(), 0);
    assert_eq!(owner.session().block(p), Ok(BlockState(2)));
    let session = owner.finish().map_err(show)?;
    let mut zero = ResidentInteractions::new(
        session,
        InteractionLimits {
            maximum_commands_per_advance: 0,
            maximum_pending_notices: 0,
            maximum_notices_per_drain: 0,
        },
    )
    .map_err(show)?;
    assert!(zero.advance(&[]).map_err(show)?.is_empty());
    assert_eq!(zero.session().step(), 3);
    let mut work = credits(0);
    let report = zero.drain(0, policy(), &mut work).map_err(show)?;
    assert!(report.outcomes.is_empty());
    assert_eq!((report.queries, report.proposals), (0, 0));
    assert!(matches!(
        zero.advance(&[command(p, 2, 3)]),
        Err(InteractionError::TooManyCommands)
    ));
    assert_eq!(zero.session().block(p), Ok(BlockState(2)));
    Ok(())
}
