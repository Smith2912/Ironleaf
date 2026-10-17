//! Original prospective joint item/world scenarios; never execute here.
use ironleaf_integration::{
    actors::{ActorError, ActorHandle, ActorLimits, ActorState, Actors},
    bindings::{BindingError, BindingLimits, BindingToken, Bindings, HostPlayerKey},
    block_selection::*,
    bound_block_intents::BlockReachPolicy,
    item_placement::*,
    placement::*,
    resident_interactions::*,
    session::{SessionLimits, WorldSession},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    BlockCommand, BlockOutcome,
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
fn work(attempts: usize) -> ItemPlacementWork {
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
fn rejected<'a>(
    result: Result<ItemPlacementReport, ItemPlacementFailure<'a>>,
) -> Result<ItemPlacementFailure<'a>, String> {
    match result {
        Err(failure) => Ok(failure),
        Ok(_) => Err("unexpected joint commit".into()),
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
                "ironleaf-item-placement-m31-{}-{id}",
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
fn readonly_capture_then_joint_changed_commit_updates_both_owners() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(14)?;
    let catalog = catalog()?;
    let (mut actors, bindings, handle, token) = authority(ORIGIN)?;
    let old_world = owner.session().prepare_checkpoint(CHUNK).map_err(show)?;
    let actor_limits = ironleaf_storage::actors::ActorRecordLimits {
        maximum_bytes: 4096,
        maximum_actors: 1,
        maximum_slots_per_actor: 2,
        maximum_total_slots: 2,
    };
    let old_actor = actors.prepare_checkpoint(actor_limits).map_err(show)?;
    let revision = actors.change_revision();
    let mut credits = work(1);
    let proposal = propose_item_placement(
        &actors,
        &bindings,
        &owner,
        &catalog,
        item_policy(),
        item_intent(token),
        &mut credits,
    )
    .map_err(show)?;
    assert_eq!(
        (proposal.target(), proposal.slot(), proposal.count()),
        (TARGET, 0, 1)
    );
    assert_eq!(
        proposal.expected_stack(),
        Stack::new(ItemId(7), 2).map_err(show)?
    );
    assert_eq!((owner.session().step(), owner.pending_count()), (1, 0));
    assert_eq!(actors.view(handle).map_err(show)?.revision, 0);
    let report = proposal
        .apply(&mut actors, &bindings, &mut owner, &mut credits)
        .map_err(show)?;
    assert_eq!(
        (report.actor.revision, report.actor.change_revision),
        (1, revision + 1)
    );
    assert_eq!(
        report.actor.after,
        Some(Stack::new(ItemId(7), 1).map_err(show)?)
    );
    assert!(matches!(
        report.world.result.as_ref().map(|event| event.outcome),
        Ok(BlockOutcome::Applied {
            previous: BlockState(0),
            current: BlockState(1)
        })
    ));
    assert_eq!((report.world.step, report.world.command_index), (2, 0));
    assert_eq!(
        (owner.session().total_entries(), owner.pending_count()),
        (2, 7)
    );
    assert_eq!(owner.session().block(TARGET), Ok(BlockState(1)));
    assert!(actors.is_dirty());
    assert!(
        actors
            .validate_checkpoint(&old_actor, actor_limits)
            .is_err()
    );
    assert!(
        owner
            .session()
            .resident(CHUNK)
            .ok_or("missing editor")?
            .validate_checkpoint(&old_world)
            .is_err()
    );
    assert_eq!(
        credits,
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
            },
        }
    );
    Ok(())
}

#[test]
fn exact_last_item_debit_clears_slot_and_preserves_other_slots() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(7)?;
    let catalog = catalog()?;
    let (mut actors, bindings, handle, token) = authority(ORIGIN)?;
    let mut credits = work(1);
    let proposal = propose_item_placement(
        &actors,
        &bindings,
        &owner,
        &catalog,
        ItemPlacementPolicy {
            count: 2,
            ..item_policy()
        },
        item_intent(token),
        &mut credits,
    )
    .map_err(show)?;
    let report = proposal
        .apply(&mut actors, &bindings, &mut owner, &mut credits)
        .map_err(show)?;
    assert_eq!((report.actor.count, report.actor.after), (2, None));
    assert_eq!(
        actors.view(handle).map_err(show)?.inventory.slots(),
        &[None, None]
    );
    assert_eq!(
        (
            actors.view(handle).map_err(show)?.revision,
            owner.pending_count()
        ),
        (1, 7)
    );
    Ok(())
}

