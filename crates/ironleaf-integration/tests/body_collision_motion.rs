//! Independent original whole-body motion fixture source; never execute here.
use ironleaf_integration::{
    actor_sweep::*,
    actors::{ActorHandle, ActorLimits, ActorState, Actors},
    bindings::{BindingError, BindingLimits, BindingToken, Bindings, HostPlayerKey},
    block_selection::*,
    body_collision_motion::*,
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
                "ironleaf-body-collision-m36-{}-{id}",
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

fn actor_limits() -> ActorSweepLimits {
    ActorSweepLimits {
        maximum_distance_cells: 64,
        maximum_slots: 4096,
        maximum_box_pairs: 16384,
    }
}
fn actor_set(positions: &[BlockPos]) -> Result<(Actors, Vec<ActorHandle>), String> {
    if positions.len() > 3 {
        return Err("fixture position bound".into());
    }
    let mut actors = Actors::new(ActorLimits {
        maximum_actors: 3,
        maximum_inventory_slots: 0,
        maximum_stack_count: 10,
    })
    .map_err(show)?;
    let mut handles = Vec::new();
    handles.try_reserve_exact(positions.len()).map_err(show)?;
    for &position in positions {
        handles.push(
            actors
                .admit(ActorState {
                    position,
                    inventory: Inventory::new(0, 0, 10).map_err(show)?,
                })
                .map_err(show)?,
        );
    }
    Ok((actors, handles))
}
fn make_bodies(entries: &[BodyEntry<'_>]) -> Result<BodyCatalog, String> {
    BodyCatalog::new(
        entries,
        BodyCatalogLimits {
            maximum_entries: 256,
            maximum_boxes_per_actor: 8,
        },
    )
    .map_err(show)
}
fn collision_policy() -> BodyCollisionMotionPolicy {
    BodyCollisionMotionPolicy {
        motion: policy(),
        actors: actor_limits(),
    }
}
fn collision_work() -> BodyCollisionMotionWork {
    let mut motion = work();
    motion.actor_queries = 3;
    BodyCollisionMotionWork {
        motion,
        actors: ActorSweepCredits {
            slots: 4,
            box_pairs: 2,
        },
    }
}
fn rejected<'a>(
    result: Result<
        ironleaf_integration::actors::ActorPositionReport,
        BodyCollisionMotionFailure<'a>,
    >,
) -> Result<BodyCollisionMotionFailure<'a>, String> {
    match result {
        Err(failure) => Ok(failure),
        Ok(_) => Err("unexpected collision commit".into()),
    }
}

#[test]
fn stationary_actor_tunneling_denies_clear_end_and_ties_keep_first_slot_and_boxes()
-> Result<(), String> {
    let (actors, handles) = actor_set(&[ORIGIN, ANCHOR, ANCHOR])?;
    let bodies = make_bodies(&[
        BodyEntry {
            handle: handles[0],
            boxes: &[CELL; 2],
        },
        BodyEntry {
            handle: handles[1],
            boxes: &[CELL; 2],
        },
        BodyEntry {
            handle: handles[2],
            boxes: &[CELL; 2],
        },
    ])?;
    let mut credits = ActorSweepCredits {
        slots: 3,
        box_pairs: 8,
    };
    let hit = match inspect_actor_sweep(
        &actors,
        &bodies,
        handles[0],
        MotionDelta { x: 3, y: 0, z: 0 },
        TouchPolicy::Allows,
        actor_limits(),
        &mut credits,
    ) {
        Err(ActorSweepError::Blocked(hit)) => hit,
        result => return Err(format!("expected actor tunneling refusal: {result:?}")),
    };
    assert_eq!(
        (hit.handle, hit.moving_box, hit.stationary_box),
        (handles[1], 0, 0)
    );
    assert_eq!((hit.time.numerator(), hit.time.denominator()), (1, 3));
    assert_eq!(
        credits,
        ActorSweepCredits {
            slots: 0,
            box_pairs: 0
        }
    );
    assert_eq!(actors.view(handles[0]).map_err(show)?.position, ORIGIN);
    let (at_end, end_handles) = actor_set(&[BlockPos { x: 5, ..ORIGIN }, ANCHOR])?;
    let end_bodies = make_bodies(&[
        BodyEntry {
            handle: end_handles[0],
            boxes: &[CELL],
        },
        BodyEntry {
            handle: end_handles[1],
            boxes: &[CELL],
        },
    ])?;
    let mut credits = ActorSweepCredits {
        slots: 3,
        box_pairs: 1,
    };
    assert!(
        inspect_actor_sweep(
            &at_end,
            &end_bodies,
            end_handles[0],
            MotionDelta { x: 0, y: 0, z: 0 },
            TouchPolicy::Allows,
            actor_limits(),
            &mut credits
        )
        .is_ok()
    );
    Ok(())
}

