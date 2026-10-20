//! Exact binary-fraction physics fixtures, not a vanilla physics reference.
use ironleaf_model::BlockPos;
use ironleaf_sim::{
    ground_locomotion::GroundControls,
    player_motion::{MotionError, MotionProfile, MotionSnapshot, PlayerMotionState},
};

fn floor(p: BlockPos) -> Option<bool> {
    Some(p.y == 0)
}
fn profile() -> Result<MotionProfile, MotionError> {
    MotionProfile::new(0.5, 0.125, 1.0, 4.0)
}
fn new() -> Result<PlayerMotionState, MotionError> {
    PlayerMotionState::new(profile()?, [0.5, 1.0, 0.5], 0, floor)
}
fn input(owner: &mut PlayerMotionState, jump: bool) -> Result<(), MotionError> {
    owner
        .prepare_controls(
            GroundControls {
                jump_requested: jump,
                ..GroundControls::default()
            },
            floor,
        )?
        .commit();
    Ok(())
}

#[test]
fn jump_ascent_apex_descent_landing_are_owned_by_exact_server_steps() -> Result<(), MotionError> {
    let mut owner = new()?;
    input(&mut owner, true)?;
    let heights = [1.5, 1.875, 2.125, 2.25, 2.25, 2.125, 1.875, 1.5, 1.0];
    for (i, height) in heights.into_iter().enumerate() {
        let step = owner
            .prepare_step(i as u64 + 1, [0.0; 2], 256, floor)?
            .commit();
        assert_eq!(step.snapshot.position[1], height);
        assert_eq!(step.jumped, i == 0);
        assert_eq!(step.snapshot.grounded, i == 8);
        assert!(step.queries <= 256);
    }
    assert_eq!(owner.snapshot().vertical_velocity, 0.0);
    // Holding the same input cannot consume another rising edge on landing.
    assert!(
        !owner
            .prepare_step(10, [0.0; 2], 256, floor)?
            .commit()
            .jumped
    );
    input(&mut owner, false)?;
    owner.prepare_step(11, [0.0; 2], 256, floor)?.commit();
    input(&mut owner, true)?;
    assert!(
        owner
            .prepare_step(12, [0.0; 2], 256, floor)?
            .commit()
            .jumped
    );
    Ok(())
}

#[test]
fn repeated_inputs_wrong_ticks_and_discarded_previews_grant_no_extra_motion()
-> Result<(), MotionError> {
    let mut owner = new()?;
    for _ in 0..20 {
        input(&mut owner, true)?;
    }
    let before = owner.snapshot();
    for tick in [0, 2, 1000] {
        let mut queries = 0;
        assert_eq!(
            owner
                .prepare_step(tick, [0.0; 2], 256, |_| {
                    queries += 1;
                    Some(false)
                })
                .err(),
            Some(MotionError::UnexpectedTick {
                expected: 1,
                supplied: tick
            })
        );
        assert_eq!(queries, 0);
        assert_eq!(owner.snapshot(), before);
    }
    for _ in 0..3 {
        let prepared = owner.prepare_step(1, [0.0; 2], 256, floor)?;
        assert!(prepared.preview().jumped);
        assert_eq!(prepared.preview().snapshot.position[1], 1.5);
        drop(prepared); // Failed output reservation or stale actor/world publication.
        assert_eq!(owner.snapshot(), before);
        assert_eq!(owner.tick(), 0);
    }
    assert!(owner.prepare_step(1, [0.0; 2], 256, floor)?.commit().jumped);
    assert_eq!(
        owner.prepare_step(1, [0.0; 2], 256, floor).err(),
        Some(MotionError::UnexpectedTick {
            expected: 2,
            supplied: 1
        })
    );
    Ok(())
}

#[test]
fn ceilings_and_missing_support_change_velocity_from_geometry() -> Result<(), MotionError> {
    let mut owner = new()?;
    input(&mut owner, true)?;
    let ceiling = |p: BlockPos| Some(p.y == 0 || p.y == 3);
    let step = owner.prepare_step(1, [0.0; 2], 256, ceiling)?.commit();
    assert!(step.blocked_axes[1]);
    assert!(step.snapshot.position[1] + 1.8 <= 3.0);
    assert_eq!(step.snapshot.vertical_velocity, -0.125);
    assert!(!step.snapshot.grounded);
    let mut falling = new()?;
    let first = falling
        .prepare_step(1, [0.0; 2], 256, |_| Some(false))?
        .commit();
    assert!(!first.snapshot.grounded);
    assert_eq!(first.snapshot.position[1], 1.0);
    assert_eq!(first.snapshot.vertical_velocity, -0.125);
    let next = falling
        .prepare_step(2, [0.0; 2], 256, |_| Some(false))?
        .commit();
    assert_eq!(next.snapshot.position[1], 0.875);
    Ok(())
}

