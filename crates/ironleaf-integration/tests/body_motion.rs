//! Independent original whole-body motion fixture source; never execute here.
use ironleaf_integration::{
    actors::{ActorHandle, ActorLimits, ActorState, Actors},
    bindings::{BindingError, BindingLimits, BindingToken, Bindings, HostPlayerKey},
    block_selection::*,
    body_motion::*,
    body_sweep::*,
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
                "ironleaf-body-motion-m35-{}-{id}",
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
const CELL: BodyBox = BodyBox {
    min: [0; 3],
    max: [1024; 3],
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
fn body(handle: ActorHandle, boxes: &[BodyBox]) -> Result<BodyCatalog, String> {
    BodyCatalog::new(
        &[BodyEntry { handle, boxes }],
        BodyCatalogLimits {
            maximum_entries: 1,
            maximum_boxes_per_actor: 8,
        },
    )
    .map_err(show)
}
fn make_session(root: &FixtureRoot) -> Result<WorldSession, String> {
    root.owner(0)?.finish().map_err(show)
}
fn work() -> BodyMotionWork {
    BodyMotionWork {
        actor_queries: 2,
        sweep: SweepCredits {
            cells: 8196,
            box_pairs: 524288,
        },
    }
}
fn rejected<'a>(
    result: Result<ironleaf_integration::actors::ActorPositionReport, BodyMotionFailure<'a>>,
) -> Result<BodyMotionFailure<'a>, String> {
    match result {
        Err(failure) => Ok(failure),
        Ok(_) => Err("unexpected motion commit".into()),
    }
}

#[test]
fn readonly_capture_then_position_commit_preserves_inventory_and_world_token() -> Result<(), String>
{
    let root = FixtureRoot::new()?;
    let session = make_session(&root)?;
    let catalog = catalog()?;
    let (mut actors, bindings, handle, token) = authority(ORIGIN)?;
    let body = body(handle, &[INNER])?;
    let inventory = actors.view(handle).map_err(show)?.inventory.clone();
    let revision = actors.change_revision();
    let world_token = session.prepare_checkpoint(CHUNK).map_err(show)?;
    let actor_limits = ironleaf_storage::actors::ActorRecordLimits {
        maximum_bytes: 4096,
        maximum_actors: 2,
        maximum_slots_per_actor: 2,
        maximum_total_slots: 4,
    };
    let actor_token = actors.prepare_checkpoint(actor_limits).map_err(show)?;
    let mut work = BodyMotionWork {
        actor_queries: 2,
        sweep: SweepCredits {
            cells: 8,
            box_pairs: 4,
        },
    };
    let proposal = propose_body_motion(
        &actors,
        &bindings,
        &session,
        &catalog,
        &body,
        policy(),
        intent(token, MotionDelta { x: 1, y: 0, z: 0 }),
        &mut work,
    )
    .map_err(show)?;
    assert_eq!(
        (proposal.inspection().start, proposal.inspection().end),
        (ORIGIN, TARGET)
    );
    assert_eq!(
        (
            proposal.inspection().charged_cells,
            proposal.inspection().box_pairs
        ),
        (4, 2)
    );
    assert_eq!(actors.view(handle).map_err(show)?.position, ORIGIN);
    let report = proposal
        .apply(&mut actors, &bindings, &session, &mut work)
        .map_err(show)?;
    assert_eq!(
        (
            report.previous,
            report.position,
            report.revision,
            report.change_revision
        ),
        (ORIGIN, TARGET, 1, revision + 1)
    );
    assert_eq!(actors.view(handle).map_err(show)?.inventory, &inventory);
    assert!(actors.is_dirty());
    assert!(
        actors
            .validate_checkpoint(&actor_token, actor_limits)
            .is_err()
    );
    session
        .resident(CHUNK)
        .ok_or("missing editor")?
        .validate_checkpoint(&world_token)
        .map_err(show)?;
    assert_eq!(session.step(), 1);
    assert_eq!(session.block(TARGET), Ok(BlockState(0)));
    assert_eq!(
        work,
        BodyMotionWork {
            actor_queries: 0,
            sweep: SweepCredits {
                cells: 0,
                box_pairs: 0
            }
        }
    );
    Ok(())
}

