//! Original geometric fixtures, not a Minecraft client or a gravity simulation.
use ironleaf_model::BlockPos;
use ironleaf_sim::ground_locomotion::{
    GroundControls, GroundMotionError as Error, MAXIMUM_FULL_BLOCK_QUERIES,
    resolve_full_block_motion,
};

fn controls() -> GroundControls {
    GroundControls::default()
}
fn floor(p: BlockPos) -> Option<bool> {
    Some(p.y == 0)
}

#[test]
fn fractional_ascent_descent_and_exact_contact_land_without_tunnelling() -> Result<(), Error> {
    let rising =
        resolve_full_block_motion([0.5, 1.0, 0.5], [0.0, 0.42, 0.0], controls(), 256, floor)?;
    assert_eq!(rising.position, [0.5, 1.42, 0.5]);
    assert_eq!(rising.blocked_axes, [false; 3]);
    assert!(!rising.grounded);
    let falling =
        resolve_full_block_motion([0.5, 3.5, 0.5], [0.0, -4.0, 0.0], controls(), 256, floor)?;
    assert_eq!(falling.position, [0.5, 1.0, 0.5]);
    assert_eq!(falling.applied, [0.0, -2.5, 0.0]);
    assert_eq!(falling.blocked_axes, [false, true, false]);
    assert!(falling.grounded);
    let exact =
        resolve_full_block_motion([0.5, 1.25, 0.5], [0.0, -0.25, 0.0], controls(), 256, floor)?;
    assert_eq!(exact.position[1], 1.0);
    assert!(exact.grounded && exact.blocked_axes[1]);
    Ok(())
}

#[test]
fn ceiling_contact_and_stance_use_the_existing_body_dimensions() -> Result<(), Error> {
    let ceiling = |p: BlockPos| Some(p.y == 0 || p.y == 3);
    let standing =
        resolve_full_block_motion([0.5, 1.0, 0.5], [0.0, 0.42, 0.0], controls(), 256, ceiling)?;
    assert!(standing.position[1] + 1.8 <= 3.0);
    assert!(standing.position[1] > 1.19);
    assert!(standing.blocked_axes[1] && !standing.grounded);
    let crouched = GroundControls {
        crouching: true,
        ..controls()
    };
    let raised =
        resolve_full_block_motion([0.5, 1.0, 0.5], [0.0, 0.42, 0.0], crouched, 256, ceiling)?;
    assert_eq!(raised.position[1], 1.42);
    assert!(!raised.blocked_axes[1]);
    Ok(())
}

#[test]
fn wall_stops_normal_travel_and_preserves_tangential_slide_in_both_directions() -> Result<(), Error>
{
    for (start, dx, wall, expected) in [(0.5, 4.0, 1, 0.7), (1.5, -4.0, 0, 1.3)] {
        let report =
            resolve_full_block_motion([start, 1.0, 0.5], [dx, 0.0, 0.75], controls(), 256, |p| {
                Some(p.y == 0 || (p.x == wall && p.y > 0))
            })?;
        assert_eq!(report.position, [expected, 1.0, 1.25]);
        assert_eq!(report.blocked_axes, [true, false, false]);
        assert!(report.grounded);
    }
    // Sliding has an explicit Y-X-Z order, independent of whole-segment integer owners.
    let corner =
        resolve_full_block_motion([0.5, 1.0, 0.5], [1.0, 0.0, 1.0], controls(), 256, |p| {
            Some(p.y == 0 || (p.x == 1 && p.z == 1 && p.y > 0))
        })?;
    assert_eq!(corner.position, [1.5, 1.0, 0.7]);
    assert_eq!(corner.blocked_axes, [false, false, true]);
    Ok(())
}

