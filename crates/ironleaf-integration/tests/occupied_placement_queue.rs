//! Original prospective joint item/world scenarios; never execute here.
use ironleaf_integration::{
    actors::{ActorHandle, ActorLimits, ActorState, Actors},
    bindings::{BindingLimits, BindingToken, Bindings, HostPlayerKey},
    block_selection::*,
    bound_block_intents::BlockReachPolicy,
    item_placement::*,
    occupancy::*,
    occupied_placement::*,
    occupied_placement_queue::*,
    placement::*,
    resident_interactions::*,
    session::{SessionLimits, WorldSession},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    BlockCommand,
    inventory::{Inventory, ItemId, Stack},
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
fn policy() -> PlacementPolicy {
    PlacementPolicy {
        selection: SelectionLimits {
            maximum_candidate_cells: 4096,
            maximum_abs_delta_ticks: 65536,
        },
        reach: BlockReachPolicy {
            maximum_distance_cells: 3,
        },
        replaceable_state: BlockState(0),
        replacement_state: BlockState(1),
    }
}
fn intent(token: BindingToken) -> PlacementIntent {
    PlacementIntent {
        token,
        expected_actor_revision: 0,
        delta: DeltaTicks {
            x: 2048,
            y: 0,
            z: 0,
        },
    }
}
fn item_work(attempts: usize) -> ItemPlacementWork {
    ItemPlacementWork {
        placement: PlacementCredits {
            actor_queries: attempts + 1,
            target_queries: 1,
            actions: 1,
        },
        selection: SelectionCredits {
            cells: 3 * (attempts + 1),
            boxes: 3 * (attempts + 1),
        },
        staging: StagingCredits {
            inventory_slots: 2 * attempts,
            world_entries: 2 * attempts,
        },
    }
}
fn item_policy() -> ItemPlacementPolicy {
    ItemPlacementPolicy {
        placement: policy(),
        item: ItemId(7),
        count: 1,
        maximum_staged_inventory_slots: 2,
        maximum_staged_world_entries: 2,
    }
}
fn item_intent(token: BindingToken) -> ItemPlacementIntent {
    ItemPlacementIntent {
        placement: intent(token),
        slot: 0,
    }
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
                "ironleaf-occupied-queue-m34-{}-{id}",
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

fn bodies(entries: &[BodyEntry<'_>]) -> Result<BodyCatalog, String> {
    BodyCatalog::new(
        entries,
        BodyCatalogLimits {
            maximum_entries: 256,
            maximum_boxes_per_actor: 8,
        },
    )
    .map_err(show)
}
fn occupied_policy() -> OccupiedPlacementPolicy {
    OccupiedPlacementPolicy {
        item: item_policy(),
        touch: TouchPolicy::Allows,
        limits: OccupancyLimits {
            maximum_slots: 4096,
            maximum_box_pairs: 65536,
        },
    }
}
fn occupied_work(attempts: usize) -> OccupiedPlacementWork {
    OccupiedPlacementWork {
        item: item_work(attempts),
        occupancy: OccupancyCredits {
            slots: 2 * (attempts + 1),
            box_pairs: 2 * (attempts + 1),
        },
    }
}
fn two_actors() -> Result<(Actors, Bindings, [ActorHandle; 2], [BindingToken; 2]), String> {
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
    let mut admit = |x, player| -> Result<(ActorHandle, BindingToken), String> {
        let mut inventory = Inventory::new(2, 2, 10).map_err(show)?;
        inventory
            .set_slot(0, Some(Stack::new(ItemId(7), 2).map_err(show)?))
            .map_err(show)?;
        let handle = actors
            .admit(ActorState {
                position: BlockPos { x, ..ORIGIN },
                inventory,
            })
            .map_err(show)?;
        let token = bindings
            .grant(&actors, HostPlayerKey([player; 16]), handle)
            .map_err(show)?;
        Ok((handle, token))
    };
    let (h0, t0) = admit(2, 8)?;
    let (h1, t1) = admit(8, 9)?;
    Ok((actors, bindings, [h0, h1], [t0, t1]))
}
fn double_work() -> ItemPlacementWork {
    ItemPlacementWork {
        placement: PlacementCredits {
            actor_queries: 4,
            target_queries: 2,
            actions: 2,
        },
        selection: SelectionCredits {
            cells: 12,
            boxes: 12,
        },
        staging: StagingCredits {
            inventory_slots: 4,
            world_entries: 8,
        },
    }
}

fn queue(pending: usize, dispatch: usize) -> Result<OccupiedPlacementQueue, String> {
    OccupiedPlacementQueue::new(OccupiedPlacementQueueLimits {
        maximum_pending: pending,
        maximum_per_dispatch: dispatch,
    })
    .map_err(show)
}

#[test]
fn whole_limits_request_credit_empty_and_cancel_preserve_owners() -> Result<(), String> {
    assert!(matches!(
        OccupiedPlacementQueue::new(OccupiedPlacementQueueLimits {
            maximum_pending: 257,
            maximum_per_dispatch: 1
        }),
        Err(OccupiedQueueBuildError::InvalidLimits)
    ));
    assert!(matches!(
        OccupiedPlacementQueue::new(OccupiedPlacementQueueLimits {
            maximum_pending: 1,
            maximum_per_dispatch: 257
        }),
        Err(OccupiedQueueBuildError::InvalidLimits)
    ));
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(7)?;
    let catalog = catalog()?;
    let (mut actors, bindings, handle, token) = authority(ORIGIN)?;
    let bodies = bodies(&[BodyEntry { handle, boxes: &[] }])?;
    for dispatch in [0, 1] {
        let mut queue = queue(1, dispatch)?;
        let request = item_intent(token);
        queue.push(request).map_err(show)?;
        assert!(matches!(
            queue.push(request),
            Err(ironleaf_sim::QueueError::Full { maximum: 1 })
        ));
        let mut credits = OccupiedDispatchCredits { requests: 0 };
        let mut work = occupied_work(1);
        let before = work;
        let result = queue.advance(
            &mut actors,
            &bindings,
            &mut owner,
            &catalog,
            &bodies,
            occupied_policy(),
            &mut credits,
            &mut work,
        );
        assert!(matches!(
            (dispatch, result),
            (0, Err(OccupiedDispatchError::TooManyRequests))
                | (1, Err(OccupiedDispatchError::WorkLimit))
        ));
        assert_eq!(queue.pending(), &[request]);
        assert_eq!(queue.step(), 0);
        assert_eq!(work, before);
        assert_eq!(queue.cancel_all(), 1);
        assert_eq!(queue.cancel_all(), 0);
    }
    let mut empty = queue(0, 0)?;
    assert!(empty.push(item_intent(token)).is_err());
    let mut credits = OccupiedDispatchCredits { requests: 0 };
    let mut work = occupied_work(0);
    let before = work;
    assert!(
        empty
            .advance(
                &mut actors,
                &bindings,
                &mut owner,
                &catalog,
                &bodies,
                occupied_policy(),
                &mut credits,
                &mut work
            )
            .map_err(show)?
            .is_empty()
    );
    assert_eq!(
        (
            empty.step(),
            owner.session().step(),
            actors.view(handle).map_err(show)?.revision
        ),
        (1, 1, 0)
    );
    assert_eq!(work, before);
    Ok(())
}

#[test]
fn two_actor_requests_capture_current_observations_and_commit_serially() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(14)?;
    let catalog = catalog()?;
    owner
        .cancel_all_and_session()
        .session
        .apply_step(&[command(BlockPos { x: 10, ..ORIGIN }, 0, 1)])
        .map_err(show)?;
    let (mut actors, bindings, handles, tokens) = two_actors()?;
    let initial = actors.change_revision();
    let bodies = bodies(&[
        BodyEntry {
            handle: handles[0],
            boxes: &[],
        },
        BodyEntry {
            handle: handles[1],
            boxes: &[],
        },
    ])?;
    let mut queue = queue(2, 2)?;
    for token in tokens {
        queue.push(item_intent(token)).map_err(show)?;
    }
    let mut credits = OccupiedDispatchCredits { requests: 2 };
    let mut work = OccupiedPlacementWork {
        item: double_work(),
        occupancy: OccupancyCredits {
            slots: 8,
            box_pairs: 0,
        },
    };
    let policy = OccupiedPlacementPolicy {
        item: ItemPlacementPolicy {
            maximum_staged_world_entries: 4,
            ..item_policy()
        },
        ..occupied_policy()
    };
    let results = queue
        .advance(
            &mut actors,
            &bindings,
            &mut owner,
            &catalog,
            &bodies,
            policy,
            &mut credits,
            &mut work,
        )
        .map_err(show)?;
    assert!(results.iter().all(|result| result.result.is_ok()));
    assert_eq!((results[0].world_step, results[1].world_step), (3, 4));
    assert_eq!(owner.session().block(TARGET), Ok(BlockState(1)));
    assert_eq!(
        owner.session().block(BlockPos { x: 9, ..ORIGIN }),
        Ok(BlockState(1))
    );
    assert_eq!(
        (
            results[0].actor_change_revision,
            results[1].actor_change_revision
        ),
        (initial + 1, initial + 2)
    );
    assert_eq!(
        (
            results[0].index,
            results[1].index,
            results[0].dispatch_step,
            results[1].dispatch_step
        ),
        (0, 1, 1, 1)
    );
    assert_eq!(
        (results[0].intent, results[1].intent),
        (item_intent(tokens[0]), item_intent(tokens[1]))
    );
    for handle in handles {
        assert_eq!(actors.view(handle).map_err(show)?.revision, 1);
        assert_eq!(
            actors.view(handle).map_err(show)?.inventory.slots()[0],
            Some(Stack::new(ItemId(7), 1).map_err(show)?)
        );
    }
    assert_eq!(
        (owner.pending_count(), owner.session().total_entries()),
        (14, 4)
    );
    assert_eq!(
        work.occupancy,
        OccupancyCredits {
            slots: 0,
            box_pairs: 0
        }
    );
    assert_eq!(work.item.placement.actions, 0);
    Ok(())
}

#[test]
fn missing_one_body_blocks_every_request_without_silent_empty_policy() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(14)?;
    let catalog = catalog()?;
    owner
        .cancel_all_and_session()
        .session
        .apply_step(&[command(BlockPos { x: 10, ..ORIGIN }, 0, 1)])
        .map_err(show)?;
    let (mut actors, bindings, handles, tokens) = two_actors()?;
    let initial = actors.change_revision();
    let bodies = bodies(&[BodyEntry {
        handle: handles[0],
        boxes: &[],
    }])?;
    let mut queue = queue(2, 2)?;
    for token in tokens {
        queue.push(item_intent(token)).map_err(show)?;
    }
    let mut credits = OccupiedDispatchCredits { requests: 2 };
    let mut work = OccupiedPlacementWork {
        item: double_work(),
        occupancy: OccupancyCredits {
            slots: 4,
            box_pairs: 0,
        },
    };
    let results = queue
        .advance(
            &mut actors,
            &bindings,
            &mut owner,
            &catalog,
            &bodies,
            occupied_policy(),
            &mut credits,
            &mut work,
        )
        .map_err(show)?;
    assert!(results.iter().all(|row|matches!(row.result,Err(OccupiedAttemptError::Proposal(
        OccupiedPlacementError::Occupancy(OccupancyError::UnmappedActor(handle)))) if handle==handles[1])));
    assert_eq!(
        (results[0].intent, results[1].intent),
        (item_intent(tokens[0]), item_intent(tokens[1]))
    );
    assert_eq!((results[0].world_step, results[1].world_step), (2, 2));
    assert_eq!(
        (
            actors.change_revision(),
            owner.pending_count(),
            queue.len(),
            credits.requests
        ),
        (initial, 0, 0, 0)
    );
    assert_eq!(work.item.staging, double_work().staging);
    assert_eq!(work.item.placement.actions, 2);
    assert_eq!(work.occupancy.slots, 0);
    Ok(())
}

#[test]
fn same_actor_second_request_uses_serial_revision_after_first_commit() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(14)?;
    let catalog = catalog()?;
    let (mut actors, bindings, handle, token) = authority(ORIGIN)?;
    let bodies = bodies(&[BodyEntry { handle, boxes: &[] }])?;
    let mut queue = queue(2, 2)?;
    queue.push(item_intent(token)).map_err(show)?;
    queue.push(item_intent(token)).map_err(show)?;
    let mut credits = OccupiedDispatchCredits { requests: 2 };
    let mut work = occupied_work(2);
    work.item.placement.target_queries = 2;
    let results = queue
        .advance(
            &mut actors,
            &bindings,
            &mut owner,
            &catalog,
            &bodies,
            occupied_policy(),
            &mut credits,
            &mut work,
        )
        .map_err(show)?;
    assert!(results[0].result.is_ok());
    assert!(matches!(
        results[1].result,
        Err(OccupiedAttemptError::Proposal(
            OccupiedPlacementError::Item(ItemPlacementError::Placement(PlacementError::Actor(
                ironleaf_integration::actors::ActorError::RevisionMismatch {
                    expected: 0,
                    actual: 1
                }
            )))
        ))
    ));
    assert_eq!((results[0].world_step, results[1].world_step), (2, 2));
    assert_eq!(
        (
            owner.pending_count(),
            queue.step(),
            queue.len(),
            credits.requests
        ),
        (7, 1, 0, 0)
    );
    assert_eq!(work.occupancy.slots, 2); // Only first capture and apply inspect.
    assert_eq!(actors.view(handle).map_err(show)?.revision, 1);
    Ok(())
}