#[test]
fn intervening_block_denies_clear_endpoint_and_ties_keep_physical_index_zero() -> Result<(), String>
{
    let root = FixtureRoot::new()?;
    let session = make_session(&root)?;
    let full = LocalBox {
        min: [0; 3],
        max: [1024; 3],
    };
    let catalog = ShapeCatalog::new(
        &[
            ShapeEntry {
                state: BlockState(0),
                boxes: &[],
            },
            ShapeEntry {
                state: BlockState(1),
                boxes: &[full; 2],
            },
        ],
        CatalogLimits {
            maximum_entries: 2,
            maximum_boxes_per_state: 2,
        },
    )
    .map_err(show)?;
    let endpoint = BlockPos { x: 5, ..ORIGIN };
    assert_eq!(session.block(endpoint), Ok(BlockState(0)));
    let mut credits = SweepCredits {
        cells: 1000,
        box_pairs: 1000,
    };
    let hit = match inspect_body_sweep(
        &session,
        &catalog,
        &[CELL; 2],
        ORIGIN,
        MotionDelta { x: 3, y: 0, z: 0 },
        TouchPolicy::Allows,
        limits(),
        &mut credits,
    ) {
        Err(SweepError::Blocked(hit)) => hit,
        result => return Err(format!("expected tunneling refusal: {result:?}")),
    };
    assert_eq!((hit.position, hit.body_box, hit.world_box), (ANCHOR, 0, 0));
    assert_eq!((hit.time.numerator(), hit.time.denominator()), (1, 3));
    assert!(credits.cells < 1000 && credits.box_pairs < 1000);
    assert_eq!(session.step(), 1);
    Ok(())
}

#[test]
fn diagonal_single_contact_differs_from_positive_overlap_and_starting_overlap() -> Result<(), String>
{
    let root = FixtureRoot::new()?;
    let session = make_session(&root)?;
    let catalog = catalog()?;
    let mut credits = SweepCredits {
        cells: 1000,
        box_pairs: 1000,
    };
    let hit = match inspect_body_sweep(
        &session,
        &catalog,
        &[CELL],
        ORIGIN,
        MotionDelta { x: 2, y: 2, z: 0 },
        TouchPolicy::Blocks,
        limits(),
        &mut credits,
    ) {
        Err(SweepError::Blocked(hit)) => hit,
        result => return Err(format!("expected edge graze: {result:?}")),
    };
    assert_eq!(hit.position, ANCHOR);
    assert_eq!((hit.time.numerator(), hit.time.denominator()), (1, 2));
    let mut credits = SweepCredits {
        cells: 1000,
        box_pairs: 1000,
    };
    assert!(
        inspect_body_sweep(
            &session,
            &catalog,
            &[CELL],
            ORIGIN,
            MotionDelta { x: 2, y: 2, z: 0 },
            TouchPolicy::Allows,
            limits(),
            &mut credits
        )
        .is_ok()
    );
    let mut credits = SweepCredits {
        cells: 1000,
        box_pairs: 1000,
    };
    let hit = match inspect_body_sweep(
        &session,
        &catalog,
        &[INNER],
        ANCHOR,
        MotionDelta { x: 0, y: 0, z: 0 },
        TouchPolicy::Allows,
        limits(),
        &mut credits,
    ) {
        Err(SweepError::Blocked(hit)) => hit,
        result => return Err(format!("expected starting overlap: {result:?}")),
    };
    assert_eq!((hit.time.numerator(), hit.time.denominator()), (0, 1));
    for touch in [TouchPolicy::Blocks, TouchPolicy::Allows] {
        let mut credits = SweepCredits {
            cells: 1000,
            box_pairs: 1000,
        };
        let result = inspect_body_sweep(
            &session,
            &catalog,
            &[CELL],
            TARGET,
            MotionDelta { x: 0, y: 0, z: 0 },
            touch,
            limits(),
            &mut credits,
        );
        match touch {
            TouchPolicy::Blocks => assert!(matches!(result, Err(SweepError::Blocked(_)))),
            TouchPolicy::Allows => assert!(result.is_ok()),
        }
    }
    Ok(())
}

