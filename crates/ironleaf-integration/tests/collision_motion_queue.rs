//! Independent original whole-body motion fixture source; never execute here.
use ironleaf_integration::{
    actor_sweep::*,
    actors::{ActorHandle, ActorLimits, ActorState, Actors},
    bindings::{BindingError, BindingLimits, BindingToken, Bindings, HostPlayerKey},
    block_selection::*,
    body_collision_motion::*,
    body_motion::*,
    body_sweep::*,
    collision_motion_queue::*,
    occupancy::*,
    resident_interactions::*,
    session::{SessionLimits, WorldSession},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    BlockCommand,
    inventory::{Inventory, ItemId, Stack},
    movement::MotionDelta,
};
use ironleaf_storage::{RecordLimits, host::HostStore};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
const ORIGIN: BlockPos = BlockPos { x: 2, y: 1, z: 2 };
const ANCHOR: BlockPos = BlockPos { x: 4, y: 1, z: 2 };
const TARGET: BlockPos = BlockPos { x: 3, y: 1, z: 2 };
const CHUNK: ChunkPos = ChunkPos { x: 0, z: 0 };
static NEXT_ROOT: AtomicU64 = AtomicU64::new(1);
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn command(position: BlockPos, expected: u32, replacement: u32) -> BlockCommand {
    BlockCommand {
        position,
        expected: BlockState(expected),
        replacement: BlockState(replacement),
    }
}
fn catalog() -> Result<ShapeCatalog, String> {
    ShapeCatalog::new(
        &[
            ShapeEntry {
                state: BlockState(0),
                boxes: &[],
            },
            ShapeEntry {
                state: BlockState(1),
                boxes: &[LocalBox {
                    min: [0; 3],
                    max: [1024; 3],
                }],
            },
            ShapeEntry {
                state: BlockState(2),
                boxes: &[],
            },
        ],
        CatalogLimits {
            maximum_entries: 3,
            maximum_boxes_per_state: 1,
        },
    )
    .map_err(show)
}
fn authority(position: BlockPos) -> Result<(Actors, Bindings, ActorHandle, BindingToken), String> {
    let mut actors = Actors::new(ActorLimits {
        maximum_actors: 2,
        maximum_inventory_slots: 2,
        maximum_stack_count: 10,
    })
    .map_err(show)?;
    let mut inventory = Inventory::new(2, 2, 10).map_err(show)?;
    inventory
        .set_slot(0, Some(Stack::new(ItemId(7), 2).map_err(show)?))
        .map_err(show)?;
    let handle = actors
        .admit(ActorState {
            position,
            inventory,
        })
        .map_err(show)?;
    let mut bindings = Bindings::new(BindingLimits {
        maximum_bindings: 1,
    })
    .map_err(show)?;
    let token = bindings
        .grant(&actors, HostPlayerKey([8; 16]), handle)
        .map_err(show)?;
    Ok((actors, bindings, handle, token))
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
            let id = NEXT_ROOT
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
                .map_err(show)?;
            let path = parent.join(format!(
                "ironleaf-collision-queue-m37-{}-{id}",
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
    fn owner(&self, notices: usize) -> Result<ResidentInteractions, String> {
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
                maximum_commands_per_step: 8,
            },
        )
        .map_err(show)?;
        session.create_empty(CHUNK, BlockState(0)).map_err(show)?;
        session.apply_step(&[command(ANCHOR, 0, 1)]).map_err(show)?;
        ResidentInteractions::new(
            session,
            InteractionLimits {
                maximum_commands_per_advance: 8,
                maximum_pending_notices: notices,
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

const INNER: BodyBox = BodyBox {
    min: [256; 3],
    max: [768; 3],
};
fn limits() -> SweepLimits {
    SweepLimits {
        maximum_distance_cells: 64,
        maximum_candidate_cells: 4096,
        maximum_box_pairs: 262144,
    }
}
fn policy() -> BodyMotionPolicy {
    BodyMotionPolicy {
        touch: TouchPolicy::Allows,
        limits: limits(),
    }
}
fn intent(token: BindingToken, delta: MotionDelta) -> BodyMotionIntent {
    BodyMotionIntent {
        token,
        expected_actor_revision: 0,
        delta,
    }
}
fn make_session(root: &FixtureRoot) -> Result<WorldSession, String> {
    root.owner(0)?.finish().map_err(show)
}
fn motion_work() -> BodyMotionWork {
    BodyMotionWork {
        actor_queries: 2,
        sweep: SweepCredits {
            cells: 8196,
            box_pairs: 524288,
        },
    }
}

fn batch_limits() -> CollisionBatchLimits {
    CollisionBatchLimits {
        maximum_authority_queries: 768,
        maximum_world_cells: 65536,
        maximum_world_pairs: 1048576,
        maximum_actor_slots: 65536,
        maximum_actor_pairs: 262144,
    }
}
fn queue(pending: usize, dispatch: usize) -> Result<CollisionMotionQueue, String> {
    CollisionMotionQueue::new(
        CollisionMotionQueueLimits {
            maximum_pending: pending,
            maximum_per_dispatch: dispatch,
        },
        batch_limits(),
    )
    .map_err(show)
}
fn collision_policy() -> BodyCollisionMotionPolicy {
    BodyCollisionMotionPolicy {
        motion: policy(),
        actors: ActorSweepLimits {
            maximum_distance_cells: 64,
            maximum_slots: 4096,
            maximum_box_pairs: 16384,
        },
    }
}
fn pooled(n: usize) -> BodyCollisionMotionWork {
    let mut motion = motion_work();
    motion.actor_queries = 3 * n;
    motion.sweep = SweepCredits {
        cells: 8 * n,
        box_pairs: 4 * n,
    };
    BodyCollisionMotionWork {
        motion,
        actors: ActorSweepCredits {
            slots: 4 * n,
            box_pairs: 2 * n,
        },
    }
}
fn make_bodies(handles: &[ActorHandle], empty: bool) -> Result<BodyCatalog, String> {
    if handles.len() != 2 {
        return Err("fixture needs two bodies".into());
    }
    let boxes = if empty { &[][..] } else { &[INNER][..] };
    BodyCatalog::new(
        &[
            BodyEntry {
                handle: handles[0],
                boxes,
            },
            BodyEntry {
                handle: handles[1],
                boxes,
            },
        ],
        BodyCatalogLimits {
            maximum_entries: 2,
            maximum_boxes_per_actor: 1,
        },
    )
    .map_err(show)
}
fn pair(
    other: BlockPos,
) -> Result<(Actors, Bindings, [ActorHandle; 2], [BindingToken; 2]), String> {
    let mut actors = Actors::new(ActorLimits {
        maximum_actors: 2,
        maximum_inventory_slots: 2,
        maximum_stack_count: 10,
    })
    .map_err(show)?;
    let mut bindings = Bindings::new(BindingLimits {
        maximum_bindings: 2,
    })
    .map_err(show)?;
    let mut admit = |position, player| -> Result<(ActorHandle, BindingToken), String> {
        let mut inventory = Inventory::new(2, 2, 10).map_err(show)?;
        inventory
            .set_slot(0, Some(Stack::new(ItemId(7), 2).map_err(show)?))
            .map_err(show)?;
        let handle = actors
            .admit(ActorState {
                position,
                inventory,
            })
            .map_err(show)?;
        let token = bindings
            .grant(&actors, HostPlayerKey([player; 16]), handle)
            .map_err(show)?;
        Ok((handle, token))
    };
    let (a, ta) = admit(ORIGIN, 8)?;
    let (b, tb) = admit(other, 9)?;
    Ok((actors, bindings, [a, b], [ta, tb]))
}
fn second(token: BindingToken) -> BodyMotionIntent {
    BodyMotionIntent {
        expected_actor_revision: 1,
        ..intent(token, MotionDelta { x: 0, y: 0, z: 1 })
    }
}

#[test]
fn same_actor_exact_successor_requests_commit_serially_and_share_every_ledger() -> Result<(), String>
{
    let root = FixtureRoot::new()?;
    let session = make_session(&root)?;
    let catalog = catalog()?;
    let (mut actors, bindings, handles, tokens) = pair(BlockPos { x: 8, ..ORIGIN })?;
    let bodies = make_bodies(&handles, false)?;
    let initial = actors.change_revision();
    let inventory = actors.view(handles[0]).map_err(show)?.inventory.clone();
    let mut queue = queue(2, 2)?;
    let first = intent(tokens[0], MotionDelta { x: 1, y: 0, z: 0 });
    let second = second(tokens[0]);
    queue.push(first).map_err(show)?;
    queue.push(second).map_err(show)?;
    let mut credits = CollisionDispatchCredits { requests: 2 };
    let mut work = pooled(2);
    let rows = queue
        .advance(
            &mut actors,
            &bindings,
            &session,
            &catalog,
            &bodies,
            collision_policy(),
            &mut credits,
            &mut work,
        )
        .map_err(show)?;
    assert!(rows.iter().all(|row| row.result.is_ok()));
    assert_eq!((rows[0].intent, rows[1].intent), (first, second));
    assert_eq!(
        (
            rows[0].index,
            rows[1].index,
            rows[0].dispatch_step,
            rows[1].dispatch_step
        ),
        (0, 1, 1, 1)
    );
    assert_eq!(
        (rows[0].actor_change_revision, rows[1].actor_change_revision),
        (initial + 1, initial + 2)
    );
    assert_eq!((rows[0].world_step, rows[1].world_step), (1, 1));
    assert_eq!(
        (
            actors.view(handles[0]).map_err(show)?.position,
            actors.view(handles[0]).map_err(show)?.revision
        ),
        (BlockPos { z: 3, ..TARGET }, 2)
    );
    assert_eq!(actors.view(handles[0]).map_err(show)?.inventory, &inventory);
    assert_eq!(session.block(TARGET), Ok(BlockState(0)));
    assert_eq!(work, pooled(0));
    assert_eq!((queue.step(), queue.len(), credits.requests), (1, 0, 0));
    Ok(())
}

#[test]
fn later_actor_path_collides_against_earlier_committed_position() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = make_session(&root)?;
    let catalog = catalog()?;
    let other = BlockPos { x: 3, y: 1, z: 3 };
    let (mut actors, bindings, handles, tokens) = pair(other)?;
    let bodies = make_bodies(&handles, false)?;
    let mut queue = queue(2, 2)?;
    queue
        .push(intent(tokens[0], MotionDelta { x: 1, y: 0, z: 0 }))
        .map_err(show)?;
    let last = intent(tokens[1], MotionDelta { x: 0, y: 0, z: -1 });
    queue.push(last).map_err(show)?;
    let mut credits = CollisionDispatchCredits { requests: 2 };
    let mut work = pooled(2);
    let rows = queue
        .advance(
            &mut actors,
            &bindings,
            &session,
            &catalog,
            &bodies,
            collision_policy(),
            &mut credits,
            &mut work,
        )
        .map_err(show)?;
    assert!(rows[0].result.is_ok());
    let hit = match &rows[1].result {
        Err(CollisionAttemptError::Proposal(BodyCollisionMotionError::Actors(
            ActorSweepError::Blocked(hit),
        ))) => hit,
        result => {
            return Err(format!(
                "expected collision against committed actor: {result:?}"
            ));
        }
    };
    assert_eq!(hit.handle, handles[0]);
    assert_eq!((hit.time.numerator(), hit.time.denominator()), (1, 2));
    assert_eq!((rows[1].index, rows[1].intent), (1, last));
    assert_eq!(rows[0].actor_change_revision, rows[1].actor_change_revision);
    assert_eq!(actors.view(handles[0]).map_err(show)?.position, TARGET);
    assert_eq!(actors.view(handles[1]).map_err(show)?.position, other);
    assert_eq!(
        (
            actors.view(handles[1]).map_err(show)?.revision,
            queue.len(),
            credits.requests
        ),
        (0, 0, 0)
    );
    Ok(())
}

#[test]
fn stale_supplied_revision_is_never_rebased_after_success() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = make_session(&root)?;
    let catalog = catalog()?;
    let (mut actors, bindings, handles, tokens) = pair(BlockPos { x: 8, ..ORIGIN })?;
    let bodies = make_bodies(&handles, false)?;
    let mut queue = queue(2, 2)?;
    queue
        .push(intent(tokens[0], MotionDelta { x: 1, y: 0, z: 0 }))
        .map_err(show)?;
    let stale = intent(tokens[0], MotionDelta { x: 0, y: 0, z: 1 });
    queue.push(stale).map_err(show)?;
    let mut credits = CollisionDispatchCredits { requests: 2 };
    let mut work = pooled(2);
    let rows = queue
        .advance(
            &mut actors,
            &bindings,
            &session,
            &catalog,
            &bodies,
            collision_policy(),
            &mut credits,
            &mut work,
        )
        .map_err(show)?;
    assert!(rows[0].result.is_ok());
    assert!(matches!(
        rows[1].result,
        Err(CollisionAttemptError::Proposal(
            BodyCollisionMotionError::Motion(BodyMotionError::Actor(
                ironleaf_integration::actors::ActorError::RevisionMismatch {
                    expected: 0,
                    actual: 1
                }
            ))
        ))
    ));
    assert_eq!(rows[1].intent, stale);
    assert_eq!(actors.view(handles[0]).map_err(show)?.position, TARGET);
    assert_eq!(
        work.actors,
        ActorSweepCredits {
            slots: 4,
            box_pairs: 2
        }
    );
    assert_eq!(
        work.motion.sweep,
        SweepCredits {
            cells: 8,
            box_pairs: 4
        }
    );
    Ok(())
}

#[test]
fn shared_authority_world_and_actor_exhaustion_preserves_success_and_late_action_custody()
-> Result<(), String> {
    let catalog = catalog()?;
    for kind in 0..3 {
        let root = FixtureRoot::new()?;
        let session = make_session(&root)?;
        let (mut actors, bindings, handles, tokens) = pair(BlockPos { x: 8, ..ORIGIN })?;
        let bodies = make_bodies(&handles, false)?;
        let mut queue = queue(2, 2)?;
        queue
            .push(intent(tokens[0], MotionDelta { x: 1, y: 0, z: 0 }))
            .map_err(show)?;
        queue.push(second(tokens[0])).map_err(show)?;
        let mut credits = CollisionDispatchCredits { requests: 2 };
        let mut work = pooled(2);
        match kind {
            0 => work.motion.actor_queries = 5,
            1 => work.motion.sweep.cells = 12,
            _ => work.actors.slots = 6,
        }
        let mut rows = queue
            .advance(
                &mut actors,
                &bindings,
                &session,
                &catalog,
                &bodies,
                collision_policy(),
                &mut credits,
                &mut work,
            )
            .map_err(show)?;
        assert!(rows[0].result.is_ok());
        let row = rows.pop().ok_or("missing failed action")?;
        let failure = match row.result {
            Err(CollisionAttemptError::Action(failure)) => failure,
            _ => return Err("expected retained action proposal".into()),
        };
        assert!(matches!(
            (kind, failure.error),
            (
                0,
                BodyCollisionMotionError::Motion(BodyMotionError::WorkLimit)
            ) | (
                1,
                BodyCollisionMotionError::Motion(BodyMotionError::Sweep(SweepError::WorkLimit))
            ) | (
                2,
                BodyCollisionMotionError::Actors(ActorSweepError::WorkLimit)
            )
        ));
        assert_eq!(
            (
                queue.len(),
                credits.requests,
                actors.view(handles[0]).map_err(show)?.position
            ),
            (0, 0, TARGET)
        );
        assert_eq!(row.intent, second(tokens[0]));
        let mut retry = pooled(1);
        failure
            .proposal
            .apply(&mut actors, &bindings, &session, &mut retry)
            .map_err(show)?;
        assert_eq!(
            (
                actors.view(handles[0]).map_err(show)?.position,
                actors.view(handles[0]).map_err(show)?.revision
            ),
            (BlockPos { z: 3, ..TARGET }, 2)
        );
    }
    Ok(())
}

#[test]
fn whole_count_invalid_incoming_pools_and_request_credit_refusals_preserve_fifo()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = make_session(&root)?;
    let catalog = catalog()?;
    let (mut actors, bindings, handles, tokens) = pair(BlockPos { x: 8, ..ORIGIN })?;
    let bodies = make_bodies(&handles, false)?;
    for kind in 0..7 {
        let mut queue = queue(1, if kind == 0 { 0 } else { 1 })?;
        let request = intent(tokens[0], MotionDelta { x: 1, y: 0, z: 0 });
        queue.push(request).map_err(show)?;
        let mut credits = CollisionDispatchCredits {
            requests: if kind == 6 { 0 } else { 1 },
        };
        let mut work = pooled(1);
        match kind {
            1 => work.motion.actor_queries = 769,
            2 => work.motion.sweep.cells = 65537,
            3 => work.motion.sweep.box_pairs = 1048577,
            4 => work.actors.slots = 65537,
            5 => work.actors.box_pairs = 262145,
            _ => (),
        }
        let before = (work, credits);
        let result = queue.advance(
            &mut actors,
            &bindings,
            &session,
            &catalog,
            &bodies,
            collision_policy(),
            &mut credits,
            &mut work,
        );
        assert!(matches!(
            (kind, result),
            (0, Err(CollisionDispatchError::TooManyRequests))
                | (1..=5, Err(CollisionDispatchError::InvalidWork))
                | (6, Err(CollisionDispatchError::WorkLimit))
        ));
        assert_eq!(queue.pending(), &[request]);
        assert_eq!(queue.step(), 0);
        assert_eq!((work, credits), before);
    }
    assert_eq!(
        (
            actors.view(handles[0]).map_err(show)?.position,
            session.step()
        ),
        (ORIGIN, 1)
    );
    Ok(())
}

#[test]
fn hard_construction_caps_cancellation_drain_and_empty_dispatch_are_explicit() -> Result<(), String>
{
    for kind in 0..7 {
        let mut limits = CollisionMotionQueueLimits {
            maximum_pending: 1,
            maximum_per_dispatch: 1,
        };
        let mut batch = batch_limits();
        match kind {
            0 => limits.maximum_pending = 257,
            1 => limits.maximum_per_dispatch = 257,
            2 => batch.maximum_authority_queries = 769,
            3 => batch.maximum_world_cells = 65537,
            4 => batch.maximum_world_pairs = 1048577,
            5 => batch.maximum_actor_slots = 65537,
            _ => batch.maximum_actor_pairs = 262145,
        }
        assert!(matches!(
            CollisionMotionQueue::new(limits, batch),
            Err(CollisionQueueBuildError::InvalidLimits)
        ));
    }
    let root = FixtureRoot::new()?;
    let session = make_session(&root)?;
    let catalog = catalog()?;
    let (mut actors, bindings, handles, tokens) = pair(BlockPos { x: 8, ..ORIGIN })?;
    let bodies = make_bodies(&handles, false)?;
    let first = intent(tokens[0], MotionDelta { x: 1, y: 0, z: 0 });
    let second = second(tokens[0]);
    let mut queue = queue(2, 2)?;
    queue.push(first).map_err(show)?;
    queue.push(second).map_err(show)?;
    assert!(matches!(
        queue.push(first),
        Err(ironleaf_sim::QueueError::Full { maximum: 2 })
    ));
    {
        let mut cancelled = queue.cancel_all();
        assert_eq!(cancelled.next(), Some(first));
    } // Drop cancels second, no owner effect.
    assert!(queue.is_empty());
    assert_eq!(queue.step(), 0);
    queue.push(second).map_err(show)?;
    let cancelled: Vec<_> = queue.cancel_all().collect();
    assert_eq!(cancelled, vec![second]);
    let mut credits = CollisionDispatchCredits { requests: 0 };
    let mut work = pooled(0);
    work.motion.actor_queries = 769;
    let before = work;
    assert!(matches!(
        queue.advance(
            &mut actors,
            &bindings,
            &session,
            &catalog,
            &bodies,
            collision_policy(),
            &mut credits,
            &mut work
        ),
        Err(CollisionDispatchError::InvalidWork)
    ));
    assert_eq!(work, before);
    assert_eq!(queue.step(), 0);
    work = pooled(0);
    assert!(
        queue
            .advance(
                &mut actors,
                &bindings,
                &session,
                &catalog,
                &bodies,
                collision_policy(),
                &mut credits,
                &mut work
            )
            .map_err(show)?
            .is_empty()
    );
    assert_eq!(queue.step(), 1);
    assert_eq!(actors.view(handles[0]).map_err(show)?.position, ORIGIN);
    let mut zero = CollisionMotionQueue::new(
        CollisionMotionQueueLimits {
            maximum_pending: 0,
            maximum_per_dispatch: 0,
        },
        batch_limits(),
    )
    .map_err(show)?;
    assert!(zero.push(first).is_err());
    Ok(())
}

#[test]
fn revoked_request_consumes_admitted_row_but_later_live_request_can_commit() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = make_session(&root)?;
    let catalog = catalog()?;
    let (mut actors, mut bindings, handle, old) = authority(ORIGIN)?;
    let bodies = BodyCatalog::new(
        &[BodyEntry {
            handle,
            boxes: &[INNER],
        }],
        BodyCatalogLimits {
            maximum_entries: 1,
            maximum_boxes_per_actor: 1,
        },
    )
    .map_err(show)?;
    bindings.revoke(old).map_err(show)?;
    let live = bindings
        .grant(&actors, HostPlayerKey([8; 16]), handle)
        .map_err(show)?;
    let mut queue = queue(2, 2)?;
    let stale = intent(old, MotionDelta { x: 1, y: 0, z: 0 });
    let fresh = intent(live, MotionDelta { x: 1, y: 0, z: 0 });
    queue.push(stale).map_err(show)?;
    queue.push(fresh).map_err(show)?;
    let mut credits = CollisionDispatchCredits { requests: 2 };
    let mut work = pooled(2);
    let rows = queue
        .advance(
            &mut actors,
            &bindings,
            &session,
            &catalog,
            &bodies,
            collision_policy(),
            &mut credits,
            &mut work,
        )
        .map_err(show)?;
    assert!(matches!(
        rows[0].result,
        Err(CollisionAttemptError::Proposal(
            BodyCollisionMotionError::Motion(BodyMotionError::Binding(BindingError::InvalidHandle))
        ))
    ));
    assert!(rows[1].result.is_ok());
    assert_eq!((rows[0].intent, rows[1].intent), (stale, fresh));
    assert_eq!((rows[0].index, rows[1].index), (0, 1));
    assert_eq!(actors.view(handle).map_err(show)?.position, TARGET);
    assert_eq!((queue.len(), credits.requests), (0, 0));
    Ok(())
}

