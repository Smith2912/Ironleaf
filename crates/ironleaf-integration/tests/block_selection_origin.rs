//! Original exact tick-origin scenarios. No eye-height, packet or live-world claim.
use ironleaf_integration::block_selection::*;
use ironleaf_model::{BlockPos, BlockState, BlockWorld, WorldError};
use std::cell::{Cell, RefCell};

const FULL: LocalBox = LocalBox {
    min: [0; 3],
    max: [1024; 3],
};
const LIMITS: SelectionLimits = SelectionLimits {
    maximum_candidate_cells: 4096,
    maximum_abs_delta_ticks: 65536,
};
const fn pos(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos { x, y, z }
}
const fn delta(x: i32, y: i32, z: i32) -> DeltaTicks {
    DeltaTicks { x, y, z }
}
fn origin(cell: BlockPos, local_ticks: [u16; 3]) -> SelectionOrigin {
    SelectionOrigin { cell, local_ticks }
}
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn catalog(full: &[LocalBox], partial: &[LocalBox]) -> Result<ShapeCatalog, String> {
    ShapeCatalog::new(
        &[
            ShapeEntry {
                state: BlockState(0),
                boxes: &[],
            },
            ShapeEntry {
                state: BlockState(1),
                boxes: full,
            },
            ShapeEntry {
                state: BlockState(2),
                boxes: partial,
            },
        ],
        CatalogLimits {
            maximum_entries: 3,
            maximum_boxes_per_state: 32,
        },
    )
    .map_err(show)
}
struct ReadWorld {
    states: Vec<(BlockPos, BlockState)>,
    unavailable: Option<BlockPos>,
    reads: RefCell<Vec<BlockPos>>,
    writes: Cell<usize>,
}
impl ReadWorld {
    fn new(states: &[(BlockPos, BlockState)]) -> Self {
        Self {
            states: states.to_vec(),
            unavailable: None,
            reads: RefCell::new(Vec::new()),
            writes: Cell::new(0),
        }
    }
}
impl BlockWorld for ReadWorld {
    fn block(&self, position: BlockPos) -> Result<BlockState, WorldError> {
        self.reads.borrow_mut().push(position);
        if self.unavailable == Some(position) {
            return Err(WorldError::Unavailable);
        }
        Ok(self
            .states
            .iter()
            .find(|(p, _)| *p == position)
            .map_or(BlockState(0), |(_, state)| *state))
    }
    fn set_block(&mut self, _: BlockPos, _: BlockState) -> Result<BlockState, WorldError> {
        self.writes.set(self.writes.get() + 1);
        Err(WorldError::Unavailable)
    }
}
fn fraction(hit: SelectionHit) -> (u64, u64) {
    (hit.fraction.numerator(), hit.fraction.denominator())
}

#[test]
fn quarter_origins_in_positive_and_negative_cells_hit_all_six_faces_at_three_eighths()
-> Result<(), String> {
    let shapes = catalog(&[FULL], &[])?;
    for base in [[0, 0, 0], [-4, -3, -2]] {
        for axis in 0..3 {
            for sign in [-1, 1] {
                let mut local = [512; 3];
                local[axis] = if sign > 0 { 256 } else { 768 };
                let mut target = base;
                target[axis] += sign;
                let target = pos(target[0], target[1], target[2]);
                let mut direction = [0; 3];
                direction[axis] = sign * 2048;
                let expected_face = match (axis, sign) {
                    (0, 1) => Face::NegativeX,
                    (0, _) => Face::PositiveX,
                    (1, 1) => Face::NegativeY,
                    (1, _) => Face::PositiveY,
                    (2, 1) => Face::NegativeZ,
                    _ => Face::PositiveZ,
                };
                let world = ReadWorld::new(&[(target, BlockState(1))]);
                let before = world.states.clone();
                let mut work = SelectionCredits { cells: 5, boxes: 7 };
                let hit = select_from_origin(
                    &world,
                    &shapes,
                    origin(pos(base[0], base[1], base[2]), local),
                    delta(direction[0], direction[1], direction[2]),
                    LIMITS,
                    &mut work,
                )
                .map_err(show)?
                .ok_or("fractional hit missing")?;
                assert_eq!(
                    (hit.position, hit.face, fraction(hit)),
                    (target, Some(expected_face), (3, 8))
                );
                assert_eq!(world.reads.borrow().len(), 3);
                assert_eq!(work, SelectionCredits { cells: 2, boxes: 4 });
                assert_eq!(world.states, before);
                assert_eq!(world.writes.get(), 0);
            }
        }
    }
    Ok(())
}