#[test]
fn all_candidate_evidence_is_required_even_after_an_earlier_hit() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut session = make_session(&root)?;
    let catalog = catalog()?;
    session
        .apply_step(&[command(BlockPos { x: 5, ..ORIGIN }, 0, 99)])
        .map_err(show)?;
    let mut credits = SweepCredits {
        cells: 1000,
        box_pairs: 1000,
    };
    assert_eq!(
        inspect_body_sweep(
            &session,
            &catalog,
            &[INNER],
            ORIGIN,
            MotionDelta { x: 3, y: 0, z: 0 },
            TouchPolicy::Allows,
            limits(),
            &mut credits
        ),
        Err(SweepError::UnmappedState(BlockState(99)))
    );
    let mut credits = SweepCredits {
        cells: 1000,
        box_pairs: 1000,
    };
    assert!(matches!(
        inspect_body_sweep(
            &session,
            &catalog,
            &[INNER],
            ORIGIN,
            MotionDelta { x: 20, y: 0, z: 0 },
            TouchPolicy::Allows,
            limits(),
            &mut credits
        ),
        Err(SweepError::World { .. })
    ));
    let (actors, bindings, handle, token) = authority(ORIGIN)?;
    let missing = BodyCatalog::new(
        &[],
        BodyCatalogLimits {
            maximum_entries: 0,
            maximum_boxes_per_actor: 0,
        },
    )
    .map_err(show)?;
    let mut work = work();
    let before = work.sweep;
    assert!(
        matches!(propose_body_motion(&actors,&bindings,&session,&catalog,&missing,policy(),intent(token,MotionDelta { x:1,y:0,z:0 }),&mut work),Err(BodyMotionError::UnmappedBody(actual)) if actual==handle)
    );
    assert_eq!(work.sweep, before);
    Ok(())
}

#[test]
fn body_distance_coordinate_region_pair_and_credit_preflight_preserves_accounts()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = make_session(&root)?;
    let catalog = catalog()?;
    let cases = [
        (
            ORIGIN,
            MotionDelta { x: 1, y: 0, z: 0 },
            SweepLimits {
                maximum_distance_cells: 65,
                ..limits()
            },
            SweepCredits {
                cells: 100,
                box_pairs: 100,
            },
            0,
        ),
        (
            ORIGIN,
            MotionDelta { x: 65, y: 0, z: 0 },
            limits(),
            SweepCredits {
                cells: 100,
                box_pairs: 100,
            },
            1,
        ),
        (
            BlockPos {
                x: i32::MAX,
                ..ORIGIN
            },
            MotionDelta { x: 1, y: 0, z: 0 },
            limits(),
            SweepCredits {
                cells: 100,
                box_pairs: 100,
            },
            2,
        ),
        (
            ORIGIN,
            MotionDelta { x: 1, y: 0, z: 0 },
            SweepLimits {
                maximum_candidate_cells: 1,
                ..limits()
            },
            SweepCredits {
                cells: 100,
                box_pairs: 100,
            },
            3,
        ),
        (
            ORIGIN,
            MotionDelta { x: 1, y: 0, z: 0 },
            SweepLimits {
                maximum_box_pairs: 1,
                ..limits()
            },
            SweepCredits {
                cells: 100,
                box_pairs: 100,
            },
            4,
        ),
        (
            ORIGIN,
            MotionDelta { x: 1, y: 0, z: 0 },
            limits(),
            SweepCredits {
                cells: 3,
                box_pairs: 2,
            },
            5,
        ),
        (
            ORIGIN,
            MotionDelta { x: 1, y: 0, z: 0 },
            limits(),
            SweepCredits {
                cells: 4,
                box_pairs: 1,
            },
            5,
        ),
    ];
    for (start, delta, limits, mut credits, kind) in cases {
        let before = credits;
        let result = inspect_body_sweep(
            &session,
            &catalog,
            &[INNER],
            start,
            delta,
            TouchPolicy::Allows,
            limits,
            &mut credits,
        );
        assert!(matches!(
            (kind, result),
            (0, Err(SweepError::InvalidLimits))
                | (1, Err(SweepError::DistanceLimit))
                | (2, Err(SweepError::CoordinateOverflow))
                | (3, Err(SweepError::CandidateLimit))
                | (4, Err(SweepError::ComparisonLimit))
                | (5, Err(SweepError::WorkLimit))
        ));
        assert_eq!(credits, before);
    }
    for boxes in [
        &[INNER; 9][..],
        &[BodyBox {
            min: [0; 3],
            max: [0, 1, 1],
        }][..],
    ] {
        let mut credits = SweepCredits {
            cells: 100,
            box_pairs: 100,
        };
        let before = credits;
        assert!(matches!(
            inspect_body_sweep(
                &session,
                &catalog,
                boxes,
                ORIGIN,
                MotionDelta { x: 0, y: 0, z: 0 },
                TouchPolicy::Allows,
                limits(),
                &mut credits
            ),
            Err(SweepError::BodyLimit) | Err(SweepError::InvalidBody)
        ));
        assert_eq!(credits, before);
    }
    Ok(())
}