#[test]
fn airborne_jump_and_horizontal_spam_do_not_override_trusted_state() -> Result<(), MotionError> {
    let mut owner = PlayerMotionState::new(profile()?, [0.5, 3.0, 0.5], 0, floor)?;
    input(&mut owner, true)?;
    let first = owner.prepare_step(1, [0.0; 2], 256, floor)?.commit();
    assert!(!first.jumped);
    assert_eq!(first.snapshot.position[1], 3.0);
    assert_eq!(first.snapshot.vertical_velocity, -0.125);
    let before = owner.snapshot();
    for horizontal in [[0.36, 0.0], [0.3, 0.3], [f64::NAN, 0.0]] {
        let mut queries = 0;
        assert_eq!(
            owner
                .prepare_step(2, horizontal, 256, |_| {
                    queries += 1;
                    Some(false)
                })
                .err(),
            Some(MotionError::HorizontalAllowance)
        );
        assert_eq!(queries, 0);
        assert_eq!(owner.snapshot(), before);
    }
    let step = owner.prepare_step(2, [0.2, 0.0], 256, floor)?.commit();
    assert_eq!(step.snapshot.position, [0.7, 2.875, 0.5]);
    Ok(())
}

#[test]
fn exhausted_work_unknown_world_and_input_preview_failure_preserve_every_field()
-> Result<(), MotionError> {
    let mut owner = new()?;
    input(&mut owner, true)?;
    let before = owner.snapshot();
    let exact = owner
        .prepare_step(1, [0.1, 0.1], 256, floor)?
        .preview()
        .queries;
    for budget in 0..exact {
        let mut queries = 0;
        assert!(
            owner
                .prepare_step(1, [0.1, 0.1], budget, |p| {
                    queries += 1;
                    floor(p)
                })
                .is_err()
        );
        assert!(queries <= budget);
        assert_eq!(owner.snapshot(), before);
        assert_eq!(owner.tick(), 0);
    }
    assert!(owner.prepare_step(1, [0.0; 2], 256, |_| None).is_err());
    assert_eq!(owner.snapshot(), before);
    let input = owner.prepare_controls(
        GroundControls {
            crouching: true,
            ..before.controls
        },
        floor,
    )?;
    assert!(input.preview().snapshot.controls.crouching);
    drop(input);
    assert_eq!(owner.snapshot(), before);
    assert!(
        owner
            .prepare_controls(GroundControls::default(), |_| Some(true))
            .is_err()
    );
    assert_eq!(owner.snapshot(), before);
    Ok(())
}

#[test]
fn midair_snapshot_restore_continues_exact_physics_without_refill_or_new_jump_edge()
-> Result<(), MotionError> {
    let mut uninterrupted = new()?;
    input(&mut uninterrupted, true)?;
    uninterrupted
        .prepare_step(1, [0.0; 2], 256, floor)?
        .commit();
    uninterrupted
        .prepare_step(2, [0.0; 2], 256, floor)?
        .commit();
    let snapshot = uninterrupted.snapshot();
    let mut resumed = PlayerMotionState::restore(profile()?, snapshot, 0, floor)?;
    assert_eq!(resumed.snapshot(), snapshot);
    for offset in 1..=8 {
        let expected = uninterrupted
            .prepare_step(2 + offset, [0.0; 2], 256, floor)?
            .commit();
        let actual = resumed.prepare_step(offset, [0.0; 2], 256, floor)?.commit();
        assert_eq!(actual.snapshot, expected.snapshot);
        assert!(!actual.jumped);
    }
    Ok(())
}

