// Include under the existing Unix + shared-snapshot-renderer bundle fixtures.
// Actual model/store/guard producers, simulated model output only: no native
// authentication, physical closure, client result or elapsed-time qualification.
mod shared_items_model_tests {
    use super::*;
    use ironleaf_storage::host::shared_alpha::shared_alpha_v2::{
        SharedV2Inputs, open_fresh_v2, open_resume_v2,
    };

    fn show(error: impl core::fmt::Debug) -> String {
        format!("{error:?}")
    }
    type Fixture = (PathBuf, SharedAlphaOwner, [Option<SharedResidentPermit>; 2]);
    fn initial() -> Result<SharedAlphaRecordV2, String> {
        guarded_initial_plan_tests::fixture_for_plan()
    }
    fn fixture(saved: SharedAlphaRecordV2) -> Result<Fixture, String> {
        fixture_with_recovery(saved, false)
    }
    fn fixture_with_recovery(
        saved: SharedAlphaRecordV2,
        recovery: bool,
    ) -> Result<Fixture, String> {
        let root = temp_root()?;
        let mut shared = input(root.clone());
        shared.binding.source = saved.record.ledger.source;
        let bundle = open_fresh_v2(SharedV2Inputs {
            shared,
            policy: saved.policy.clone(),
        })
        .map_err(show)?
        .initialize(saved.clone())
        .map_err(show)?;
        let bindings =
            guarded_initial_plan_tests::bindings(&saved, [201, 202, 203, 204, 205, 206, 207])?;
        let (mut owner, issuer) =
            SharedAlphaOwner::resume_v2_loading(bundle, shared_motion_policy(&saved)?)
                .map_err(|_| "resume")?;
        let mut permits = [None, None];
        for (index, destination) in permits.iter_mut().enumerate() {
            let mut declaration = guarded_initial_plan_tests::declaration(
                owner.players[index].identity,
                i32::try_from(index + 1).map_err(show)?,
            );
            let retained_menu =
                recovery && saved.record.table_owner == Some(owner.players[index].identity.0);
            if retained_menu {
                declaration = declaration.with_recovery_wire(
                    crate::peer_publication::MenuWireDeclaration::new(0x7e, 0x7f, 0x13, 9)
                        .map_err(show)?,
                );
            }
            let mut handle = Some(
                owner
                    .reserve_v2_loading_peer(&issuer, declaration)
                    .map_err(show)?,
            );
            let source = handle.as_ref().ok_or("handle")?;
            let mut receipt = Some({
                let mut guard = owner.prepare_v2_loading_guard(source).map_err(show)?;
                let mut limits = guarded_initial_plan_tests::limits();
                if retained_menu {
                    limits.maximum_frames = 25;
                }
                let plan = guard
                    .prepare_initial_plan(
                        &bindings,
                        limits,
                        guarded_initial_plan_tests::credits(&bindings),
                    )
                    .map_err(show)?;
                assert_eq!(plan.frame_count(), if retained_menu { 25 } else { 24 });
                plan.commit_model()
            });
            owner
                .observe_v2_loading_output(source, &mut receipt)
                .map_err(show)?;
            let pending = owner.players[index]
                .v2_loading_permit
                .as_ref()
                .ok_or("loading")?
                .correction()
                .pending()
                .ok_or("correction")?;
            owner
                .accept_v2_loading_correction(
                    source,
                    ironleaf_java::teleport::TeleportAccept {
                        id: pending.id(),
                        position: pending.position(),
                        yaw: pending.rotation()[0],
                        pitch: pending.rotation()[1],
                    },
                )
                .map_err(show)?;
            owner.record_v2_loading_batch(source, 1.0).map_err(show)?;
            owner.record_v2_loaded(source).map_err(show)?;
            *destination = Some(owner.activate_v2_play(&mut handle).map_err(show)?);
            assert!(handle.is_none());
        }
        Ok((root, owner, permits))
    }
    fn refs(
        permits: &[Option<SharedResidentPermit>; 2],
    ) -> Result<[&SharedResidentPermit; 2], String> {
        Ok([
            permits[0].as_ref().ok_or("first permit")?,
            permits[1].as_ref().ok_or("second permit")?,
        ])
    }
    fn drain(
        owner: &mut SharedAlphaOwner,
        permits: &mut [Option<SharedResidentPermit>; 2],
    ) -> Result<(), String> {
        for permit in permits.iter_mut().flatten() {
            let mut ended = false;
            for _ in 0..9 {
                if owner.pop_output(permit).map_err(show)?.is_none() {
                    ended = true;
                    break;
                }
            }
            assert!(ended);
        }
        Ok(())
    }
    fn earn(
        owner: &mut SharedAlphaOwner,
        permits: &mut [Option<SharedResidentPermit>; 2],
    ) -> Result<Option<SharedItemTickCredit>, String> {
        let actual = refs(permits)?;
        let mut committed = Some(
            owner
                .prepare_v2_group_motion(&actual, [SharedGroupMotionInput::default(); 2])
                .map_err(show)?
                .prepare_outputs([None; 2])
                .map_err(show)?
                .commit(),
        );
        let credit = owner
            .finish_v2_group_motion_with_item_credit(&mut committed)
            .map_err(show)?;
        assert!(committed.is_none());
        drain(owner, permits)?;
        Ok(Some(credit))
    }
    fn service(
        owner: &mut SharedAlphaOwner,
        permits: &mut [Option<SharedResidentPermit>; 2],
        credit: &mut Option<SharedItemTickCredit>,
    ) -> Result<SharedItemOutcome, String> {
        let mut committed = Some(
            owner
                .prepare_v2_item_step(credit, &refs(permits)?)
                .map_err(show)?
                .commit(),
        );
        assert!(credit.is_none());
        let outcome = owner.finish_v2_item_step(&mut committed).map_err(show)?;
        assert!(committed.is_none());
        drain(owner, permits)?;
        Ok(outcome)
    }
    fn finish_drop(
        owner: &mut SharedAlphaOwner,
        permits: &mut [Option<SharedResidentPermit>; 2],
        action: u8,
    ) -> Result<SharedItemOutcome, String> {
        let actual = refs(permits)?;
        let request = ironleaf_java::gameplay::PlayerAction {
            action,
            sequence: 0,
            face: 0,
            packed_position: 0,
        };
        let mut committed = Some(
            owner
                .prepare_v2_selected_drop(actual[0], &[actual[1]], request)
                .map_err(show)?
                .commit(),
        );
        let outcome = owner.finish_v2_item_step(&mut committed).map_err(show)?;
        assert!(committed.is_none());
        drain(owner, permits)?;
        Ok(outcome)
    }
    fn ground_from_cursor(delay: u64) -> Result<SharedAlphaRecordV2, String> {
        let mut saved = initial()?;
        let source = saved.record.playable.actors.entries[0].inventory[41]
            .take()
            .ok_or("cursor source")?;
        saved.record.ground.entries.push(StoredGroundItem {
            id: 1,
            position: BlockPos { x: 0, y: 1, z: 0 },
            stack: source,
            available_at: saved
                .record
                .ground
                .tick
                .checked_add(delay)
                .ok_or("delay overflow")?,
        });
        saved.record.ground.next_id = 2;
        Ok(saved)
    }
    pub(super) fn capacity_fixture(room: bool) -> Result<SharedAlphaRecordV2, String> {
        let mut saved = initial()?;
        for actor in &mut saved.record.playable.actors.entries {
            actor.inventory = vec![None; 42];
            for slot in &mut actor.inventory[..36] {
                *slot = Some(stack(102, 64));
            }
        }
        if room {
            saved.record.playable.actors.entries[0].inventory[0] = Some(stack(102, 63));
        }
        saved.record.ground.entries = vec![StoredGroundItem {
            id: 1,
            position: BlockPos { x: 0, y: 1, z: 0 },
            stack: stack(102, 10),
            available_at: 9,
        }];
        saved.record.ground.next_id = 2;
        saved.record.ledger.tools = [ironleaf_storage::survival_record::ToolBudget::default(); 2];
        let inventory_count = 72u64 * 64 - u64::from(room);
        saved.record.ledger.source = ironleaf_storage::survival_record::MaterialUnits {
            wood: inventory_count * 2 + 20 + 8,
            stone: 1,
        };
        validate_shared_alpha_record(&saved.record, checkpoint_limits()).map_err(show)?;
        Ok(saved)
    }

