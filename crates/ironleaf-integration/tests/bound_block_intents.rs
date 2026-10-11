//! Independent original bound-block prospective scenarios; never execute here.
use ironleaf_integration::{
    actors::{ActorError, ActorLimits, ActorState, Actors},
    bindings::{BindingError, BindingLimits, BindingToken, Bindings, HostPlayerKey},
    bound_block_intents::*,
    resident_interactions::*,
    session::{SessionLimits, WorldSession},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{BlockCommand, BlockOutcome, QueueError, inventory::Inventory};
use ironleaf_storage::{RecordLimits, host::HostStore};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

const CHUNK: ChunkPos = ChunkPos { x: 0, z: 0 };
const KEY: HostPlayerKey = HostPlayerKey([3; 16]);
const ACTOR_LIMITS: ActorLimits = ActorLimits {
    maximum_actors: 1,
    maximum_inventory_slots: 0,
    maximum_stack_count: 1,
};
static NEXT_ROOT: AtomicU64 = AtomicU64::new(1);
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn position(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos { x, y, z }
}
fn command(p: BlockPos, expected: u32, replacement: u32) -> BlockCommand {
    BlockCommand {
        position: p,
        expected: BlockState(expected),
        replacement: BlockState(replacement),
    }
}
fn actor(p: BlockPos) -> Result<ActorState, String> {
    Ok(ActorState {
        position: p,
        inventory: Inventory::new(0, 0, 1).map_err(show)?,
    })
}
fn bindings() -> Result<Bindings, String> {
    Bindings::new(BindingLimits {
        maximum_bindings: 1,
    })
    .map_err(show)
}
fn queue(n: usize) -> Result<BoundBlockIntentQueue, String> {
    BoundBlockIntentQueue::new(BoundBlockLimits {
        maximum_intents: n,
        maximum_intents_per_dispatch: n,
    })
    .map_err(show)
}
fn intent(token: BindingToken, revision: u64, command: BlockCommand) -> BoundBlockIntent {
    BoundBlockIntent {
        token,
        expected_actor_revision: revision,
        command,
    }
}
fn credits(n: usize) -> BoundBlockCredits {
    BoundBlockCredits {
        operations: n,
        actor_queries: n,
    }
}
const REACH: BlockReachPolicy = BlockReachPolicy {
    maximum_distance_cells: 2,
};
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
                "ironleaf-bound-block-m28-{}-{serial}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path, parent }),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(show(error)),
            }
        }
        Err("owned fixture acquisition exhausted".into())
    }
    fn owner(
        &self,
        notice_capacity: usize,
        session_commands: usize,
    ) -> Result<ResidentInteractions, String> {
        let mut session = WorldSession::new(
            HostStore::open(
                &self.path,
                RecordLimits {
                    maximum_bytes: 65536,
                    maximum_entries: 512,
                },
            )
            .map_err(show)?,
            SessionLimits {
                maximum_resident_chunks: 2,
                maximum_entries_per_chunk: 512,
                maximum_total_entries: 1024,
                maximum_commands_per_step: session_commands,
            },
        )
        .map_err(show)?;
        session.create_empty(CHUNK, BlockState(0)).map_err(show)?;
        ResidentInteractions::new(
            session,
            InteractionLimits {
                maximum_commands_per_advance: 8,
                maximum_pending_notices: notice_capacity,
                maximum_notices_per_drain: 64,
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

#[test]
fn revoked_regrant_and_foreign_registry_are_dispatch_errors_without_world_step()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(21, 8)?;
    let mut actors = Actors::new(ACTOR_LIMITS).map_err(show)?;
    let handle = actors.admit(actor(position(2, 1, 2))?).map_err(show)?;
    let mut registry = bindings()?;
    let old = registry.grant(&actors, KEY, handle).map_err(show)?;
    let mut pending = queue(1)?;
    pending
        .push(intent(old, 0, command(position(2, 1, 2), 0, 1)))
        .map_err(show)?;
    registry.revoke(old).map_err(show)?;
    let fresh = registry.grant(&actors, KEY, handle).map_err(show)?;
    let mut work = credits(1);
    let result = pending
        .advance(&actors, &registry, &mut owner, REACH, &mut work)
        .map_err(show)?;
    assert!(matches!(
        result[0].result,
        Err(BoundBlockError::Authority(BlockAuthorityError::Binding(
            BindingError::InvalidHandle
        )))
    ));
    assert_eq!(
        (
            pending.step(),
            owner.session().step(),
            owner.pending_count()
        ),
        (1, 0, 0)
    );
    assert_eq!(work, credits(0));
    pending
        .push(intent(fresh, 0, command(position(2, 1, 2), 0, 1)))
        .map_err(show)?;
    let other = bindings()?;
    let mut work = credits(1);
    assert!(matches!(
        pending
            .advance(&actors, &other, &mut owner, REACH, &mut work)
            .map_err(show)?[0]
            .result,
        Err(BoundBlockError::Authority(BlockAuthorityError::Binding(
            BindingError::InvalidHandle
        )))
    ));
    assert_eq!(owner.session().step(), 0);
    assert_eq!(actors.view(handle).map_err(show)?.revision, 0);
    pending
        .push(intent(fresh, 0, command(position(2, 1, 2), 0, 1)))
        .map_err(show)?;
    let mut work = credits(1);
    assert!(
        pending
            .advance(&actors, &registry, &mut owner, REACH, &mut work)
            .map_err(show)?[0]
            .result
            .is_ok()
    );
    assert_eq!(owner.pending_count(), 7);
    assert_eq!(owner.session().step(), 1);
    Ok(())
}

#[test]
fn retired_reused_actor_and_stale_revision_do_not_retarget_grant() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(14, 8)?;
    let mut actors = Actors::new(ACTOR_LIMITS).map_err(show)?;
    let old_actor = actors.admit(actor(position(2, 1, 2))?).map_err(show)?;
    let mut registry = bindings()?;
    let token = registry.grant(&actors, KEY, old_actor).map_err(show)?;
    let returned = actors.retire(old_actor).map_err(show)?;
    let fresh_actor = actors.admit(returned).map_err(show)?;
    assert_ne!(old_actor, fresh_actor);
    let mut pending = queue(1)?;
    pending
        .push(intent(token, 0, command(position(2, 1, 2), 0, 1)))
        .map_err(show)?;
    let mut work = credits(1);
    assert!(matches!(
        pending
            .advance(&actors, &registry, &mut owner, REACH, &mut work)
            .map_err(show)?[0]
            .result,
        Err(BoundBlockError::Authority(BlockAuthorityError::Binding(
            BindingError::Actor(ActorError::InvalidHandle)
        )))
    ));
    registry.revoke(token).map_err(show)?;
    let fresh = registry.grant(&actors, KEY, fresh_actor).map_err(show)?;
    pending
        .push(intent(fresh, 1, command(position(2, 1, 2), 0, 1)))
        .map_err(show)?;
    let mut work = credits(1);
    assert!(matches!(
        pending
            .advance(&actors, &registry, &mut owner, REACH, &mut work)
            .map_err(show)?[0]
            .result,
        Err(BoundBlockError::Authority(BlockAuthorityError::Actor(
            ActorError::RevisionMismatch {
                expected: 1,
                actual: 0
            }
        )))
    ));
    assert_eq!(owner.session().block(position(2, 1, 2)), Ok(BlockState(0)));
    assert_eq!(owner.pending_count(), 0);
    Ok(())
}

#[test]
fn serial_authorized_cas_and_conflict_map_original_indices_without_actor_revision()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(21, 8)?;
    let mut actors = Actors::new(ACTOR_LIMITS).map_err(show)?;
    let handle = actors.admit(actor(position(2, 1, 2))?).map_err(show)?;
    let mut registry = bindings()?;
    let token = registry.grant(&actors, KEY, handle).map_err(show)?;
    let mut pending = queue(3)?;
    let p = position(2, 1, 2);
    for request in [command(p, 0, 1), command(p, 0, 8), command(p, 1, 2)] {
        pending.push(intent(token, 0, request)).map_err(show)?;
    }
    let mut work = credits(3);
    let result = pending
        .advance(&actors, &registry, &mut owner, REACH, &mut work)
        .map_err(show)?;
    for (index, outcome) in result.iter().enumerate() {
        assert_eq!(
            (outcome.index, outcome.dispatch_step, outcome.world_step),
            (index, 1, 1)
        );
    }
    assert!(matches!(
        result[1].result.as_ref().map(|event| event.outcome),
        Ok(BlockOutcome::Conflict {
            expected: BlockState(0),
            actual: BlockState(1)
        })
    ));
    assert_eq!(owner.session().block(p), Ok(BlockState(2)));
    assert_eq!(owner.pending_count(), 14);
    assert_eq!(actors.view(handle).map_err(show)?.revision, 0);
    assert_eq!(
        actors.view(handle).map_err(show)?.inventory.slots().len(),
        0
    );
    assert_eq!(work, credits(0));
    assert!(pending.is_empty());
    Ok(())
}

