// Original model custody fixtures. No native client, clock or operational V2 permit.
#[test]
fn live_ground_conversion_preserves_order_wear_delay_and_refuses_bad_sequence() -> Result<(), String>
{
    use ironleaf_sim::ground_items::GroundItemError;
    let saved = StoredGroundState {
        revision: 12,
        tick: 9,
        next_id: 8,
        entries: vec![
            StoredGroundItem {
                id: 2,
                position: BlockPos { x: 0, y: 1, z: 0 },
                stack: stack(103, 3),
                available_at: 11,
            },
            StoredGroundItem {
                id: 7,
                position: BlockPos { x: 1, y: 1, z: 0 },
                stack: tool(106, 5, 11),
                available_at: u64::MAX,
            },
        ],
    };
    let live = shared_live_ground::restore_ground(&saved, 64).map_err(|e| format!("{e:?}"))?;
    assert_eq!(live.total_count(), 4);
    assert_eq!(
        shared_live_ground::capture_ground(&live).map_err(|e| format!("{e:?}"))?,
        saved
    );
    for (ids, next_id, expected) in [
        ([2, 2], 8, GroundItemError::DuplicateId),
        ([7, 2], 8, GroundItemError::NonCanonicalOrder),
        ([0, 7], 8, GroundItemError::InvalidId),
        ([2, 7], 7, GroundItemError::IdOutsideSequence),
    ] {
        let mut bad = saved.clone();
        bad.entries[0].id = ids[0];
        bad.entries[1].id = ids[1];
        bad.next_id = next_id;
        assert!(matches!(
            shared_live_ground::restore_ground(&bad, 64),
            Err(SharedResumeError::Ground(error)) if error == expected
        ));
    }
    assert!(matches!(
        shared_live_ground::restore_ground(&saved, 2),
        Err(SharedResumeError::Shape)
    ));
    let mut bad_stack = saved.clone();
    bad_stack.entries[1].stack.count = 2;
    assert!(matches!(
        shared_live_ground::restore_ground(&bad_stack, 64),
        Err(SharedResumeError::Inventory(
            InventoryError::ToolCountCapacity
        ))
    ));
    let mut too_many = saved.clone();
    too_many.entries = vec![saved.entries[0]; 257];
    assert!(matches!(
        shared_live_ground::restore_ground(&too_many, 64),
        Err(SharedResumeError::Ground(GroundItemError::ItemCapacity))
    ));
    // Conversion/refusal never consumes the original stored input.
    assert_eq!(saved.entries[1].stack, tool(106, 5, 11));
    Ok(())
}

#[test]
fn actual_v2_resume_owns_live_ground_and_preserves_immutable_baseline() -> Result<(), String> {
    let root = temp_root()?;
    let mut saved = bridge_v2_fixture();
    // Move retained cursor material into ground, retaining exact ledger mass.
    let value = saved.record.playable.actors.entries[0].inventory[41]
        .take()
        .ok_or("missing source")?;
    saved.record.ground.entries.push(StoredGroundItem {
        id: 1,
        position: BlockPos { x: 0, y: 1, z: 0 },
        stack: value,
        available_at: 49,
    });
    saved.record.ground.next_id = 2;
    let bundle = bridge_v2_bundle(&root, saved.clone())?;
    let owner = SharedAlphaOwner::resume_v2(bundle).map_err(|_| "resume failed")?;
    assert_eq!(owner.ground.total_count(), u64::from(value.count));
    assert_eq!(owner.ground.items().len(), 1);
    assert_eq!(owner.ground.items()[0].available_at, 49);
    assert_eq!(
        owner.snapshot().map_err(|e| format!("{e:?}"))?,
        saved.record
    );
    assert_eq!(owner.retained_v2_record(), Some(&saved));
    assert!(owner.committed_epoch().is_err()); // Motion installation is still required.
    drop(owner);
    remove_fixture(&root)
}

