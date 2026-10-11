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
