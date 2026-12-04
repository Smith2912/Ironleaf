use ironleaf_model::BlockPos;
use ironleaf_sim::ground_locomotion::{
    GroundControls, GroundMotionError as Error, GroundMotionState, MAXIMUM_OCCUPANCY_QUERIES,
};
fn floor(p: BlockPos) -> bool {
    p.y == 0
}
fn state() -> Result<GroundMotionState, Error> {
    GroundMotionState::new([0.5, 1.0, 0.5], 10)
}
fn controls(crouching: bool, sprinting: bool) -> GroundControls {
    GroundControls {
        crouching,
        sprinting,
        jump_requested: false,
    }
}

#[test]
fn mode_allowances_change_real_accepted_travel_and_crouch_overrides_sprint() -> Result<(), Error> {
    for (mode, distance, too_far) in [
        (controls(false, false), 0.216, 0.36),
        (controls(false, true), 0.57, 0.63),
        (controls(true, false), 0.065, 0.13),
        (controls(true, true), 0.065, 0.13),
    ] {
        let mut owner = state()?;
        owner.set_controls(mode);
        owner
            .stage_move(10, [0.5 + distance, 1.0, 0.5], floor)?
            .commit();
        assert_eq!(owner.position(), [0.5 + distance, 1.0, 0.5]);
        owner.advance_server_tick(11)?;
        let target = [owner.position()[0] + too_far, 1.0, 0.5];
        assert!(matches!(
            owner.stage_move(11, target, floor),
            Err(Error::TravelAllowance)
        ));
    }
    assert_eq!(controls(false, false).body_height(), 1.8);
    assert_eq!(controls(true, true).body_height(), 1.5);
    Ok(())
}

#[test]
fn same_tick_spam_modes_and_idle_ticks_cannot_replenish_or_bank_credit() -> Result<(), Error> {
    let mut owner = state()?;
    owner.stage_move(10, [0.8, 1.0, 0.5], floor)?.commit();
    owner.advance_server_tick(10)?;
    assert!(matches!(
        owner.stage_move(10, [0.7, 1.0, 0.5], floor),
        Err(Error::TravelAllowance)
    ));
    owner.set_controls(controls(false, true));
    owner.stage_move(10, [0.9, 1.0, 0.5], floor)?.commit();
    owner.set_controls(controls(true, false));
    owner.set_controls(controls(false, true));
    assert!(matches!(
        owner.stage_move(10, [1.15, 1.0, 0.5], floor),
        Err(Error::TravelAllowance)
    ));
    owner.advance_server_tick(1_000_000)?;
    assert_eq!(owner.spent_distance(), 0.0);
    assert!(matches!(
        owner.stage_move(1_000_000, [1.6, 1.0, 0.5], floor),
        Err(Error::TravelAllowance)
    ));
    assert_eq!(owner.advance_server_tick(12), Err(Error::StaleTick));
    assert_eq!(owner.tick(), 1_000_000);
    Ok(())
}

#[test]
fn preview_drop_and_world_refusal_preserve_position_tick_distance_and_controls() -> Result<(), Error>
{
    let mut owner = state()?;
    let before = (
        owner.position(),
        owner.tick(),
        owner.spent_distance(),
        owner.controls(),
    );
    let staged = owner.stage_move(11, [0.7, 1.0, 0.5], floor)?;
    assert_eq!(staged.position(), [0.7, 1.0, 0.5]);
    assert_eq!(staged.preview().tick, 11);
    drop(staged); // Models failed output admission or host mutation.
    assert_eq!(
        (
            owner.position(),
            owner.tick(),
            owner.spent_distance(),
            owner.controls()
        ),
        before
    );
    assert!(matches!(
        owner.stage_move(11, [0.7, 1.0, 0.5], |_| true),
        Err(Error::BodyCollision)
    ));
    assert_eq!(
        (
            owner.position(),
            owner.tick(),
            owner.spent_distance(),
            owner.controls()
        ),
        before
    );
    let mut preflight_queries = 0;
    assert!(matches!(
        owner.stage_move(9, [0.7, 1.0, 0.5], |_| {
            preflight_queries += 1;
            false
        }),
        Err(Error::StaleTick)
    ));
    assert_eq!(preflight_queries, 0);
    Ok(())
}

#[test]
fn body_width_headroom_and_full_support_are_checked_beyond_the_center_point() -> Result<(), Error> {
    let mut owner = GroundMotionState::new([0.8, 1.0, 0.5], 0)?;
    let side = |p: BlockPos| floor(p) || p == (BlockPos { x: 1, y: 1, z: 0 });
    assert_eq!(owner.validate_body(side), Err(Error::BodyCollision));
    let ceiling = |p: BlockPos| floor(p) || p.y == 2;
    assert_eq!(owner.validate_body(ceiling), Err(Error::BodyCollision));
    assert!(matches!(
        owner.stage_move(0, [0.9, 1.0, 0.5], |p| p.y == 0 && p.x == 0),
        Err(Error::UnsupportedGround)
    ));
    let mut visits = 0;
    let report = owner
        .stage_move(0, [0.9, 1.0, 0.5], |p| {
            visits += 1;
            floor(p)
        })?
        .commit();
    assert_eq!(report.queries, visits);
    assert!(visits <= MAXIMUM_OCCUPANCY_QUERIES);
    assert_eq!(visits, 6);
    Ok(())
}