#[test]
fn ground_conversion_failure_precedes_owner_publication_without_changing_record()
-> Result<(), String> {
    let mut saved = fixture();
    saved.ground.next_id = 0;
    let before = saved.clone();
    assert!(matches!(
        SharedAlphaOwner::prepare_resume(&saved, 1, 2),
        Err(SharedResumeError::Ground(
            ironleaf_sim::ground_items::GroundItemError::InvalidNextId
        ))
    ));
    assert_eq!(saved, before);
    // Existing resume failure tests retain the original actual store bundle;
    // this fixture isolates the newly fallible ground-conversion phase.
    Ok(())
}

#[test]
fn committed_epoch_tick_drop_and_commit_preserve_two_residents_and_dirty_baseline()
-> Result<(), String> {
    let root = temp_root()?;
    let saved = bridge_v2_fixture();
    let policy = shared_motion_policy(&saved)?;
    let mut owner = SharedAlphaOwner::resume_v2(bridge_v2_bundle(&root, saved.clone())?)
        .map_err(|_| "resume")?;
    owner
        .restore_v2_motion(policy)
        .map_err(|e| format!("{e:?}"))?;
    let original = owner.committed_epoch().map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        (original.epoch(), original.generation(), original.is_dirty()),
        (0, 1, false)
    );
    // Active model bindings do not invoke checkpoint eligibility for epoch reads.
    let binding = owner
        .bindings
        .grant(
            &owner.actors,
            owner.players[0].identity,
            owner.players[0].actor,
        )
        .map_err(|e| format!("{e:?}"))?;
    assert!(owner.validate_committed_epoch(&original).is_ok());
    assert!(matches!(
        owner.prepare_checkpoint(),
        Err(SharedCheckpointError::Frozen)
    ));
    owner
        .bindings
        .revoke(binding)
        .map_err(|e| format!("{e:?}"))?;
    let before = owner.snapshot().map_err(|e| format!("{e:?}"))?;
    let resident_stamps = [
        owner
            .read_v2_motion_stamp(owner.players[0].identity)
            .map_err(|e| format!("{e:?}"))?
            .stamp,
        owner
            .read_v2_motion_stamp(owner.players[1].identity)
            .map_err(|e| format!("{e:?}"))?
            .stamp,
    ];
    {
        let _prepared = owner
            .prepare_held_ground_tick_for_test(10)
            .map_err(|e| format!("{e:?}"))?;
    }
    assert!(owner.committed_epoch().map_err(|e| format!("{e:?}"))? == original);
    assert_eq!(owner.snapshot().map_err(|e| format!("{e:?}"))?, before);
    owner
        .prepare_held_ground_tick_for_test(10)
        .map_err(|e| format!("{e:?}"))?
        .commit();
    let current = owner.committed_epoch().map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        (current.epoch(), current.generation(), current.is_dirty()),
        (1, 1, true)
    );
    assert!(matches!(
        owner.validate_committed_epoch(&original),
        Err(SharedCheckpointError::Stale)
    ));
    let snapshot = owner.snapshot().map_err(|e| format!("{e:?}"))?;
    assert_eq!(snapshot.ground.tick, 10);
    assert_eq!(snapshot.ledger, saved.record.ledger);
    assert_eq!(snapshot.playable, saved.record.playable);
    assert_eq!(owner.retained_v2_record(), Some(&saved));
    for (index, expected) in resident_stamps.into_iter().enumerate() {
        assert_eq!(
            owner
                .read_v2_motion_stamp(owner.players[index].identity)
                .map_err(|e| format!("{e:?}"))?
                .stamp,
            expected
        );
    }
    assert!(owner.is_frozen());
    assert!(matches!(
        owner.prepare_checkpoint(),
        Err(SharedCheckpointError::Frozen)
    ));
    drop(owner);
    remove_fixture(&root)
}

