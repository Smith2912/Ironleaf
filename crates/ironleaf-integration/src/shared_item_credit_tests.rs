// Actual original model/guard producers; output completion is simulated.
// No native close, elapsed-time, factory or client acceptance is established.
mod earned_item_credit_tests {
    use super::*;
    fn show(error: impl core::fmt::Debug) -> String {
        format!("{error:?}")
    }
    fn earn(
        owner: &mut SharedAlphaOwner,
        permits: &[Option<SharedResidentPermit>; 2],
        looks: [Option<[f32; 2]>; 2],
    ) -> Result<SharedItemTickCredit, String> {
        let prepared = match (&permits[0], &permits[1]) {
            (Some(first), Some(second)) => owner
                .prepare_v2_group_motion(&[first, second], [SharedGroupMotionInput::default(); 2]),
            (Some(first), None) => {
                owner.prepare_v2_group_motion(&[first], [SharedGroupMotionInput::default(); 2])
            }
            _ => return Err("fixture membership".into()),
        }
        .map_err(show)?;
        let mut committed = Some(prepared.prepare_outputs(looks).map_err(show)?.commit());
        let credit = owner
            .finish_v2_group_motion_with_item_credit(&mut committed)
            .map_err(show)?;
        assert!(committed.is_none());
        Ok(credit)
    }
    fn drain(
        owner: &mut SharedAlphaOwner,
        permits: &mut [Option<SharedResidentPermit>; 2],
    ) -> Result<(), String> {
        for permit in permits.iter_mut().flatten() {
            let mut ended = false;
            for _ in 0..16 {
                if owner.pop_output(permit).map_err(show)?.is_none() {
                    ended = true;
                    break;
                }
            }
            assert!(ended);
        }
        Ok(())
    }

