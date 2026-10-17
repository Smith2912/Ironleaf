//! Original prospective placement integration scenarios; never execute here.
use ironleaf_integration::{
    actors::{ActorError, ActorHandle, ActorLimits, ActorState, Actors},
    bindings::{BindingError, BindingLimits, BindingToken, Bindings, HostPlayerKey},
    block_selection::*,
    bound_block_intents::BlockReachPolicy,
    placement::*,
    resident_interactions::*,
    session::{SessionCommandResult, SessionLimits, WorldSession},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    BlockCommand, BlockOutcome,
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
fn work(actor_queries: usize) -> PlacementCredits {
    PlacementCredits {
        actor_queries,
        target_queries: 1,
        actions: 1,
    }
}
fn selection(cells: usize) -> SelectionCredits {
    SelectionCredits {
        cells,
        boxes: cells,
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
fn rejected<'a>(
    result: Result<Vec<SessionCommandResult>, PlacementFailure<'a>>,
) -> Result<PlacementFailure<'a>, String> {
    match result {
        Err(failure) => Ok(failure),
        Ok(_) => Err("unexpected accepted placement".into()),
    }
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
                "ironleaf-placement-m30-{}-{id}",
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

#[test]
fn readonly_proposal_then_explicit_cas_publishes_notices_without_inventory_or_actor_revision()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(14)?;
    let catalog = catalog()?;
    let (actors, bindings, handle, token) = authority(ORIGIN)?;
    let inventory = actors.view(handle).map_err(show)?.inventory.clone();
    let dirty = owner.session().prepare_checkpoint(CHUNK).map_err(show)?;
    let mut credits = work(2);
    let mut select_work = selection(6);
    let proposal = propose_placement(
        &actors,
        &bindings,
        &owner,
        &catalog,
        policy(),
        intent(token),
        &mut credits,
        &mut select_work,
    )
    .map_err(show)?;
    assert_eq!(
        (
            proposal.target(),
            proposal.expected(),
            proposal.replacement()
        ),
        (TARGET, BlockState(0), BlockState(1))
    );
    assert_eq!(
        (
            proposal.hit().fraction.numerator(),
            proposal.hit().fraction.denominator()
        ),
        (3, 4)
    );
    assert_eq!(proposal.hit().face, Some(Face::NegativeX));
    assert_eq!((owner.session().step(), owner.pending_count()), (1, 0));
    assert_eq!(owner.session().block(TARGET), Ok(BlockState(0)));
    owner
        .session()
        .resident(CHUNK)
        .ok_or("missing editor")?
        .validate_checkpoint(&dirty)
        .map_err(show)?;
    let result = proposal
        .apply(
            &actors,
            &bindings,
            &mut owner,
            &mut credits,
            &mut select_work,
        )
        .map_err(show)?;
    assert!(matches!(
        result[0].result.as_ref().map(|event| event.outcome),
        Ok(BlockOutcome::Applied {
            previous: BlockState(0),
            current: BlockState(1)
        })
    ));
    assert_eq!((owner.session().step(), owner.pending_count()), (2, 7));
    assert_eq!(owner.session().block(TARGET), Ok(BlockState(1)));
    assert!(
        owner
            .session()
            .resident(CHUNK)
            .ok_or("missing editor")?
            .validate_checkpoint(&dirty)
            .is_err()
    );
    assert_eq!(actors.view(handle).map_err(show)?.revision, 0);
    assert_eq!(actors.view(handle).map_err(show)?.inventory, &inventory);
    assert_eq!(
        credits,
        PlacementCredits {
            actor_queries: 0,
            target_queries: 0,
            actions: 0
        }
    );
    assert_eq!(select_work, selection(0));
    Ok(())
}

#[test]
fn revoked_and_regranted_tokens_return_old_proposal_without_edit_then_allow_fresh_capture()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(14)?;
    let catalog = catalog()?;
    let (actors, mut bindings, handle, token) = authority(ORIGIN)?;
    let mut credits = work(3);
    let mut select_work = selection(6);
    let proposal = propose_placement(
        &actors,
        &bindings,
        &owner,
        &catalog,
        policy(),
        intent(token),
        &mut credits,
        &mut select_work,
    )
    .map_err(show)?;
    bindings.revoke(token).map_err(show)?;
    let fresh = bindings
        .grant(&actors, HostPlayerKey([8; 16]), handle)
        .map_err(show)?;
    let failure = rejected(proposal.apply(
        &actors,
        &bindings,
        &mut owner,
        &mut credits,
        &mut select_work,
    ))?;
    assert!(matches!(
        failure.error,
        PlacementError::Binding(BindingError::InvalidHandle)
    ));
    assert_eq!(failure.proposal.target(), TARGET);
    assert_eq!((owner.session().step(), owner.pending_count()), (1, 0));
    assert_eq!(select_work, selection(3));
    assert_eq!(credits.actions, 1);
    let failure = rejected(failure.proposal.apply(
        &actors,
        &bindings,
        &mut owner,
        &mut credits,
        &mut select_work,
    ))?;
    assert!(matches!(
        failure.error,
        PlacementError::Binding(BindingError::InvalidHandle)
    ));
    assert_eq!(owner.session().block(TARGET), Ok(BlockState(0)));
    let mut credits = work(2);
    let mut select_work = selection(6);
    let proposal = propose_placement(
        &actors,
        &bindings,
        &owner,
        &catalog,
        policy(),
        intent(fresh),
        &mut credits,
        &mut select_work,
    )
    .map_err(show)?;
    proposal
        .apply(
            &actors,
            &bindings,
            &mut owner,
            &mut credits,
            &mut select_work,
        )
        .map_err(show)?;
    assert_eq!(owner.pending_count(), 7);
    Ok(())
}