#[test]
fn conservative_diagonal_rectangle_refuses_corner_and_diagonal_distance_is_not_per_axis()
-> Result<(), Error> {
    let mut owner = GroundMotionState::new([0.7, 1.0, 0.7], 0)?;
    owner.set_controls(controls(false, true));
    let corner = |p: BlockPos| floor(p) || p == (BlockPos { x: 1, y: 1, z: 0 });
    assert!(matches!(
        owner.stage_move(0, [0.95, 1.0, 0.95], corner),
        Err(Error::BodyCollision)
    ));
    assert!(matches!(
        owner.stage_move(0, [1.15, 1.0, 1.15], floor),
        Err(Error::TravelAllowance)
    ));
    assert_eq!(owner.spent_distance(), 0.0);
    Ok(())
}

#[test]
fn vertical_motion_extreme_coordinates_nonfinite_and_step_preflight_query_nothing()
-> Result<(), Error> {
    let mut owner = state()?;
    owner.set_controls(GroundControls {
        jump_requested: true,
        ..GroundControls::default()
    });
    let mut preflight_queries = 0;
    for y in [1.1, 0.0, 2.0] {
        assert!(matches!(
            owner.stage_move(10, [0.5, y, 0.5], |_| {
                preflight_queries += 1;
                false
            }),
            Err(Error::JumpUnsupported)
        ));
        assert_eq!(preflight_queries, 0);
    }
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(matches!(
            owner.stage_move(10, [value, 1.0, 0.5], |_| {
                preflight_queries += 1;
                false
            }),
            Err(Error::NonFinite)
        ));
        assert_eq!(preflight_queries, 0);
        assert!(matches!(
            GroundMotionState::new([0.0, value, 0.0], 0),
            Err(Error::NonFinite)
        ));
    }
    assert!(matches!(
        GroundMotionState::new([0.0, 1.5, 0.0], 0),
        Err(Error::NonIntegralGround)
    ));
    assert!(matches!(
        GroundMotionState::new([f64::from(i32::MAX), 1.0, 0.0], 0),
        Err(Error::CoordinateRange)
    ));
    assert!(matches!(
        owner.stage_move(10, [2.0, 1.0, 0.5], |_| {
            preflight_queries += 1;
            false
        }),
        Err(Error::StepLimit)
    ));
    assert_eq!(preflight_queries, 0);
    owner.stage_move(10, [0.6, 1.0, 0.5], floor)?.commit();
    assert!(owner.controls().jump_requested); // Key intent alone does not create a jump.
    Ok(())
}

#[test]
fn proposed_controls_body_check_preserves_current_state_and_max_tick_does_not_wrap()
-> Result<(), Error> {
    let mut owner = GroundMotionState::new([-0.1, -1.0, -0.1], u64::MAX)?;
    assert!(
        owner
            .validate_controls(controls(true, true), |p| p.y == -2)
            .is_ok()
    );
    assert_eq!(owner.controls(), GroundControls::default());
    owner.advance_server_tick(u64::MAX)?;
    let report = owner
        .stage_move(u64::MAX, [-0.2, -1.0, -0.1], |p| p.y == -2)?
        .commit();
    assert!(report.queries <= MAXIMUM_OCCUPANCY_QUERIES);
    assert_eq!(owner.tick(), u64::MAX);
    Ok(())
}

#[test]
fn switching_to_crouch_after_walking_admits_no_new_travel_without_refunding_spend()
-> Result<(), Error> {
    let mut owner = GroundMotionState::new([0.0, 1.0, 0.0], 0)?;
    owner.stage_move(0, [0.2, 1.0, 0.0], floor)?.commit();
    owner.set_controls(controls(true, false));
    owner.stage_move(0, [0.2, 1.0, 0.0], floor)?.commit();
    assert_eq!(owner.spent_distance(), 0.2);
    assert!(matches!(
        owner.stage_move(0, [0.21, 1.0, 0.0], floor),
        Err(Error::TravelAllowance)
    ));
    assert_eq!(owner.spent_distance(), 0.2);
    owner.advance_server_tick(1)?;
    owner.stage_move(1, [0.21, 1.0, 0.0], floor)?.commit();
    assert_eq!(owner.position(), [0.21, 1.0, 0.0]);
    Ok(())
}