    #[test]
    fn actual_mint_roster_excludes_later_activation_but_includes_new_observer() -> Result<(), String>
    {
        let mut saved = shared_items_model_tests::capacity_fixture(false)?;
        for slot in &mut saved.record.playable.actors.entries[1].inventory[..36] {
            *slot = None;
        }
        saved.record.ledger.source.wood -= 36 * 64 * 2;
        validate_shared_alpha_record(&saved.record, checkpoint_limits()).map_err(show)?;
        let source_ledger = saved.record.ledger.source;
        let ((root, mut owner, mut permits, bindings), mut held) =
            model_play_fixture_with_seed(1, true, saved)?;
        // Reconcile the original resident through an actual prior earned credit.
        let mut initial_credit = Some(earn(&mut owner, &permits, [None; 2])?);
        let first = permits[0].as_ref().ok_or("first")?;
        let prepared = owner
            .prepare_v2_item_step(&mut initial_credit, &[first])
            .map_err(show)?;
        assert_eq!(
            prepared.outcome(),
            SharedItemOutcome::Visibility {
                resident: first.player(),
                item_id: 1
            }
        );
        let mut initial_commit = Some(prepared.commit());
        owner
            .finish_v2_item_step(&mut initial_commit)
            .map_err(show)?;
        assert!(initial_credit.is_none() && initial_commit.is_none());
        drain(&mut owner, &mut permits)?;
        let mut credit = Some(earn(&mut owner, &permits, [None; 2])?);
        let mint_epoch = owner.committed_epoch().map_err(show)?;
        let handle = held[1].as_ref().ok_or("actual retained held handle")?;
        let mut receipt = Some({
            let mut guard = owner.prepare_v2_loading_guard(handle).map_err(show)?;
            guard
                .prepare_initial_plan(
                    &bindings,
                    guarded_initial_plan_tests::limits(),
                    guarded_initial_plan_tests::credits(&bindings),
                )
                .map_err(show)?
                .commit_model()
        });
        owner
            .observe_v2_loading_output(handle, &mut receipt)
            .map_err(show)?;
        let pending = owner.players[1]
            .v2_loading_permit
            .as_ref()
            .ok_or("held permit")?
            .correction()
            .pending()
            .ok_or("actual pending loading correction")?;
        let rotation = pending.rotation();
        let ack = ironleaf_java::teleport::TeleportAccept {
            id: pending.id(),
            position: pending.position(),
            yaw: rotation[0],
            pitch: rotation[1],
        };
        owner
            .accept_v2_loading_correction(handle, ack)
            .map_err(show)?;
        owner.record_v2_loading_batch(handle, 1.0).map_err(show)?;
        owner.record_v2_loaded(handle).map_err(show)?;
        permits[1] = Some(owner.activate_v2_play(&mut held[1]).map_err(show)?);
        assert!(held[1].is_none());
        assert_eq!(
            owner.committed_epoch().map_err(show)?.epoch(),
            mint_epoch.epoch()
        );
        let first = permits[0].as_ref().ok_or("mint participant")?;
        let second = permits[1]
            .as_ref()
            .ok_or("actual newly activated observer")?;
        let source = credit.as_ref().ok_or("retained earned credit")?;
        assert!(source.allows_collector(first));
        assert!(!source.allows_collector(second));
        owner
            .check_v2_item_credit(source, &[first, second])
            .map_err(show)?;
        // New current observer is required even though it is not an old collector.
        assert!(owner.check_v2_item_credit(source, &[first]).is_err());
        let prepared = owner
            .prepare_v2_item_step(&mut credit, &[first, second])
            .map_err(show)?;
        assert_eq!(
            prepared.outcome(),
            SharedItemOutcome::Visibility {
                resident: second.player(),
                item_id: 1
            }
        );
        let mut committed = Some(prepared.commit());
        owner.finish_v2_item_step(&mut committed).map_err(show)?;
        assert!(credit.is_none() && committed.is_none());
        drain(&mut owner, &mut permits)?;
        // The new resident can collect only after another genuine group step;
        // the first resident's actual storage is full and cannot take this item.
        let mut next_credit = Some(earn(&mut owner, &permits, [None; 2])?);
        let first = permits[0].as_ref().ok_or("first")?;
        let second = permits[1].as_ref().ok_or("new resident")?;
        let prepared = owner
            .prepare_v2_item_step(&mut next_credit, &[first, second])
            .map_err(show)?;
        assert_eq!(
            prepared.outcome(),
            SharedItemOutcome::Pickup {
                collector: second.player(),
                item_id: 1,
                accepted: 10
            }
        );
        let mut next_commit = Some(prepared.commit());
        owner.finish_v2_item_step(&mut next_commit).map_err(show)?;
        assert!(next_credit.is_none() && next_commit.is_none());
        assert!(owner.ground.items().is_empty());
        assert_eq!(owner.snapshot().map_err(show)?.ledger.source, source_ledger);
        drain(&mut owner, &mut permits)?;
        drop((owner, permits, held));
        remove_fixture(&root)
    }