#[test]
fn actor_revision_changed_by_independent_inventory_operation_rejects_captured_proposal()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(14)?;
    let catalog = catalog()?;
    let (mut actors, bindings, handle, token) = authority(ORIGIN)?;
    let mut credits = work(2);
    let mut select_work = selection(6);
    let proposal = propose_placement(
        &actors,
        &bindings,
        &owner,
        &catalog,
        policy(),
        intent(token),
        &mut credits,
        &mut select_work,
    )
    .map_err(show)?;
    actors.transfer_actor(handle, 0, 0, 1, 1).map_err(show)?;
    let inventory = actors.view(handle).map_err(show)?.inventory.clone();
    let failure = rejected(proposal.apply(
        &actors,
        &bindings,
        &mut owner,
        &mut credits,
        &mut select_work,
    ))?;
    assert!(matches!(
        failure.error,
        PlacementError::Actor(ActorError::RevisionMismatch {
            expected: 0,
            actual: 1
        })
    ));
    assert_eq!((owner.session().step(), owner.pending_count()), (1, 0));
    assert_eq!(owner.session().block(TARGET), Ok(BlockState(0)));
    assert_eq!(actors.view(handle).map_err(show)?.inventory, &inventory);
    assert_eq!(select_work, selection(3));
    assert_eq!(credits.actions, 1);
    Ok(())
}

#[test]
fn changed_anchor_and_nearer_occluder_fail_exact_reselection_without_target_write()
-> Result<(), String> {
    let catalog = catalog()?;
    for edit in [command(ANCHOR, 1, 2), command(TARGET, 0, 1)] {
        let root = FixtureRoot::new()?;
        let mut owner = root.owner(14)?;
        let (actors, bindings, _, token) = authority(ORIGIN)?;
        let mut credits = work(2);
        let mut select_work = selection(6);
        let proposal = propose_placement(
            &actors,
            &bindings,
            &owner,
            &catalog,
            policy(),
            intent(token),
            &mut credits,
            &mut select_work,
        )
        .map_err(show)?;
        owner
            .cancel_all_and_session()
            .session
            .apply_step(&[edit])
            .map_err(show)?;
        let failure = rejected(proposal.apply(
            &actors,
            &bindings,
            &mut owner,
            &mut credits,
            &mut select_work,
        ))?;
        assert!(matches!(failure.error, PlacementError::SelectionChanged));
        assert_eq!(failure.proposal.expected(), BlockState(0));
        assert_eq!((owner.session().step(), owner.pending_count()), (2, 0));
        assert_eq!(credits.actions, 1);
        assert_eq!(select_work, selection(0));
        assert_eq!(
            owner.session().block(TARGET),
            Ok(BlockState(if edit.position == TARGET { 1 } else { 0 }))
        );
    }
    Ok(())
}