#[test]
fn invalid_policy_and_stack_admission_never_changes_owners() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let owner = root.owner(14)?;
    let catalog = catalog()?;
    let (actors, bindings, handle, token) = authority(ORIGIN)?;
    for (policy, index) in [
        (
            ItemPlacementPolicy {
                count: 0,
                ..item_policy()
            },
            0,
        ),
        (
            ItemPlacementPolicy {
                maximum_staged_world_entries: 4097,
                ..item_policy()
            },
            1,
        ),
        (
            ItemPlacementPolicy {
                placement: PlacementPolicy {
                    replacement_state: BlockState(0),
                    ..policy()
                },
                ..item_policy()
            },
            2,
        ),
    ] {
        let mut credits = work(1);
        let before = credits;
        let error = match propose_item_placement(
            &actors,
            &bindings,
            &owner,
            &catalog,
            policy,
            item_intent(token),
            &mut credits,
        ) {
            Err(error) => error,
            Ok(_) => return Err("invalid policy accepted".into()),
        };
        assert!(matches!(
            (index, error),
            (0, ItemPlacementError::Inventory(InventoryError::ZeroCount))
                | (1, ItemPlacementError::InvalidStagingLimits)
                | (2, ItemPlacementError::NoChangePolicy)
        ));
        assert_eq!(credits, before);
    }
    for (policy, slot, index) in [
        (
            ItemPlacementPolicy {
                item: ItemId(8),
                ..item_policy()
            },
            0,
            0,
        ),
        (
            ItemPlacementPolicy {
                count: 3,
                ..item_policy()
            },
            0,
            1,
        ),
        (item_policy(), 1, 2),
        (item_policy(), 2, 3),
        (
            ItemPlacementPolicy {
                maximum_staged_inventory_slots: 1,
                ..item_policy()
            },
            0,
            4,
        ),
    ] {
        let mut credits = work(1);
        let error = match propose_item_placement(
            &actors,
            &bindings,
            &owner,
            &catalog,
            policy,
            ItemPlacementIntent {
                slot,
                ..item_intent(token)
            },
            &mut credits,
        ) {
            Err(error) => error,
            Ok(_) => return Err("invalid stack admitted".into()),
        };
        assert!(matches!(
            (index, error),
            (
                0,
                ItemPlacementError::Inventory(InventoryError::ItemMismatch)
            ) | (
                1,
                ItemPlacementError::Inventory(InventoryError::InsufficientCount)
            ) | (
                2,
                ItemPlacementError::Inventory(InventoryError::EmptySource)
            ) | (
                3,
                ItemPlacementError::Inventory(InventoryError::SlotOutOfBounds)
            ) | (
                4,
                ItemPlacementError::ActorDebit(
                    ironleaf_integration::actors::ActorDebitError::StagedSlotLimit {
                        required: 2,
                        maximum: 1
                    }
                )
            )
        ));
        assert_eq!(credits.staging, work(1).staging);
        assert_eq!(credits.placement.actions, 1);
    }
    assert_eq!(
        (
            owner.session().step(),
            owner.pending_count(),
            actors.view(handle).map_err(show)?.revision
        ),
        (1, 0, 0)
    );
    Ok(())
}

#[test]
fn revoked_regranted_and_stale_revision_proposals_return_without_joint_effects()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(14)?;
    let catalog = catalog()?;
    let (mut actors, mut bindings, handle, token) = authority(ORIGIN)?;
    let mut credits = work(1);
    let proposal = propose_item_placement(
        &actors,
        &bindings,
        &owner,
        &catalog,
        item_policy(),
        item_intent(token),
        &mut credits,
    )
    .map_err(show)?;
    bindings.revoke(token).map_err(show)?;
    let fresh = bindings
        .grant(&actors, HostPlayerKey([8; 16]), handle)
        .map_err(show)?;
    let failure = rejected(proposal.apply(&mut actors, &bindings, &mut owner, &mut credits))?;
    assert!(matches!(
        failure.error,
        ItemPlacementError::Placement(PlacementError::Binding(BindingError::InvalidHandle))
    ));
    assert_eq!(failure.proposal.expected_stack().count(), 2);
    assert_eq!(credits.staging, work(1).staging);
    let mut credits = work(1);
    let proposal = propose_item_placement(
        &actors,
        &bindings,
        &owner,
        &catalog,
        item_policy(),
        item_intent(fresh),
        &mut credits,
    )
    .map_err(show)?;
    actors.transfer_actor(handle, 0, 0, 1, 1).map_err(show)?;
    let inventory = actors.view(handle).map_err(show)?.inventory.clone();
    let failure = rejected(proposal.apply(&mut actors, &bindings, &mut owner, &mut credits))?;
    assert!(matches!(
        failure.error,
        ItemPlacementError::Placement(PlacementError::Actor(ActorError::RevisionMismatch {
            expected: 0,
            actual: 1
        }))
    ));
    assert_eq!(actors.view(handle).map_err(show)?.inventory, &inventory);
    assert_eq!((owner.session().step(), owner.pending_count()), (1, 0));
    assert_eq!(credits.placement.actions, 1);
    assert_eq!(credits.staging, work(1).staging);
    Ok(())
}

