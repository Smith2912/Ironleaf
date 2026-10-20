//! Original offline custody fixtures, not captured packets or delivery proof.
use ironleaf_integration::teleport_pending::{TeleportPending, TeleportPendingError};
const POSITION: [f64; 3] = [8.5, 1.0, 8.25];
const ROTATION: [f32; 2] = [45.0, -12.0];

#[test]
fn staging_and_dropping_preserve_owner_then_commit_publishes_exact_authoritative_values()
-> Result<(), TeleportPendingError> {
    let mut owner = TeleportPending::new();
    assert_eq!(owner.last_id(), 0);
    assert_eq!(owner.pending(), None);
    {
        let candidate = owner.stage_new(POSITION, ROTATION, 7, 9)?;
        let pending = candidate.pending();
        assert_eq!(pending.id(), 1);
        assert_eq!(pending.position(), POSITION);
        assert_eq!(pending.rotation(), ROTATION);
        assert_eq!(pending.actor_revision(), 7);
        assert_eq!(pending.world_revision(), 9);
    }
    assert_eq!(owner.last_id(), 0);
    assert_eq!(owner.pending(), None);
    let pending = owner.stage_new(POSITION, ROTATION, 7, 9)?.commit();
    assert_eq!(pending.id(), 1);
    assert_eq!(owner.pending(), Some(pending));
    assert_eq!(owner.last_id(), 1);
    assert_eq!(
        owner.stage_new(POSITION, ROTATION, 7, 9).err(),
        Some(TeleportPendingError::ExistingPending)
    );
    assert_eq!(owner.pending(), Some(pending));
    Ok(())
}

#[test]
fn matching_ack_exposes_authoritative_state_and_clears_only_on_commit()
-> Result<(), TeleportPendingError> {
    let mut owner = TeleportPending::new();
    let pending = owner.stage_new(POSITION, ROTATION, 7, 9)?.commit();
    {
        let ack = owner.stage_ack(pending.id(), 7, 9)?;
        assert_eq!(ack.pending(), pending);
        // Simulate host model refusal: drop instead of acknowledging acceptance.
    }
    assert_eq!(owner.pending(), Some(pending));
    assert_eq!(owner.last_id(), 1);
    assert_eq!(owner.stage_ack(1, 7, 9)?.commit(), pending);
    assert_eq!(owner.pending(), None);
    assert_eq!(owner.last_id(), 1);
    assert_eq!(
        owner.stage_ack(1, 7, 9).err(),
        Some(TeleportPendingError::MissingPending)
    );
    assert_eq!(owner.stage_new(POSITION, ROTATION, 8, 10)?.commit().id(), 2);
    Ok(())
}

#[test]
fn wrong_ids_and_either_changed_revision_preserve_pending_and_high_water()
-> Result<(), TeleportPendingError> {
    let mut owner = TeleportPending::new();
    let pending = owner.stage_new(POSITION, ROTATION, 7, 9)?.commit();
    for (id, ar, wr, error) in [
        (-1, 7, 9, TeleportPendingError::IdMismatch),
        (0, 7, 9, TeleportPendingError::IdMismatch),
        (2, 7, 9, TeleportPendingError::IdMismatch),
        (i32::MAX, 7, 9, TeleportPendingError::IdMismatch),
        (1, 8, 9, TeleportPendingError::RevisionMismatch),
        (1, 7, 10, TeleportPendingError::RevisionMismatch),
    ] {
        assert_eq!(owner.stage_ack(id, ar, wr).err(), Some(error));
        assert_eq!(owner.pending(), Some(pending));
        assert_eq!(owner.last_id(), 1);
    }
    Ok(())
}