#[test]
fn whole_work_fanout_boundary_and_session_errors_retain_pending_world_and_credits()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(7, 8)?;
    let mut actors = Actors::new(ACTOR_LIMITS).map_err(show)?;
    let handle = actors.admit(actor(position(2, 1, 2))?).map_err(show)?;
    let mut registry = bindings()?;
    let token = registry.grant(&actors, KEY, handle).map_err(show)?;
    let mut pending = queue(2)?;
    let request = intent(token, 0, command(position(2, 1, 2), 0, 1));
    pending.push(request).map_err(show)?;
    let mut work = BoundBlockCredits {
        operations: 1,
        actor_queries: 0,
    };
    assert!(matches!(
        pending.advance(&actors, &registry, &mut owner, REACH, &mut work),
        Err(BoundBlockDispatchError::WorkLimit)
    ));
    assert_eq!(work.actor_queries, 0);
    assert_eq!(pending.pending(), &[request]);
    pending.push(request).map_err(show)?;
    let mut work = credits(2);
    assert!(matches!(
        pending.advance(&actors, &registry, &mut owner, REACH, &mut work),
        Err(BoundBlockDispatchError::Interaction(
            InteractionError::NoticeCapacity
        ))
    ));
    assert_eq!(work, credits(2));
    assert_eq!(pending.len(), 2);
    assert_eq!(pending.cancel_all(), 2);
    let boundary = intent(token, 1, command(position(i32::MAX, 1, 2), 0, 1));
    pending.push(boundary).map_err(show)?;
    let mut work = credits(1);
    assert!(matches!(
        pending.advance(&actors, &registry, &mut owner, REACH, &mut work),
        Err(BoundBlockDispatchError::Interaction(
            InteractionError::Boundary
        ))
    ));
    assert_eq!(pending.pending(), &[boundary]);
    assert_eq!(work, credits(1));
    pending.cancel_all();
    assert_eq!(
        (
            pending.step(),
            owner.session().step(),
            owner.pending_count()
        ),
        (0, 0, 0)
    );
    let second = FixtureRoot::new()?;
    let mut narrow = second.owner(7, 0)?;
    pending.push(request).map_err(show)?;
    assert!(matches!(
        pending.advance(&actors, &registry, &mut narrow, REACH, &mut work),
        Err(BoundBlockDispatchError::Interaction(
            InteractionError::Session(_)
        ))
    ));
    assert_eq!(pending.pending(), &[request]);
    assert_eq!(work, credits(1));
    assert_eq!(narrow.session().step(), 0);
    Ok(())
}