#[test]
fn isolated_actor_graze_contact_and_start_overlap_follow_touch_policy() -> Result<(), String> {
    for touch in [TouchPolicy::Blocks, TouchPolicy::Allows] {
        let (actors, handles) = actor_set(&[ORIGIN, ANCHOR])?;
        let bodies = make_bodies(&[
            BodyEntry {
                handle: handles[0],
                boxes: &[CELL],
            },
            BodyEntry {
                handle: handles[1],
                boxes: &[CELL],
            },
        ])?;
        let mut credits = ActorSweepCredits {
            slots: 3,
            box_pairs: 1,
        };
        let result = inspect_actor_sweep(
            &actors,
            &bodies,
            handles[0],
            MotionDelta { x: 2, y: 2, z: 0 },
            touch,
            actor_limits(),
            &mut credits,
        );
        match touch {
            TouchPolicy::Blocks => match result {
                Err(ActorSweepError::Blocked(hit)) => {
                    assert_eq!((hit.time.numerator(), hit.time.denominator()), (1, 2))
                }
                _ => return Err("expected actor graze".into()),
            },
            TouchPolicy::Allows => assert!(result.is_ok()),
        }
        let (actors, handles) = actor_set(&[ORIGIN, TARGET])?;
        let bodies = make_bodies(&[
            BodyEntry {
                handle: handles[0],
                boxes: &[CELL],
            },
            BodyEntry {
                handle: handles[1],
                boxes: &[CELL],
            },
        ])?;
        let mut credits = ActorSweepCredits {
            slots: 3,
            box_pairs: 1,
        };
        let result = inspect_actor_sweep(
            &actors,
            &bodies,
            handles[0],
            MotionDelta { x: 0, y: 0, z: 0 },
            touch,
            actor_limits(),
            &mut credits,
        );
        match touch {
            TouchPolicy::Blocks => assert!(matches!(result, Err(ActorSweepError::Blocked(_)))),
            TouchPolicy::Allows => assert!(result.is_ok()),
        }
    }
    let (actors, handles) = actor_set(&[ORIGIN, ORIGIN])?;
    let bodies = make_bodies(&[
        BodyEntry {
            handle: handles[0],
            boxes: &[INNER],
        },
        BodyEntry {
            handle: handles[1],
            boxes: &[INNER],
        },
    ])?;
    let mut credits = ActorSweepCredits {
        slots: 3,
        box_pairs: 1,
    };
    let hit = match inspect_actor_sweep(
        &actors,
        &bodies,
        handles[0],
        MotionDelta { x: 0, y: 0, z: 0 },
        TouchPolicy::Allows,
        actor_limits(),
        &mut credits,
    ) {
        Err(ActorSweepError::Blocked(hit)) => hit,
        _ => return Err("expected starting actor overlap".into()),
    };
    assert_eq!((hit.time.numerator(), hit.time.denominator()), (0, 1));
    Ok(())
}

#[test]
fn missing_later_body_precedes_hit_and_empty_mover_requires_all_mappings() -> Result<(), String> {
    let (actors, handles) = actor_set(&[ORIGIN, TARGET, ANCHOR])?;
    for empty in [false, true] {
        let moving = if empty { &[][..] } else { &[CELL][..] };
        let bodies = make_bodies(&[
            BodyEntry {
                handle: handles[0],
                boxes: moving,
            },
            BodyEntry {
                handle: handles[1],
                boxes: &[CELL],
            },
        ])?;
        let mut credits = ActorSweepCredits {
            slots: 3,
            box_pairs: 2,
        };
        assert_eq!(
            inspect_actor_sweep(
                &actors,
                &bodies,
                handles[0],
                MotionDelta { x: 3, y: 0, z: 0 },
                TouchPolicy::Blocks,
                actor_limits(),
                &mut credits
            ),
            Err(ActorSweepError::UnmappedActor(handles[2]))
        );
        assert_eq!(credits.slots, 0);
    }
    let bodies = make_bodies(&[
        BodyEntry {
            handle: handles[0],
            boxes: &[],
        },
        BodyEntry {
            handle: handles[1],
            boxes: &[],
        },
        BodyEntry {
            handle: handles[2],
            boxes: &[],
        },
    ])?;
    let mut credits = ActorSweepCredits {
        slots: 3,
        box_pairs: 0,
    };
    let report = inspect_actor_sweep(
        &actors,
        &bodies,
        handles[0],
        MotionDelta { x: 3, y: 0, z: 0 },
        TouchPolicy::Blocks,
        actor_limits(),
        &mut credits,
    )
    .map_err(show)?;
    assert_eq!((report.inspected_slots, report.box_pairs), (3, 0));
    Ok(())
}

