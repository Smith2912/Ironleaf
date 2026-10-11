//! Independent original whole-body motion fixture source; never execute here.
use ironleaf_integration::{
    actor_intents::{ActorIntent, IntentParseError},
    actor_sweep::*,
    actors::{ActorHandle, ActorLimits, ActorState, Actors},
    bindings::{BindingError, BindingLimits, BindingToken, Bindings, HostPlayerKey},
    block_selection::*,
    body_actor_frame::*,
    body_actor_intents::*,
    body_collision_motion::*,
    body_motion::*,
    body_sweep::*,
    bound_actor_intents::BoundIntent,
    collision_motion_queue::*,
    occupancy::*,
    resident_interactions::*,
    session::{SessionLimits, WorldSession},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    BlockCommand,
    inventory::{Inventory, InventoryError, ItemId, Stack},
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
                "ironleaf-body-intents-m38-{}-{id}",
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
fn intent(token: BindingToken, delta: MotionDelta) -> BoundIntent {
    BoundIntent {
        token,
        expected_revision: 0,
        intent: ActorIntent::Move(delta),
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
fn queue(pending: usize, dispatch: usize) -> Result<BodyActorIntentQueue, String> {
    BodyActorIntentQueue::new(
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

fn moved(token: BindingToken, revision: u64, delta: MotionDelta) -> BoundIntent {
    BoundIntent {
        expected_revision: revision,
        ..intent(token, delta)
    }
}
fn transfer(token: BindingToken, revision: u64, count: u32) -> BoundIntent {
    BoundIntent {
        token,
        expected_revision: revision,
        intent: ActorIntent::Transfer {
            source: 0,
            destination: 1,
            count,
        },
    }
}
const FRAME: [u8; 15] = [14, 2, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0];
const FRAME_LIMITS: ironleaf_wire::frame::FrameLimits = ironleaf_wire::frame::FrameLimits {
    maximum_body_bytes: 64,
    maximum_length_prefix_bytes: 3,
};

#[test]
fn move_transfer_move_serial_successors_share_work_and_preserve_world() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = make_session(&root)?;
    let catalog = catalog()?;
    let (mut actors, bindings, handles, tokens) = pair(BlockPos { x: 8, ..ORIGIN })?;
    let bodies = make_bodies(&handles, false)?;
    let initial = actors.change_revision();
    let requests = [
        intent(tokens[0], MotionDelta { x: 1, y: 0, z: 0 }),
        transfer(tokens[0], 1, 1),
        moved(tokens[0], 2, MotionDelta { x: 0, y: 0, z: 1 }),
    ];
    let mut queue = queue(3, 3)?;
    for request in requests {
        queue.push(request).map_err(show)?;
    }
    let mut credits = CollisionDispatchCredits { requests: 3 };
    let mut work = pooled(2);
    work.motion.actor_queries += 1;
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
    assert!(matches!(rows[0].result, Ok(BodyActorOutcome::Moved(_))));
    assert!(matches!(
        rows[1].result,
        Ok(BodyActorOutcome::Transferred(_))
    ));
    assert!(matches!(rows[2].result, Ok(BodyActorOutcome::Moved(_))));
    for (index, row) in rows.iter().enumerate() {
        assert_eq!(row.intent, requests[index]);
        assert_eq!(
            (row.index, row.dispatch_step, row.world_step),
            (index, 1, 1)
        );
        assert_eq!(row.actor_change_revision, initial + index as u64 + 1);
    }
    let view = actors.view(handles[0]).map_err(show)?;
    assert_eq!(
        (view.position, view.revision),
        (BlockPos { x: 3, y: 1, z: 3 }, 3)
    );
    assert_eq!(
        view.inventory.slots()[0],
        Some(Stack::new(ItemId(7), 1).map_err(show)?)
    );
    assert_eq!(
        view.inventory.slots()[1],
        Some(Stack::new(ItemId(7), 1).map_err(show)?)
    );
    assert_eq!(session.block(TARGET), Ok(BlockState(0)));
    assert_eq!(work, pooled(0));
    assert_eq!(credits.requests, 0);
    assert!(queue.is_empty());
    assert_eq!(queue.step(), 1);
    Ok(())
}

#[test]
fn committed_transfer_survives_stale_move_and_later_actor_collision() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = make_session(&root)?;
    let catalog = catalog()?;
    let (mut actors, bindings, handles, tokens) = pair(TARGET)?;
    let bodies = make_bodies(&handles, false)?;
    let initial = actors.change_revision();
    let requests = [
        transfer(tokens[0], 0, 1),
        intent(tokens[0], MotionDelta { x: 1, y: 0, z: 0 }),
        moved(tokens[0], 1, MotionDelta { x: 1, y: 0, z: 0 }),
    ];
    let mut queue = queue(3, 3)?;
    for r in requests {
        queue.push(r).map_err(show)?;
    }
    let mut credits = CollisionDispatchCredits { requests: 3 };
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
        Ok(BodyActorOutcome::Transferred(_))
    ));
    assert!(matches!(
        rows[1].result,
        Err(BodyActorAttemptError::Motion(
            CollisionAttemptError::Proposal(BodyCollisionMotionError::Motion(
                BodyMotionError::Actor(
                    ironleaf_integration::actors::ActorError::RevisionMismatch {
                        expected: 0,
                        actual: 1
                    }
                )
            ))
        ))
    ));
    match &rows[2].result {
        Err(BodyActorAttemptError::Motion(CollisionAttemptError::Proposal(
            BodyCollisionMotionError::Actors(ActorSweepError::Blocked(hit)),
        ))) => {
            assert_eq!(hit.handle, handles[1]);
            assert_eq!((hit.time.numerator(), hit.time.denominator()), (1, 2));
        }
        other => return Err(show(other)),
    }
    assert!(
        rows.iter()
            .all(|r| r.actor_change_revision == initial + 1 && r.world_step == 1)
    );
    let view = actors.view(handles[0]).map_err(show)?;
    assert_eq!((view.position, view.revision), (ORIGIN, 1));
    assert_eq!(
        view.inventory.slots()[1],
        Some(Stack::new(ItemId(7), 1).map_err(show)?)
    );
    assert!(queue.is_empty());
    assert_eq!(credits.requests, 0);
    Ok(())
}

#[test]
fn invalid_transfer_consumes_one_query_but_later_motion_uses_unchanged_revision()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = make_session(&root)?;
    let catalog = catalog()?;
    let (mut actors, bindings, handles, tokens) = pair(BlockPos { x: 8, ..ORIGIN })?;
    let bodies = make_bodies(&handles, false)?;
    let before = actors.view(handles[0]).map_err(show)?.inventory.clone();
    let mut queue = queue(2, 2)?;
    queue.push(transfer(tokens[0], 0, 0)).map_err(show)?;
    queue
        .push(intent(tokens[0], MotionDelta { x: 1, y: 0, z: 0 }))
        .map_err(show)?;
    let mut credits = CollisionDispatchCredits { requests: 2 };
    let mut work = pooled(1);
    work.motion.actor_queries += 1;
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
        Err(BodyActorAttemptError::Actor(
            ironleaf_integration::actors::ActorError::Inventory(InventoryError::ZeroCount)
        ))
    ));
    assert!(matches!(rows[1].result, Ok(BodyActorOutcome::Moved(_))));
    let view = actors.view(handles[0]).map_err(show)?;
    assert_eq!((view.position, view.revision), (TARGET, 1));
    assert_eq!(view.inventory, &before);
    assert_eq!(work, pooled(0));
    assert_eq!(credits.requests, 0);
    Ok(())
}