#[test]
fn replacement_requires_pending_and_fresh_committed_id_without_accepting_stale_ack()
-> Result<(), TeleportPendingError> {
    let mut owner = TeleportPending::new();
    assert_eq!(
        owner.stage_replacement(POSITION, ROTATION, 7, 9).err(),
        Some(TeleportPendingError::MissingPending)
    );
    let original = owner.stage_new(POSITION, ROTATION, 7, 9)?.commit();
    let next = [9.0, 1.0, 8.25];
    {
        let candidate = owner.stage_replacement(next, ROTATION, 8, 10)?;
        assert_eq!(candidate.pending().id(), 2);
        assert_eq!(candidate.pending().position(), next);
    }
    assert_eq!(owner.pending(), Some(original));
    assert_eq!(owner.last_id(), 1);
    let replacement = owner.stage_replacement(next, ROTATION, 8, 10)?.commit();
    assert_eq!(replacement.id(), 2);
    assert_eq!(replacement.position(), next);
    assert_eq!(replacement.actor_revision(), 8);
    assert_eq!(replacement.world_revision(), 10);
    assert_eq!(
        owner.stage_ack(1, 7, 9).err(),
        Some(TeleportPendingError::IdMismatch)
    );
    assert_eq!(owner.pending(), Some(replacement));
    owner.stage_ack(2, 8, 10)?.commit();
    assert_eq!(owner.pending(), None);
    assert_eq!(owner.last_id(), 2);
    Ok(())
}

#[test]
fn nonfinite_fields_refuse_before_publication_while_physical_policy_remains_host_owned()
-> Result<(), TeleportPendingError> {
    let mut owner = TeleportPending::new();
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for axis in 0..3 {
            let mut position = POSITION;
            position[axis] = bad;
            assert_eq!(
                owner.stage_new(position, ROTATION, 7, 9).err(),
                Some(TeleportPendingError::InvalidPosition)
            );
            assert_eq!(owner.pending(), None);
            assert_eq!(owner.last_id(), 0);
        }
    }
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for axis in 0..2 {
            let mut rotation = ROTATION;
            rotation[axis] = bad;
            assert_eq!(
                owner.stage_new(POSITION, rotation, 7, 9).err(),
                Some(TeleportPendingError::InvalidRotation)
            );
        }
    }
    // Custody checks finiteness only; these values prove no playable bounds.
    let pending = owner
        .stage_new([f64::MAX; 3], [f32::MAX; 2], u64::MAX, u64::MAX)?
        .commit();
    assert_eq!(pending.id(), 1);
    assert_eq!(
        owner.stage_replacement([f64::NAN; 3], ROTATION, 0, 0).err(),
        Some(TeleportPendingError::InvalidPosition)
    );
    assert_eq!(
        owner.stage_replacement(POSITION, [f32::NAN; 2], 0, 0).err(),
        Some(TeleportPendingError::InvalidRotation)
    );
    assert_eq!(owner.pending(), Some(pending));
    assert_eq!(owner.last_id(), 1);
    Ok(())
}

fn stamp() -> ironleaf_integration::teleport_pending::MotionStamp {
    use ironleaf_sim::{ground_locomotion::GroundControls, player_motion::MotionSnapshot};
    ironleaf_integration::teleport_pending::MotionStamp {
        snapshot: MotionSnapshot {
            position: [8.5, 1.875, 8.25],
            vertical_velocity: 0.25,
            grounded: false,
            jump_held: true,
            jump_delay: 0,
            controls: GroundControls {
                crouching: true,
                sprinting: false,
                jump_requested: false,
            },
        },
        tick: 17,
    }
}

#[test]
fn motion_correction_retains_complete_state_and_ack_only_clears_on_commit()
-> Result<(), TeleportPendingError> {
    let mut owner = TeleportPending::new();
    let motion = stamp();
    let staged = owner.stage_motion_new(motion, ROTATION, 7, 9)?;
    let pending = staged.pending();
    assert_eq!(
        pending.position().map(f64::to_bits),
        motion.snapshot.position.map(f64::to_bits)
    );
    assert_eq!(pending.velocity(), [0.0, 0.25, 0.0]);
    assert_eq!(pending.motion_stamp(), Some(motion));
    drop(staged);
    assert_eq!(owner.pending(), None);
    assert_eq!(owner.last_id(), 0);
    let pending = owner.stage_motion_new(motion, ROTATION, 7, 9)?.commit();
    assert_eq!(
        owner.stage_new(POSITION, ROTATION, 7, 9).err(),
        Some(TeleportPendingError::ExistingPending)
    );
    assert_eq!(
        owner.stage_motion_new(motion, ROTATION, 7, 9).err(),
        Some(TeleportPendingError::ExistingPending)
    );
    let ack = owner.stage_motion_ack(pending.id(), 7, 9, motion)?;
    assert_eq!(ack.pending().motion_stamp(), Some(motion));
    drop(ack);
    assert_eq!(owner.pending(), Some(pending));
    assert_eq!(owner.last_id(), 1);
    assert_eq!(owner.stage_motion_ack(1, 7, 9, motion)?.commit(), pending);
    assert_eq!(owner.pending(), None);
    assert_eq!(owner.last_id(), 1);
    assert_eq!(motion, stamp()); // No tick, input edge or snapshot field was consumed.
    assert_eq!(
        owner.stage_motion_ack(1, 7, 9, motion).err(),
        Some(TeleportPendingError::MissingPending)
    );
    Ok(())
}

