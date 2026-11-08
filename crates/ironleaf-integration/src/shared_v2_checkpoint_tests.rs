// Include in the existing actual-store Unix bundle fixture module.
// These tests deliberately cannot mint ROOT's production retirement proof.
mod v2_checkpoint_tests {
    use super::*;
    use crate::shared_alpha_owner::shared_v2_checkpoint::SharedV2CheckpointError;

    fn show(error: impl core::fmt::Debug) -> String {
        format!("{error:?}")
    }

    #[test]
    fn complete_v2_capture_uses_current_ground_and_actual_resident_ticks() -> Result<(), String> {
        let root = temp_root()?;
        let saved = bridge_v2_fixture();
        let policy = shared_motion_policy(&saved)?;
        let mut owner = SharedAlphaOwner::resume_v2(bridge_v2_bundle(&root, saved.clone())?)
            .map_err(|_| "resume")?;
        owner.restore_v2_motion(policy).map_err(show)?;
        let initial_epoch = owner.committed_epoch().map_err(show)?;
        {
            let capture = owner.prepare_v2_checkpoint_capture().map_err(show)?;
            assert_eq!(capture.proposed(), &saved);
            assert!(capture.epoch() == initial_epoch);
        }
        owner
            .prepare_held_ground_tick_for_test(10)
            .map_err(show)?
            .commit();
        let before = owner.snapshot().map_err(show)?;
        let epoch = owner.committed_epoch().map_err(show)?;
        {
            let capture = owner.prepare_v2_checkpoint_capture().map_err(show)?;
            assert_eq!(capture.proposed().policy, saved.policy);
            assert_eq!(capture.proposed().resident_ticks, saved.resident_ticks);
            assert_eq!(capture.proposed().record, before);
            assert_eq!(capture.proposed().record.ground.tick, 10);
            assert_eq!(capture.proposed().record.ledger, saved.record.ledger);
            assert_eq!(capture.proposed().record.table, saved.record.table);
            assert_eq!(capture.proposed().record.playable, saved.record.playable);
            assert!(capture.epoch() == epoch);
            assert!(capture.epoch().is_dirty());
        }
        assert!(owner.validate_committed_epoch(&epoch).is_ok());
        assert_eq!(owner.snapshot().map_err(show)?, before);
        assert_eq!(owner.retained_v2_record(), Some(&saved));
        drop(owner);
        remove_fixture(&root)
    }

    #[test]
    fn held_capture_commit_refuses_without_retirement_and_never_writes() -> Result<(), String> {
        let root = temp_root()?;
        let saved = bridge_v2_fixture();
        let (mut owner, _issuer) = SharedAlphaOwner::resume_v2_loading(
            bridge_v2_bundle(&root, saved.clone())?,
            shared_motion_policy(&saved)?,
        )
        .map_err(|_| "resume")?;
        let target = root.join("shared-alpha.ilxf");
        let original = std::fs::read(&target).map_err(show)?;
        let epoch = owner.committed_epoch().map_err(show)?;
        let capture = owner.prepare_v2_checkpoint_capture().map_err(show)?;
        assert_eq!(capture.proposed(), &saved);
        assert!(matches!(
            capture.commit(),
            Err(SharedV2CheckpointError::Owner(_))
        ));
        assert_eq!(std::fs::read(&target).map_err(show)?, original);
        assert!(!root.join("shared-alpha.ilxf.tmp").exists());
        assert!(root.join(".ironleaf-writer.lock").is_file());
        assert_eq!(owner.retained_v2_record(), Some(&saved));
        assert!(owner.validate_committed_epoch(&epoch).is_ok());
        assert_eq!(owner.generation(), 1);
        assert!(owner.unresolved.is_none());
        drop(owner);
        remove_fixture(&root)
    }

    #[test]
    fn invalid_actual_ledger_or_resident_state_refuses_complete_capture() -> Result<(), String> {
        let root = temp_root()?;
        let saved = bridge_v2_fixture();
        let (mut owner, _issuer) = SharedAlphaOwner::resume_v2_loading(
            bridge_v2_bundle(&root, saved.clone())?,
            shared_motion_policy(&saved)?,
        )
        .map_err(|_| "resume")?;
        let ledger = owner.ledger;
        owner.ledger.source.wood += 1;
        assert!(owner.prepare_v2_checkpoint_capture().is_err());
        owner.ledger = ledger;
        let original_motion = owner.players[0].motion;
        owner.players[0].motion.flags ^= 2;
        assert!(owner.prepare_v2_checkpoint_capture().is_err());
        owner.players[0].motion = original_motion;
        {
            let capture = owner.prepare_v2_checkpoint_capture().map_err(show)?;
            assert_eq!(capture.proposed(), &saved);
        }
        assert_eq!(owner.retained_v2_record(), Some(&saved));
        assert_eq!(owner.generation(), 1);
        drop(owner);
        remove_fixture(&root)
    }

    #[test]
    fn v1_and_unrestored_v2_cannot_invent_complete_capture() -> Result<(), String> {
        let first = temp_root()?;
        let second = temp_root()?;
        let mut legacy =
            SharedAlphaOwner::resume(checkpoint_fixture(&first)?).map_err(|_| "legacy resume")?;
        assert!(legacy.prepare_v2_checkpoint_capture().is_err());
        let saved = bridge_v2_fixture();
        let mut unrestored = SharedAlphaOwner::resume_v2(bridge_v2_bundle(&second, saved.clone())?)
            .map_err(|_| "v2 resume")?;
        assert!(unrestored.prepare_v2_checkpoint_capture().is_err());
        assert_eq!(unrestored.retained_v2_record(), Some(&saved));
        drop(legacy);
        drop(unrestored);
        remove_fixture(&first)?;
        remove_fixture(&second)
    }
}