#[test]
fn captured_target_expectation_is_not_refreshed_when_empty_shape_target_changes()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(14)?;
    let catalog = catalog()?;
    let (actors, bindings, handle, token) = authority(ORIGIN)?;
    let mut credits = work(2);
    let mut select_work = selection(6);
    let proposal = propose_placement(
        &actors,
        &bindings,
        &owner,
        &catalog,
        policy(),
        intent(token),
        &mut credits,
        &mut select_work,
    )
    .map_err(show)?;
    owner
        .cancel_all_and_session()
        .session
        .apply_step(&[command(TARGET, 0, 2)])
        .map_err(show)?;
    let result = proposal
        .apply(
            &actors,
            &bindings,
            &mut owner,
            &mut credits,
            &mut select_work,
        )
        .map_err(show)?;
    assert!(matches!(
        result[0].result.as_ref().map(|event| event.outcome),
        Ok(BlockOutcome::Conflict {
            expected: BlockState(0),
            actual: BlockState(2)
        })
    ));
    assert_eq!(owner.session().block(TARGET), Ok(BlockState(2)));
    assert_eq!((owner.session().step(), owner.pending_count()), (3, 0));
    assert_eq!(actors.view(handle).map_err(show)?.revision, 0);
    assert_eq!(credits.actions, 0);
    Ok(())
}

#[test]
fn wrong_world_and_missing_action_credit_return_custody_before_read_debits() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(14)?;
    let other_root = FixtureRoot::new()?;
    let mut other = other_root.owner(14)?;
    let catalog = catalog()?;
    let (actors, bindings, _, token) = authority(ORIGIN)?;
    let mut credits = work(2);
    let mut select_work = selection(6);
    let proposal = propose_placement(
        &actors,
        &bindings,
        &owner,
        &catalog,
        policy(),
        intent(token),
        &mut credits,
        &mut select_work,
    )
    .map_err(show)?;
    let before = (credits, select_work);
    let failure = rejected(proposal.apply(
        &actors,
        &bindings,
        &mut other,
        &mut credits,
        &mut select_work,
    ))?;
    assert!(matches!(failure.error, PlacementError::WrongWorldOwner));
    assert_eq!((credits, select_work), before);
    credits.actions = 0;
    let before = (credits, select_work);
    let failure = rejected(failure.proposal.apply(
        &actors,
        &bindings,
        &mut owner,
        &mut credits,
        &mut select_work,
    ))?;
    assert!(matches!(failure.error, PlacementError::WorkLimit));
    assert_eq!((credits, select_work), before);
    assert_eq!(failure.proposal.target(), TARGET);
    assert_eq!((owner.session().step(), other.session().step()), (1, 1));
    assert_eq!(owner.pending_count(), 0);
    assert_eq!(other.pending_count(), 0);
    Ok(())
}

