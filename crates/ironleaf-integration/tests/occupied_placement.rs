//! Original prospective joint item/world scenarios; never execute here.
use ironleaf_integration::{
    actors::{ActorHandle, ActorLimits, ActorState, Actors},
    bindings::{BindingError, BindingLimits, BindingToken, Bindings, HostPlayerKey},
    block_selection::*,
    bound_block_intents::BlockReachPolicy,
    item_placement::*,
    occupancy::*,
    occupied_placement::*,
    placement::*,
    resident_interactions::*,
    session::{SessionLimits, WorldSession},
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
            let path = parent.join(format!("ironleaf-occupied-m33-{}-{id}", std::process::id()));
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

const CELL: BodyBox = BodyBox {
    min: [0; 3],
    max: [1024; 3],
};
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
fn rejected<'a>(
    result: Result<ItemPlacementReport, OccupiedPlacementFailure<'a>>,
) -> Result<OccupiedPlacementFailure<'a>, String> {
    match result {
        Err(failure) => Ok(failure),
        Ok(_) => Err("unexpected occupied commit".into()),
    }
}

#[test]
fn readonly_nonblocking_capture_then_joint_commit_repeats_bounded_inspection() -> Result<(), String>
{
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(7)?;
    let catalog = catalog()?;
    let (mut actors, bindings, handle, token) = authority(ORIGIN)?;
    let bodies = bodies(&[BodyEntry {
        handle,
        boxes: &[BodyBox {
            min: [0; 3],
            max: [512; 3],
        }],
    }])?;
    let revision = actors.change_revision();
    let mut work = occupied_work(1);
    let proposal = propose_occupied_placement(
        &actors,
        &bindings,
        &owner,
        &catalog,
        &bodies,
        occupied_policy(),
        item_intent(token),
        &mut work,
    )
    .map_err(show)?;
    assert_eq!(
        (
            proposal.target(),
            proposal.actor_change_revision(),
            proposal.world_step()
        ),
        (TARGET, revision, 1)
    );
    assert_eq!(
        (
            owner.session().step(),
            owner.pending_count(),
            actors.view(handle).map_err(show)?.revision
        ),
        (1, 0, 0)
    );
    assert_eq!(
        work.occupancy,
        OccupancyCredits {
            slots: 2,
            box_pairs: 3
        }
    );
    let report = proposal
        .apply(&mut actors, &bindings, &mut owner, &mut work)
        .map_err(show)?;
    assert!(matches!(
        report.world.result.as_ref().map(|event| event.outcome),
        Ok(BlockOutcome::Applied {
            previous: BlockState(0),
            current: BlockState(1)
        })
    ));
    assert_eq!(
        report.actor.after,
        Some(Stack::new(ItemId(7), 1).map_err(show)?)
    );
    assert_eq!((owner.session().step(), owner.pending_count()), (2, 7));
    assert_eq!(
        work.occupancy,
        OccupancyCredits {
            slots: 0,
            box_pairs: 2
        }
    );
    Ok(())
}

#[test]
fn placer_and_other_actor_overlap_each_block_without_item_or_world_changes() -> Result<(), String> {
    let catalog = catalog()?;
    for other in [false, true] {
        let root = FixtureRoot::new()?;
        let owner = root.owner(7)?;
        let (mut actors, bindings, handle, token) = authority(ORIGIN)?;
        let blocker = if other {
            actors
                .admit(ActorState {
                    position: TARGET,
                    inventory: Inventory::new(0, 0, 10).map_err(show)?,
                })
                .map_err(show)?
        } else {
            handle
        };
        let overlap = BodyBox {
            min: [0; 3],
            max: [1025, 1024, 1024],
        };
        let bodies = if other {
            bodies(&[
                BodyEntry { handle, boxes: &[] },
                BodyEntry {
                    handle: blocker,
                    boxes: &[CELL],
                },
            ])?
        } else {
            bodies(&[BodyEntry {
                handle,
                boxes: &[overlap],
            }])?
        };
        let before = actors.view(handle).map_err(show)?.inventory.clone();
        let mut work = occupied_work(1);
        assert!(
            matches!(propose_occupied_placement(&actors,&bindings,&owner,&catalog,&bodies,
            occupied_policy(),item_intent(token),&mut work),Err(OccupiedPlacementError::Occupancy(
                OccupancyError::BodyBlocked { handle:actual })) if actual==blocker)
        );
        assert_eq!(actors.view(handle).map_err(show)?.inventory, &before);
        assert_eq!(
            (
                actors.view(handle).map_err(show)?.revision,
                owner.session().step(),
                owner.pending_count()
            ),
            (0, 1, 0)
        );
        assert_eq!(work.item.placement.actions, 1);
    }
    Ok(())
}

