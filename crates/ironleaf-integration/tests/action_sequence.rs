//! Original bounded policy fixtures, not reference captures or gameplay acceptance.
use ironleaf_integration::action_sequence::{
    ActionDecision, ActionSequence, BreakAttempt, SequenceError,
};
use ironleaf_model::BlockPos;
const TARGET: BlockPos = BlockPos { x: -2, y: 1, z: 3 };
fn show(e: SequenceError) -> String {
    format!("{e:?}")
}
#[test]
fn start_abort_stop_stage_before_commit_and_tick_ack_is_maximum() -> Result<(), String> {
    let mut owner = ActionSequence::new();
    {
        let prepared = owner.stage_action(0, 0, TARGET, 7, 9).map_err(show)?;
        assert_eq!(prepared.decision(), ActionDecision::Started);
    }
    assert_eq!(owner.last_sequence(), None);
    assert_eq!(owner.attempt(), None);
    assert_eq!(owner.take_tick_ack(), None);
    owner
        .stage_action(0, 0, TARGET, 7, 9)
        .map_err(show)?
        .commit();
    assert_eq!(
        owner.attempt(),
        Some(BreakAttempt {
            target: TARGET,
            actor_revision: 7,
            world_revision: 9
        })
    );
    let prepared = owner.stage_action(3, 3, TARGET, 7, 9).map_err(show)?;
    assert_eq!(
        prepared.decision(),
        ActionDecision::Break(BreakAttempt {
            target: TARGET,
            actor_revision: 7,
            world_revision: 9
        })
    );
    assert_eq!(prepared.sequence(), 3);
    prepared.commit();
    assert_eq!(owner.attempt(), None);
    assert_eq!(owner.pending_ack(), Some(3));
    assert_eq!(owner.take_tick_ack(), Some(3));
    assert_eq!(owner.take_tick_ack(), None);
    owner
        .stage_action(4, 0, TARGET, 8, 10)
        .map_err(show)?
        .commit();
    owner
        .stage_action(5, 2, BlockPos { x: 10, ..TARGET }, 99, 99)
        .map_err(show)?
        .commit();
    assert_eq!(owner.attempt(), None);
    assert_eq!(owner.take_tick_ack(), Some(5));
    Ok(())
}
#[test]
fn invalid_sequences_actions_and_stop_mismatches_preserve_full_tracker() -> Result<(), String> {
    let mut owner = ActionSequence::new();
    assert_eq!(
        owner.stage_action(0, 3, TARGET, 7, 9).err(),
        Some(SequenceError::MissingAttempt)
    );
    owner
        .stage_action(4, 0, TARGET, 7, 9)
        .map_err(show)?
        .commit();
    let before = (owner.last_sequence(), owner.pending_ack(), owner.attempt());
    for (sequence, status, target, ar, wr, expected) in [
        (-1, 0, TARGET, 7, 9, SequenceError::NegativeSequence),
        (4, 2, TARGET, 7, 9, SequenceError::StaleSequence),
        (3, 0, TARGET, 7, 9, SequenceError::StaleSequence),
        (
            5,
            3,
            BlockPos { x: 9, ..TARGET },
            7,
            9,
            SequenceError::TargetMismatch,
        ),
        (5, 3, TARGET, 8, 9, SequenceError::RevisionMismatch),
        (5, 3, TARGET, 7, 10, SequenceError::RevisionMismatch),
    ] {
        assert_eq!(
            owner.stage_action(sequence, status, target, ar, wr).err(),
            Some(expected)
        );
        assert_eq!(
            (owner.last_sequence(), owner.pending_ack(), owner.attempt()),
            before
        );
    }
    for status in [4, 5, 6, 7, 8, 9, u8::MAX] {
        assert_eq!(
            owner.stage_action(5, status, TARGET, 7, 9).err(),
            Some(SequenceError::UnsupportedAction)
        );
        assert_eq!(
            (owner.last_sequence(), owner.pending_ack(), owner.attempt()),
            before
        );
    }
    Ok(())
}
#[test]
fn placement_receipt_is_not_success_and_only_changed_world_invalidates_attempt()
-> Result<(), String> {
    let mut owner = ActionSequence::new();
    owner
        .stage_action(0, 0, TARGET, 1, 2)
        .map_err(show)?
        .commit();
    {
        let candidate = owner.stage_placement(1).map_err(show)?;
        assert_eq!(candidate.decision(), ActionDecision::Placement);
    }
    assert_eq!(owner.last_sequence(), Some(0));
    // Host model refusal/no-op: commit receipt but preserve actual world revision.
    owner.stage_placement(1).map_err(show)?.commit();
    owner.invalidate_world(2);
    assert!(owner.attempt().is_some());
    assert_eq!(owner.take_tick_ack(), Some(1));
    // Host actual changed placement: tracking never grants mutation authority.
    owner.stage_placement(2).map_err(show)?.commit();
    owner.invalidate_world(3);
    assert_eq!(owner.attempt(), None);
    assert_eq!(owner.take_tick_ack(), Some(2));
    assert_eq!(
        owner.stage_action(3, 3, TARGET, 1, 3).err(),
        Some(SequenceError::MissingAttempt)
    );
    Ok(())
}
#[test]
fn maximum_sequence_is_accepted_without_increment_and_then_exhausts_order() -> Result<(), String> {
    let mut owner = ActionSequence::new();
    owner.stage_placement(i32::MAX).map_err(show)?.commit();
    assert_eq!(owner.take_tick_ack(), Some(i32::MAX));
    for sequence in [0, i32::MAX - 1, i32::MAX] {
        assert_eq!(
            owner.stage_placement(sequence).err(),
            Some(SequenceError::StaleSequence)
        );
    }
    assert_eq!(
        owner.stage_placement(i32::MIN).err(),
        Some(SequenceError::NegativeSequence)
    );
    assert_eq!(owner.last_sequence(), Some(i32::MAX));
    assert_eq!(owner.pending_ack(), None);
    Ok(())
}