#[test]
fn actor_sweep_numerical_slots_live_pairs_and_credits_are_independent() -> Result<(), String> {
    let (actors, handles) = actor_set(&[ORIGIN, ANCHOR])?;
    let bodies = make_bodies(&[
        BodyEntry {
            handle: handles[0],
            boxes: &[CELL; 2],
        },
        BodyEntry {
            handle: handles[1],
            boxes: &[CELL; 2],
        },
    ])?;
    for (limits, mut credits, delta, kind) in [
        (
            ActorSweepLimits {
                maximum_slots: 4097,
                ..actor_limits()
            },
            ActorSweepCredits {
                slots: 3,
                box_pairs: 4,
            },
            MotionDelta { x: 0, y: 0, z: 0 },
            0,
        ),
        (
            ActorSweepLimits {
                maximum_slots: 2,
                ..actor_limits()
            },
            ActorSweepCredits {
                slots: 3,
                box_pairs: 4,
            },
            MotionDelta { x: 0, y: 0, z: 0 },
            1,
        ),
        (
            ActorSweepLimits {
                maximum_box_pairs: 3,
                ..actor_limits()
            },
            ActorSweepCredits {
                slots: 3,
                box_pairs: 4,
            },
            MotionDelta { x: 0, y: 0, z: 0 },
            2,
        ),
        (
            actor_limits(),
            ActorSweepCredits {
                slots: 2,
                box_pairs: 4,
            },
            MotionDelta { x: 0, y: 0, z: 0 },
            3,
        ),
        (
            actor_limits(),
            ActorSweepCredits {
                slots: 3,
                box_pairs: 3,
            },
            MotionDelta { x: 0, y: 0, z: 0 },
            3,
        ),
        (
            actor_limits(),
            ActorSweepCredits {
                slots: 3,
                box_pairs: 4,
            },
            MotionDelta { x: 65, y: 0, z: 0 },
            4,
        ),
    ] {
        let before = credits;
        let result = inspect_actor_sweep(
            &actors,
            &bodies,
            handles[0],
            delta,
            TouchPolicy::Allows,
            limits,
            &mut credits,
        );
        assert!(matches!(
            (kind, result),
            (0, Err(ActorSweepError::InvalidLimits))
                | (1, Err(ActorSweepError::SlotLimit))
                | (2, Err(ActorSweepError::ComparisonLimit))
                | (3, Err(ActorSweepError::WorkLimit))
                | (4, Err(ActorSweepError::DistanceLimit))
        ));
        assert_eq!(credits, before);
    }
    let (extreme, handles) = actor_set(&[BlockPos {
        x: i32::MAX,
        y: i32::MIN,
        z: i32::MAX,
    }])?;
    let empty = make_bodies(&[BodyEntry {
        handle: handles[0],
        boxes: &[],
    }])?;
    let mut credits = ActorSweepCredits {
        slots: 3,
        box_pairs: 0,
    };
    let before = credits;
    assert_eq!(
        inspect_actor_sweep(
            &extreme,
            &empty,
            handles[0],
            MotionDelta { x: 1, y: 0, z: 0 },
            TouchPolicy::Allows,
            actor_limits(),
            &mut credits
        ),
        Err(ActorSweepError::CoordinateOverflow)
    );
    assert_eq!(credits, before);
    assert!(
        inspect_actor_sweep(
            &extreme,
            &empty,
            handles[0],
            MotionDelta { x: 0, y: 0, z: 0 },
            TouchPolicy::Allows,
            actor_limits(),
            &mut credits
        )
        .is_ok()
    );
    let mut many = Actors::new(ActorLimits {
        maximum_actors: 257,
        maximum_inventory_slots: 0,
        maximum_stack_count: 10,
    })
    .map_err(show)?;
    let mut mover = None;
    for _ in 0..257 {
        let handle = many
            .admit(ActorState {
                position: ORIGIN,
                inventory: Inventory::new(0, 0, 10).map_err(show)?,
            })
            .map_err(show)?;
        if mover.is_none() {
            mover = Some(handle);
        }
    }
    let empty = make_bodies(&[])?;
    let mut credits = ActorSweepCredits {
        slots: 257,
        box_pairs: 0,
    };
    let before = credits;
    assert_eq!(
        inspect_actor_sweep(
            &many,
            &empty,
            mover.ok_or("missing mover")?,
            MotionDelta { x: 0, y: 0, z: 0 },
            TouchPolicy::Allows,
            actor_limits(),
            &mut credits
        ),
        Err(ActorSweepError::ActorLimit)
    );
    assert_eq!(credits, before);
    Ok(())
}