#[test]
fn same_cell_vertical_origin_change_exposes_nearer_partial_occluder() -> Result<(), String> {
    let shapes = catalog(
        &[FULL],
        &[LocalBox {
            min: [0, 512, 0],
            max: [1024; 3],
        }],
    )?;
    let near = pos(1, 0, 0);
    let far = pos(2, 0, 0);
    let world = ReadWorld::new(&[(near, BlockState(2)), (far, BlockState(1))]);
    for (local_y, target, time) in [(256, far, (7, 8)), (768, near, (3, 8))] {
        let mut work = SelectionCredits { cells: 3, boxes: 3 };
        let hit = select_from_origin(
            &world,
            &shapes,
            origin(pos(0, 0, 0), [256, local_y, 512]),
            delta(2048, 0, 0),
            LIMITS,
            &mut work,
        )
        .map_err(show)?
        .ok_or("height-dependent hit missing")?;
        assert_eq!(
            (hit.position, hit.face, fraction(hit)),
            (target, Some(Face::NegativeX), time)
        );
        assert_eq!(work, SelectionCredits { cells: 0, boxes: 0 });
    }
    assert_eq!(world.writes.get(), 0);
    Ok(())
}

#[test]
fn exact_origin_plane_includes_closed_neighbor_with_zero_fraction_and_no_entry_face()
-> Result<(), String> {
    let shapes = catalog(&[FULL], &[])?;
    let neighbor = pos(-1, 0, 0);
    let world = ReadWorld::new(&[(neighbor, BlockState(1))]);
    let mut work = SelectionCredits { cells: 3, boxes: 3 };
    let hit = select_from_origin(
        &world,
        &shapes,
        origin(pos(0, 0, 0), [0, 512, 512]),
        delta(1024, 0, 0),
        LIMITS,
        &mut work,
    )
    .map_err(show)?
    .ok_or("closed origin-plane hit missing")?;
    assert_eq!(
        (hit.position, hit.face, fraction(hit)),
        (neighbor, None, (0, 1))
    );
    assert_eq!(
        &*world.reads.borrow(),
        &[pos(-1, 0, 0), pos(0, 0, 0), pos(1, 0, 0)]
    );
    assert_eq!(work, SelectionCredits { cells: 0, boxes: 0 });
    assert_eq!(world.writes.get(), 0);
    Ok(())
}

#[test]
fn single_tick_endpoints_touch_positive_and_negative_neighbors_exactly() -> Result<(), String> {
    let shapes = catalog(&[FULL], &[])?;
    for (local, dx, target, face) in [
        (1023, 1, pos(1, 0, 0), Face::NegativeX),
        (1, -1, pos(-1, 0, 0), Face::PositiveX),
    ] {
        let world = ReadWorld::new(&[(target, BlockState(1))]);
        let mut work = SelectionCredits { cells: 2, boxes: 2 };
        let hit = select_from_origin(
            &world,
            &shapes,
            origin(pos(0, 0, 0), [local, 512, 512]),
            delta(dx, 0, 0),
            LIMITS,
            &mut work,
        )
        .map_err(show)?
        .ok_or("single-tick endpoint hit missing")?;
        assert_eq!(
            (hit.position, hit.face, fraction(hit)),
            (target, Some(face), (1, 1))
        );
        assert_eq!(world.reads.borrow().len(), 2);
        assert_eq!(world.writes.get(), 0);
    }
    Ok(())
}