#[test]
fn mixed_shared_pool_depletion_keeps_transfer_and_returns_retryable_motion() -> Result<(), String> {
    for kind in 0..3 {
        let root = FixtureRoot::new()?;
        let session = make_session(&root)?;
        let catalog = catalog()?;
        let (mut actors, bindings, handles, tokens) = pair(BlockPos { x: 8, ..ORIGIN })?;
        let bodies = make_bodies(&handles, false)?;
        let mut queue = queue(2, 2)?;
        queue.push(transfer(tokens[0], 0, 1)).map_err(show)?;
        let request = moved(tokens[0], 1, MotionDelta { x: 1, y: 0, z: 0 });
        queue.push(request).map_err(show)?;
        let mut credits = CollisionDispatchCredits { requests: 2 };
        let mut work = pooled(1);
        work.motion.actor_queries = 4;
        match kind {
            0 => work.motion.actor_queries = 3,
            1 => work.motion.sweep.cells = 4,
            _ => work.actors.slots = 2,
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
        assert!(matches!(
            rows[0].result,
            Ok(BodyActorOutcome::Transferred(_))
        ));
        let row = rows.pop().ok_or("missing failed row")?;
        assert_eq!(row.intent, request);
        let failure = match row.result {
            Err(BodyActorAttemptError::Motion(CollisionAttemptError::Action(failure))) => failure,
            other => return Err(show(other)),
        };
        match kind {
            0 => assert!(matches!(
                failure.error,
                BodyCollisionMotionError::Motion(BodyMotionError::WorkLimit)
            )),
            1 => assert!(matches!(
                failure.error,
                BodyCollisionMotionError::Motion(BodyMotionError::Sweep(SweepError::WorkLimit))
            )),
            _ => assert!(matches!(
                failure.error,
                BodyCollisionMotionError::Actors(ActorSweepError::WorkLimit)
            )),
        }
        assert!(queue.is_empty());
        assert_eq!(credits.requests, 0);
        let view = actors.view(handles[0]).map_err(show)?;
        assert_eq!((view.position, view.revision), (ORIGIN, 1));
        assert_eq!(
            view.inventory.slots()[1],
            Some(Stack::new(ItemId(7), 1).map_err(show)?)
        );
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
            (TARGET, 2)
        );
    }
    Ok(())
}