#[test]
fn later_occupancy_work_failure_preserves_first_commit_and_current_proposal_for_retry()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(14)?;
    let catalog = catalog()?;
    owner
        .cancel_all_and_session()
        .session
        .apply_step(&[command(BlockPos { x: 10, ..ORIGIN }, 0, 1)])
        .map_err(show)?;
    let (mut actors, bindings, handles, tokens) = two_actors()?;
    let bodies = bodies(&[
        BodyEntry {
            handle: handles[0],
            boxes: &[],
        },
        BodyEntry {
            handle: handles[1],
            boxes: &[],
        },
    ])?;
    let mut queue = queue(2, 2)?;
    for token in tokens {
        queue.push(item_intent(token)).map_err(show)?;
    }
    let mut credits = OccupiedDispatchCredits { requests: 2 };
    let mut work = OccupiedPlacementWork {
        item: double_work(),
        occupancy: OccupancyCredits {
            slots: 6,
            box_pairs: 0,
        },
    };
    let policy = OccupiedPlacementPolicy {
        item: ItemPlacementPolicy {
            maximum_staged_world_entries: 4,
            ..item_policy()
        },
        ..occupied_policy()
    };
    let mut results = queue
        .advance(
            &mut actors,
            &bindings,
            &mut owner,
            &catalog,
            &bodies,
            policy,
            &mut credits,
            &mut work,
        )
        .map_err(show)?;
    assert!(results[0].result.is_ok());
    let row = results.pop().ok_or("missing failed request")?;
    let failure = match row.result {
        Err(OccupiedAttemptError::Action(failure)) => failure,
        _ => return Err("missing occupied custody".into()),
    };
    assert!(matches!(
        failure.error,
        OccupiedPlacementError::Occupancy(OccupancyError::WorkLimit)
    ));
    assert_eq!(
        (row.index, row.world_step, queue.len(), credits.requests),
        (1, 3, 0, 0)
    );
    assert_eq!(
        (
            failure.proposal.world_step(),
            failure.proposal.actor_change_revision()
        ),
        (3, actors.change_revision())
    );
    assert_eq!(
        (
            actors.view(handles[0]).map_err(show)?.revision,
            actors.view(handles[1]).map_err(show)?.revision
        ),
        (1, 0)
    );
    assert_eq!(owner.pending_count(), 7);
    assert_eq!(work.item.placement.actions, 1);
    assert_eq!(work.occupancy.slots, 0);
    let mut retry = occupied_work(1);
    retry.item.staging.world_entries = 4;
    failure
        .proposal
        .apply(&mut actors, &bindings, &mut owner, &mut retry)
        .map_err(show)?;
    assert_eq!(
        (
            owner.session().step(),
            owner.pending_count(),
            actors.view(handles[1]).map_err(show)?.revision
        ),
        (4, 14, 1)
    );
    Ok(())
}