#[test]
fn parsed_policy_refusal_can_commit_receipt_without_changing_break_attempt() -> Result<(), String> {
    let mut owner = ActionSequence::new();
    owner
        .stage_action(0, 0, TARGET, 1, 2)
        .map_err(show)?
        .commit();
    let attempt = owner.attempt();
    assert_eq!(
        owner.stage_action(1, 4, TARGET, 1, 2).err(),
        Some(SequenceError::UnsupportedAction)
    );
    let receipt = owner.stage_receipt(1).map_err(show)?;
    assert_eq!(receipt.decision(), ActionDecision::Receipt);
    receipt.commit();
    assert_eq!(owner.attempt(), attempt);
    assert_eq!(owner.take_tick_ack(), Some(1));
    assert_eq!(
        owner.stage_action(2, 3, TARGET, 3, 2).err(),
        Some(SequenceError::RevisionMismatch)
    );
    owner.stage_receipt(2).map_err(show)?.commit();
    assert_eq!(owner.attempt(), attempt);
    assert_eq!(owner.pending_ack(), Some(2));
    assert_eq!(
        owner.stage_receipt(2).err(),
        Some(SequenceError::StaleSequence)
    );
    assert_eq!(
        owner.stage_receipt(-1).err(),
        Some(SequenceError::NegativeSequence)
    );
    assert_eq!(owner.last_sequence(), Some(2));
    Ok(())
}

#[test]
fn direction_change_retains_only_the_same_live_break_custody() -> Result<(), String> {
    let mut owner = ActionSequence::new();
    assert_eq!(
        owner.stage_action(0, 1, TARGET, 7, 9).err(),
        Some(SequenceError::MissingAttempt)
    );
    owner
        .stage_action(0, 0, TARGET, 7, 9)
        .map_err(show)?
        .commit();
    let before = (owner.last_sequence(), owner.pending_ack(), owner.attempt());
    for (target, actor, world, error) in [
        (
            BlockPos { x: 9, ..TARGET },
            7,
            9,
            SequenceError::TargetMismatch,
        ),
        (TARGET, 8, 9, SequenceError::RevisionMismatch),
        (TARGET, 7, 10, SequenceError::RevisionMismatch),
    ] {
        assert_eq!(
            owner.stage_action(1, 1, target, actor, world).err(),
            Some(error)
        );
        assert_eq!(
            (owner.last_sequence(), owner.pending_ack(), owner.attempt()),
            before
        );
    }
    let direction = owner.stage_action(1, 1, TARGET, 7, 9).map_err(show)?;
    assert_eq!(direction.decision(), ActionDecision::DirectionChanged);
    drop(direction);
    assert_eq!(
        (owner.last_sequence(), owner.pending_ack(), owner.attempt()),
        before
    );
    owner
        .stage_action(1, 1, TARGET, 7, 9)
        .map_err(show)?
        .commit();
    assert_eq!(owner.attempt(), before.2);
    assert_eq!(owner.pending_ack(), Some(1));
    assert!(matches!(
        owner
            .stage_action(2, 3, TARGET, 7, 9)
            .map_err(show)?
            .decision(),
        ActionDecision::Break(_)
    ));
    Ok(())
}

#[test]
fn unsequenced_control_commit_never_rewrites_prediction_or_ack() -> Result<(), String> {
    let mut owner = ActionSequence::new();
    owner
        .stage_action(7, 0, TARGET, 1, 2)
        .map_err(show)?
        .commit();
    let before = (owner.last_sequence(), owner.pending_ack(), owner.attempt());
    let direction = owner.stage_control(1, TARGET, 1, 2).map_err(show)?;
    assert_eq!(direction.decision(), ActionDecision::DirectionChanged);
    drop(direction);
    assert_eq!(
        (owner.last_sequence(), owner.pending_ack(), owner.attempt()),
        before
    );
    for status in [0, 3, 4, 5, 6, 7, 8, 255] {
        assert_eq!(
            owner.stage_control(status, TARGET, 1, 2).err(),
            Some(SequenceError::UnsupportedAction)
        );
    }
    assert_eq!(
        owner.stage_control(1, TARGET, 9, 2).err(),
        Some(SequenceError::RevisionMismatch)
    );
    assert_eq!(
        owner
            .stage_control(2, BlockPos { x: 9, ..TARGET }, 1, 2)
            .err(),
        Some(SequenceError::TargetMismatch)
    );
    owner.stage_control(1, TARGET, 1, 2).map_err(show)?.commit();
    assert_eq!(
        (owner.last_sequence(), owner.pending_ack(), owner.attempt()),
        before
    );
    assert_eq!(owner.take_tick_ack(), Some(7));
    // Matching cancellation cleans stale custody; never makes an old receipt new.
    owner
        .stage_control(2, TARGET, 99, 99)
        .map_err(show)?
        .commit();
    assert_eq!(owner.last_sequence(), Some(7));
    assert_eq!(owner.pending_ack(), None);
    assert_eq!(owner.attempt(), None);
    assert_eq!(
        owner.stage_control(2, TARGET, 99, 99).err(),
        Some(SequenceError::MissingAttempt)
    );
    assert_eq!(
        owner.stage_action(7, 0, TARGET, 1, 2).err(),
        Some(SequenceError::StaleSequence)
    );
    Ok(())
}