fn connected_other(actors: &mut Actors) -> Result<ActorHandle, String> {
    actors
        .admit(ActorState {
            position: BlockPos { x: 8, ..ORIGIN },
            inventory: Inventory::new(0, 0, 10).map_err(show)?,
        })
        .map_err(show)
}

#[test]
fn connected_clear_capture_commit_preserves_inventory_and_world_with_three_authority_checks()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = make_session(&root)?;
    let catalog = catalog()?;
    let (mut actors, bindings, handle, token) = authority(ORIGIN)?;
    let other = connected_other(&mut actors)?;
    let bodies = make_bodies(&[
        BodyEntry {
            handle,
            boxes: &[INNER],
        },
        BodyEntry {
            handle: other,
            boxes: &[INNER],
        },
    ])?;
    let inventory = actors.view(handle).map_err(show)?.inventory.clone();
    let revision = actors.change_revision();
    let world_token = session.prepare_checkpoint(CHUNK).map_err(show)?;
    let mut work = collision_work();
    work.motion.sweep = SweepCredits {
        cells: 8,
        box_pairs: 4,
    };
    let proposal = propose_body_collision_motion(
        &actors,
        &bindings,
        &session,
        &catalog,
        &bodies,
        collision_policy(),
        intent(token, MotionDelta { x: 1, y: 0, z: 0 }),
        &mut work,
    )
    .map_err(show)?;
    assert_eq!(
        (
            proposal.inspection().start,
            proposal.inspection().end,
            proposal.inspection().actor_change_revision
        ),
        (ORIGIN, TARGET, revision)
    );
    assert_eq!(actors.view(handle).map_err(show)?.position, ORIGIN);
    let report = proposal
        .apply(&mut actors, &bindings, &session, &mut work)
        .map_err(show)?;
    assert_eq!((report.position, report.revision), (TARGET, 1));
    assert_eq!(actors.view(handle).map_err(show)?.inventory, &inventory);
    session
        .resident(CHUNK)
        .ok_or("missing editor")?
        .validate_checkpoint(&world_token)
        .map_err(show)?;
    assert_eq!(session.step(), 1);
    assert_eq!(actors.view(other).map_err(show)?.revision, 0);
    assert_eq!(
        work,
        BodyCollisionMotionWork {
            motion: BodyMotionWork {
                actor_queries: 0,
                sweep: SweepCredits {
                    cells: 0,
                    box_pairs: 0
                }
            },
            actors: ActorSweepCredits {
                slots: 0,
                box_pairs: 0
            }
        }
    );
    Ok(())
}