#[test]
fn inclusive_box_edge_and_equal_distance_cell_box_axis_ties_remain_exact() -> Result<(), String> {
    let partial = LocalBox {
        min: [256; 3],
        max: [768; 3],
    };
    let shapes = catalog(&[partial, partial], &[])?;
    let world = ReadWorld::new(&[(pos(0, 0, 0), BlockState(1))]);
    let mut work = SelectionCredits { cells: 1, boxes: 2 };
    let hit = select_from_origin(
        &world,
        &shapes,
        origin(pos(0, 0, 0), [256; 3]),
        delta(128, 0, 0),
        LIMITS,
        &mut work,
    )
    .map_err(show)?
    .ok_or("inclusive box-edge hit missing")?;
    assert_eq!((hit.box_index, hit.face, fraction(hit)), (0, None, (0, 1)));
    let shapes = catalog(&[FULL, FULL], &[])?;
    for (states, expected_cell, expected_face) in [
        (
            vec![
                (pos(0, 1, 0), BlockState(1)),
                (pos(1, 0, 0), BlockState(1)),
                (pos(1, 1, 0), BlockState(1)),
            ],
            pos(0, 1, 0),
            Face::NegativeY,
        ),
        (
            vec![(pos(1, 1, 0), BlockState(1))],
            pos(1, 1, 0),
            Face::NegativeX,
        ),
    ] {
        let world = ReadWorld::new(&states);
        let mut work = SelectionCredits { cells: 4, boxes: 8 };
        let hit = select_from_origin(
            &world,
            &shapes,
            origin(pos(0, 0, 0), [256, 256, 512]),
            delta(1536, 1536, 0),
            LIMITS,
            &mut work,
        )
        .map_err(show)?
        .ok_or("fractional corner hit missing")?;
        assert_eq!(
            (hit.position, hit.box_index, hit.face, fraction(hit)),
            (expected_cell, 0, Some(expected_face), (1, 2))
        );
        assert_eq!(work, SelectionCredits { cells: 0, boxes: 0 });
        assert_eq!(world.writes.get(), 0);
    }
    Ok(())
}

#[test]
fn nearer_hit_does_not_hide_unknown_or_unmapped_cell_behind_it() -> Result<(), String> {
    let shapes = catalog(&[FULL], &[])?;
    let near = pos(1, 0, 0);
    let bad = pos(2, 0, 0);
    for unmapped in [false, true] {
        let mut world = ReadWorld::new(&[(near, BlockState(1))]);
        let expected = if unmapped {
            world.states.push((bad, BlockState(99)));
            SelectionError::UnmappedState(BlockState(99))
        } else {
            world.unavailable = Some(bad);
            SelectionError::World {
                position: bad,
                error: WorldError::Unavailable,
            }
        };
        let before = world.states.clone();
        let mut work = SelectionCredits { cells: 5, boxes: 6 };
        assert_eq!(
            select_from_origin(
                &world,
                &shapes,
                origin(pos(0, 0, 0), [256, 512, 512]),
                delta(2048, 0, 0),
                LIMITS,
                &mut work
            ),
            Err(expected)
        );
        assert_eq!(&*world.reads.borrow(), &[pos(0, 0, 0), near, bad]);
        assert_eq!(work, SelectionCredits { cells: 2, boxes: 3 });
        assert_eq!(world.states, before);
        assert_eq!(world.writes.get(), 0);
    }
    Ok(())
}

#[test]
fn whole_region_cell_and_box_credits_are_preflighted_without_partial_debit_or_read()
-> Result<(), String> {
    let shapes = catalog(&[FULL, FULL], &[])?;
    let world = ReadWorld::new(&[]);
    for mut work in [
        SelectionCredits { cells: 2, boxes: 6 },
        SelectionCredits { cells: 3, boxes: 5 },
    ] {
        let before = work;
        assert_eq!(
            select_from_origin(
                &world,
                &shapes,
                origin(pos(0, 0, 0), [256, 512, 512]),
                delta(2048, 0, 0),
                LIMITS,
                &mut work
            ),
            Err(SelectionError::WorkLimit)
        );
        assert_eq!(work, before);
        assert!(world.reads.borrow().is_empty());
    }
    let mut work = SelectionCredits {
        cells: 10,
        boxes: 20,
    };
    assert_eq!(
        select_from_origin(
            &world,
            &shapes,
            origin(pos(0, 0, 0), [256, 512, 512]),
            delta(2048, 0, 0),
            LIMITS,
            &mut work
        )
        .map_err(show)?,
        None
    );
    assert_eq!(
        work,
        SelectionCredits {
            cells: 7,
            boxes: 14
        }
    );
    assert_eq!(world.reads.borrow().len(), 3);
    assert_eq!(world.writes.get(), 0);
    Ok(())
}