#[test]
fn unavailable_actor_and_exact_signed_reach_use_original_resident_policy() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(14, 8)?;
    let mut actors = Actors::new(ACTOR_LIMITS).map_err(show)?;
    let absent = actors.admit(actor(position(-1, 1, 2))?).map_err(show)?;
    let mut registry = bindings()?;
    let token = registry.grant(&actors, KEY, absent).map_err(show)?;
    let mut pending = queue(1)?;
    pending
        .push(intent(token, 0, command(position(0, 1, 2), 0, 1)))
        .map_err(show)?;
    let mut work = credits(1);
    assert!(matches!(
        pending
            .advance(&actors, &registry, &mut owner, REACH, &mut work)
            .map_err(show)?[0]
            .result,
        Err(BoundBlockError::Authority(
            BlockAuthorityError::ActorUnavailable(_)
        ))
    ));
    owner
        .cancel_all_and_session()
        .session
        .create_empty(ChunkPos { x: -1, z: 0 }, BlockState(0))
        .map_err(show)?;
    pending
        .push(intent(token, 0, command(position(0, 1, 2), 0, 1)))
        .map_err(show)?;
    let mut work = credits(1);
    assert!(
        pending
            .advance(
                &actors,
                &registry,
                &mut owner,
                BlockReachPolicy {
                    maximum_distance_cells: 1
                },
                &mut work
            )
            .map_err(show)?[0]
            .result
            .is_ok()
    );
    registry.revoke(token).map_err(show)?;
    actors.retire(absent).map_err(show)?;
    let low = actors
        .admit(actor(position(0, i32::MIN, 2))?)
        .map_err(show)?;
    let token = registry.grant(&actors, KEY, low).map_err(show)?;
    let target = position(0, i32::MAX - 1, 2);
    pending
        .push(intent(token, 0, command(target, 0, 1)))
        .map_err(show)?;
    let mut work = credits(1);
    assert!(matches!(
        pending
            .advance(
                &actors,
                &registry,
                &mut owner,
                BlockReachPolicy {
                    maximum_distance_cells: u32::MAX - 2
                },
                &mut work
            )
            .map_err(show)?[0]
            .result,
        Err(BoundBlockError::Authority(BlockAuthorityError::OutOfReach))
    ));
    pending
        .push(intent(token, 0, command(target, 0, 1)))
        .map_err(show)?;
    let mut work = credits(1);
    assert!(
        pending
            .advance(
                &actors,
                &registry,
                &mut owner,
                BlockReachPolicy {
                    maximum_distance_cells: u32::MAX - 1
                },
                &mut work
            )
            .map_err(show)?[0]
            .result
            .is_ok()
    );
    assert_eq!(owner.session().block(target), Ok(BlockState(1)));
    assert_eq!(owner.session().resident_count(), 2);
    Ok(())
}