#[test]
fn unknown_mapping_residency_reach_inside_and_replaceability_are_explicit_gates()
-> Result<(), String> {
    let catalog = catalog()?;
    for (edit, expected) in [
        (command(TARGET, 0, 99), 0),
        (command(ORIGIN, 0, 1), 1),
        (command(TARGET, 0, 2), 2),
    ] {
        let root = FixtureRoot::new()?;
        let owner = root.owner(14)?;
        let mut session = owner.finish().map_err(show)?;
        session.apply_step(&[edit]).map_err(show)?;
        let owner = ResidentInteractions::new(
            session,
            InteractionLimits {
                maximum_commands_per_advance: 8,
                maximum_pending_notices: 14,
                maximum_notices_per_drain: 64,
            },
        )
        .map_err(show)?;
        let (actors, bindings, _, token) = authority(ORIGIN)?;
        let mut credits = work(1);
        let mut select_work = selection(3);
        let result = propose_placement(
            &actors,
            &bindings,
            &owner,
            &catalog,
            policy(),
            intent(token),
            &mut credits,
            &mut select_work,
        );
        assert!(matches!(
            (expected, result),
            (
                0,
                Err(PlacementError::Selection(SelectionError::UnmappedState(
                    BlockState(99)
                )))
            ) | (1, Err(PlacementError::OriginInside))
                | (
                    2,
                    Err(PlacementError::NotReplaceable {
                        actual: BlockState(2)
                    })
                )
        ));
        assert_eq!(owner.pending_count(), 0);
        assert_eq!(credits.actions, 1);
    }
    let root = FixtureRoot::new()?;
    let owner = root.owner(14)?;
    let (actors, bindings, _, token) = authority(ORIGIN)?;
    let mut credits = work(1);
    let mut select_work = selection(3);
    let narrow = PlacementPolicy {
        reach: BlockReachPolicy {
            maximum_distance_cells: 1,
        },
        ..policy()
    };
    assert!(matches!(
        propose_placement(
            &actors,
            &bindings,
            &owner,
            &catalog,
            narrow,
            intent(token),
            &mut credits,
            &mut select_work
        ),
        Err(PlacementError::OutOfReach)
    ));
    assert_eq!(select_work, selection(3));
    assert_eq!(credits.target_queries, 1);
    let (actors, bindings, _, token) = authority(BlockPos { x: 15, ..ORIGIN })?;
    let mut credits = work(1);
    let mut select_work = selection(3);
    assert!(matches!(
        propose_placement(
            &actors,
            &bindings,
            &owner,
            &catalog,
            policy(),
            intent(token),
            &mut credits,
            &mut select_work
        ),
        Err(PlacementError::Selection(SelectionError::World { .. }))
    ));
    assert_eq!(select_work, selection(0));
    assert_eq!(owner.session().resident_count(), 1);
    Ok(())
}

#[test]
fn notice_capacity_rejection_returns_proposal_for_explicit_retry_with_new_read_cost()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(7)?;
    let catalog = catalog()?;
    let (actors, bindings, _, token) = authority(ORIGIN)?;
    owner
        .advance(&[command(BlockPos { x: 5, ..ORIGIN }, 0, 2)])
        .map_err(show)?;
    assert_eq!(owner.pending_count(), 7);
    let mut credits = work(3);
    let mut select_work = selection(9);
    let proposal = propose_placement(
        &actors,
        &bindings,
        &owner,
        &catalog,
        policy(),
        intent(token),
        &mut credits,
        &mut select_work,
    )
    .map_err(show)?;
    let failure = rejected(proposal.apply(
        &actors,
        &bindings,
        &mut owner,
        &mut credits,
        &mut select_work,
    ))?;
    assert!(matches!(
        failure.error,
        PlacementError::Interaction(InteractionError::NoticeCapacity)
    ));
    assert_eq!((owner.session().step(), owner.pending_count()), (2, 7));
    assert_eq!(
        credits,
        PlacementCredits {
            actor_queries: 1,
            target_queries: 0,
            actions: 1
        }
    );
    assert_eq!(select_work, selection(3));
    assert_eq!(owner.cancel_all_and_session().cancelled_notices, 7);
    failure
        .proposal
        .apply(
            &actors,
            &bindings,
            &mut owner,
            &mut credits,
            &mut select_work,
        )
        .map_err(show)?;
    assert_eq!((owner.session().step(), owner.pending_count()), (3, 7));
    assert_eq!(owner.session().block(TARGET), Ok(BlockState(1)));
    assert_eq!(
        credits,
        PlacementCredits {
            actor_queries: 0,
            target_queries: 0,
            actions: 0
        }
    );
    assert_eq!(select_work, selection(0));
    Ok(())
}