#[test]
fn signed_extreme_cell_zero_sweep_uses_wide_ticks_without_overflow() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut session = make_session(&root)?;
    let catalog = catalog()?;
    let start = BlockPos {
        x: i32::MAX,
        y: i32::MIN,
        z: i32::MAX,
    };
    session
        .create_empty(
            ChunkPos {
                x: i32::MAX.div_euclid(16),
                z: i32::MAX.div_euclid(16),
            },
            BlockState(0),
        )
        .map_err(show)?;
    let mut credits = SweepCredits {
        cells: 3,
        box_pairs: 1,
    };
    let report = inspect_body_sweep(
        &session,
        &catalog,
        &[INNER],
        start,
        MotionDelta { x: 0, y: 0, z: 0 },
        TouchPolicy::Allows,
        limits(),
        &mut credits,
    )
    .map_err(show)?;
    assert_eq!(
        (
            report.start,
            report.end,
            report.charged_cells,
            report.box_pairs
        ),
        (start, start, 3, 1)
    );
    assert_eq!(
        credits,
        SweepCredits {
            cells: 0,
            box_pairs: 0
        }
    );
    Ok(())
}

#[test]
fn captured_owner_actor_and_world_observations_reject_without_work_charges() -> Result<(), String> {
    let catalog = catalog()?;
    for kind in 0..3 {
        let root = FixtureRoot::new()?;
        let mut session = make_session(&root)?;
        let other_root = FixtureRoot::new()?;
        let other = make_session(&other_root)?;
        let (mut actors, bindings, handle, token) = authority(ORIGIN)?;
        let body = body(handle, &[INNER])?;
        let revision = actors.change_revision();
        let mut work = work();
        let proposal = propose_body_motion(
            &actors,
            &bindings,
            &session,
            &catalog,
            &body,
            policy(),
            intent(token, MotionDelta { x: 1, y: 0, z: 0 }),
            &mut work,
        )
        .map_err(show)?;
        if kind == 1 {
            actors.transfer_actor(handle, 0, 0, 1, 1).map_err(show)?;
        }
        if kind == 2 {
            session
                .apply_step(&[command(BlockPos { x: 5, ..ORIGIN }, 0, 2)])
                .map_err(show)?;
        }
        let before = work;
        let actual_session = if kind == 0 { &other } else { &session };
        let failure = rejected(proposal.apply(&mut actors, &bindings, actual_session, &mut work))?;
        assert!(matches!(
            (kind, failure.error),
            (0, BodyMotionError::WrongWorldOwner)
                | (
                    1,
                    BodyMotionError::ActorChanged {
                        expected: _,
                        actual: _
                    }
                )
                | (
                    2,
                    BodyMotionError::WorldChanged {
                        expected: 1,
                        actual: 2
                    }
                )
        ));
        if kind == 1 {
            assert_eq!(failure.proposal.actor_change_revision(), revision);
        }
        assert_eq!(work, before);
        assert_eq!(actors.view(handle).map_err(show)?.position, ORIGIN);
    }
    Ok(())
}