#[test]
fn stamped_zero_velocity_cannot_downgrade_and_signed_zero_bits_are_exact()
-> Result<(), TeleportPendingError> {
    for velocity in [0.0f64, -0.0] {
        let mut motion = stamp();
        motion.snapshot.position = [-0.0; 3];
        motion.snapshot.vertical_velocity = velocity;
        motion.snapshot.grounded = true;
        let mut owner = TeleportPending::new();
        let pending = owner.stage_motion_new(motion, ROTATION, 7, 9)?.commit();
        assert_eq!(pending.velocity()[1].to_bits(), velocity.to_bits());
        assert_eq!(pending.motion_stamp(), Some(motion));
        assert_eq!(
            owner.stage_ack(1, 7, 9).err(),
            Some(TeleportPendingError::MotionRequired)
        );
        assert_eq!(
            owner.stage_replacement(POSITION, ROTATION, 7, 9).err(),
            Some(TeleportPendingError::MotionRequired)
        );
        for axis in 0..3 {
            let mut altered = motion;
            altered.snapshot.position[axis] = 0.0;
            assert_ne!(motion, altered);
            assert_eq!(
                owner.stage_motion_ack(1, 7, 9, altered).err(),
                Some(TeleportPendingError::MotionMismatch)
            );
        }
        let mut altered = motion;
        altered.snapshot.vertical_velocity = -velocity;
        assert_ne!(motion, altered);
        assert_eq!(
            owner.stage_motion_ack(1, 7, 9, altered).err(),
            Some(TeleportPendingError::MotionMismatch)
        );
        assert_eq!(owner.pending(), Some(pending));
        assert_eq!(owner.last_id(), 1);
        owner.stage_motion_ack(1, 7, 9, motion)?.commit();
    }
    Ok(())
}

#[test]
fn each_phase_control_tick_position_and_velocity_change_refuses_without_consuming_custody()
-> Result<(), TeleportPendingError> {
    let mut motion = stamp();
    motion.snapshot.vertical_velocity = 0.0;
    motion.snapshot.position[1] = 1.0;
    motion.snapshot.grounded = true;
    let mut owner = TeleportPending::new();
    let pending = owner.stage_motion_new(motion, ROTATION, 7, 9)?.commit();
    let mut variants = Vec::new();
    let mut altered = motion;
    altered.tick = u64::MAX;
    variants.push(altered);
    let mut altered = motion;
    altered.snapshot.grounded = false;
    variants.push(altered);
    let mut altered = motion;
    altered.snapshot.jump_held = !altered.snapshot.jump_held;
    variants.push(altered);
    let mut altered = motion;
    altered.snapshot.controls.crouching = !altered.snapshot.controls.crouching;
    variants.push(altered);
    let mut altered = motion;
    altered.snapshot.controls.sprinting = !altered.snapshot.controls.sprinting;
    variants.push(altered);
    let mut altered = motion;
    altered.snapshot.controls.jump_requested = !altered.snapshot.controls.jump_requested;
    variants.push(altered);
    for axis in 0..3 {
        let mut altered = motion;
        altered.snapshot.position[axis] += 1.0;
        variants.push(altered);
    }
    for altered in variants {
        assert_eq!(
            owner.stage_motion_ack(1, 7, 9, altered).err(),
            Some(TeleportPendingError::MotionMismatch)
        );
        assert_eq!(owner.pending(), Some(pending));
        assert_eq!(owner.last_id(), 1);
    }
    let mut invalid = motion;
    invalid.snapshot.vertical_velocity = 0.5;
    assert_eq!(
        owner.stage_motion_ack(1, 7, 9, invalid).err(),
        Some(TeleportPendingError::InvalidMotion)
    );
    let mut airborne = stamp();
    let mut owner = TeleportPending::new();
    let pending = owner.stage_motion_new(airborne, ROTATION, 7, 9)?.commit();
    airborne.snapshot.vertical_velocity = -0.25;
    assert_eq!(
        owner.stage_motion_ack(1, 7, 9, airborne).err(),
        Some(TeleportPendingError::MotionMismatch)
    );
    assert_eq!(owner.pending(), Some(pending));
    Ok(())
}