    #[test]
    fn retained_visibility_stabilizes_across_ticks_then_pickup_commits_once() -> Result<(), String>
    {
        let saved = ground_from_cursor(4)?;
        let (root, mut owner, mut permits) = fixture(saved.clone())?;
        let source = saved.record.ledger;
        let mut absent = None;
        assert!(
            owner
                .prepare_v2_item_step(&mut absent, &refs(&permits)?)
                .is_err()
        );
        for resident in 0..2 {
            let mut credit = earn(&mut owner, &mut permits)?;
            assert_eq!(
                service(&mut owner, &mut permits, &mut credit)?,
                SharedItemOutcome::Visibility {
                    resident: owner.players[resident].identity,
                    item_id: 1
                }
            );
            for (previous, permit) in permits.iter().enumerate().take(resident + 1) {
                let permit = permit.as_ref().ok_or("permit")?;
                assert!(
                    owner.players[previous]
                        .peer
                        .as_ref()
                        .ok_or("peer")?
                        .item_visible(permit.generation(), 1)
                        .map_err(show)?
                );
            }
        }
        let mut credit = earn(&mut owner, &mut permits)?;
        assert_eq!(owner.ground.tick(), 12);
        assert_eq!(
            service(&mut owner, &mut permits, &mut credit)?,
            SharedItemOutcome::Noop
        );
        let mut credit = earn(&mut owner, &mut permits)?;
        assert_eq!(
            service(&mut owner, &mut permits, &mut credit)?,
            SharedItemOutcome::Pickup {
                collector: owner.players[0].identity,
                item_id: 1,
                accepted: 2
            }
        );
        assert!(owner.ground.items().is_empty());
        let after = owner.snapshot().map_err(show)?;
        assert_eq!(after.ledger.source, source.source);
        assert_eq!(after.ledger.destroyed, source.destroyed);
        assert_eq!(after.ledger.tools, source.tools);
        validate_shared_alpha_record(&after, checkpoint_limits()).map_err(show)?;
        assert!(
            owner
                .prepare_v2_item_step(&mut credit, &refs(&permits)?)
                .is_err()
        );
        drop((owner, permits));
        remove_fixture(&root)
    }