#[test]
fn support_is_contact_evidence_and_walking_off_an_edge_reports_airborne() -> Result<(), Error> {
    let edge = |p: BlockPos| Some(p.y == 0 && p.x <= 0);
    let partial = resolve_full_block_motion([0.8, 1.0, 0.5], [0.0; 3], controls(), 256, edge)?;
    assert!(partial.grounded); // Some, rather than every, footprint column supports the body.
    let departed =
        resolve_full_block_motion([0.8, 1.0, 0.5], [1.0, 0.0, 0.0], controls(), 256, edge)?;
    assert_eq!(departed.position, [1.8, 1.0, 0.5]);
    assert!(!departed.grounded);
    let fall =
        resolve_full_block_motion(departed.position, [0.0, -0.5, 0.0], controls(), 256, edge)?;
    assert_eq!(fall.position[1], 0.5);
    assert!(!fall.grounded);
    Ok(())
}

#[test]
fn malformed_bounds_and_budget_refuse_before_querying() {
    let mut calls = 0;
    for (start, delta, budget, expected) in [
        ([f64::NAN, 1.0, 0.5], [0.0; 3], 256, Error::NonFinite),
        (
            [0.5, 1.0, 0.5],
            [0.0, f64::INFINITY, 0.0],
            256,
            Error::NonFinite,
        ),
        ([0.5, 1.0, 0.5], [4.0001, 0.0, 0.0], 256, Error::StepLimit),
        (
            [f64::from(i32::MIN), 1.0, 0.5],
            [0.0; 3],
            256,
            Error::CoordinateRange,
        ),
        (
            [f64::from(i32::MAX) - 8.0, 1.0, 0.5],
            [1.0, 0.0, 0.0],
            256,
            Error::CoordinateRange,
        ),
        ([0.5, 1.0, 0.5], [0.0; 3], 0, Error::QueryLimit),
        ([0.5, 1.0, 0.5], [0.0; 3], 257, Error::InvalidQueryLimit),
    ] {
        assert_eq!(
            resolve_full_block_motion(start, delta, controls(), budget, |_| {
                calls += 1;
                Some(false)
            }),
            Err(expected)
        );
    }
    assert_eq!(calls, 0);
}

#[test]
fn blocked_start_unknown_cells_and_exhausted_queries_never_publish_partial_motion()
-> Result<(), Error> {
    let start = [0.5, 1.0, 0.5];
    assert_eq!(
        resolve_full_block_motion(start, [0.0, 0.42, 0.0], controls(), 256, |_| Some(true)),
        Err(Error::BodyCollision)
    );
    let unknown = BlockPos { x: 0, y: 2, z: 0 };
    assert_eq!(
        resolve_full_block_motion(start, [0.1, 0.0, 0.0], controls(), 256, |p| {
            if p == unknown { None } else { floor(p) }
        }),
        Err(Error::WorldUnavailable(unknown))
    );
    let expected = resolve_full_block_motion(start, [0.2, 0.0, 0.2], controls(), 256, floor)?;
    assert!(expected.queries <= MAXIMUM_FULL_BLOCK_QUERIES);
    for budget in 1..expected.queries {
        let mut calls = 0;
        assert_eq!(
            resolve_full_block_motion(start, [0.2, 0.0, 0.2], controls(), budget, |p| {
                calls += 1;
                floor(p)
            }),
            Err(Error::QueryLimit)
        );
        assert_eq!(calls, budget);
        assert_eq!(start, [0.5, 1.0, 0.5]);
    }
    let exact =
        resolve_full_block_motion(start, [0.2, 0.0, 0.2], controls(), expected.queries, floor)?;
    assert_eq!(exact, expected);
    Ok(())
}

#[test]
fn contact_rounding_never_crosses_wall_faces_at_positive_or_negative_coordinates()
-> Result<(), Error> {
    for cell in [-1_000_000, -32, -1, 0, 1, 32, 1_000_000] {
        for positive in [false, true] {
            let origin = if positive {
                f64::from(cell) - 0.8
            } else {
                f64::from(cell) + 1.8
            };
            let report = resolve_full_block_motion(
                [origin, 1.0, 0.5],
                [if positive { 4.0 } else { -4.0 }, 0.0, 0.0],
                controls(),
                256,
                |p| Some(p.y == 0 || (p.x == cell && p.y > 0)),
            )?;
            assert!(report.blocked_axes[0]);
            if positive {
                assert!(report.position[0] + 0.3 <= f64::from(cell));
            } else {
                assert!(report.position[0] - 0.3 >= f64::from(cell) + 1.0);
            }
        }
    }
    Ok(())
}

