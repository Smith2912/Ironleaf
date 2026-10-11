//! Original readonly incoming-body fixture source; never execute here.
use ironleaf_integration::{
    actor_sweep::{ActorSweepCredits, ActorSweepLimits},
    actors::{ActorHandle, ActorLimits, ActorState, Actors},
    body_admission::*,
    occupancy::{BodyBox, BodyCatalog, BodyCatalogLimits, BodyEntry, TouchPolicy},
};
use ironleaf_model::BlockPos;
use ironleaf_sim::inventory::Inventory;
const CELL: BodyBox = BodyBox {
    min: [0; 3],
    max: [1024; 3],
};
const ORIGIN: BlockPos = BlockPos { x: 0, y: 0, z: 0 };
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn actors(slots: usize) -> Result<Actors, String> {
    Actors::new(ActorLimits {
        maximum_actors: slots,
        maximum_inventory_slots: 0,
        maximum_stack_count: 1,
    })
    .map_err(show)
}
fn admit(actors: &mut Actors, position: BlockPos) -> Result<ActorHandle, String> {
    actors
        .admit(ActorState {
            position,
            inventory: Inventory::new(0, 0, 1).map_err(show)?,
        })
        .map_err(show)
}
fn catalog(entries: &[BodyEntry<'_>]) -> Result<BodyCatalog, String> {
    BodyCatalog::new(
        entries,
        BodyCatalogLimits {
            maximum_entries: 256,
            maximum_boxes_per_actor: 8,
        },
    )
    .map_err(show)
}
fn limits() -> ActorSweepLimits {
    ActorSweepLimits {
        maximum_distance_cells: 0,
        maximum_slots: 4096,
        maximum_box_pairs: 16384,
    }
}
fn credits() -> ActorSweepCredits {
    ActorSweepCredits {
        slots: 4096,
        box_pairs: 16384,
    }
}

#[test]
fn exact_face_edge_corner_contacts_and_positive_overlap_are_distinct() -> Result<(), String> {
    let mut actors = actors(2)?;
    let handle = admit(&mut actors, ORIGIN)?;
    let bodies = catalog(&[BodyEntry {
        handle,
        boxes: &[CELL],
    }])?;
    let revision = actors.change_revision();
    for position in [
        BlockPos { x: 1, y: 0, z: 0 },
        BlockPos { x: 1, y: 1, z: 0 },
        BlockPos { x: 1, y: 1, z: 1 },
    ] {
        let hit = match inspect_incoming_body(
            &actors,
            &bodies,
            &[CELL],
            position,
            TouchPolicy::Blocks,
            limits(),
            &mut credits(),
        ) {
            Err(IncomingBodyError::Blocked(hit)) => hit,
            other => return Err(show(other)),
        };
        assert_eq!(hit.handle, handle);
        assert_eq!((hit.time.numerator(), hit.time.denominator()), (0, 1));
        let mut work = credits();
        let report = inspect_incoming_body(
            &actors,
            &bodies,
            &[CELL],
            position,
            TouchPolicy::Allows,
            limits(),
            &mut work,
        )
        .map_err(show)?;
        assert_eq!((report.inspected_slots, report.box_pairs), (2, 1));
        assert_eq!(report.actor_change_revision, revision);
        assert_eq!(
            work,
            ActorSweepCredits {
                slots: 4094,
                box_pairs: 16383
            }
        );
    }
    assert!(matches!(
        inspect_incoming_body(
            &actors,
            &bodies,
            &[CELL],
            ORIGIN,
            TouchPolicy::Allows,
            limits(),
            &mut credits()
        ),
        Err(IncomingBodyError::Blocked(_))
    ));
    assert_eq!(actors.view(handle).map_err(show)?.position, ORIGIN);
    assert_eq!(actors.change_revision(), revision);
    Ok(())
}

#[test]
fn missing_later_mapping_precedes_known_collision_even_for_empty_incoming() -> Result<(), String> {
    let mut actors = actors(3)?;
    let first = admit(&mut actors, ORIGIN)?;
    let missing = admit(&mut actors, BlockPos { x: 10, ..ORIGIN })?;
    let bodies = catalog(&[BodyEntry {
        handle: first,
        boxes: &[CELL],
    }])?;
    for body in [&[CELL][..], &[][..]] {
        let mut work = credits();
        assert_eq!(
            inspect_incoming_body(
                &actors,
                &bodies,
                body,
                ORIGIN,
                TouchPolicy::Allows,
                limits(),
                &mut work
            ),
            Err(IncomingBodyError::UnmappedActor(missing))
        );
        assert_eq!(work.slots, 4093);
        assert_eq!(work.box_pairs, 16384 - 2 * body.len());
    }
    let complete = catalog(&[
        BodyEntry {
            handle: first,
            boxes: &[CELL],
        },
        BodyEntry {
            handle: missing,
            boxes: &[],
        },
    ])?;
    let report = inspect_incoming_body(
        &actors,
        &complete,
        &[],
        ORIGIN,
        TouchPolicy::Blocks,
        limits(),
        &mut credits(),
    )
    .map_err(show)?;
    assert_eq!((report.inspected_slots, report.box_pairs), (3, 0));
    Ok(())
}

#[test]
fn ties_choose_physical_slot_then_incoming_and_stationary_box() -> Result<(), String> {
    let mut actors = actors(3)?;
    let first = admit(&mut actors, ORIGIN)?;
    let second = admit(&mut actors, ORIGIN)?;
    let bodies = catalog(&[
        BodyEntry {
            handle: second,
            boxes: &[CELL, CELL],
        },
        BodyEntry {
            handle: first,
            boxes: &[CELL, CELL],
        },
    ])?;
    let mut work = credits();
    let hit = match inspect_incoming_body(
        &actors,
        &bodies,
        &[CELL, CELL],
        ORIGIN,
        TouchPolicy::Allows,
        limits(),
        &mut work,
    ) {
        Err(IncomingBodyError::Blocked(hit)) => hit,
        other => return Err(show(other)),
    };
    assert_eq!(
        (hit.handle, hit.incoming_box, hit.stationary_box),
        (first, 0, 0)
    );
    assert_eq!((hit.time.numerator(), hit.time.denominator()), (0, 1));
    assert_eq!(
        work,
        ActorSweepCredits {
            slots: 4093,
            box_pairs: 16376
        }
    );
    Ok(())
}

#[test]
fn shape_limits_and_independent_work_refusals_precede_charges() -> Result<(), String> {
    let mut actors = actors(2)?;
    let handle = admit(&mut actors, ORIGIN)?;
    let bodies = catalog(&[BodyEntry {
        handle,
        boxes: &[CELL],
    }])?;
    for body in [
        &[BodyBox {
            min: [0; 3],
            max: [0; 3],
        }][..],
        &[BodyBox {
            min: [-65537; 3],
            max: [0; 3],
        }][..],
        &[CELL; 9][..],
    ] {
        let mut work = credits();
        assert_eq!(
            inspect_incoming_body(
                &actors,
                &bodies,
                body,
                ORIGIN,
                TouchPolicy::Allows,
                limits(),
                &mut work
            ),
            Err(IncomingBodyError::InvalidBody)
        );
        assert_eq!(work, credits());
    }
    for (policy, expected) in [
        (
            ActorSweepLimits {
                maximum_distance_cells: 65,
                ..limits()
            },
            IncomingBodyError::InvalidLimits,
        ),
        (
            ActorSweepLimits {
                maximum_slots: 1,
                ..limits()
            },
            IncomingBodyError::SlotLimit,
        ),
        (
            ActorSweepLimits {
                maximum_box_pairs: 0,
                ..limits()
            },
            IncomingBodyError::ComparisonLimit,
        ),
    ] {
        let mut work = credits();
        assert_eq!(
            inspect_incoming_body(
                &actors,
                &bodies,
                &[CELL],
                ORIGIN,
                TouchPolicy::Allows,
                policy,
                &mut work
            ),
            Err(expected)
        );
        assert_eq!(work, credits());
    }
    for mut work in [
        ActorSweepCredits {
            slots: 1,
            box_pairs: 1,
        },
        ActorSweepCredits {
            slots: 2,
            box_pairs: 0,
        },
    ] {
        let before = work;
        assert_eq!(
            inspect_incoming_body(
                &actors,
                &bodies,
                &[CELL],
                ORIGIN,
                TouchPolicy::Allows,
                limits(),
                &mut work
            ),
            Err(IncomingBodyError::WorkLimit)
        );
        assert_eq!(work, before);
    }
    Ok(())
}

#[test]
fn signed_extreme_corners_empty_actors_and_hard_live_cap_are_bounded() -> Result<(), String> {
    let empty = actors(0)?;
    let empty_bodies = catalog(&[])?;
    let wide = BodyBox {
        min: [-65536; 3],
        max: [65536; 3],
    };
    for value in [i32::MIN, i32::MAX] {
        let position = BlockPos {
            x: value,
            y: value,
            z: value,
        };
        let report = inspect_incoming_body(
            &empty,
            &empty_bodies,
            &[wide],
            position,
            TouchPolicy::Blocks,
            limits(),
            &mut credits(),
        )
        .map_err(show)?;
        assert_eq!((report.inspected_slots, report.box_pairs), (0, 0));
        let mut one = actors(1)?;
        let handle = admit(&mut one, position)?;
        let bodies = catalog(&[BodyEntry {
            handle,
            boxes: &[wide],
        }])?;
        assert!(matches!(
            inspect_incoming_body(
                &one,
                &bodies,
                &[wide],
                position,
                TouchPolicy::Allows,
                limits(),
                &mut credits()
            ),
            Err(IncomingBodyError::Blocked(_))
        ));
    }
    let mut many = actors(257)?;
    for _ in 0..257 {
        admit(&mut many, ORIGIN)?;
    }
    let mut work = credits();
    assert_eq!(
        inspect_incoming_body(
            &many,
            &empty_bodies,
            &[],
            ORIGIN,
            TouchPolicy::Allows,
            limits(),
            &mut work
        ),
        Err(IncomingBodyError::ActorLimit)
    );
    assert_eq!(work, credits());
    Ok(())
}