    #[test]
    fn full_and_partial_storage_keep_exact_id_count_and_persisted_equation() -> Result<(), String> {
        for room in [false, true] {
            let saved = capacity_fixture(room)?;
            let (root, mut owner, mut permits) = fixture(saved.clone())?;
            for _ in 0..2 {
                let mut credit = earn(&mut owner, &mut permits)?;
                service(&mut owner, &mut permits, &mut credit)?;
            }
            let mut credit = earn(&mut owner, &mut permits)?;
            let result = service(&mut owner, &mut permits, &mut credit)?;
            if room {
                assert_eq!(
                    result,
                    SharedItemOutcome::Pickup {
                        collector: owner.players[0].identity,
                        item_id: 1,
                        accepted: 1
                    }
                );
            } else {
                assert_eq!(result, SharedItemOutcome::Noop);
                assert!(credit.is_none());
                let tick = owner.ground.tick();
                let mut next_credit = earn(&mut owner, &mut permits)?;
                assert_eq!(owner.ground.tick(), tick + 1);
                assert_eq!(
                    service(&mut owner, &mut permits, &mut next_credit)?,
                    SharedItemOutcome::Noop
                );
                assert!(next_credit.is_none());
            }
            assert_eq!(owner.ground.items()[0].id, 1);
            assert_eq!(
                owner.ground.items()[0].stack.count(),
                if room { 9 } else { 10 }
            );
            let after = owner.snapshot().map_err(show)?;
            assert_eq!(after.ledger.source, saved.record.ledger.source);
            assert_eq!(after.ledger.destroyed, saved.record.ledger.destroyed);
            assert_eq!(
                after.playable.actors.entries[0].inventory[0].map(|s| s.count),
                Some(64)
            );
            validate_shared_alpha_record(&after, checkpoint_limits()).map_err(show)?;
            drop((owner, permits));
            remove_fixture(&root)?;
        }
        Ok(())
    }

    #[test]
    fn repeated_zero_sequence_selected_controls_preserve_wear_noop_and_delay40()
    -> Result<(), String> {
        let (root, mut owner, mut permits, _) = model_play_fixture(2)?;
        let before = owner.snapshot().map_err(show)?;
        owner
            .apply_v2_selection(permits[0].as_mut().ok_or("permit")?, 1)
            .map_err(show)?;
        drain(&mut owner, &mut permits)?;
        for id in [1, 2] {
            assert_eq!(
                finish_drop(&mut owner, &mut permits, 5)?,
                SharedItemOutcome::Drop {
                    player: owner.players[0].identity,
                    item_id: id,
                    count: 1
                }
            );
        }
        let next = owner.ground.next_id();
        assert_eq!(
            finish_drop(&mut owner, &mut permits, 5)?,
            SharedItemOutcome::Noop
        );
        assert_eq!(owner.ground.next_id(), next);
        assert!(
            owner
                .ground
                .items()
                .iter()
                .all(|item| item.available_at == 49)
        );
        for tick in 10..49 {
            let mut credit = earn(&mut owner, &mut permits)?;
            assert_eq!(owner.ground.tick(), tick);
            assert_eq!(
                service(&mut owner, &mut permits, &mut credit)?,
                SharedItemOutcome::Noop
            );
        }
        let mut credit = earn(&mut owner, &mut permits)?;
        assert!(matches!(
            service(&mut owner, &mut permits, &mut credit)?,
            SharedItemOutcome::Pickup {
                item_id: 1,
                accepted: 1,
                ..
            }
        ));
        let mut credit = earn(&mut owner, &mut permits)?;
        assert!(matches!(
            service(&mut owner, &mut permits, &mut credit)?,
            SharedItemOutcome::Pickup {
                item_id: 2,
                accepted: 1,
                ..
            }
        ));
        assert_eq!(
            finish_drop(&mut owner, &mut permits, 4)?,
            SharedItemOutcome::Drop {
                player: owner.players[0].identity,
                item_id: 3,
                count: 2
            }
        );
        owner
            .apply_v2_selection(permits[0].as_mut().ok_or("permit")?, 0)
            .map_err(show)?;
        drain(&mut owner, &mut permits)?;
        let tool = owner.snapshot().map_err(show)?.playable.actors.entries[0].inventory[0]
            .ok_or("tool")?;
        assert_eq!(
            finish_drop(&mut owner, &mut permits, 4)?,
            SharedItemOutcome::Drop {
                player: owner.players[0].identity,
                item_id: 4,
                count: 1
            }
        );
        let dropped = owner
            .ground
            .items()
            .iter()
            .find(|item| item.id == 4)
            .ok_or("dropped tool")?;
        assert_eq!(stored_stack(dropped.stack), tool);
        let after = owner.snapshot().map_err(show)?;
        assert_eq!(after.ledger.source, before.ledger.source);
        assert_eq!(after.ledger.tools, before.ledger.tools);
        assert_eq!(after.ledger.destroyed, before.ledger.destroyed);
        assert_eq!(
            after.playable.actors.entries[0].inventory[41],
            before.playable.actors.entries[0].inventory[41]
        );
        validate_shared_alpha_record(&after, checkpoint_limits()).map_err(show)?;
        drop((owner, permits));
        remove_fixture(&root)
    }