#[test]
fn exact_face_touch_is_host_policy_blocks_or_allows() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(7)?;
    let catalog = catalog()?;
    let (mut actors, bindings, handle, token) = authority(ORIGIN)?;
    let bodies = bodies(&[BodyEntry {
        handle,
        boxes: &[CELL],
    }])?;
    for target in [
        TARGET,
        BlockPos { x: 3, y: 2, z: 2 },
        BlockPos { x: 3, y: 2, z: 3 },
    ] {
        for touch in [TouchPolicy::Blocks, TouchPolicy::Allows] {
            let mut credits = OccupancyCredits {
                slots: 2,
                box_pairs: 1,
            };
            let result = inspect_occupancy(
                &actors,
                &bodies,
                &catalog,
                target,
                BlockState(1),
                touch,
                occupied_policy().limits,
                &mut credits,
            );
            match touch {
                TouchPolicy::Blocks => {
                    assert_eq!(result, Err(OccupancyError::BodyBlocked { handle }))
                }
                TouchPolicy::Allows => assert!(result.is_ok()),
            }
            assert_eq!(
                credits,
                OccupancyCredits {
                    slots: 0,
                    box_pairs: 0
                }
            );
        }
    }
    let mut work = occupied_work(1);
    assert!(
        matches!(propose_occupied_placement(&actors,&bindings,&owner,&catalog,&bodies,
        OccupiedPlacementPolicy { touch:TouchPolicy::Blocks,..occupied_policy() },item_intent(token),&mut work),
        Err(OccupiedPlacementError::Occupancy(OccupancyError::BodyBlocked { handle:actual })) if actual==handle)
    );
    assert_eq!(owner.session().block(TARGET), Ok(BlockState(0)));
    let mut work = occupied_work(1);
    let proposal = propose_occupied_placement(
        &actors,
        &bindings,
        &owner,
        &catalog,
        &bodies,
        occupied_policy(),
        item_intent(token),
        &mut work,
    )
    .map_err(show)?;
    proposal
        .apply(&mut actors, &bindings, &mut owner, &mut work)
        .map_err(show)?;
    assert_eq!(
        (
            owner.pending_count(),
            actors.view(handle).map_err(show)?.revision
        ),
        (7, 1)
    );
    Ok(())
}