#[test]
fn committed_epoch_rejects_other_owner_and_unrecorded_component_mutation() -> Result<(), String> {
    let first_root = temp_root()?;
    let second_root = temp_root()?;
    let saved = bridge_v2_fixture();
    let policy = shared_motion_policy(&saved)?;
    let mut first = SharedAlphaOwner::resume_v2(bridge_v2_bundle(&first_root, saved.clone())?)
        .map_err(|_| "first resume")?;
    let mut second = SharedAlphaOwner::resume_v2(bridge_v2_bundle(&second_root, saved)?)
        .map_err(|_| "second resume")?;
    first
        .restore_v2_motion(policy)
        .map_err(|e| format!("{e:?}"))?;
    second
        .restore_v2_motion(policy)
        .map_err(|e| format!("{e:?}"))?;
    let stamp = first.committed_epoch().map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        second.validate_committed_epoch(&stamp),
        Err(SharedCheckpointError::Stale)
    ));
    let ledger = first.ledger;
    first.ledger.source.wood += 1; // Same revision must still refuse.
    assert!(matches!(
        first.committed_epoch(),
        Err(SharedCheckpointError::Stale)
    ));
    assert!(first.snapshot().is_err());
    first.ledger = ledger;
    assert!(first.validate_committed_epoch(&stamp).is_ok());
    first.players[1].motion.flags ^= 2;
    assert!(first.committed_epoch().is_err());
    first.players[1].motion.flags ^= 2;
    let cursor = first.players[1].cursor.cursor();
    first.players[1].cursor = InventorySession::with_cursor(Some(
        Stack::new(ItemId(103), 1).map_err(|e| format!("{e:?}"))?,
    ));
    assert!(first.committed_epoch().is_err());
    first.players[1].cursor = InventorySession::with_cursor(cursor);
    assert!(first.validate_committed_epoch(&stamp).is_ok());
    let table = first.table;
    first.table[1] = Some(stack(103, 1));
    assert!(first.committed_epoch().is_err());
    first.table = table;
    // Bypassing the prepared epoch protocol cannot publish a new logical time.
    first
        .ground
        .advance_tick(10)
        .map_err(|e| format!("{e:?}"))?;
    assert!(first.committed_epoch().is_err());
    assert!(
        first
            .read_v2_motion_stamp(first.players[0].identity)
            .is_err()
    );
    drop(first);
    drop(second);
    remove_fixture(&first_root)?;
    remove_fixture(&second_root)
}

#[test]
fn epoch_overflow_and_capture_failure_leave_actual_ground_and_baseline_unchanged()
-> Result<(), String> {
    let root = temp_root()?;
    let saved = bridge_v2_fixture();
    let policy = shared_motion_policy(&saved)?;
    let mut owner = SharedAlphaOwner::resume_v2(bridge_v2_bundle(&root, saved.clone())?)
        .map_err(|_| "resume")?;
    owner
        .restore_v2_motion(policy)
        .map_err(|e| format!("{e:?}"))?;
    let ground = owner.ground.try_snapshot().map_err(|e| format!("{e:?}"))?;
    // Capture validates the actual ledger and preserves owner custody on refusal.
    let ledger = owner.ledger;
    owner.ledger.source.wood += 1;
    assert!(owner.snapshot().is_err());
    assert_eq!(
        owner.ground.try_snapshot().map_err(|e| format!("{e:?}"))?,
        ground
    );
    assert_eq!(owner.retained_v2_record(), Some(&saved));
    owner.ledger = ledger;
    owner.exhaust_epoch_for_test();
    let before = owner.committed_epoch().map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        owner.prepare_held_ground_tick_for_test(10),
        Err(SharedCheckpointError::Generation)
    ));
    assert!(owner.validate_committed_epoch(&before).is_ok());
    assert_eq!(
        owner.ground.try_snapshot().map_err(|e| format!("{e:?}"))?,
        ground
    );
    assert_eq!(owner.retained_v2_record(), Some(&saved));
    drop(owner);
    remove_fixture(&root)
}