    #[test]
    fn dropped_prepare_and_later_observer_refusal_retain_credit_model_and_retry()
    -> Result<(), String> {
        let (root, mut owner, mut permits) = fixture(ground_from_cursor(0)?)?;
        for _ in 0..2 {
            let mut credit = earn(&mut owner, &mut permits)?;
            service(&mut owner, &mut permits, &mut credit)?;
        }
        let mut credit = earn(&mut owner, &mut permits)?;
        let before = owner.snapshot().map_err(show)?;
        let epoch = owner.committed_epoch().map_err(show)?;
        {
            let _prepared = owner
                .prepare_v2_item_step(&mut credit, &refs(&permits)?)
                .map_err(show)?;
        }
        assert!(credit.is_some());
        assert_eq!(owner.snapshot().map_err(show)?, before);
        assert!(owner.validate_committed_epoch(&epoch).is_ok());
        // Legitimate non-clock input advances epoch while the original credit
        // remains bound to its actual earned tick and mint roster.
        owner
            .apply_v2_selection(permits[1].as_mut().ok_or("observer")?, 1)
            .map_err(show)?;
        let before = owner.snapshot().map_err(show)?;
        let error = owner
            .prepare_v2_item_step(&mut credit, &refs(&permits)?)
            .err()
            .ok_or("busy observer accepted")?;
        assert!(error.is_retryable_output_refusal());
        assert!(credit.is_some());
        assert_eq!(owner.snapshot().map_err(show)?, before);
        assert!(
            owner.players[0]
                .peer
                .as_ref()
                .ok_or("collector")?
                .output_head()
                .is_none()
        );
        drain(&mut owner, &mut permits)?;
        assert!(
            matches!(service(&mut owner,&mut permits,&mut credit)?,SharedItemOutcome::Pickup{collector,item_id:1,accepted:2}
            if collector==owner.players[0].identity)
        );
        drop((owner, permits));
        remove_fixture(&root)
    }

    #[test]
    fn wrong_owner_stale_credit_and_wrong_finish_never_replay_item_effect() -> Result<(), String> {
        let (first, mut owner, mut permits) = fixture(ground_from_cursor(0)?)?;
        let (second, mut other, other_permits) = fixture(initial()?)?;
        let mut credit = earn(&mut owner, &mut permits)?;
        assert!(
            other
                .prepare_v2_item_step(&mut credit, &refs(&other_permits)?)
                .is_err()
        );
        assert!(credit.is_some());
        let mut next = earn(&mut owner, &mut permits)?;
        assert!(
            owner
                .prepare_v2_item_step(&mut credit, &refs(&permits)?)
                .is_err()
        );
        assert!(credit.is_some());
        let mut committed = Some(
            owner
                .prepare_v2_item_step(&mut next, &refs(&permits)?)
                .map_err(show)?
                .commit(),
        );
        assert!(other.finish_v2_item_step(&mut committed).is_err());
        assert!(committed.is_some());
        owner.finish_v2_item_step(&mut committed).map_err(show)?;
        assert!(committed.is_none());
        assert!(owner.finish_v2_item_step(&mut committed).is_err());
        drop((credit, owner, permits, other, other_permits));
        remove_fixture(&first)?;
        remove_fixture(&second)
    }