#[test]
fn whole_refusal_cancel_revoke_and_empty_dispatch_preserve_external_owners() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = make_session(&root)?;
    let catalog = catalog()?;
    let (mut actors, mut bindings, handles, tokens) = pair(BlockPos { x: 8, ..ORIGIN })?;
    let bodies = make_bodies(&handles, false)?;
    let request = transfer(tokens[0], 0, 1);
    let mut queue = queue(1, 0)?;
    queue.push(request).map_err(show)?;
    let mut credits = CollisionDispatchCredits { requests: 1 };
    let mut work = pooled(1);
    let before = work;
    assert_eq!(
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
            .err(),
        Some(CollisionDispatchError::TooManyRequests)
    );
    assert_eq!(queue.pending(), &[request]);
    assert_eq!((queue.step(), credits.requests), (0, 1));
    assert_eq!(work, before);
    assert_eq!(queue.cancel_all().next(), Some(request));
    assert!(queue.is_empty());
    let mut queue = BodyActorIntentQueue::new(
        CollisionMotionQueueLimits {
            maximum_pending: 1,
            maximum_per_dispatch: 1,
        },
        batch_limits(),
    )
    .map_err(show)?;
    queue.push(request).map_err(show)?;
    work.motion.actor_queries = 769;
    let before = work;
    assert_eq!(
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
            .err(),
        Some(CollisionDispatchError::InvalidWork)
    );
    assert_eq!(work, before);
    assert_eq!(queue.pending(), &[request]);
    assert_eq!(credits.requests, 1);
    work = pooled(0);
    credits.requests = 0;
    assert_eq!(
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
            .err(),
        Some(CollisionDispatchError::WorkLimit)
    );
    bindings.revoke(tokens[0]).map_err(show)?;
    work.motion.actor_queries = 1;
    credits.requests = 1;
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
        Err(BodyActorAttemptError::Binding(BindingError::InvalidHandle))
    ));
    assert_eq!(actors.view(handles[0]).map_err(show)?.revision, 0);
    assert_eq!(actors.view(handles[0]).map_err(show)?.position, ORIGIN);
    assert_eq!(session.step(), 1);
    assert!(queue.is_empty());
    assert_eq!(queue.step(), 1);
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
    assert!(rows.is_empty());
    assert_eq!(queue.step(), 2);
    Ok(())
}

#[test]
fn fragmented_wrong_and_malformed_frames_never_acknowledge_or_enqueue() -> Result<(), String> {
    let (actors, _bindings, handle, token) = authority(ORIGIN)?;
    let mut queue = queue(2, 2)?;
    for end in 0..FRAME.len() {
        assert_eq!(
            enqueue_body_actor_frame(&FRAME[..end], FRAME_LIMITS, token, 0, &mut queue),
            Ok(None)
        );
    }
    let mut wrong = FRAME;
    wrong[1] = 3;
    assert_eq!(
        enqueue_body_actor_frame(&wrong, FRAME_LIMITS, token, 0, &mut queue),
        Err(BodyActorFrameError::UnknownEnvelope)
    );
    let mut invalid = FRAME;
    invalid[2] = 2;
    assert_eq!(
        enqueue_body_actor_frame(&invalid, FRAME_LIMITS, token, 0, &mut queue),
        Err(BodyActorFrameError::Intent(
            IntentParseError::UnknownIntent(2)
        ))
    );
    let short = [13, 2, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0];
    assert!(matches!(
        enqueue_body_actor_frame(&short, FRAME_LIMITS, token, 0, &mut queue),
        Err(BodyActorFrameError::Intent(_))
    ));
    let mut trailing = FRAME.to_vec();
    trailing[0] = 15;
    trailing.push(0);
    assert_eq!(
        enqueue_body_actor_frame(&trailing, FRAME_LIMITS, token, 0, &mut queue),
        Err(BodyActorFrameError::Intent(
            IntentParseError::TrailingPayload
        ))
    );
    assert!(matches!(
        enqueue_body_actor_frame(
            &FRAME,
            ironleaf_wire::frame::FrameLimits {
                maximum_body_bytes: 13,
                ..FRAME_LIMITS
            },
            token,
            0,
            &mut queue
        ),
        Err(BodyActorFrameError::Wire(_))
    ));
    assert!(queue.is_empty());
    assert_eq!(queue.step(), 0);
    assert_eq!(actors.view(handle).map_err(show)?.revision, 0);
    Ok(())
}