#[test]
fn accepted_queue_returns_notice_failure_proposal_after_clearing_pending() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(7)?;
    let catalog = catalog()?;
    owner
        .advance(&[command(BlockPos { x: 5, ..ORIGIN }, 0, 2)])
        .map_err(show)?;
    let (mut actors, bindings, handle, token) = authority(ORIGIN)?;
    let bodies = bodies(&[BodyEntry { handle, boxes: &[] }])?;
    let mut queue = queue(1, 1)?;
    queue.push(item_intent(token)).map_err(show)?;
    let mut credits = OccupiedDispatchCredits { requests: 1 };
    let mut work = occupied_work(1);
    work.item.staging.world_entries = 3;
    let policy = OccupiedPlacementPolicy {
        item: ItemPlacementPolicy {
            maximum_staged_world_entries: 3,
            ..item_policy()
        },
        ..occupied_policy()
    };
    let mut rows = queue
        .advance(
            &mut actors,
            &bindings,
            &mut owner,
            &catalog,
            &bodies,
            policy,
            &mut credits,
            &mut work,
        )
        .map_err(show)?;
    let row = rows.pop().ok_or("missing failed request")?;
    let failure = match row.result {
        Err(OccupiedAttemptError::Action(failure)) => failure,
        _ => return Err("missing retained notice proposal".into()),
    };
    assert!(matches!(
        failure.error,
        OccupiedPlacementError::Item(ItemPlacementError::Interaction(
            InteractionError::NoticeCapacity
        ))
    ));
    assert_eq!((row.intent, row.world_step), (item_intent(token), 2));
    assert_eq!((queue.len(), queue.step(), credits.requests), (0, 1, 0));
    assert_eq!(queue.cancel_all(), 0);
    assert_eq!(owner.cancel_all_and_session().cancelled_notices, 7);
    assert_eq!(actors.view(handle).map_err(show)?.revision, 0);
    let mut retry = occupied_work(1);
    retry.item.staging.world_entries = 3;
    failure
        .proposal
        .apply(&mut actors, &bindings, &mut owner, &mut retry)
        .map_err(show)?;
    assert_eq!(
        (
            owner.session().step(),
            owner.pending_count(),
            actors.view(handle).map_err(show)?.revision
        ),
        (3, 7, 1)
    );
    Ok(())
}
