//! Original prospective joint item/world scenarios; never execute here.
use ironleaf_integration::{
    actors::{ActorError, ActorHandle, ActorLimits, ActorState, Actors},
    bindings::{BindingError, BindingLimits, BindingToken, Bindings, HostPlayerKey},
    block_selection::*,
    bound_block_intents::BlockReachPolicy,
    item_placement::*,
    item_placement_queue::*,
    placement::*,
    resident_interactions::*,
    session::{SessionLimits, WorldSession},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    BlockCommand,
    inventory::{Inventory, InventoryError, ItemId, Stack},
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
fn make_work(attempts: usize) -> ItemPlacementWork {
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
        maximum_actors: 1,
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
                "ironleaf-item-queue-m32-{}-{id}",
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

fn queue(pending: usize, dispatch: usize) -> Result<ItemPlacementQueue, String> {
    ItemPlacementQueue::new(ItemPlacementQueueLimits {
        maximum_pending: pending,
        maximum_per_dispatch: dispatch,
    })
    .map_err(show)
}

#[test]
fn independent_hard_limits_zero_capacity_cancellation_and_empty_dispatch() -> Result<(), String> {
    for limits in [
        ItemPlacementQueueLimits {
            maximum_pending: 257,
            maximum_per_dispatch: 1,
        },
        ItemPlacementQueueLimits {
            maximum_pending: 1,
            maximum_per_dispatch: 257,
        },
    ] {
        assert!(matches!(
            ItemPlacementQueue::new(limits),
            Err(ItemQueueBuildError::InvalidLimits)
        ));
    }
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(14)?;
    let catalog = catalog()?;
    let (mut actors, bindings, _, token) = authority(ORIGIN)?;
    let mut empty = queue(0, 0)?;
    assert!(matches!(
        empty.push(item_intent(token)),
        Err(ironleaf_sim::QueueError::Full { maximum: 0 })
    ));
    let mut credits = ItemDispatchCredits { requests: 0 };
    let mut work = make_work(0);
    let before = work;
    assert!(
        empty
            .advance(
                &mut actors,
                &bindings,
                &mut owner,
                &catalog,
                item_policy(),
                &mut credits,
                &mut work
            )
            .map_err(show)?
            .is_empty()
    );
    assert_eq!((empty.step(), owner.session().step()), (1, 1));
    assert_eq!(work, before);
    let mut pending = queue(1, 1)?;
    pending.push(item_intent(token)).map_err(show)?;
    assert!(matches!(
        pending.push(item_intent(token)),
        Err(ironleaf_sim::QueueError::Full { maximum: 1 })
    ));
    assert_eq!(pending.cancel_all(), 1);
    assert_eq!(pending.cancel_all(), 0);
    assert_eq!((pending.step(), owner.pending_count()), (0, 0));
    Ok(())
}

#[test]
fn whole_dispatch_count_and_request_credit_rejections_preserve_fifo_and_work() -> Result<(), String>
{
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(14)?;
    let catalog = catalog()?;
    let (mut actors, bindings, handle, token) = authority(ORIGIN)?;
    for dispatch in [0, 1] {
        let mut queue = queue(1, dispatch)?;
        let request = item_intent(token);
        queue.push(request).map_err(show)?;
        let mut credits = ItemDispatchCredits { requests: 0 };
        let mut work = make_work(1);
        let before = work;
        let result = queue.advance(
            &mut actors,
            &bindings,
            &mut owner,
            &catalog,
            item_policy(),
            &mut credits,
            &mut work,
        );
        assert!(matches!(
            (dispatch, result),
            (0, Err(ItemDispatchError::TooManyRequests)) | (1, Err(ItemDispatchError::WorkLimit))
        ));
        assert_eq!(queue.pending(), &[request]);
        assert_eq!(queue.step(), 0);
        assert_eq!(work, before);
        assert_eq!(credits.requests, 0);
    }
    assert_eq!(
        (
            actors.view(handle).map_err(show)?.revision,
            owner.session().step(),
            owner.pending_count()
        ),
        (0, 1, 0)
    );
    Ok(())
}

#[test]
fn later_expected_revision_is_checked_after_first_joint_success() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(14)?;
    let catalog = catalog()?;
    let (mut actors, bindings, handle, token) = authority(ORIGIN)?;
    let initial = actors.change_revision();
    let mut queue = queue(2, 2)?;
    queue.push(item_intent(token)).map_err(show)?;
    queue.push(item_intent(token)).map_err(show)?;
    let mut credits = ItemDispatchCredits { requests: 2 };
    let mut work = make_work(2);
    work.placement.target_queries = 2;
    let results = queue
        .advance(
            &mut actors,
            &bindings,
            &mut owner,
            &catalog,
            item_policy(),
            &mut credits,
            &mut work,
        )
        .map_err(show)?;
    assert!(results[0].result.is_ok());
    assert!(matches!(
        results[1].result,
        Err(ItemAttemptError::Proposal(ItemPlacementError::Placement(
            PlacementError::Actor(ActorError::RevisionMismatch {
                expected: 0,
                actual: 1
            })
        )))
    ));
    assert_eq!((results[0].index, results[1].index), (0, 1));
    assert_eq!(results[0].intent, item_intent(token));
    assert_eq!(results[1].intent, item_intent(token));
    assert_eq!((results[0].dispatch_step, results[1].dispatch_step), (1, 1));
    assert_eq!(
        (
            results[0].actor_change_revision,
            results[1].actor_change_revision
        ),
        (initial + 1, initial + 1)
    );
    assert_eq!((results[0].world_step, results[1].world_step), (2, 2));
    assert_eq!(
        actors.view(handle).map_err(show)?.inventory.slots()[0],
        Some(Stack::new(ItemId(7), 1).map_err(show)?)
    );
    assert_eq!(
        (
            queue.len(),
            queue.step(),
            credits.requests,
            owner.pending_count()
        ),
        (0, 1, 0, 7)
    );
    assert_eq!(work.placement.actions, 0);
    Ok(())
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

#[test]
fn distinct_actors_serial_successes_preserve_each_result_snapshot() -> Result<(), String> {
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
    let mut queue = queue(2, 2)?;
    for token in tokens {
        queue.push(item_intent(token)).map_err(show)?;
    }
    let mut credits = ItemDispatchCredits { requests: 2 };
    let mut work = double_work();
    let results = queue
        .advance(
            &mut actors,
            &bindings,
            &mut owner,
            &catalog,
            ItemPlacementPolicy {
                maximum_staged_world_entries: 4,
                ..item_policy()
            },
            &mut credits,
            &mut work,
        )
        .map_err(show)?;
    assert!(results.iter().all(|result| result.result.is_ok()));
    assert_eq!((results[0].world_step, results[1].world_step), (3, 4));
    assert_eq!(
        (
            results[0].actor_change_revision,
            results[1].actor_change_revision
        ),
        (initial + 1, initial + 2)
    );
    assert_eq!((results[0].token, results[1].token), (tokens[0], tokens[1]));
    assert_eq!(owner.session().block(TARGET), Ok(BlockState(1)));
    assert_eq!(
        owner.session().block(BlockPos { x: 9, ..ORIGIN }),
        Ok(BlockState(1))
    );
    for handle in handles {
        assert_eq!(actors.view(handle).map_err(show)?.revision, 1);
        assert_eq!(
            actors.view(handle).map_err(show)?.inventory.slots()[0],
            Some(Stack::new(ItemId(7), 1).map_err(show)?)
        );
    }
    assert_eq!(
        (owner.session().total_entries(), owner.pending_count()),
        (4, 14)
    );
    assert_eq!(
        work,
        ItemPlacementWork {
            placement: PlacementCredits {
                actor_queries: 0,
                target_queries: 0,
                actions: 0
            },
            selection: SelectionCredits { cells: 0, boxes: 0 },
            staging: StagingCredits {
                inventory_slots: 0,
                world_entries: 0
            }
        }
    );
    Ok(())
}

#[test]
fn later_shared_work_failure_keeps_first_commit_and_returns_second_proposal() -> Result<(), String>
{
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(14)?;
    let catalog = catalog()?;
    owner
        .cancel_all_and_session()
        .session
        .apply_step(&[command(BlockPos { x: 10, ..ORIGIN }, 0, 1)])
        .map_err(show)?;
    let (mut actors, bindings, handles, tokens) = two_actors()?;
    let mut queue = queue(2, 2)?;
    for token in tokens {
        queue.push(item_intent(token)).map_err(show)?;
    }
    let mut credits = ItemDispatchCredits { requests: 2 };
    let mut work = double_work();
    work.staging.inventory_slots = 2;
    let mut results = queue
        .advance(
            &mut actors,
            &bindings,
            &mut owner,
            &catalog,
            ItemPlacementPolicy {
                maximum_staged_world_entries: 4,
                ..item_policy()
            },
            &mut credits,
            &mut work,
        )
        .map_err(show)?;
    assert!(results[0].result.is_ok());
    let last = results.pop().ok_or("missing second result")?;
    let failure = match last.result {
        Err(ItemAttemptError::Action(failure)) => failure,
        _ => return Err("missing action custody".into()),
    };
    assert!(matches!(failure.error, ItemPlacementError::WorkLimit));
    assert_eq!(failure.proposal.target(), BlockPos { x: 9, ..ORIGIN });
    assert_eq!(
        (last.index, last.world_step, credits.requests, queue.len()),
        (1, 3, 0, 0)
    );
    assert_eq!(
        (
            actors.view(handles[0]).map_err(show)?.revision,
            actors.view(handles[1]).map_err(show)?.revision
        ),
        (1, 0)
    );
    assert_eq!(owner.pending_count(), 7);
    assert_eq!(work.placement.actions, 1);
    let mut retry = make_work(1);
    retry.staging.world_entries = 4;
    failure
        .proposal
        .apply(&mut actors, &bindings, &mut owner, &mut retry)
        .map_err(show)?;
    assert_eq!((owner.session().step(), owner.pending_count()), (4, 14));
    Ok(())
}

#[test]
fn revoked_request_is_consumed_before_later_live_request_without_index_filtering()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(7)?;
    let catalog = catalog()?;
    let (mut actors, mut bindings, handle, old) = authority(ORIGIN)?;
    bindings.revoke(old).map_err(show)?;
    let live = bindings
        .grant(&actors, HostPlayerKey([8; 16]), handle)
        .map_err(show)?;
    let mut queue = queue(2, 2)?;
    queue.push(item_intent(old)).map_err(show)?;
    queue.push(item_intent(live)).map_err(show)?;
    let mut credits = ItemDispatchCredits { requests: 2 };
    let mut work = make_work(2);
    let results = queue
        .advance(
            &mut actors,
            &bindings,
            &mut owner,
            &catalog,
            item_policy(),
            &mut credits,
            &mut work,
        )
        .map_err(show)?;
    assert!(matches!(
        results[0].result,
        Err(ItemAttemptError::Proposal(ItemPlacementError::Placement(
            PlacementError::Binding(BindingError::InvalidHandle)
        )))
    ));
    assert!(results[1].result.is_ok());
    assert_eq!(
        (
            results[0].index,
            results[1].index,
            results[0].world_step,
            results[1].world_step
        ),
        (0, 1, 1, 2)
    );
    assert_eq!((results[0].token, results[1].token), (old, live));
    assert_eq!(
        (
            credits.requests,
            queue.len(),
            queue.cancel_all(),
            owner.pending_count()
        ),
        (0, 0, 0, 7)
    );
    assert_eq!(actors.view(handle).map_err(show)?.revision, 1);
    Ok(())
}

#[test]
fn returned_notice_capacity_proposal_survives_queue_clear_and_explicit_retry() -> Result<(), String>
{
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(7)?;
    let catalog = catalog()?;
    owner
        .advance(&[command(BlockPos { x: 5, ..ORIGIN }, 0, 2)])
        .map_err(show)?;
    let (mut actors, bindings, handle, token) = authority(ORIGIN)?;
    let mut queue = queue(1, 1)?;
    queue.push(item_intent(token)).map_err(show)?;
    let mut credits = ItemDispatchCredits { requests: 1 };
    let mut work = make_work(1);
    work.staging.world_entries = 3;
    let mut results = queue
        .advance(
            &mut actors,
            &bindings,
            &mut owner,
            &catalog,
            ItemPlacementPolicy {
                maximum_staged_world_entries: 3,
                ..item_policy()
            },
            &mut credits,
            &mut work,
        )
        .map_err(show)?;
    let failure = match results.pop().ok_or("missing result")?.result {
        Err(ItemAttemptError::Action(failure)) => failure,
        _ => return Err("missing notice-failure proposal".into()),
    };
    assert!(matches!(
        failure.error,
        ItemPlacementError::Interaction(InteractionError::NoticeCapacity)
    ));
    assert_eq!(
        (
            queue.step(),
            queue.len(),
            credits.requests,
            actors.view(handle).map_err(show)?.revision
        ),
        (1, 0, 0, 0)
    );
    assert_eq!(queue.cancel_all(), 0);
    assert_eq!(owner.cancel_all_and_session().cancelled_notices, 7);
    let mut retry = make_work(1);
    retry.staging.world_entries = 3;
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

#[test]
fn trusted_dispatch_policy_errors_are_per_request_results_not_whole_rollback() -> Result<(), String>
{
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(14)?;
    let catalog = catalog()?;
    let (mut actors, bindings, handle, token) = authority(ORIGIN)?;
    let mut queue = queue(2, 2)?;
    queue.push(item_intent(token)).map_err(show)?;
    queue.push(item_intent(token)).map_err(show)?;
    let mut credits = ItemDispatchCredits { requests: 2 };
    let mut work = make_work(2);
    let before = work;
    let results = queue
        .advance(
            &mut actors,
            &bindings,
            &mut owner,
            &catalog,
            ItemPlacementPolicy {
                count: 0,
                ..item_policy()
            },
            &mut credits,
            &mut work,
        )
        .map_err(show)?;
    assert!(results.iter().all(|result| matches!(
        result.result,
        Err(ItemAttemptError::Proposal(ItemPlacementError::Inventory(
            InventoryError::ZeroCount
        )))
    )));
    assert_eq!((queue.step(), queue.len(), credits.requests), (1, 0, 0));
    assert_eq!(work, before);
    assert_eq!(
        (
            results[0].world_step,
            results[1].world_step,
            owner.pending_count(),
            actors.view(handle).map_err(show)?.revision
        ),
        (1, 1, 0, 0)
    );
    Ok(())
}