#[test]
fn accepted_zero_motion_requests_advance_exact_revisions_and_conserve_empty_body_work()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = make_session(&root)?;
    let catalog = catalog()?;
    let (mut actors, bindings, handles, tokens) = pair(BlockPos { x: 8, ..ORIGIN })?;
    let bodies = make_bodies(&handles, true)?;
    let initial = actors.change_revision();
    let inventory = actors.view(handles[0]).map_err(show)?.inventory.clone();
    let mut queue = queue(2, 2)?;
    let zero = intent(tokens[0], MotionDelta { x: 0, y: 0, z: 0 });
    queue.push(zero).map_err(show)?;
    queue
        .push(BodyMotionIntent {
            expected_actor_revision: 1,
            ..zero
        })
        .map_err(show)?;
    let mut credits = CollisionDispatchCredits { requests: 2 };
    let mut work = pooled(2);
    work.motion.sweep = SweepCredits {
        cells: 8,
        box_pairs: 0,
    };
    work.actors.box_pairs = 0;
    let rows = queue
        .advance(
            &mut actors,
            &bindings,
            &session,
            &catalog,
            &bodies,
            collision_policy(),
            &mut credits,
            &mut work,
        )
        .map_err(show)?;
    assert!(rows.iter().all(|row| row.result.is_ok()));
    assert_eq!(
        (rows[0].actor_change_revision, rows[1].actor_change_revision),
        (initial + 1, initial + 2)
    );
    assert_eq!(
        (
            actors.view(handles[0]).map_err(show)?.position,
            actors.view(handles[0]).map_err(show)?.revision
        ),
        (ORIGIN, 2)
    );
    assert_eq!(actors.view(handles[0]).map_err(show)?.inventory, &inventory);
    assert_eq!(work, pooled(0));
    assert_eq!(session.step(), 1);
    Ok(())
}
