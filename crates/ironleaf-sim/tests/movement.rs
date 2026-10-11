//! Independently authored pure fixtures; compile only, never execute here.
use ironleaf_model::{BlockPos, BlockState, WorldError};
use ironleaf_sim::movement::{MotionDelta, MotionError, MotionLimits, move_point};

const ORIGIN: BlockPos = BlockPos { x: 0, y: 0, z: 0 };
fn limits(distance: u32, queries: usize) -> MotionLimits {
    MotionLimits {
        maximum_distance_cells: distance,
        maximum_queries: queries,
    }
}
fn solid(state: BlockState) -> bool {
    state == BlockState(1)
}

#[test]
fn clear_motion_queries_initial_then_unit_cells_in_xyz_order() -> Result<(), MotionError> {
    let mut actor = ORIGIN;
    let mut visited = Vec::new();
    let report = move_point(
        &mut actor,
        MotionDelta { x: 2, y: -1, z: 1 },
        limits(4, 5),
        |position| {
            visited.push(position);
            Ok(BlockState(0))
        },
        solid,
    )?;
    assert_eq!(
        visited,
        [
            ORIGIN,
            BlockPos { x: 1, y: 0, z: 0 },
            BlockPos { x: 2, y: 0, z: 0 },
            BlockPos { x: 2, y: -1, z: 0 },
            BlockPos { x: 2, y: -1, z: 1 }
        ]
    );
    assert_eq!(report.position, BlockPos { x: 2, y: -1, z: 1 });
    assert_eq!(actor, report.position);
    assert_eq!(report.queries, 5);
    assert_eq!(report.blocked_axes, [false; 3]);
    Ok(())
}

#[test]
fn solid_stops_only_one_axis_and_later_axes_use_last_clear_cell() -> Result<(), MotionError> {
    let mut actor = ORIGIN;
    let mut visited = Vec::new();
    let report = move_point(
        &mut actor,
        MotionDelta { x: 3, y: 2, z: -1 },
        limits(6, 8),
        |position| {
            visited.push(position);
            Ok(
                if position == (BlockPos { x: 2, y: 0, z: 0 })
                    || position == (BlockPos { x: 1, y: 2, z: 0 })
                {
                    BlockState(1)
                } else {
                    BlockState(0)
                },
            )
        },
        solid,
    )?;
    assert_eq!(
        visited,
        [
            ORIGIN,
            BlockPos { x: 1, y: 0, z: 0 },
            BlockPos { x: 2, y: 0, z: 0 },
            BlockPos { x: 1, y: 1, z: 0 },
            BlockPos { x: 1, y: 2, z: 0 },
            BlockPos { x: 1, y: 1, z: -1 }
        ]
    );
    assert_eq!(actor, BlockPos { x: 1, y: 1, z: -1 });
    assert_eq!(report.blocked_axes, [true, true, false]);
    assert_eq!(report.queries, 6);
    Ok(())
}

#[test]
fn distance_extrema_and_coordinate_overflow_precede_callbacks() {
    for (start, delta, policy, expected) in [
        (
            ORIGIN,
            MotionDelta { x: 1, y: 1, z: 0 },
            limits(1, 20),
            MotionError::DistanceLimit,
        ),
        (
            ORIGIN,
            MotionDelta {
                x: i32::MIN,
                y: i32::MIN,
                z: 0,
            },
            limits(u32::MAX, 20),
            MotionError::DistanceLimit,
        ),
        (
            BlockPos {
                x: i32::MAX,
                ..ORIGIN
            },
            MotionDelta { x: 1, y: 0, z: 0 },
            limits(1, 20),
            MotionError::CoordinateOverflow,
        ),
        (
            BlockPos {
                x: i32::MIN,
                ..ORIGIN
            },
            MotionDelta { x: -1, y: 0, z: 0 },
            limits(1, 20),
            MotionError::CoordinateOverflow,
        ),
        (
            BlockPos { x: -1, ..ORIGIN },
            MotionDelta {
                x: i32::MIN,
                y: 0,
                z: 0,
            },
            limits(u32::MAX, 20),
            MotionError::CoordinateOverflow,
        ),
        (
            BlockPos {
                y: i32::MAX,
                ..ORIGIN
            },
            MotionDelta { x: 0, y: 1, z: 0 },
            limits(1, 20),
            MotionError::CoordinateOverflow,
        ),
        (
            BlockPos {
                z: i32::MAX,
                ..ORIGIN
            },
            MotionDelta { x: 0, y: 0, z: 1 },
            limits(1, 20),
            MotionError::CoordinateOverflow,
        ),
    ] {
        let mut actor = start;
        let mut queried = 0;
        let mut inspected = 0;
        let result = move_point(
            &mut actor,
            delta,
            policy,
            |_| {
                queried += 1;
                Ok(BlockState(0))
            },
            |_| {
                inspected += 1;
                false
            },
        );
        assert_eq!(result, Err(expected));
        assert_eq!(actor, start);
        assert_eq!(queried, 0);
        assert_eq!(inspected, 0);
    }
}