#[test]
fn missing_live_body_fails_even_empty_replacement_but_explicit_empty_is_nonblocking()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(7)?;
    let catalog = catalog()?;
    let (mut actors, bindings, handle, token) = authority(ORIGIN)?;
    let missing = bodies(&[])?;
    let mut work = occupied_work(1);
    assert!(
        matches!(propose_occupied_placement(&actors,&bindings,&owner,&catalog,&missing,
        occupied_policy(),item_intent(token),&mut work),Err(OccupiedPlacementError::Occupancy(OccupancyError::UnmappedActor(actual))) if actual==handle)
    );
    let mut credits = OccupancyCredits {
        slots: 2,
        box_pairs: 0,
    };
    assert_eq!(
        inspect_occupancy(
            &actors,
            &missing,
            &catalog,
            TARGET,
            BlockState(2),
            TouchPolicy::Allows,
            occupied_policy().limits,
            &mut credits
        ),
        Err(OccupancyError::UnmappedActor(handle))
    );
    assert_eq!(credits.slots, 0);
    let empty = bodies(&[BodyEntry { handle, boxes: &[] }])?;
    let mut credits = OccupancyCredits {
        slots: 2,
        box_pairs: 0,
    };
    assert!(
        inspect_occupancy(
            &actors,
            &empty,
            &catalog,
            TARGET,
            BlockState(2),
            TouchPolicy::Blocks,
            occupied_policy().limits,
            &mut credits
        )
        .is_ok()
    );
    let mut credits = OccupancyCredits {
        slots: 2,
        box_pairs: 0,
    };
    let before = credits;
    assert_eq!(
        inspect_occupancy(
            &actors,
            &empty,
            &catalog,
            TARGET,
            BlockState(99),
            TouchPolicy::Allows,
            occupied_policy().limits,
            &mut credits
        ),
        Err(OccupancyError::UnmappedState(BlockState(99)))
    );
    assert_eq!(credits, before);
    let mut work = occupied_work(1);
    let proposal = propose_occupied_placement(
        &actors,
        &bindings,
        &owner,
        &catalog,
        &empty,
        occupied_policy(),
        item_intent(token),
        &mut work,
    )
    .map_err(show)?;
    proposal
        .apply(&mut actors, &bindings, &mut owner, &mut work)
        .map_err(show)?;
    Ok(())
}

#[test]
fn body_catalog_validates_copies_geometry_and_wide_signed_coordinates() -> Result<(), String> {
    let (actors, _, handle, _) = authority(BlockPos {
        x: i32::MAX,
        y: i32::MIN,
        z: i32::MAX,
    })?;
    let mut source = [CELL];
    let copied = bodies(&[BodyEntry {
        handle,
        boxes: &source,
    }])?;
    source[0] = BodyBox {
        min: [-65536; 3],
        max: [65536; 3],
    };
    assert_ne!(source[0], CELL);
    assert_eq!(copied.boxes(handle), Some([CELL].as_slice()));
    for shape in [
        BodyBox {
            min: [0; 3],
            max: [0, 1, 1],
        },
        BodyBox {
            min: [-65537, 0, 0],
            max: [1; 3],
        },
        BodyBox {
            min: [0; 3],
            max: [65537, 1, 1],
        },
    ] {
        assert!(matches!(
            BodyCatalog::new(
                &[BodyEntry {
                    handle,
                    boxes: &[shape]
                }],
                BodyCatalogLimits {
                    maximum_entries: 1,
                    maximum_boxes_per_actor: 1
                }
            ),
            Err(BodyCatalogError::InvalidBox)
        ));
    }
    assert!(matches!(
        BodyCatalog::new(
            &[
                BodyEntry { handle, boxes: &[] },
                BodyEntry { handle, boxes: &[] }
            ],
            BodyCatalogLimits {
                maximum_entries: 2,
                maximum_boxes_per_actor: 0
            }
        ),
        Err(BodyCatalogError::DuplicateActor)
    ));
    assert!(matches!(
        BodyCatalog::new(
            &[],
            BodyCatalogLimits {
                maximum_entries: 257,
                maximum_boxes_per_actor: 8
            }
        ),
        Err(BodyCatalogError::InvalidLimits)
    ));
    assert!(matches!(
        BodyCatalog::new(
            &[BodyEntry {
                handle,
                boxes: &[CELL; 2]
            }],
            BodyCatalogLimits {
                maximum_entries: 1,
                maximum_boxes_per_actor: 1
            }
        ),
        Err(BodyCatalogError::BoxLimit)
    ));
    let catalog = catalog()?;
    let mut credits = OccupancyCredits {
        slots: 2,
        box_pairs: 1,
    };
    assert_eq!(
        inspect_occupancy(
            &actors,
            &copied,
            &catalog,
            BlockPos {
                x: i32::MAX,
                y: i32::MIN,
                z: i32::MAX
            },
            BlockState(1),
            TouchPolicy::Allows,
            occupied_policy().limits,
            &mut credits
        ),
        Err(OccupancyError::BodyBlocked { handle })
    );
    assert_eq!(
        credits,
        OccupancyCredits {
            slots: 0,
            box_pairs: 0
        }
    );
    let bounded = bodies(&[BodyEntry {
        handle,
        boxes: &source,
    }])?;
    let mut credits = OccupancyCredits {
        slots: 2,
        box_pairs: 1,
    };
    assert_eq!(
        inspect_occupancy(
            &actors,
            &bounded,
            &catalog,
            BlockPos {
                x: i32::MIN,
                y: i32::MAX,
                z: i32::MIN
            },
            BlockState(1),
            TouchPolicy::Allows,
            occupied_policy().limits,
            &mut credits
        )
        .map_err(show)?
        .box_pairs,
        1
    );
    Ok(())
}