#[test]
fn movement_into_unknown_space_is_refused_even_after_an_earlier_known_wall() {
    let unavailable = BlockPos { x: 3, y: 1, z: 0 };
    assert_eq!(
        resolve_full_block_motion([0.5, 1.0, 0.5], [4.0, 0.0, 0.0], controls(), 256, |p| {
            if p == unavailable {
                None
            } else {
                Some(p.y == 0 || (p.x == 1 && p.y > 0))
            }
        }),
        Err(Error::WorldUnavailable(unavailable))
    );
}

#[test]
fn exact_horizontal_end_contact_allows_tangential_and_away_motion() -> Result<(), Error> {
    for axis in [0, 2] {
        for positive in [false, true] {
            let mut start = [0.5, 1.0, 0.5];
            if !positive {
                start[axis] = 1.5;
            }
            let wall = if positive { 1 } else { 0 };
            let occupied = |p: BlockPos| {
                Some(p.y == 0 || (if axis == 0 { p.x } else { p.z }) == wall && p.y > 0)
            };
            let mut delta = [0.0; 3];
            delta[axis] = if positive { 0.2 } else { -0.2 };
            let touching = resolve_full_block_motion(start, delta, controls(), 256, occupied)?;
            assert!(touching.blocked_axes[axis]);
            let mut tangent = [0.0; 3];
            tangent[2 - axis] = 0.25;
            let slid =
                resolve_full_block_motion(touching.position, tangent, controls(), 256, occupied)?;
            assert_eq!(slid.blocked_axes, [false; 3]);
            assert_eq!(slid.position[axis], touching.position[axis]);
            let mut away = [0.0; 3];
            away[axis] = if positive { -0.25 } else { 0.25 };
            let left = resolve_full_block_motion(slid.position, away, controls(), 256, occupied)?;
            assert_eq!(left.blocked_axes, [false; 3]);
            assert_eq!(left.position[axis], slid.position[axis] + away[axis]);
        }
    }
    Ok(())
}

#[test]
fn a_known_support_cell_cannot_hide_a_later_unknown_support_cell() {
    let unknown = BlockPos { x: 1, y: 0, z: 0 };
    let mut support_seen = false;
    let result = resolve_full_block_motion([0.8, 1.0, 0.5], [0.0; 3], controls(), 256, |p| {
        if p == unknown {
            assert!(support_seen);
            None
        } else {
            if p.y == 0 {
                support_seen = true;
            }
            Some(p.y == 0)
        }
    });
    assert_eq!(result, Err(Error::WorldUnavailable(unknown)));
}

#[test]
fn vertical_faces_and_valid_coordinate_extremes_remain_nonpenetrating() -> Result<(), Error> {
    for base in [-1_000_000, -8, 0, 8, 1_000_000] {
        let floor_y = f64::from(base);
        let landing = resolve_full_block_motion(
            [0.5, floor_y + 3.0, 0.5],
            [0.0, -4.0, 0.0],
            controls(),
            256,
            |p| Some(p.y == base),
        )?;
        assert_eq!(landing.position[1], floor_y + 1.0);
        assert!(landing.grounded && landing.blocked_axes[1]);
        let ceiling = resolve_full_block_motion(
            [0.5, floor_y - 2.0, 0.5],
            [0.0, 4.0, 0.0],
            controls(),
            256,
            |p| Some(p.y == base),
        )?;
        assert!(ceiling.position[1] + 1.8 <= floor_y);
        assert!(ceiling.blocked_axes[1]);
    }
    for x in [f64::from(i32::MIN) + 8.0, f64::from(i32::MAX) - 8.0] {
        let result = resolve_full_block_motion([x, 1.0, 0.5], [0.0; 3], controls(), 256, floor)?;
        assert_eq!(result.position, [x, 1.0, 0.5]);
        assert!(result.grounded);
    }
    Ok(())
}