    #[test]
    fn actual_pickup_rebases_valid_mining_without_refreshing_delayed_finish() -> Result<(), String>
    {
        let saved = ground_from_cursor(0)?;
        let bindings =
            guarded_initial_plan_tests::bindings(&saved, [201, 202, 203, 204, 205, 206, 207])?;
        let (root, mut owner, mut permits) = fixture(saved)?;
        for _ in 0..2 {
            let mut credit = earn(&mut owner, &mut permits)?;
            service(&mut owner, &mut permits, &mut credit)?;
        }
        let (first, second) = permits.split_at_mut(1);
        let collector = first[0].as_mut().ok_or("collector")?;
        let observer = second[0].as_ref().ok_or("observer")?;
        let start = ironleaf_java::gameplay::PlayerAction {
            action: 0,
            sequence: 1,
            face: 1,
            packed_position: ironleaf_java::packed_position::pack(1, 0, 0).map_err(show)?,
        };
        owner
            .apply_v2_dig(collector, &[observer], start, &bindings)
            .map_err(show)?;
        owner
            .apply_v2_dig(
                collector,
                &[observer],
                ironleaf_java::gameplay::PlayerAction {
                    action: 3,
                    sequence: 2,
                    ..start
                },
                &bindings,
            )
            .map_err(show)?;
        let progress = match owner.players[0].tracking.as_ref() {
            Some(crate::action_tracking::ActionTracking::Resource(progress)) => progress,
            _ => return Err("tracker".into()),
        };
        let before = progress.attempt().ok_or("attempt")?;
        let pending = progress.pending_finish();
        let mut credit = earn(&mut owner, &mut permits)?;
        assert!(matches!(
            service(&mut owner, &mut permits, &mut credit)?,
            SharedItemOutcome::Pickup { accepted: 2, .. }
        ));
        let progress = match owner.players[0].tracking.as_ref() {
            Some(crate::action_tracking::ActionTracking::Resource(progress)) => progress,
            _ => return Err("tracker".into()),
        };
        let after = progress.attempt().ok_or("retained attempt")?;
        assert_eq!(after.started_at(), before.started_at());
        assert_eq!(after.ready_at(), before.ready_at());
        assert_eq!(after.completion_at(), before.completion_at());
        assert_eq!(
            after.custody().world_revision,
            before.custody().world_revision
        );
        assert_eq!(
            after.custody().actor_revision,
            before.custody().actor_revision + 1
        );
        assert_eq!(after.held(), before.held());
        assert_eq!(
            progress.pending_finish().map(|(sequence, _)| sequence),
            pending.map(|(sequence, _)| sequence)
        );
        drop((owner, permits));
        remove_fixture(&root)
    }

    #[test]
    fn worn_ground_pickup_survives_complete_v2_model_checkpoint_and_resume() -> Result<(), String> {
        let mut saved = initial()?;
        let tool = saved.record.playable.actors.entries[0].inventory[0]
            .take()
            .ok_or("tool")?;
        saved.record.ground.entries = vec![StoredGroundItem {
            id: 1,
            position: BlockPos { x: 0, y: 1, z: 0 },
            stack: tool,
            available_at: 9,
        }];
        saved.record.ground.next_id = 2;
        let (root, mut owner, mut permits) = fixture(saved.clone())?;
        for _ in 0..2 {
            let mut credit = earn(&mut owner, &mut permits)?;
            service(&mut owner, &mut permits, &mut credit)?;
        }
        let mut credit = earn(&mut owner, &mut permits)?;
        assert!(matches!(
            service(&mut owner, &mut permits, &mut credit)?,
            SharedItemOutcome::Pickup { accepted: 1, .. }
        ));
        let captured = owner.snapshot().map_err(show)?;
        assert_eq!(captured.playable.actors.entries[0].inventory[0], Some(tool));
        assert_eq!(captured.ledger.tools, saved.record.ledger.tools);
        assert!(captured.ground.entries.is_empty());
        // This is actual drained MODEL retirement only; no native close or
        // physical output completion is asserted by this storage fixture.
        owner.retire_v2_drained_model(&mut permits).map_err(show)?;
        let receipt = owner
            .prepare_v2_checkpoint_capture()
            .map_err(show)?
            .commit()
            .map_err(show)?;
        assert_eq!(receipt.generation(), 2);
        let exact = owner.retained_v2_record().ok_or("v2")?.clone();
        assert_eq!(exact.record, captured);
        drop(owner);
        // Exact synthetic-root marker reconciliation, never a live save.
        std::fs::remove_file(root.join(".ironleaf-writer.lock")).map_err(show)?;
        let mut shared = input(root.clone());
        shared.binding.source = exact.record.ledger.source;
        let bundle = open_resume_v2(
            SharedV2Inputs {
                shared,
                policy: exact.policy.clone(),
            },
            2,
        )
        .map_err(show)?;
        let mut resumed = SharedAlphaOwner::resume_v2(bundle).map_err(|_| "resume")?;
        resumed
            .restore_v2_motion(shared_motion_policy(&exact)?)
            .map_err(show)?;
        assert_eq!(resumed.retained_v2_record(), Some(&exact));
        assert_eq!(resumed.snapshot().map_err(show)?, captured);
        assert!(!resumed.committed_epoch().map_err(show)?.is_dirty());
        drop(resumed);
        remove_fixture(&root)
    }