#[test]
fn invalid_local_origin_components_refuse_before_work_or_world_access() -> Result<(), String> {
    let shapes = catalog(&[FULL], &[])?;
    let world = ReadWorld::new(&[]);
    for axis in 0..3 {
        for invalid in [1024, u16::MAX] {
            let mut local = [512; 3];
            local[axis] = invalid;
            let mut work = SelectionCredits {
                cells: 9,
                boxes: 11,
            };
            let before = work;
            assert_eq!(
                select_from_origin(
                    &world,
                    &shapes,
                    origin(pos(-2, 3, -4), local),
                    delta(1, 1, 1),
                    LIMITS,
                    &mut work
                ),
                Err(SelectionError::InvalidOrigin)
            );
            assert_eq!(work, before);
        }
    }
    assert!(world.reads.borrow().is_empty());
    assert_eq!(world.writes.get(), 0);
    Ok(())
}

#[test]
fn limits_delta_volume_and_signed_boundary_errors_keep_all_preflight_credits() -> Result<(), String>
{
    let shapes = catalog(&[FULL], &[])?;
    let world = ReadWorld::new(&[]);
    let middle = origin(pos(0, 0, 0), [256, 512, 512]);
    for (start, direction, limits, expected) in [
        (
            middle,
            delta(1, 0, 0),
            SelectionLimits {
                maximum_candidate_cells: 4097,
                ..LIMITS
            },
            SelectionError::InvalidLimits,
        ),
        (
            middle,
            delta(1, 0, 0),
            SelectionLimits {
                maximum_abs_delta_ticks: 65537,
                ..LIMITS
            },
            SelectionError::InvalidLimits,
        ),
        (middle, delta(0, 0, 0), LIMITS, SelectionError::ZeroDelta),
        (
            middle,
            delta(i32::MIN, 0, 0),
            LIMITS,
            SelectionError::DeltaLimit,
        ),
        (
            middle,
            delta(65536, 65536, 65536),
            LIMITS,
            SelectionError::CandidateLimit,
        ),
        (
            middle,
            delta(2048, 0, 0),
            SelectionLimits {
                maximum_candidate_cells: 2,
                ..LIMITS
            },
            SelectionError::CandidateLimit,
        ),
        // The closed origin plane includes a lower neighbor even for +1tick.
        (
            origin(pos(i32::MIN, 0, 0), [0, 512, 512]),
            delta(1, 0, 0),
            LIMITS,
            SelectionError::CoordinateOverflow,
        ),
        (
            origin(pos(i32::MIN, 0, 0), [1, 512, 512]),
            delta(-1, 0, 0),
            LIMITS,
            SelectionError::CoordinateOverflow,
        ),
        (
            origin(pos(i32::MAX, 0, 0), [1023, 512, 512]),
            delta(1, 0, 0),
            LIMITS,
            SelectionError::CoordinateOverflow,
        ),
    ] {
        let mut work = SelectionCredits {
            cells: 4096,
            boxes: 8192,
        };
        let before = work;
        assert_eq!(
            select_from_origin(&world, &shapes, start, direction, limits, &mut work),
            Err(expected)
        );
        assert_eq!(work, before);
    }
    assert!(world.reads.borrow().is_empty());
    assert_eq!(world.writes.get(), 0);
    Ok(())
}