#[test]
fn motion_ids_revisions_replacements_and_legacy_upgrade_keep_one_exact_owner()
-> Result<(), TeleportPendingError> {
    let mut owner = TeleportPending::new();
    let first = stamp();
    assert_eq!(
        owner.stage_motion_replacement(first, ROTATION, 7, 9).err(),
        Some(TeleportPendingError::MissingPending)
    );
    let original = owner.stage_motion_new(first, ROTATION, 7, 9)?.commit();
    for (id, ar, wr, error) in [
        (-1, 7, 9, TeleportPendingError::IdMismatch),
        (0, 7, 9, TeleportPendingError::IdMismatch),
        (2, 7, 9, TeleportPendingError::IdMismatch),
        (1, 8, 9, TeleportPendingError::RevisionMismatch),
        (1, 7, 10, TeleportPendingError::RevisionMismatch),
    ] {
        assert_eq!(owner.stage_motion_ack(id, ar, wr, first).err(), Some(error));
        assert_eq!(owner.pending(), Some(original));
        assert_eq!(owner.last_id(), 1);
    }
    let mut next = first;
    next.tick += 1;
    next.snapshot.position[1] += 0.25;
    next.snapshot.vertical_velocity = 0.125;
    let candidate = owner.stage_motion_replacement(next, [0.0; 2], 8, 10)?;
    assert_eq!(candidate.pending().id(), 2);
    assert_eq!(candidate.pending().motion_stamp(), Some(next));
    drop(candidate);
    assert_eq!(owner.pending(), Some(original));
    assert_eq!(owner.last_id(), 1);
    let replacement = owner
        .stage_motion_replacement(next, [0.0; 2], 8, 10)?
        .commit();
    assert_eq!(
        owner.stage_motion_ack(1, 7, 9, first).err(),
        Some(TeleportPendingError::IdMismatch)
    );
    assert_eq!(
        owner.stage_motion_ack(2, 8, 10, first).err(),
        Some(TeleportPendingError::MotionMismatch)
    );
    assert_eq!(owner.pending(), Some(replacement));
    owner.stage_motion_ack(2, 8, 10, next)?.commit();
    let legacy = owner.stage_new(POSITION, ROTATION, 9, 11)?.commit();
    assert_eq!(legacy.motion_stamp(), None);
    assert_eq!(legacy.velocity(), [0.0; 3]);
    assert_eq!(
        owner.stage_motion_ack(legacy.id(), 9, 11, first).err(),
        Some(TeleportPendingError::MotionMismatch)
    );
    assert_eq!(owner.pending(), Some(legacy));
    let upgraded = owner
        .stage_motion_replacement(first, ROTATION, 9, 11)?
        .commit();
    assert_eq!(upgraded.motion_stamp(), Some(first));
    assert_eq!(upgraded.id(), 4);
    assert_eq!(
        owner.stage_ack(4, 9, 11).err(),
        Some(TeleportPendingError::MotionRequired)
    );
    Ok(())
}