    #[test]
    fn actual_selected_drop_observer_refusal_and_abandon_preserve_all_custody() -> Result<(), String>
    {
        let (root, mut owner, mut permits, _) = model_play_fixture(2)?;
        owner
            .apply_v2_selection(permits[1].as_mut().ok_or("observer")?, 1)
            .map_err(show)?;
        let before = owner.snapshot().map_err(show)?;
        let epoch = owner.committed_epoch().map_err(show)?;
        let actual = refs(&permits)?;
        let request = ironleaf_java::gameplay::PlayerAction {
            action: 4,
            sequence: 0,
            face: 0,
            packed_position: 0,
        };
        let error = owner
            .prepare_v2_selected_drop(actual[0], &[actual[1]], request)
            .err()
            .ok_or("busy observer accepted drop")?;
        assert!(error.is_retryable_output_refusal());
        assert_eq!(owner.snapshot().map_err(show)?, before);
        assert!(owner.validate_committed_epoch(&epoch).is_ok());
        assert_eq!(owner.ground.next_id(), 1);
        assert!(
            owner.players[0]
                .peer
                .as_ref()
                .ok_or("collector")?
                .output_head()
                .is_none()
        );
        drain(&mut owner, &mut permits)?;
        let actual = refs(&permits)?;
        {
            let _prepared = owner
                .prepare_v2_selected_drop(actual[0], &[actual[1]], request)
                .map_err(show)?;
        }
        assert_eq!(owner.snapshot().map_err(show)?, before);
        assert!(owner.validate_committed_epoch(&epoch).is_ok());
        assert!(matches!(
            finish_drop(&mut owner, &mut permits, 4)?,
            SharedItemOutcome::Drop {
                item_id: 1,
                count: 1,
                ..
            }
        ));
        assert_eq!(owner.ground.next_id(), 2);
        assert_eq!(
            owner.ground.items()[0]
                .stack
                .wear()
                .map(|wear| wear.damage()),
            Some(1)
        );
        drop((owner, permits));
        remove_fixture(&root)
    }

    #[test]
    fn pending_correction_refuses_both_selected_controls_until_actual_ack() -> Result<(), String> {
        for action in [4, 5] {
            let (root, mut owner, mut permits, _) = model_play_fixture(2)?;
            let actual = refs(&permits)?;
            let mut committed = Some(
                owner
                    .prepare_v2_group_motion(&actual, [SharedGroupMotionInput::default(); 2])
                    .map_err(show)?
                    .prepare_outputs([Some([0.0; 2]), None])
                    .map_err(show)?
                    .commit(),
            );
            let credit = Some(
                owner
                    .finish_v2_group_motion_with_item_credit(&mut committed)
                    .map_err(show)?,
            );
            assert!(committed.is_none());
            let pending = owner.players[0]
                .v2_loading_permit
                .as_ref()
                .ok_or("loading")?
                .correction()
                .pending()
                .ok_or("actual correction")?;
            let before = owner.snapshot().map_err(show)?;
            let epoch = owner.committed_epoch().map_err(show)?;
            let earned_tick = credit.as_ref().ok_or("credit")?.earned_tick();
            let request = ironleaf_java::gameplay::PlayerAction {
                action,
                sequence: 0,
                face: 0,
                packed_position: 0,
            };
            let error = owner
                .prepare_v2_selected_drop(actual[0], &[actual[1]], request)
                .err()
                .ok_or("pending correction accepted drop")?;
            assert!(matches!(error, SharedItemError::CorrectionPending));
            assert!(!error.is_retryable_output_refusal());
            assert_eq!(owner.snapshot().map_err(show)?, before);
            assert!(owner.validate_committed_epoch(&epoch).is_ok());
            assert_eq!(
                credit.as_ref().ok_or("retained credit")?.earned_tick(),
                earned_tick
            );
            assert_eq!(owner.ground.next_id(), 1);
            assert_eq!(
                owner.players[0]
                    .v2_loading_permit
                    .as_ref()
                    .ok_or("loading")?
                    .correction()
                    .pending(),
                Some(pending)
            );
            assert!(
                owner.players[0]
                    .peer
                    .as_ref()
                    .ok_or("peer")?
                    .output_head()
                    .is_some()
            );
            // Model queue drain is not an ACK or native output proof.
            drain(&mut owner, &mut permits)?;
            let actual = refs(&permits)?;
            owner
                .accept_v2_play_correction(
                    actual[0],
                    ironleaf_java::teleport::TeleportAccept {
                        id: pending.id(),
                        position: pending.position(),
                        yaw: pending.rotation()[0],
                        pitch: pending.rotation()[1],
                    },
                )
                .map_err(show)?;
            assert!(
                owner.players[0]
                    .v2_loading_permit
                    .as_ref()
                    .ok_or("loading")?
                    .correction()
                    .pending()
                    .is_none()
            );
            assert!(matches!(
                finish_drop(&mut owner, &mut permits, action)?,
                SharedItemOutcome::Drop {
                    item_id: 1,
                    count: 1,
                    ..
                }
            ));
            assert_eq!(
                credit
                    .as_ref()
                    .ok_or("Q must not consume credit")?
                    .earned_tick(),
                earned_tick
            );
            let after = owner.snapshot().map_err(show)?;
            assert_eq!(after.ledger.source, before.ledger.source);
            assert_eq!(after.ledger.destroyed, before.ledger.destroyed);
            assert_eq!(after.ledger.tools, before.ledger.tools);
            validate_shared_alpha_record(&after, checkpoint_limits()).map_err(show)?;
            drop((owner, permits, credit));
            remove_fixture(&root)?;
        }
        Ok(())
    }