#[test]
fn revoked_support_proposal_is_consumed_without_edit_or_extra_notices() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(14, 8)?;
    let p = position(2, 1, 2);
    owner.advance(&[command(p, 0, 1)]).map_err(show)?;
    let mut drain = InteractionWorkCredits {
        notices: 1,
        queries: 2,
        proposals: 1,
    };
    let report = owner
        .drain(
            1,
            SupportPolicy {
                dependent_state: BlockState(1),
                required_support_state: BlockState(9),
                replacement_state: BlockState(0),
            },
            &mut drain,
        )
        .map_err(show)?;
    let proposal = match report.outcomes[0].result {
        Ok(SupportEvaluation::Proposal(command)) => command,
        other => return Err(show(other)),
    };
    let mut actors = Actors::new(ACTOR_LIMITS).map_err(show)?;
    let handle = actors.admit(actor(p)?).map_err(show)?;
    let mut registry = bindings()?;
    let token = registry.grant(&actors, KEY, handle).map_err(show)?;
    let mut pending = queue(1)?;
    pending.push(intent(token, 0, proposal)).map_err(show)?;
    registry.revoke(token).map_err(show)?;
    let mut work = credits(1);
    let result = pending
        .advance(&actors, &registry, &mut owner, REACH, &mut work)
        .map_err(show)?;
    assert!(matches!(
        result[0].result,
        Err(BoundBlockError::Authority(_))
    ));
    assert_eq!(owner.session().block(p), Ok(BlockState(1)));
    assert_eq!((owner.session().step(), owner.pending_count()), (1, 6));
    assert_eq!(work, credits(0));
    assert!(pending.is_empty());
    Ok(())
}