#[test]
fn support_below_a_rising_body_does_not_cancel_ascent_or_forge_a_landing() -> Result<(), MotionError>
{
    let world = |p: BlockPos| Some(p.y == 0 || p == (BlockPos { x: 1, y: 1, z: 0 }));
    let snapshot = MotionSnapshot {
        position: [0.5, 1.5, 0.5],
        vertical_velocity: 0.5,
        grounded: false,
        jump_held: true,
        jump_delay: 0,
        controls: GroundControls::default(),
    };
    let mut owner = PlayerMotionState::restore(profile()?, snapshot, 0, world)?;
    let rising = owner.prepare_step(1, [0.3, 0.0], 256, world)?.commit();
    assert_eq!(rising.snapshot.position, [0.8, 2.0, 0.5]);
    assert!(!rising.snapshot.grounded);
    assert_eq!(rising.snapshot.vertical_velocity, 0.375);
    let mut restored = PlayerMotionState::restore(profile()?, rising.snapshot, 0, world)?;
    let continued = restored.prepare_step(1, [0.0; 2], 256, world)?.commit();
    assert_eq!(continued.snapshot.position[1], 2.375);
    assert!(!continued.snapshot.grounded);
    let mut descending = PlayerMotionState::restore(
        profile()?,
        MotionSnapshot {
            grounded: true,
            vertical_velocity: 0.0,
            ..rising.snapshot
        },
        0,
        world,
    )?;
    assert!(
        descending
            .prepare_step(1, [0.0; 2], 256, world)?
            .commit()
            .snapshot
            .grounded
    );
    Ok(())
}

#[test]
fn ledge_contact_at_zero_or_sign_changing_next_velocity_restores_and_continues()
-> Result<(), MotionError> {
    let world = |p: BlockPos| Some(p.y == 0 || p == (BlockPos { x: 1, y: 1, z: 0 }));
    for gravity in [0.125, 0.25] {
        let profile = MotionProfile::new(0.5, gravity, 1.0, 4.0)?;
        let snapshot = MotionSnapshot {
            position: [0.5, 1.875, 0.5],
            vertical_velocity: 0.125,
            grounded: false,
            jump_held: true,
            jump_delay: 0,
            controls: GroundControls::default(),
        };
        let mut owner = PlayerMotionState::restore(profile, snapshot, 0, world)?;
        let settled = owner.prepare_step(1, [0.3, 0.0], 256, world)?.commit();
        assert_eq!(settled.snapshot.position, [0.8, 2.0, 0.5]);
        assert!(settled.snapshot.grounded);
        assert_eq!(settled.snapshot.vertical_velocity, 0.0);
        let mut restored = PlayerMotionState::restore(profile, settled.snapshot, 0, world)?;
        for tick in 1..=3 {
            let expected = owner.prepare_step(tick + 1, [0.0; 2], 256, world)?.commit();
            let actual = restored.prepare_step(tick, [0.0; 2], 256, world)?.commit();
            assert_eq!(actual.snapshot, expected.snapshot);
            assert!(!actual.jumped);
        }
    }
    Ok(())
}

#[test]
fn input_cannot_checkpoint_a_stale_support_phase() -> Result<(), MotionError> {
    let mut owner = new()?;
    let before = owner.snapshot();
    assert_eq!(
        owner
            .prepare_controls(GroundControls::default(), |_| Some(false))
            .err(),
        Some(MotionError::InvalidSnapshot)
    );
    assert_eq!(owner.snapshot(), before);
    assert_eq!(owner.tick(), 0);
    let falling = owner
        .prepare_step(1, [0.0; 2], 256, |_| Some(false))?
        .commit();
    assert!(!falling.snapshot.grounded);
    owner
        .prepare_controls(GroundControls::default(), |_| Some(false))?
        .commit();
    PlayerMotionState::restore(profile()?, owner.snapshot(), 0, |_| Some(false))?;
    Ok(())
}

#[test]
fn world_edit_preview_reconciles_phase_without_clock_impulse_or_edge_credit()
-> Result<(), MotionError> {
    let mut owner = new()?;
    input(&mut owner, true)?;
    let original = owner.snapshot();
    let staged = owner.prepare_world_reconciliation(|_| Some(false))?;
    assert!(!staged.preview().snapshot.grounded);
    assert!(!staged.preview().jumped);
    assert_eq!(staged.preview().tick, 0);
    drop(staged);
    assert_eq!(owner.snapshot(), original);
    owner
        .prepare_world_reconciliation(|_| Some(false))?
        .commit();
    assert_eq!(owner.snapshot().position, original.position);
    assert_eq!(owner.snapshot().vertical_velocity, 0.0);
    assert_eq!(owner.snapshot().jump_held, original.jump_held);
    assert_eq!(owner.tick(), 0);
    for _ in 0..20 {
        owner.prepare_world_reconciliation(floor)?.commit();
    }
    assert_eq!(owner.snapshot(), original);
    assert!(owner.prepare_world_reconciliation(|_| None).is_err());
    assert_eq!(owner.snapshot(), original);
    assert!(owner.prepare_step(1, [0.0; 2], 256, floor)?.commit().jumped);
    Ok(())
}