#[test]
fn valid_i32_min_delta_is_bounded_by_queries_without_abs_overflow() {
    let mut actor = ORIGIN;
    let mut visited = Vec::new();
    let result = move_point(
        &mut actor,
        MotionDelta {
            x: i32::MIN,
            y: 0,
            z: 0,
        },
        limits(1 << 31, 2),
        |position| {
            visited.push(position);
            Ok(BlockState(0))
        },
        solid,
    );
    assert_eq!(result, Err(MotionError::QueryLimit));
    assert_eq!(visited, [ORIGIN, BlockPos { x: -1, y: 0, z: 0 }]);
    assert_eq!(actor, ORIGIN);
}

#[test]
fn initial_block_or_world_error_preserves_actor_even_for_zero_delta() {
    let delta = MotionDelta { x: 0, y: 0, z: 0 };
    let mut actor = ORIGIN;
    assert_eq!(
        move_point(
            &mut actor,
            delta,
            limits(0, 1),
            |_| Ok(BlockState(1)),
            solid
        ),
        Err(MotionError::StartingBlocked)
    );
    assert_eq!(actor, ORIGIN);
    assert_eq!(
        move_point(
            &mut actor,
            delta,
            limits(0, 1),
            |_| Err(WorldError::Unavailable),
            solid
        ),
        Err(MotionError::World(WorldError::Unavailable))
    );
    assert_eq!(actor, ORIGIN);
    assert_eq!(
        move_point(
            &mut actor,
            delta,
            limits(0, 1),
            |_| Err(WorldError::Capacity),
            solid
        ),
        Err(MotionError::World(WorldError::Capacity))
    );
    assert_eq!(actor, ORIGIN);
}

#[test]
fn query_limit_precedes_each_query_and_staged_motion_rolls_back() {
    let delta = MotionDelta { x: 1, y: 1, z: 0 };
    for budget in 0..3 {
        let mut actor = ORIGIN;
        let mut queries = 0;
        let result = move_point(
            &mut actor,
            delta,
            limits(2, budget),
            |_| {
                queries += 1;
                Ok(BlockState(0))
            },
            solid,
        );
        assert_eq!(result, Err(MotionError::QueryLimit));
        assert_eq!(queries, budget);
        assert_eq!(actor, ORIGIN);
    }
}

#[test]
fn unavailable_later_axis_preserves_actor_and_leaves_callback_effects_visible() {
    let mut actor = ORIGIN;
    let unavailable = BlockPos { x: 1, y: 1, z: 0 };
    let mut visited = Vec::new();
    let result = move_point(
        &mut actor,
        MotionDelta { x: 1, y: 1, z: 1 },
        limits(3, 8),
        |position| {
            visited.push(position);
            if position == unavailable {
                Err(WorldError::Unavailable)
            } else {
                Ok(BlockState(0))
            }
        },
        solid,
    );
    assert_eq!(result, Err(MotionError::World(WorldError::Unavailable)));
    assert_eq!(actor, ORIGIN);
    assert_eq!(
        visited,
        [ORIGIN, BlockPos { x: 1, y: 0, z: 0 }, unavailable]
    );
}

#[test]
fn zero_delta_still_queries_initial_cell_and_clear_success_uses_one_budget()
-> Result<(), MotionError> {
    let mut actor = BlockPos {
        x: i32::MIN,
        y: i32::MAX,
        z: -1,
    };
    let start = actor;
    let mut queried = Vec::new();
    let report = move_point(
        &mut actor,
        MotionDelta { x: 0, y: 0, z: 0 },
        limits(0, 1),
        |position| {
            queried.push(position);
            Ok(BlockState(8))
        },
        solid,
    )?;
    assert_eq!(actor, start);
    assert_eq!(queried, [start]);
    assert_eq!(report.position, start);
    assert_eq!(report.queries, 1);
    assert_eq!(report.blocked_axes, [false; 3]);
    Ok(())
}