#[test]
fn valid_fractional_origins_near_both_i32_extremes_keep_exact_reduced_fractions()
-> Result<(), String> {
    let shapes = catalog(&[FULL], &[])?;
    for (cell, local, target, dx, face) in [
        (i32::MAX - 1, 256, i32::MAX, 1024, Face::NegativeX),
        (i32::MIN + 1, 768, i32::MIN, -1024, Face::PositiveX),
    ] {
        let world = ReadWorld::new(&[(pos(target, 0, 0), BlockState(1))]);
        let mut work = SelectionCredits { cells: 2, boxes: 2 };
        let hit = select_from_origin(
            &world,
            &shapes,
            origin(pos(cell, 0, 0), [local, 512, 512]),
            delta(dx, 0, 0),
            LIMITS,
            &mut work,
        )
        .map_err(show)?
        .ok_or("signed-extreme hit missing")?;
        assert_eq!(
            (hit.position, hit.face, fraction(hit)),
            (pos(target, 0, 0), Some(face), (3, 4))
        );
        assert_eq!(world.reads.borrow().len(), 2);
        assert_eq!(work, SelectionCredits { cells: 0, boxes: 0 });
    }
    Ok(())
}

#[test]
fn old_center_wrapper_preserves_results_errors_query_order_and_credit_accounting()
-> Result<(), String> {
    #[derive(Clone, Copy)]
    struct Case<'a> {
        cell: BlockPos,
        direction: DeltaTicks,
        limits: SelectionLimits,
        work: SelectionCredits,
        states: &'a [(BlockPos, BlockState)],
        unavailable: Option<BlockPos>,
    }
    let shapes = catalog(&[FULL, FULL], &[])?;
    let base = Case {
        cell: pos(0, 0, 0),
        direction: delta(1024, 0, 0),
        limits: LIMITS,
        work: SelectionCredits {
            cells: 128,
            boxes: 256,
        },
        states: &[],
        unavailable: None,
    };
    let cases = [
        base,
        Case {
            states: &[(pos(1, 0, 0), BlockState(1))],
            ..base
        },
        Case {
            states: &[(pos(0, 0, 0), BlockState(1))],
            ..base
        },
        Case {
            states: &[(pos(1, 0, 0), BlockState(99))],
            ..base
        },
        Case {
            unavailable: Some(pos(1, 0, 0)),
            ..base
        },
        Case {
            direction: delta(0, 0, 0),
            ..base
        },
        Case {
            direction: delta(i32::MAX, 0, 0),
            ..base
        },
        Case {
            limits: SelectionLimits {
                maximum_candidate_cells: 4097,
                ..LIMITS
            },
            ..base
        },
        Case {
            limits: SelectionLimits {
                maximum_candidate_cells: 1,
                ..LIMITS
            },
            ..base
        },
        Case {
            cell: pos(i32::MAX, 0, 0),
            direction: delta(512, 0, 0),
            ..base
        },
        Case {
            work: SelectionCredits { cells: 2, boxes: 3 },
            ..base
        },
    ];
    for case in cases {
        let mut old_world = ReadWorld::new(case.states);
        old_world.unavailable = case.unavailable;
        let mut new_world = ReadWorld::new(case.states);
        new_world.unavailable = case.unavailable;
        let mut old_work = case.work;
        let mut new_work = case.work;
        const CENTER: SelectionOrigin = SelectionOrigin::cell_center(pos(0, 0, 0));
        assert_eq!(CENTER.local_ticks, [512; 3]);
        let center = SelectionOrigin::cell_center(case.cell);
        assert_eq!((center.cell, center.local_ticks), (case.cell, [512; 3]));
        let old = select(
            &old_world,
            &shapes,
            case.cell,
            case.direction,
            case.limits,
            &mut old_work,
        );
        let new = select_from_origin(
            &new_world,
            &shapes,
            center,
            case.direction,
            case.limits,
            &mut new_work,
        );
        assert_eq!(old, new);
        assert_eq!(old_work, new_work);
        assert_eq!(&*old_world.reads.borrow(), &*new_world.reads.borrow());
        assert_eq!((old_world.writes.get(), new_world.writes.get()), (0, 0));
    }
    Ok(())
}