#[test]
fn independent_slot_pair_limit_and_credit_refusals_preserve_accounts() -> Result<(), String> {
    let (actors, _, handle, _) = authority(ORIGIN)?;
    let catalog = catalog()?;
    let bodies = bodies(&[BodyEntry {
        handle,
        boxes: &[CELL; 2],
    }])?;
    for (limits, credits, kind) in [
        (
            OccupancyLimits {
                maximum_slots: 4097,
                maximum_box_pairs: 65536,
            },
            OccupancyCredits {
                slots: 2,
                box_pairs: 2,
            },
            0,
        ),
        (
            OccupancyLimits {
                maximum_slots: 1,
                maximum_box_pairs: 2,
            },
            OccupancyCredits {
                slots: 2,
                box_pairs: 2,
            },
            1,
        ),
        (
            OccupancyLimits {
                maximum_slots: 2,
                maximum_box_pairs: 1,
            },
            OccupancyCredits {
                slots: 2,
                box_pairs: 2,
            },
            2,
        ),
        (
            occupied_policy().limits,
            OccupancyCredits {
                slots: 1,
                box_pairs: 2,
            },
            3,
        ),
        (
            occupied_policy().limits,
            OccupancyCredits {
                slots: 2,
                box_pairs: 1,
            },
            3,
        ),
    ] {
        let mut credits = credits;
        let before = credits;
        let error = inspect_occupancy(
            &actors,
            &bodies,
            &catalog,
            TARGET,
            BlockState(1),
            TouchPolicy::Allows,
            limits,
            &mut credits,
        );
        assert!(matches!(
            (kind, error),
            (0, Err(OccupancyError::InvalidLimits))
                | (1, Err(OccupancyError::SlotLimit))
                | (2, Err(OccupancyError::ComparisonLimit))
                | (3, Err(OccupancyError::WorkLimit))
        ));
        assert_eq!(credits, before);
    }
    let mut credits = OccupancyCredits {
        slots: 2,
        box_pairs: 2,
    };
    let report = inspect_occupancy(
        &actors,
        &bodies,
        &catalog,
        TARGET,
        BlockState(1),
        TouchPolicy::Allows,
        occupied_policy().limits,
        &mut credits,
    )
    .map_err(show)?;
    assert_eq!((report.inspected_slots, report.box_pairs), (2, 2));
    assert_eq!(
        credits,
        OccupancyCredits {
            slots: 0,
            box_pairs: 0
        }
    );
    Ok(())
}

#[test]
fn changed_actor_or_world_evidence_rejects_before_fresh_inspection() -> Result<(), String> {
    let catalog = catalog()?;
    for change_actor in [false, true] {
        let root = FixtureRoot::new()?;
        let mut owner = root.owner(7)?;
        let (mut actors, bindings, handle, token) = authority(ORIGIN)?;
        let bodies = bodies(&[BodyEntry { handle, boxes: &[] }])?;
        let revision = actors.change_revision();
        let mut work = occupied_work(1);
        let proposal = propose_occupied_placement(
            &actors,
            &bindings,
            &owner,
            &catalog,
            &bodies,
            occupied_policy(),
            item_intent(token),
            &mut work,
        )
        .map_err(show)?;
        if change_actor {
            actors.transfer_actor(handle, 0, 0, 1, 1).map_err(show)?;
        } else {
            owner
                .cancel_all_and_session()
                .session
                .apply_step(&[command(BlockPos { x: 5, ..ORIGIN }, 0, 2)])
                .map_err(show)?;
        }
        let before = work;
        let failure = rejected(proposal.apply(&mut actors, &bindings, &mut owner, &mut work))?;
        assert!(
            matches!((change_actor,&failure.error),(true,OccupiedPlacementError::ActorChanged { expected,actual }) if *expected==revision && *actual==revision+1)
                || matches!(
                    (change_actor, &failure.error),
                    (
                        false,
                        OccupiedPlacementError::WorldChanged {
                            expected: 1,
                            actual: 2
                        }
                    )
                )
        );
        assert_eq!(work, before);
        assert_eq!(failure.proposal.target(), TARGET);
        assert_eq!(owner.session().block(TARGET), Ok(BlockState(0)));
        assert_eq!(owner.pending_count(), 0);
    }
    Ok(())
}