    #[test]
    fn pending_credit_allows_actual_ack_and_completed_nonclock_epoch_before_service()
    -> Result<(), String> {
        let (root, mut owner, mut permits, _) = model_play_fixture(2)?;
        let mut credit = Some(earn(&mut owner, &permits, [Some([12.0, 34.0]), None])?);
        let tick = owner.v2_group_tick().map_err(show)?;
        let epoch = owner.committed_epoch().map_err(show)?;
        let output = owner
            .prepare_output(permits[0].as_mut().ok_or("first")?)
            .map_err(show)?
            .ok_or("actual correction head")?;
        assert_eq!(output.packet_id(), ironleaf_java::teleport::CORRECTION_ID);
        let correction = ironleaf_java::teleport::decode_correction(
            output.payload(),
            ironleaf_java::teleport::TeleportLimits {
                maximum_payload_bytes: 80,
            },
        )
        .map_err(show)?;
        let ack = ironleaf_java::teleport::TeleportAccept {
            id: correction.id,
            position: correction.state.position,
            yaw: correction.state.yaw,
            pitch: correction.state.pitch,
        };
        let native_pending = output.commit();
        let first = permits[0].as_ref().ok_or("first")?;
        let second = permits[1].as_ref().ok_or("second")?;
        let before = owner.snapshot().map_err(show)?;
        assert!(
            owner
                .prepare_v2_item_step(&mut credit, &[first, second])
                .err()
                .is_some_and(|error| error.is_retryable_output_refusal())
        );
        assert!(credit.is_some());
        assert_eq!(owner.snapshot().map_err(show)?, before);
        let mut wrong = ack;
        wrong.position[0] += 1.0;
        assert!(owner.accept_v2_play_correction(first, wrong).is_err());
        // A refused predicted Q is repaired from actual inventory even while
        // the old native correction fence is retained. Queuing the newer resync
        // must neither replace that receipt nor clear its correction.
        owner.resync_v2_item_inventory(first).map_err(show)?;
        assert_eq!(owner.snapshot().map_err(show)?, before);
        assert!(matches!(
            owner.resync_v2_item_inventory(first),
            Err(SharedPlayError::Owner(SharedOperationError::Busy))
        ));
        assert!(!owner.v2_correction_output_drained(first).map_err(show)?);
        assert!(owner.committed_epoch().map_err(show)?.epoch() > epoch.epoch());
        owner
            .check_v2_item_credit(credit.as_ref().ok_or("same credit")?, &[first, second])
            .map_err(show)?;
        // Model-local accepted output completion only; physical delivery is not inferred.
        owner
            .complete_v2_output(first, &native_pending)
            .map_err(show)?;
        assert!(owner.complete_v2_output(first, &native_pending).is_err());
        assert!(!owner.v2_correction_output_drained(first).map_err(show)?);
        drain(&mut owner, &mut permits)?;
        let first = permits[0].as_ref().ok_or("first")?;
        let second = permits[1].as_ref().ok_or("second")?;
        assert!(owner.v2_correction_output_drained(first).map_err(show)?);
        let after_resync_epoch = owner.committed_epoch().map_err(show)?.epoch();
        owner.accept_v2_play_correction(first, ack).map_err(show)?;
        assert!(owner.accept_v2_play_correction(first, ack).is_err());
        assert_eq!(
            owner.committed_epoch().map_err(show)?.epoch(),
            after_resync_epoch
        );
        // After the actual ACK, a queued resync is genuine output Busy rather
        // than correction Busy. Abandoning these actual group guards must not
        // advance time, mutate custody, or invalidate the original item credit.
        owner.resync_v2_item_inventory(first).map_err(show)?;
        let queued_resync = owner.snapshot().map_err(show)?;
        let queued_epoch = owner.committed_epoch().map_err(show)?;
        assert!(matches!(
            owner
                .prepare_v2_group_motion(&[first, second], [SharedGroupMotionInput::default(); 2])
                .map_err(show)?
                .prepare_outputs([None; 2]),
            Err(SharedPlayError::Owner(SharedOperationError::Busy))
        ));
        assert_eq!(owner.snapshot().map_err(show)?, queued_resync);
        assert_eq!(
            owner.committed_epoch().map_err(show)?.epoch(),
            queued_epoch.epoch()
        );
        assert_eq!(owner.v2_group_tick().map_err(show)?, tick);
        owner
            .check_v2_item_credit(credit.as_ref().ok_or("same credit")?, &[first, second])
            .map_err(show)?;
        drain(&mut owner, &mut permits)?;
        owner
            .apply_v2_selection(permits[0].as_mut().ok_or("first")?, 1)
            .map_err(show)?;
        assert!(owner.committed_epoch().map_err(show)?.epoch() > epoch.epoch());
        assert_eq!(owner.v2_group_tick().map_err(show)?, tick);
        drain(&mut owner, &mut permits)?;
        let refs = [
            permits[0].as_ref().ok_or("first")?,
            permits[1].as_ref().ok_or("second")?,
        ];
        owner
            .check_v2_item_credit(credit.as_ref().ok_or("original credit")?, &refs)
            .map_err(show)?;
        let mut committed = Some(
            owner
                .prepare_v2_item_step(&mut credit, &refs)
                .map_err(show)?
                .commit(),
        );
        owner.finish_v2_item_step(&mut committed).map_err(show)?;
        assert!(credit.is_none() && committed.is_none());
        assert_eq!(owner.v2_group_tick().map_err(show)?, tick);
        assert!(owner.prepare_v2_item_step(&mut credit, &refs).is_err());
        drain(&mut owner, &mut permits)?;
        drop((owner, permits));
        remove_fixture(&root)
    }
}