#[test]
fn reselection_and_preaccepted_cas_conflict_never_debit_items() -> Result<(), String> {
    let catalog = catalog()?;
    for (edit, changed_selection) in [
        (command(ANCHOR, 1, 2), true),
        (command(TARGET, 0, 1), true),
        (command(TARGET, 0, 2), false),
    ] {
        let root = FixtureRoot::new()?;
        let mut owner = root.owner(14)?;
        let (mut actors, bindings, handle, token) = authority(ORIGIN)?;
        let inventory = actors.view(handle).map_err(show)?.inventory.clone();
        let mut credits = work(1);
        let proposal = propose_item_placement(
            &actors,
            &bindings,
            &owner,
            &catalog,
            item_policy(),
            item_intent(token),
            &mut credits,
        )
        .map_err(show)?;
        owner
            .cancel_all_and_session()
            .session
            .apply_step(&[edit])
            .map_err(show)?;
        let failure = rejected(proposal.apply(&mut actors, &bindings, &mut owner, &mut credits))?;
        if changed_selection {
            assert!(matches!(
                failure.error,
                ItemPlacementError::Placement(PlacementError::SelectionChanged)
            ));
            assert_eq!(credits.staging, work(1).staging);
        } else {
            assert!(matches!(
                failure.error,
                ItemPlacementError::Interaction(InteractionError::Session(
                    ironleaf_integration::session::SessionError::Staging(
                        ironleaf_integration::edit_owner::StagedEditError::Conflict {
                            expected: BlockState(0),
                            actual: BlockState(2)
                        }
                    )
                ))
            ));
            assert_eq!(
                credits.staging,
                StagingCredits {
                    inventory_slots: 0,
                    world_entries: 0
                }
            );
        }
        assert_eq!(actors.view(handle).map_err(show)?.inventory, &inventory);
        assert_eq!(actors.view(handle).map_err(show)?.revision, 0);
        assert_eq!((owner.session().step(), owner.pending_count()), (2, 0));
        assert_eq!(credits.placement.actions, 1);
    }
    Ok(())
}

#[test]
fn world_capacity_rejection_drops_prepared_inventory_without_live_change() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(14)?;
    let catalog = catalog()?;
    let (mut actors, bindings, handle, token) = authority(ORIGIN)?;
    let before_revision = actors.change_revision();
    let inventory = actors.view(handle).map_err(show)?.inventory.clone();
    let mut credits = work(1);
    let proposal = propose_item_placement(
        &actors,
        &bindings,
        &owner,
        &catalog,
        ItemPlacementPolicy {
            maximum_staged_world_entries: 1,
            ..item_policy()
        },
        item_intent(token),
        &mut credits,
    )
    .map_err(show)?;
    let failure = rejected(proposal.apply(&mut actors, &bindings, &mut owner, &mut credits))?;
    assert!(matches!(
        failure.error,
        ItemPlacementError::Interaction(InteractionError::Session(
            ironleaf_integration::session::SessionError::Staging(
                ironleaf_integration::edit_owner::StagedEditError::StageCapacity
            )
        ))
    ));
    assert_eq!(
        (
            actors.change_revision(),
            actors.view(handle).map_err(show)?.revision
        ),
        (before_revision, 0)
    );
    assert_eq!(actors.view(handle).map_err(show)?.inventory, &inventory);
    assert_eq!(
        (
            owner.session().step(),
            owner.session().total_entries(),
            owner.pending_count()
        ),
        (1, 1, 0)
    );
    assert_eq!(owner.session().block(TARGET), Ok(BlockState(0)));
    assert_eq!(
        credits.staging,
        StagingCredits {
            inventory_slots: 0,
            world_entries: 1
        }
    );
    assert_eq!(credits.placement.actions, 1);
    Ok(())
}