#[test]
fn new_support_settles_descent_but_does_not_cancel_positive_ascent() -> Result<(), MotionError> {
    for (velocity, grounded, expected_velocity) in
        [(-0.125, true, 0.0), (0.0, true, 0.0), (0.375, false, 0.375)]
    {
        let snapshot = MotionSnapshot {
            position: [0.5, 2.0, 0.5],
            vertical_velocity: velocity,
            grounded: false,
            jump_held: true,
            jump_delay: 0,
            controls: GroundControls::default(),
        };
        let mut owner = PlayerMotionState::restore(profile()?, snapshot, 7, floor)?;
        let raised_floor = |p: BlockPos| Some(p.y == 0 || p.y == 1);
        owner.prepare_world_reconciliation(raised_floor)?.commit();
        assert_eq!(owner.snapshot().grounded, grounded);
        assert_eq!(owner.snapshot().vertical_velocity, expected_velocity);
        assert_eq!(owner.snapshot().position, snapshot.position);
        assert_eq!(owner.snapshot().jump_held, snapshot.jump_held);
        assert_eq!(owner.tick(), 7);
        PlayerMotionState::restore(profile()?, owner.snapshot(), 0, raised_floor)?;
    }
    Ok(())
}

#[test]
fn malformed_profiles_snapshots_and_exhausted_ticks_refuse_before_callbacks()
-> Result<(), MotionError> {
    for values in [
        [0.0, 0.125, 1.0, 4.0],
        [0.5, -1.0, 1.0, 4.0],
        [0.5, 0.125, f64::INFINITY, 4.0],
        [0.5, 0.125, 1.0, 5.0],
    ] {
        assert_eq!(
            MotionProfile::new(values[0], values[1], values[2], values[3]),
            Err(MotionError::InvalidProfile)
        );
    }
    let snapshot = new()?.snapshot();
    for bad in [
        MotionSnapshot {
            vertical_velocity: f64::NAN,
            ..snapshot
        },
        MotionSnapshot {
            vertical_velocity: 0.25,
            ..snapshot
        },
        MotionSnapshot {
            vertical_velocity: -4.1,
            grounded: false,
            ..snapshot
        },
    ] {
        let mut queries = 0;
        assert_eq!(
            PlayerMotionState::restore(profile()?, bad, 0, |_| {
                queries += 1;
                floor(BlockPos { x: 0, y: 0, z: 0 })
            })
            .err(),
            Some(MotionError::InvalidSnapshot)
        );
        assert_eq!(queries, 0);
    }
    assert_eq!(
        PlayerMotionState::restore(
            profile()?,
            MotionSnapshot {
                grounded: false,
                ..snapshot
            },
            0,
            floor
        )
        .err(),
        Some(MotionError::InvalidSnapshot)
    );
    let mut owner = PlayerMotionState::restore(profile()?, snapshot, u64::MAX, floor)?;
    let mut queries = 0;
    assert_eq!(
        owner
            .prepare_step(0, [0.0; 2], 256, |_| {
                queries += 1;
                Some(false)
            })
            .err(),
        Some(MotionError::TickOverflow)
    );
    assert_eq!(queries, 0);
    assert_eq!(owner.snapshot(), snapshot);
    Ok(())
}

#[test]
fn invalid_saved_jump_delay_is_refused_before_any_geometry_query() -> Result<(), MotionError> {
    let owner = new()?;
    for delay in [11, 255] {
        let snapshot = MotionSnapshot {
            jump_delay: delay,
            ..owner.snapshot()
        };
        let mut queries = 0;
        let result = PlayerMotionState::restore(profile()?, snapshot, 0, |cell| {
            queries += 1;
            floor(cell)
        });
        assert!(matches!(result, Err(MotionError::InvalidSnapshot)));
        assert_eq!(queries, 0);
        assert_eq!(owner.snapshot().jump_delay, 0);
    }
    Ok(())
}