    #[test]
    fn retained_recovery_menu_refuses_actual_drop_and_pickup_but_allows_ground_visibility()
    -> Result<(), String> {
        let mut saved = ground_from_cursor(0)?;
        let ledger = saved.record.ledger;
        // Reverse fixture_for_plan's exact relocation: one existing stack moves
        // inventory9 -> retained table0, preserving every material/tool budget.
        let table_stack = saved.record.playable.actors.entries[0].inventory[9]
            .take()
            .ok_or("retained table source")?;
        assert!(saved.record.table[0].is_none());
        saved.record.table[0] = Some(table_stack);
        let slot = saved.record.playable.actors.entries[0].slot;
        saved.record.table_owner = Some(
            saved
                .record
                .playable
                .identities
                .iter()
                .find(|identity| identity.slot == slot)
                .ok_or("table owner")?
                .key,
        );
        validate_shared_alpha_record(&saved.record, checkpoint_limits()).map_err(show)?;
        assert_eq!(saved.record.ledger, ledger);
        let (root, mut owner, mut permits) = fixture_with_recovery(saved, true)?;
        assert!(
            owner.players[0]
                .peer
                .as_ref()
                .ok_or("recovery peer")?
                .recovery_blocked()
                .map_err(show)?
        );
        // Ground-only publication remains legitimate even with this menu held.
        for index in 0..2 {
            let mut credit = earn(&mut owner, &mut permits)?;
            assert_eq!(
                service(&mut owner, &mut permits, &mut credit)?,
                SharedItemOutcome::Visibility {
                    resident: owner.players[index].identity,
                    item_id: 1
                }
            );
        }
        let mut credit = earn(&mut owner, &mut permits)?;
        let tick = credit.as_ref().ok_or("credit")?.earned_tick();
        let before = owner.snapshot().map_err(show)?;
        let epoch = owner.committed_epoch().map_err(show)?;
        let actual = refs(&permits)?;
        for action in [4, 5] {
            let error = owner
                .prepare_v2_selected_drop(
                    actual[0],
                    &[actual[1]],
                    ironleaf_java::gameplay::PlayerAction {
                        action,
                        sequence: 0,
                        face: 0,
                        packed_position: 0,
                    },
                )
                .err()
                .ok_or("recovery menu accepted drop")?;
            assert!(matches!(
                error,
                SharedItemError::Play(SharedPlayError::Owner(SharedOperationError::Mapping))
            ));
            assert!(!error.is_retryable_output_refusal());
        }
        let error = owner
            .prepare_v2_item_step(&mut credit, &actual)
            .err()
            .ok_or("recovery collector accepted pickup")?;
        assert!(matches!(
            error,
            SharedItemError::Play(SharedPlayError::Owner(SharedOperationError::Mapping))
        ));
        assert!(!error.is_retryable_output_refusal());
        assert_eq!(owner.snapshot().map_err(show)?, before);
        assert!(owner.validate_committed_epoch(&epoch).is_ok());
        assert_eq!(
            credit.as_ref().ok_or("retained credit")?.earned_tick(),
            tick
        );
        assert!(owner.players.iter().all(|resident| {
            resident
                .peer
                .as_ref()
                .is_some_and(|peer| peer.output_head().is_none())
        }));
        assert!(
            owner.players[0]
                .peer
                .as_ref()
                .ok_or("recovery peer")?
                .recovery_blocked()
                .map_err(show)?
        );
        drop((owner, permits, credit));
        remove_fixture(&root)
    }