#[test]
fn owner_action_and_staging_credit_failures_preserve_proposal_custody() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let other_root = FixtureRoot::new()?;
    let mut owner = root.owner(14)?;
    let mut other = other_root.owner(14)?;
    let catalog = catalog()?;
    let (mut actors, bindings, handle, token) = authority(ORIGIN)?;
    let mut credits = work(3);
    let proposal = propose_item_placement(
        &actors,
        &bindings,
        &owner,
        &catalog,
        item_policy(),
        item_intent(token),
        &mut credits,
    )
    .map_err(show)?;
    let before = credits;
    let failure = rejected(proposal.apply(&mut actors, &bindings, &mut other, &mut credits))?;
    assert!(matches!(
        failure.error,
        ItemPlacementError::Placement(PlacementError::WrongWorldOwner)
    ));
    assert_eq!(credits, before);
    credits.placement.actions = 0;
    let before = credits;
    let failure = rejected(failure.proposal.apply(
        &mut actors,
        &bindings,
        &mut owner,
        &mut credits,
    ))?;
    assert!(matches!(
        failure.error,
        ItemPlacementError::Placement(PlacementError::WorkLimit)
    ));
    assert_eq!(credits, before);
    credits.placement.actions = 1;
    credits.staging.inventory_slots = 1;
    let before_stage = credits.staging;
    let failure = rejected(failure.proposal.apply(
        &mut actors,
        &bindings,
        &mut owner,
        &mut credits,
    ))?;
    assert!(matches!(failure.error, ItemPlacementError::WorkLimit));
    assert_eq!(credits.staging, before_stage);
    credits.staging.inventory_slots = 2;
    credits.staging.world_entries = 1;
    let before_stage = credits.staging;
    let failure = rejected(failure.proposal.apply(
        &mut actors,
        &bindings,
        &mut owner,
        &mut credits,
    ))?;
    assert!(matches!(failure.error, ItemPlacementError::WorkLimit));
    assert_eq!(credits.staging, before_stage);
    assert_eq!(failure.proposal.target(), TARGET);
    assert_eq!(
        (
            owner.session().step(),
            other.session().step(),
            actors.view(handle).map_err(show)?.revision
        ),
        (1, 1, 0)
    );
    Ok(())
}

#[test]
fn notice_capacity_failure_recovers_proposal_then_explicit_cancel_allows_joint_retry()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(7)?;
    let catalog = catalog()?;
    let (mut actors, bindings, handle, token) = authority(ORIGIN)?;
    owner
        .advance(&[command(BlockPos { x: 5, ..ORIGIN }, 0, 2)])
        .map_err(show)?;
    let mut credits = work(2);
    credits.staging.world_entries = 6;
    let proposal = propose_item_placement(
        &actors,
        &bindings,
        &owner,
        &catalog,
        ItemPlacementPolicy {
            maximum_staged_world_entries: 3,
            ..item_policy()
        },
        item_intent(token),
        &mut credits,
    )
    .map_err(show)?;
    let failure = rejected(proposal.apply(&mut actors, &bindings, &mut owner, &mut credits))?;
    assert!(matches!(
        failure.error,
        ItemPlacementError::Interaction(InteractionError::NoticeCapacity)
    ));
    assert_eq!(
        (
            owner.session().step(),
            owner.pending_count(),
            actors.view(handle).map_err(show)?.revision
        ),
        (2, 7, 0)
    );
    assert_eq!(
        actors.view(handle).map_err(show)?.inventory.slots()[0],
        Some(Stack::new(ItemId(7), 2).map_err(show)?)
    );
    assert_eq!(
        credits.staging,
        StagingCredits {
            inventory_slots: 2,
            world_entries: 3
        }
    );
    assert_eq!(credits.placement.actions, 1);
    assert_eq!(owner.cancel_all_and_session().cancelled_notices, 7);
    let report = failure
        .proposal
        .apply(&mut actors, &bindings, &mut owner, &mut credits)
        .map_err(show)?;
    assert_eq!(
        (
            report.world.step,
            owner.pending_count(),
            actors.view(handle).map_err(show)?.revision
        ),
        (3, 7, 1)
    );
    assert_eq!(owner.session().block(TARGET), Ok(BlockState(1)));
    assert_eq!(
        credits.staging,
        StagingCredits {
            inventory_slots: 0,
            world_entries: 0
        }
    );
    assert_eq!(credits.selection, SelectionCredits { cells: 0, boxes: 0 });
    assert_eq!(credits.placement.actions, 0);
    Ok(())
}