#[test]
fn joint_notice_failure_retains_occupied_proposal_for_explicit_charged_retry() -> Result<(), String>
{
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(7)?;
    let catalog = catalog()?;
    owner
        .advance(&[command(BlockPos { x: 5, ..ORIGIN }, 0, 2)])
        .map_err(show)?;
    let (mut actors, bindings, handle, token) = authority(ORIGIN)?;
    let bodies = bodies(&[BodyEntry { handle, boxes: &[] }])?;
    let mut work = occupied_work(2);
    work.item.staging.world_entries = 6;
    let policy = OccupiedPlacementPolicy {
        item: ItemPlacementPolicy {
            maximum_staged_world_entries: 3,
            ..item_policy()
        },
        ..occupied_policy()
    };
    let proposal = propose_occupied_placement(
        &actors,
        &bindings,
        &owner,
        &catalog,
        &bodies,
        policy,
        item_intent(token),
        &mut work,
    )
    .map_err(show)?;
    let failure = rejected(proposal.apply(&mut actors, &bindings, &mut owner, &mut work))?;
    assert!(matches!(
        failure.error,
        OccupiedPlacementError::Item(ItemPlacementError::Interaction(
            InteractionError::NoticeCapacity
        ))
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
        work.item.staging,
        StagingCredits {
            inventory_slots: 2,
            world_entries: 3
        }
    );
    assert_eq!(owner.cancel_all_and_session().cancelled_notices, 7);
    failure
        .proposal
        .apply(&mut actors, &bindings, &mut owner, &mut work)
        .map_err(show)?;
    assert_eq!(
        (
            owner.session().step(),
            owner.pending_count(),
            actors.view(handle).map_err(show)?.revision
        ),
        (3, 7, 1)
    );
    assert_eq!(work.occupancy.slots, 0);
    assert_eq!(work.item.placement.actions, 0);
    Ok(())
}

#[test]
fn revoked_binding_still_recovers_joint_custody_after_fresh_occupancy() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut owner = root.owner(7)?;
    let catalog = catalog()?;
    let (mut actors, mut bindings, handle, token) = authority(ORIGIN)?;
    let bodies = bodies(&[BodyEntry { handle, boxes: &[] }])?;
    let mut work = occupied_work(1);
    let proposal = propose_occupied_placement(
        &actors,
        &bindings,
        &owner,
        &catalog,
        &bodies,
        occupied_policy(),
        item_intent(token),
        &mut work,
    )
    .map_err(show)?;
    bindings.revoke(token).map_err(show)?;
    let failure = rejected(proposal.apply(&mut actors, &bindings, &mut owner, &mut work))?;
    assert!(matches!(
        failure.error,
        OccupiedPlacementError::Item(ItemPlacementError::Placement(PlacementError::Binding(
            BindingError::InvalidHandle
        )))
    ));
    assert_eq!(failure.proposal.target(), TARGET);
    assert_eq!(work.occupancy.slots, 0);
    assert_eq!(
        (
            owner.session().step(),
            owner.pending_count(),
            actors.view(handle).map_err(show)?.revision
        ),
        (1, 0, 0)
    );
    assert_eq!(work.item.staging, item_work(1).staging);
    assert_eq!(work.item.placement.actions, 1);
    Ok(())
}