#[test]
fn revoked_binding_and_read_work_failure_return_proposal_for_explicit_retry() -> Result<(), String>
{
    let root = FixtureRoot::new()?;
    let session = make_session(&root)?;
    let catalog = catalog()?;
    let (mut actors, mut bindings, handle, token) = authority(ORIGIN)?;
    let body = body(handle, &[INNER])?;
    let mut work = work();
    let proposal = propose_body_motion(
        &actors,
        &bindings,
        &session,
        &catalog,
        &body,
        policy(),
        intent(token, MotionDelta { x: 1, y: 0, z: 0 }),
        &mut work,
    )
    .map_err(show)?;
    work.actor_queries = 0;
    let before = work;
    let failure = rejected(proposal.apply(&mut actors, &bindings, &session, &mut work))?;
    assert_eq!(failure.error, BodyMotionError::WorkLimit);
    assert_eq!(work, before);
    work.actor_queries = 1;
    work.sweep = SweepCredits {
        cells: 0,
        box_pairs: 0,
    };
    let failure = rejected(
        failure
            .proposal
            .apply(&mut actors, &bindings, &session, &mut work),
    )?;
    assert_eq!(failure.error, BodyMotionError::Sweep(SweepError::WorkLimit));
    assert_eq!(actors.view(handle).map_err(show)?.position, ORIGIN);
    work.actor_queries = 1;
    work.sweep = SweepCredits {
        cells: 4,
        box_pairs: 2,
    };
    failure
        .proposal
        .apply(&mut actors, &bindings, &session, &mut work)
        .map_err(show)?;
    assert_eq!(actors.view(handle).map_err(show)?.position, TARGET);
    let mut work = BodyMotionWork {
        actor_queries: 2,
        sweep: SweepCredits {
            cells: 6,
            box_pairs: 2,
        },
    };
    let proposal = propose_body_motion(
        &actors,
        &bindings,
        &session,
        &catalog,
        &body,
        policy(),
        BodyMotionIntent {
            expected_actor_revision: 1,
            ..intent(token, MotionDelta { x: 0, y: 0, z: 0 })
        },
        &mut work,
    )
    .map_err(show)?;
    bindings.revoke(token).map_err(show)?;
    let before_sweep = work.sweep;
    let failure = rejected(proposal.apply(&mut actors, &bindings, &session, &mut work))?;
    assert_eq!(
        failure.error,
        BodyMotionError::Binding(BindingError::InvalidHandle)
    );
    assert_eq!(work.sweep, before_sweep);
    assert_eq!(actors.view(handle).map_err(show)?.revision, 1);
    Ok(())
}

#[test]
fn explicit_empty_body_checks_anchors_and_zero_motion_has_success_revision_policy()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = make_session(&root)?;
    let catalog = catalog()?;
    let (mut actors, bindings, handle, token) = authority(ORIGIN)?;
    let body = body(handle, &[])?;
    let mut work = BodyMotionWork {
        actor_queries: 2,
        sweep: SweepCredits {
            cells: 4,
            box_pairs: 0,
        },
    };
    let proposal = propose_body_motion(
        &actors,
        &bindings,
        &session,
        &catalog,
        &body,
        policy(),
        intent(token, MotionDelta { x: 0, y: 0, z: 0 }),
        &mut work,
    )
    .map_err(show)?;
    assert_eq!(
        (
            proposal.inspection().charged_cells,
            proposal.inspection().box_pairs
        ),
        (2, 0)
    );
    let report = proposal
        .apply(&mut actors, &bindings, &session, &mut work)
        .map_err(show)?;
    assert_eq!(
        (report.previous, report.position, report.revision),
        (ORIGIN, ORIGIN, 1)
    );
    assert!(actors.is_dirty());
    let mut credits = SweepCredits {
        cells: 2,
        box_pairs: 0,
    };
    assert!(matches!(
        inspect_body_sweep(
            &session,
            &catalog,
            &[],
            ORIGIN,
            MotionDelta { x: 20, y: 0, z: 0 },
            TouchPolicy::Allows,
            limits(),
            &mut credits
        ),
        Err(SweepError::World { .. })
    ));
    assert_eq!(credits.cells, 0);
    Ok(())
}