#[test]
fn zero_capacity_full_cancellation_and_empty_dispatch_have_explicit_custody() -> Result<(), String>
{
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(14, 8)?;
    let mut actors = Actors::new(ACTOR_LIMITS).map_err(show)?;
    let handle = actors.admit(actor(position(2, 1, 2))?).map_err(show)?;
    let mut registry = bindings()?;
    let token = registry.grant(&actors, KEY, handle).map_err(show)?;
    let request = intent(token, 0, command(position(2, 1, 2), 0, 1));
    let mut zero = queue(0)?;
    assert!(matches!(
        zero.push(request),
        Err(QueueError::Full { maximum: 0 })
    ));
    let mut work = credits(0);
    assert!(
        zero.advance(&actors, &registry, &mut owner, REACH, &mut work)
            .map_err(show)?
            .is_empty()
    );
    assert_eq!((zero.step(), owner.session().step()), (1, 0));
    let mut blocked = BoundBlockIntentQueue::new(BoundBlockLimits {
        maximum_intents: 1,
        maximum_intents_per_dispatch: 0,
    })
    .map_err(show)?;
    blocked.push(request).map_err(show)?;
    let mut work = credits(1);
    assert!(matches!(
        blocked.advance(&actors, &registry, &mut owner, REACH, &mut work),
        Err(BoundBlockDispatchError::TooManyIntents)
    ));
    assert_eq!(blocked.pending(), &[request]);
    assert_eq!(work, credits(1));
    let mut pending = queue(1)?;
    pending.push(request).map_err(show)?;
    assert!(matches!(
        pending.push(request),
        Err(QueueError::Full { maximum: 1 })
    ));
    assert_eq!(pending.cancel_all(), 1);
    assert_eq!(pending.cancel_all(), 0);
    assert_eq!(
        owner.session().block(request.command.position),
        Ok(BlockState(0))
    );
    pending.push(request).map_err(show)?;
    let mut work = credits(1);
    pending
        .advance(&actors, &registry, &mut owner, REACH, &mut work)
        .map_err(show)?;
    assert_eq!(pending.cancel_all(), 0);
    assert_eq!(
        owner.session().block(request.command.position),
        Ok(BlockState(1))
    );
    assert_eq!(owner.pending_count(), 7);
    Ok(())
}

#[test]
fn mixed_revoked_and_live_intents_keep_original_indices_in_one_filtered_step() -> Result<(), String>
{
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(21, 8)?;
    let p = position(2, 1, 2);
    let mut actors = Actors::new(ActorLimits {
        maximum_actors: 2,
        ..ACTOR_LIMITS
    })
    .map_err(show)?;
    let live_actor = actors.admit(actor(p)?).map_err(show)?;
    let revoked_actor = actors.admit(actor(p)?).map_err(show)?;
    let mut registry = Bindings::new(BindingLimits {
        maximum_bindings: 2,
    })
    .map_err(show)?;
    let live = registry.grant(&actors, KEY, live_actor).map_err(show)?;
    let revoked = registry
        .grant(&actors, HostPlayerKey([4; 16]), revoked_actor)
        .map_err(show)?;
    let mut pending = queue(3)?;
    pending
        .push(intent(live, 0, command(p, 0, 1)))
        .map_err(show)?;
    pending
        .push(intent(revoked, 0, command(p, 0, 7)))
        .map_err(show)?;
    pending
        .push(intent(live, 0, command(p, 1, 2)))
        .map_err(show)?;
    registry.revoke(revoked).map_err(show)?;
    let mut work = credits(3);
    let result = pending
        .advance(&actors, &registry, &mut owner, REACH, &mut work)
        .map_err(show)?;
    assert_eq!(result.len(), 3);
    for (index, outcome) in result.iter().enumerate() {
        assert_eq!(
            (outcome.index, outcome.dispatch_step, outcome.world_step),
            (index, 1, 1)
        );
    }
    assert!(matches!(
        result[0].result.as_ref().map(|event| event.outcome),
        Ok(BlockOutcome::Applied {
            previous: BlockState(0),
            current: BlockState(1)
        })
    ));
    assert!(matches!(
        result[1].result,
        Err(BoundBlockError::Authority(BlockAuthorityError::Binding(
            BindingError::InvalidHandle
        )))
    ));
    assert!(matches!(
        result[2].result.as_ref().map(|event| event.outcome),
        Ok(BlockOutcome::Applied {
            previous: BlockState(1),
            current: BlockState(2)
        })
    ));
    assert_eq!(owner.session().block(p), Ok(BlockState(2)));
    assert_eq!(owner.pending_count(), 14);
    assert_eq!(actors.view(live_actor).map_err(show)?.revision, 0);
    assert_eq!(actors.view(revoked_actor).map_err(show)?.revision, 0);
    assert_eq!(work, credits(0));
    assert!(pending.is_empty());
    Ok(())
}