#[test]
fn changed_other_actor_and_revoked_grant_return_connected_proposal_without_sweeps()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = make_session(&root)?;
    let catalog = catalog()?;
    for revoke in [false, true] {
        let (mut actors, mut bindings, handle, token) = authority(ORIGIN)?;
        let other = connected_other(&mut actors)?;
        let bodies = make_bodies(&[
            BodyEntry {
                handle,
                boxes: &[INNER],
            },
            BodyEntry {
                handle: other,
                boxes: &[],
            },
        ])?;
        let mut work = collision_work();
        let proposal = propose_body_collision_motion(
            &actors,
            &bindings,
            &session,
            &catalog,
            &bodies,
            collision_policy(),
            intent(token, MotionDelta { x: 1, y: 0, z: 0 }),
            &mut work,
        )
        .map_err(show)?;
        if revoke {
            bindings.revoke(token).map_err(show)?;
        } else {
            actors
                .prepare_position(other, 0, BlockPos { x: 8, ..ORIGIN }, TARGET)
                .map_err(show)?
                .commit();
        }
        let before = work;
        let failure = rejected(proposal.apply(&mut actors, &bindings, &session, &mut work))?;
        assert!(matches!(
            (revoke, failure.error),
            (
                false,
                BodyCollisionMotionError::Motion(BodyMotionError::ActorChanged { .. })
            ) | (
                true,
                BodyCollisionMotionError::Motion(BodyMotionError::Binding(
                    BindingError::InvalidHandle
                ))
            )
        ));
        assert_eq!(work.actors, before.actors);
        assert_eq!(work.motion.sweep, before.motion.sweep);
        if !revoke {
            assert_eq!(work.motion.actor_queries, before.motion.actor_queries);
        }
        assert_eq!(actors.view(handle).map_err(show)?.position, ORIGIN);
    }
    Ok(())
}

#[test]
fn actor_and_delegated_world_work_failures_retain_current_proposal_for_retry() -> Result<(), String>
{
    let root = FixtureRoot::new()?;
    let session = make_session(&root)?;
    let catalog = catalog()?;
    let (mut actors, bindings, handle, token) = authority(ORIGIN)?;
    let other = connected_other(&mut actors)?;
    let bodies = make_bodies(&[
        BodyEntry {
            handle,
            boxes: &[INNER],
        },
        BodyEntry {
            handle: other,
            boxes: &[INNER],
        },
    ])?;
    let mut work = collision_work();
    let proposal = propose_body_collision_motion(
        &actors,
        &bindings,
        &session,
        &catalog,
        &bodies,
        collision_policy(),
        intent(token, MotionDelta { x: 1, y: 0, z: 0 }),
        &mut work,
    )
    .map_err(show)?;
    work.actors.slots = 0;
    let failure = rejected(proposal.apply(&mut actors, &bindings, &session, &mut work))?;
    assert_eq!(
        failure.error,
        BodyCollisionMotionError::Actors(ActorSweepError::WorkLimit)
    );
    assert_eq!(actors.view(handle).map_err(show)?.position, ORIGIN);
    work.motion.actor_queries = 2;
    work.actors = ActorSweepCredits {
        slots: 2,
        box_pairs: 1,
    };
    work.motion.sweep = SweepCredits {
        cells: 0,
        box_pairs: 0,
    };
    let failure = rejected(
        failure
            .proposal
            .apply(&mut actors, &bindings, &session, &mut work),
    )?;
    assert_eq!(
        failure.error,
        BodyCollisionMotionError::Motion(BodyMotionError::Sweep(SweepError::WorkLimit))
    );
    assert_eq!(
        work.actors,
        ActorSweepCredits {
            slots: 0,
            box_pairs: 0
        }
    );
    assert_eq!(actors.view(handle).map_err(show)?.position, ORIGIN);
    work.motion.actor_queries = 2;
    work.actors = ActorSweepCredits {
        slots: 2,
        box_pairs: 1,
    };
    work.motion.sweep = SweepCredits {
        cells: 4,
        box_pairs: 2,
    };
    failure
        .proposal
        .apply(&mut actors, &bindings, &session, &mut work)
        .map_err(show)?;
    assert_eq!(actors.view(handle).map_err(show)?.position, TARGET);
    assert_eq!(session.step(), 1);
    Ok(())
}

#[test]
fn world_refusal_precedes_actor_sweep_and_never_changes_owners() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let session = make_session(&root)?;
    let catalog = catalog()?;
    let (actors, bindings, handle, token) = authority(ORIGIN)?;
    let bodies = make_bodies(&[BodyEntry {
        handle,
        boxes: &[CELL],
    }])?;
    let mut work = collision_work();
    let before = work.actors;
    assert!(matches!(
        propose_body_collision_motion(
            &actors,
            &bindings,
            &session,
            &catalog,
            &bodies,
            collision_policy(),
            intent(token, MotionDelta { x: 3, y: 0, z: 0 }),
            &mut work
        ),
        Err(BodyCollisionMotionError::Motion(BodyMotionError::Sweep(
            SweepError::Blocked(_)
        )))
    ));
    assert_eq!(work.actors, before);
    assert_eq!(actors.view(handle).map_err(show)?.position, ORIGIN);
    assert_eq!(session.step(), 1);
    Ok(())
}