#[test]
fn malformed_motion_and_rotation_preserve_new_and_replacement_state()
-> Result<(), TeleportPendingError> {
    let valid = stamp();
    let mut variants = Vec::new();
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for axis in 0..3 {
            let mut altered = valid;
            altered.snapshot.position[axis] = value;
            variants.push(altered);
        }
    }
    for value in [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        4.00001,
        -4.00001,
    ] {
        let mut altered = valid;
        altered.snapshot.vertical_velocity = value;
        variants.push(altered);
    }
    let mut altered = valid;
    altered.snapshot.grounded = true;
    variants.push(altered);
    let mut altered = valid;
    altered.snapshot.grounded = true;
    altered.snapshot.vertical_velocity = 0.0;
    variants.push(altered);
    for invalid in variants {
        let mut empty = TeleportPending::new();
        assert_eq!(
            empty.stage_motion_new(invalid, ROTATION, 7, 9).err(),
            Some(TeleportPendingError::InvalidMotion)
        );
        assert_eq!(empty.pending(), None);
        assert_eq!(empty.last_id(), 0);
        let mut owner = TeleportPending::new();
        let pending = owner.stage_motion_new(valid, ROTATION, 7, 9)?.commit();
        assert_eq!(
            owner
                .stage_motion_replacement(invalid, ROTATION, 7, 9)
                .err(),
            Some(TeleportPendingError::InvalidMotion)
        );
        assert_eq!(
            owner.stage_motion_ack(1, 7, 9, invalid).err(),
            Some(TeleportPendingError::InvalidMotion)
        );
        assert_eq!(owner.pending(), Some(pending));
        assert_eq!(owner.last_id(), 1);
    }
    let mut owner = TeleportPending::new();
    assert_eq!(
        owner.stage_motion_new(valid, [f32::NAN; 2], 7, 9).err(),
        Some(TeleportPendingError::InvalidRotation)
    );
    assert_eq!(owner.last_id(), 0);
    assert_eq!(owner.pending(), None);
    let pending = owner.stage_motion_new(valid, ROTATION, 7, 9)?.commit();
    assert_eq!(
        owner
            .stage_motion_replacement(valid, [f32::INFINITY; 2], 7, 9)
            .err(),
        Some(TeleportPendingError::InvalidRotation)
    );
    assert_eq!(owner.pending(), Some(pending));
    assert_eq!(owner.last_id(), 1);
    // Velocity boundary is admitted; profile/geometry qualification remains external.
    for velocity in [-4.0f64, 4.0] {
        let mut owner = TeleportPending::new();
        let mut boundary = valid;
        boundary.snapshot.vertical_velocity = velocity;
        let pending = owner
            .stage_motion_new(boundary, ROTATION, u64::MAX, u64::MAX)?
            .commit();
        assert_eq!(pending.motion_stamp(), Some(boundary));
    }
    Ok(())
}

#[test]
fn correction_custody_includes_nonzero_jump_delay_and_rejects_invalid_delay()
-> Result<(), TeleportPendingError> {
    let mut exact = stamp();
    exact.snapshot.jump_delay = 7;
    let mut owner = TeleportPending::new();
    let pending = owner.stage_motion_new(exact, ROTATION, 7, 9)?.commit();
    for delay in [0, 6, 8, 10] {
        let mut changed = exact;
        changed.snapshot.jump_delay = delay;
        assert_ne!(changed, exact);
        assert_eq!(
            owner.stage_motion_ack(1, 7, 9, changed).err(),
            Some(TeleportPendingError::MotionMismatch)
        );
        assert_eq!(owner.pending(), Some(pending));
        assert_eq!(owner.last_id(), 1);
    }
    for delay in [11, 255] {
        let mut invalid = exact;
        invalid.snapshot.jump_delay = delay;
        assert_eq!(
            owner.stage_motion_ack(1, 7, 9, invalid).err(),
            Some(TeleportPendingError::InvalidMotion)
        );
        assert_eq!(
            owner
                .stage_motion_replacement(invalid, ROTATION, 7, 9)
                .err(),
            Some(TeleportPendingError::InvalidMotion)
        );
        assert_eq!(owner.pending(), Some(pending));
        let mut empty = TeleportPending::new();
        assert_eq!(
            empty.stage_motion_new(invalid, ROTATION, 7, 9).err(),
            Some(TeleportPendingError::InvalidMotion)
        );
        assert_eq!(empty.last_id(), 0);
        assert_eq!(empty.pending(), None);
    }
    drop(owner.stage_motion_ack(1, 7, 9, exact)?);
    assert_eq!(owner.pending(), Some(pending));
    owner.stage_motion_ack(1, 7, 9, exact)?.commit();
    assert_eq!(owner.pending(), None);
    Ok(())
}