#[test]
fn coalesced_frames_preserve_host_fields_and_ack_only_first_admission() -> Result<(), String> {
    let (mut actors, bindings, handles, tokens) = pair(BlockPos { x: 8, ..ORIGIN })?;
    let mut queue = queue(2, 2)?;
    let transfer_frame: [u8; 15] = [14, 2, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0xff, 0xff, 0xff, 0xff];
    let coalesced = [FRAME.as_slice(), transfer_frame.as_slice()].concat();
    assert_eq!(
        enqueue_body_actor_frame(&coalesced, FRAME_LIMITS, tokens[0], 7, &mut queue),
        Ok(Some(15))
    );
    assert_eq!(queue.len(), 1);
    assert_eq!(
        enqueue_body_actor_frame(&coalesced[15..], FRAME_LIMITS, tokens[1], 9, &mut queue),
        Ok(Some(15))
    );
    assert_eq!(
        queue.pending()[0],
        BoundIntent {
            token: tokens[0],
            expected_revision: 7,
            intent: ActorIntent::Move(MotionDelta { x: 1, y: 0, z: 0 })
        }
    );
    assert_eq!(
        queue.pending()[1],
        BoundIntent {
            token: tokens[1],
            expected_revision: 9,
            intent: ActorIntent::Transfer {
                source: 0,
                destination: 1,
                count: u32::MAX
            }
        }
    );
    assert_eq!(
        enqueue_body_actor_frame(&FRAME, FRAME_LIMITS, tokens[0], 0, &mut queue),
        Err(BodyActorFrameError::Queue(ironleaf_sim::QueueError::Full {
            maximum: 2
        }))
    );
    assert_eq!(queue.len(), 2);
    assert_eq!(actors.view(handles[0]).map_err(show)?.revision, 0);
    // These parsed stale fields remain pending until explicit dispatch; bytes did not bind authority.
    let root = FixtureRoot::new()?;
    let session = make_session(&root)?;
    let catalog = catalog()?;
    let bodies = make_bodies(&handles, false)?;
    let mut credits = CollisionDispatchCredits { requests: 2 };
    let mut work = pooled(1);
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
    assert!(rows.iter().all(|r| r.result.is_err()));
    assert!(queue.is_empty());
    assert_eq!(actors.view(handles[1]).map_err(show)?.revision, 0);
    Ok(())
}

#[test]
fn admitted_frames_dispatch_real_move_and_transfer_with_caller_revision() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = make_session(&root)?;
    let catalog = catalog()?;
    let (mut actors, bindings, handles, tokens) = pair(BlockPos { x: 8, ..ORIGIN })?;
    let bodies = make_bodies(&handles, false)?;
    let mut queue = queue(2, 2)?;
    let transfer_frame: [u8; 15] = [14, 2, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1];
    assert_eq!(
        enqueue_body_actor_frame(&FRAME, FRAME_LIMITS, tokens[0], 0, &mut queue),
        Ok(Some(15))
    );
    assert_eq!(
        enqueue_body_actor_frame(&transfer_frame, FRAME_LIMITS, tokens[0], 1, &mut queue),
        Ok(Some(15))
    );
    let mut credits = CollisionDispatchCredits { requests: 2 };
    let mut work = pooled(1);
    work.motion.actor_queries += 1;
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
    assert!(matches!(rows[0].result, Ok(BodyActorOutcome::Moved(_))));
    assert!(matches!(
        rows[1].result,
        Ok(BodyActorOutcome::Transferred(_))
    ));
    let view = actors.view(handles[0]).map_err(show)?;
    assert_eq!((view.position, view.revision), (TARGET, 2));
    assert_eq!(
        view.inventory.slots()[0],
        Some(Stack::new(ItemId(7), 1).map_err(show)?)
    );
    assert_eq!(
        view.inventory.slots()[1],
        Some(Stack::new(ItemId(7), 1).map_err(show)?)
    );
    assert_eq!(work, pooled(0));
    assert_eq!(session.block(TARGET), Ok(BlockState(0)));
    assert_eq!(credits.requests, 0);
    Ok(())
}