    #[test]
    fn actual_item_consumers_refuse_stale_peer_generation_without_spending_credit()
    -> Result<(), String> {
        let (root, mut owner, mut permits) = fixture(ground_from_cursor(0)?)?;
        for _ in 0..2 {
            let mut credit = earn(&mut owner, &mut permits)?;
            assert!(matches!(
                service(&mut owner, &mut permits, &mut credit)?,
                SharedItemOutcome::Visibility { .. }
            ));
        }
        let mut credit = earn(&mut owner, &mut permits)?;
        let before = owner.snapshot().map_err(show)?;
        let epoch = owner.committed_epoch().map_err(show)?;
        let tick = credit.as_ref().ok_or("credit")?.earned_tick();
        let generation = owner.players[1].peer.as_ref().ok_or("peer")?.generation();
        owner.players[1]
            .peer
            .as_mut()
            .ok_or("peer")?
            .test_set_generation(generation + 1);
        let actual = refs(&permits)?;
        let request = ironleaf_java::gameplay::PlayerAction {
            action: 4,
            sequence: 0,
            face: 0,
            packed_position: 0,
        };
        let drop_error = owner
            .prepare_v2_selected_drop(actual[0], &[actual[1]], request)
            .err()
            .ok_or("stale observer accepted selected drop")?;
        assert!(matches!(
            drop_error,
            SharedItemError::Play(SharedPlayError::Owner(SharedOperationError::Stale))
        ));
        assert!(!drop_error.is_retryable_output_refusal());
        let pickup_error = owner
            .prepare_v2_item_step(&mut credit, &actual)
            .err()
            .ok_or("stale observer accepted item step")?;
        assert!(matches!(
            pickup_error,
            SharedItemError::Play(SharedPlayError::Owner(SharedOperationError::Stale))
        ));
        assert!(!pickup_error.is_retryable_output_refusal());
        assert_eq!(owner.snapshot().map_err(show)?, before);
        assert!(owner.validate_committed_epoch(&epoch).is_ok());
        assert_eq!(
            credit.as_ref().ok_or("retained credit")?.earned_tick(),
            tick
        );
        assert!(owner.players.iter().all(|resident| {
            resident
                .peer
                .as_ref()
                .is_some_and(|peer| peer.output_head().is_none())
        }));
        owner.players[1]
            .peer
            .as_mut()
            .ok_or("peer")?
            .test_set_generation(generation);
        assert!(matches!(
            service(&mut owner, &mut permits, &mut credit)?,
            SharedItemOutcome::Pickup { accepted: 2, .. }
        ));
        drop((owner, permits));
        remove_fixture(&root)
    }

    #[test]
    fn contested_partial_pickup_then_second_collector_preserves_same_ground_id()
    -> Result<(), String> {
        let mut saved = capacity_fixture(true)?;
        for slot in &mut saved.record.playable.actors.entries[1].inventory[..36] {
            *slot = None;
        }
        saved.record.ledger.source.wood -= 36 * 64 * 2;
        validate_shared_alpha_record(&saved.record, checkpoint_limits()).map_err(show)?;
        let (root, mut owner, mut permits) = fixture(saved.clone())?;
        for _ in 0..2 {
            let mut credit = earn(&mut owner, &mut permits)?;
            service(&mut owner, &mut permits, &mut credit)?;
        }
        let mut credit = earn(&mut owner, &mut permits)?;
        assert_eq!(
            service(&mut owner, &mut permits, &mut credit)?,
            SharedItemOutcome::Pickup {
                collector: owner.players[0].identity,
                item_id: 1,
                accepted: 1,
            }
        );
        assert_eq!(
            (
                owner.ground.items()[0].id,
                owner.ground.items()[0].stack.count()
            ),
            (1, 9)
        );
        let mut credit = earn(&mut owner, &mut permits)?;
        assert_eq!(
            service(&mut owner, &mut permits, &mut credit)?,
            SharedItemOutcome::Pickup {
                collector: owner.players[1].identity,
                item_id: 1,
                accepted: 9,
            }
        );
        assert!(owner.ground.items().is_empty());
        let after = owner.snapshot().map_err(show)?;
        assert_eq!(
            after.playable.actors.entries[0].inventory[0].map(|stack| stack.count),
            Some(64)
        );
        assert_eq!(
            after.playable.actors.entries[1].inventory[0].map(|stack| stack.count),
            Some(9)
        );
        assert_eq!(after.ledger.source, saved.record.ledger.source);
        assert_eq!(after.ledger.destroyed, saved.record.ledger.destroyed);
        assert_eq!(after.ledger.tools, saved.record.ledger.tools);
        validate_shared_alpha_record(&after, checkpoint_limits()).map_err(show)?;
        drop((owner, permits));
        remove_fixture(&root)
    }
}
