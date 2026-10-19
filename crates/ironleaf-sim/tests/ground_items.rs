//! Original bounded custody fixtures; no packet, scheduler, game or filesystem.
use ironleaf_model::BlockPos;
use ironleaf_sim::{
    ground_items::{
        GroundChange, GroundItem, GroundItemError, GroundItems, GroundItemsSnapshot,
        MAXIMUM_DROPPED_ITEMS,
    },
    inventory::{ItemId, Stack, ToolWear},
};

type TestResult = Result<(), String>;
const POSITION: BlockPos = BlockPos { x: 2, y: 3, z: 4 };

fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn stack(count: u32) -> Result<Stack, String> {
    Stack::new(ItemId(3), count).map_err(show)
}
fn tool(damage: u32) -> Result<Stack, String> {
    Ok(Stack::tool(
        ItemId(7),
        ToolWear::new(damage, 19).map_err(show)?,
    ))
}
fn empty_snapshot() -> GroundItemsSnapshot {
    GroundItemsSnapshot {
        revision: 0,
        tick: 0,
        next_id: 1,
        entries: Vec::new(),
    }
}
fn entry(id: u64, stack: Stack) -> GroundItem {
    GroundItem {
        id,
        position: POSITION,
        stack,
        available_at: 0,
    }
}

#[test]
fn delayed_partial_and_full_pickup_use_only_exact_owned_ticks() -> TestResult {
    let mut owner = GroundItems::new(4, 16).map_err(show)?;
    let source = stack(7)?;
    let spawned = owner
        .prepare_spawn(0, POSITION, source, 2)
        .map_err(show)?
        .commit();
    assert_eq!(
        spawned,
        GroundChange::Spawned(GroundItem {
            available_at: 2,
            ..entry(1, source)
        })
    );
    assert_eq!(
        (
            owner.revision(),
            owner.tick(),
            owner.next_id(),
            owner.total_count()
        ),
        (1, 0, 2, 7)
    );
    assert_eq!(
        owner.prepare_take(1, 1, source, 3).err(),
        Some(GroundItemError::PickupDelayed {
            now: 0,
            available_at: 2
        })
    );
    assert_eq!(
        owner.advance_tick(2),
        Err(GroundItemError::UnexpectedTick {
            expected: 1,
            supplied: 2
        })
    );
    assert_eq!(owner.tick(), 0);
    owner.advance_tick(1).map_err(show)?;
    assert_eq!(owner.revision(), 1);
    assert_eq!(
        owner.prepare_take(1, 1, source, 3).err(),
        Some(GroundItemError::PickupDelayed {
            now: 1,
            available_at: 2
        })
    );
    owner.advance_tick(2).map_err(show)?;
    let before = owner.items()[0];
    let after = GroundItem {
        stack: stack(4)?,
        ..before
    };
    let change = owner.prepare_take(1, 1, source, 3).map_err(show)?.commit();
    assert_eq!(
        change,
        GroundChange::Taken {
            before,
            removed: stack(3)?,
            after: Some(after)
        }
    );
    assert_eq!(owner.items(), &[after]);
    assert_eq!(owner.total_count() + 3, 7);
    let saved = owner.try_snapshot().map_err(show)?;
    let mut restored = GroundItems::from_snapshot(&saved, 4, 16).map_err(show)?;
    assert_eq!(restored.try_snapshot().map_err(show)?, saved);
    let change = restored
        .prepare_take(2, 1, stack(4)?, 4)
        .map_err(show)?
        .commit();
    assert_eq!(
        change,
        GroundChange::Taken {
            before: after,
            removed: stack(4)?,
            after: None
        }
    );
    assert!(restored.items().is_empty());
    assert_eq!(
        (
            restored.total_count(),
            restored.tick(),
            restored.revision(),
            restored.next_id()
        ),
        (0, 2, 3, 2)
    );
    assert_eq!(
        restored.prepare_take(2, 1, source, 1).err(),
        Some(GroundItemError::StaleRevision {
            expected: 2,
            actual: 3
        })
    );
    assert_eq!(
        restored.prepare_take(3, 1, source, 1).err(),
        Some(GroundItemError::MissingItem)
    );
    Ok(())
}

#[test]
fn tool_wear_survives_restore_take_and_empty_restore_never_refills() -> TestResult {
    let mut owner = GroundItems::new(2, 8).map_err(show)?;
    let value = tool(6)?;
    owner
        .prepare_spawn(0, POSITION, value, 0)
        .map_err(show)?
        .commit();
    let snapshot = owner.try_snapshot().map_err(show)?;
    let mut restored = GroundItems::from_snapshot(&snapshot, 2, 8).map_err(show)?;
    assert_eq!(restored.items()[0].stack, value);
    let change = restored
        .prepare_take(1, 1, value, 1)
        .map_err(show)?
        .commit();
    assert_eq!(
        change,
        GroundChange::Taken {
            before: entry(1, value),
            removed: value,
            after: None
        }
    );
    assert_eq!(value.count(), 1);
    let empty = restored.try_snapshot().map_err(show)?;
    let mut again = GroundItems::from_snapshot(&empty, 2, 8).map_err(show)?;
    assert!(again.items().is_empty());
    assert_eq!(again.next_id(), 2);
    assert_eq!(
        again
            .prepare_spawn(2, POSITION, value, 0)
            .map_err(show)?
            .change(),
        GroundChange::Spawned(entry(2, value))
    );
    assert_eq!(again.next_id(), 2); // Discarded spawn consumes no next ID.
    assert_eq!(again.try_snapshot().map_err(show)?, empty);
    Ok(())
}

#[test]
fn dropped_spawn_and_take_previews_leave_every_field_and_live_custody_unchanged() -> TestResult {
    let mut owner = GroundItems::new(2, 10).map_err(show)?;
    let before = owner.try_snapshot().map_err(show)?;
    let candidate = owner
        .prepare_spawn(0, POSITION, stack(8)?, 1)
        .map_err(show)?;
    assert_eq!(
        candidate.preview(),
        &[GroundItem {
            available_at: 1,
            ..entry(1, stack(8)?)
        }]
    );
    drop(candidate); // Simulated failed output reservation.
    assert_eq!(owner.try_snapshot().map_err(show)?, before);
    owner
        .prepare_spawn(0, POSITION, stack(8)?, 1)
        .map_err(show)?
        .commit();
    owner.advance_tick(1).map_err(show)?;
    let before = owner.try_snapshot().map_err(show)?;
    let candidate = owner.prepare_take(1, 1, stack(8)?, 3).map_err(show)?;
    assert_eq!(candidate.preview()[0].stack, stack(5)?);
    drop(candidate);
    assert_eq!(owner.try_snapshot().map_err(show)?, before);
    assert_eq!(owner.total_count(), 8);
    let candidate = owner.prepare_take(1, 1, stack(8)?, 8).map_err(show)?;
    assert!(candidate.preview().is_empty());
    drop(candidate);
    assert_eq!(owner.try_snapshot().map_err(show)?, before);
    Ok(())
}

#[test]
fn malformed_snapshot_ids_order_and_capacities_refuse_without_repair() -> TestResult {
    let one = entry(1, stack(2)?);
    let source = GroundItemsSnapshot {
        revision: 4,
        tick: 9,
        next_id: 3,
        entries: vec![one, entry(2, tool(3)?)],
    };
    let original = source.clone();
    for (entries, next_id, error) in [
        (vec![entry(0, stack(1)?)], 3, GroundItemError::InvalidId),
        (vec![one, one], 3, GroundItemError::DuplicateId),
        (
            vec![entry(2, stack(1)?), one],
            3,
            GroundItemError::NonCanonicalOrder,
        ),
        (vec![one], 1, GroundItemError::IdOutsideSequence),
        (Vec::new(), 0, GroundItemError::InvalidNextId),
    ] {
        let invalid = GroundItemsSnapshot {
            entries,
            next_id,
            ..source.clone()
        };
        let before = invalid.clone();
        assert_eq!(
            GroundItems::from_snapshot(&invalid, 2, 8).err(),
            Some(error)
        );
        assert_eq!(invalid, before);
    }
    assert_eq!(
        GroundItems::from_snapshot(&source, 1, 8).err(),
        Some(GroundItemError::ItemCapacity)
    );
    assert_eq!(
        GroundItems::from_snapshot(&source, 2, 2).err(),
        Some(GroundItemError::CountCapacity)
    );
    let oversized = GroundItemsSnapshot {
        entries: vec![one; 257],
        ..source.clone()
    };
    assert_eq!(
        GroundItems::from_snapshot(&oversized, 256, u64::MAX).err(),
        Some(GroundItemError::ItemCapacity)
    );
    let restored = GroundItems::from_snapshot(&source, 2, 8).map_err(show)?;
    assert_eq!(restored.try_snapshot().map_err(show)?, original);
    assert_eq!(source, original);
    Ok(())
}

#[test]
fn maximum_bounded_counts_use_u64_without_wrap_and_reject_one_below_total() -> TestResult {
    let maximum_stack = Stack::new(ItemId(3), u32::MAX).map_err(show)?;
    let source = GroundItemsSnapshot {
        revision: u64::MAX,
        tick: u64::MAX,
        next_id: 257,
        entries: (1..=256).map(|id| entry(id, maximum_stack)).collect(),
    };
    let total = MAXIMUM_DROPPED_ITEMS as u64 * u64::from(u32::MAX);
    let restored = GroundItems::from_snapshot(&source, 256, total).map_err(show)?;
    assert_eq!(restored.total_count(), total);
    assert_eq!(restored.try_snapshot().map_err(show)?, source);
    assert_eq!(
        GroundItems::from_snapshot(&source, 256, total - 1).err(),
        Some(GroundItemError::CountCapacity)
    );
    Ok(())
}

#[test]
fn spawn_replay_capacity_and_removal_never_reuse_ids_or_publish_extra_counts() -> TestResult {
    let mut owner = GroundItems::new(2, 6).map_err(show)?;
    owner
        .prepare_spawn(0, POSITION, stack(4)?, 0)
        .map_err(show)?
        .commit();
    let before = owner.try_snapshot().map_err(show)?;
    assert_eq!(
        owner.prepare_spawn(1, POSITION, stack(3)?, 0).err(),
        Some(GroundItemError::CountCapacity)
    );
    assert_eq!(
        owner.prepare_spawn(0, POSITION, stack(1)?, 0).err(),
        Some(GroundItemError::StaleRevision {
            expected: 0,
            actual: 1
        })
    );
    assert_eq!(owner.try_snapshot().map_err(show)?, before);
    owner
        .prepare_spawn(1, POSITION, stack(2)?, 0)
        .map_err(show)?
        .commit();
    let before = owner.try_snapshot().map_err(show)?;
    assert_eq!(
        owner.prepare_spawn(2, POSITION, stack(1)?, 0).err(),
        Some(GroundItemError::ItemCapacity)
    );
    assert_eq!(owner.try_snapshot().map_err(show)?, before);
    owner
        .prepare_take(2, 1, stack(4)?, 2)
        .map_err(show)?
        .commit();
    owner
        .prepare_take(3, 1, stack(2)?, 2)
        .map_err(show)?
        .commit();
    let change = owner
        .prepare_spawn(4, POSITION, stack(1)?, 0)
        .map_err(show)?
        .commit();
    assert_eq!(change, GroundChange::Spawned(entry(3, stack(1)?)));
    assert_eq!(
        owner.items().iter().map(|item| item.id).collect::<Vec<_>>(),
        vec![2, 3]
    );
    assert_eq!(
        (owner.next_id(), owner.total_count(), owner.revision()),
        (4, 3, 5)
    );
    Ok(())
}

#[test]
fn revision_id_time_and_capacity_failures_preserve_snapshots() -> TestResult {
    assert_eq!(
        GroundItems::new(257, 8).err(),
        Some(GroundItemError::InvalidItemLimit)
    );
    let value = stack(1)?;
    for (maximum_items, maximum_count, error) in [
        (0, 8, GroundItemError::ItemCapacity),
        (1, 0, GroundItemError::CountCapacity),
    ] {
        let mut owner = GroundItems::new(maximum_items, maximum_count).map_err(show)?;
        assert_eq!(
            owner.prepare_spawn(0, POSITION, value, 0).err(),
            Some(error)
        );
        assert_eq!(owner.try_snapshot().map_err(show)?, empty_snapshot());
    }
    for (source, delay, error) in [
        (
            GroundItemsSnapshot {
                revision: u64::MAX,
                ..empty_snapshot()
            },
            0,
            GroundItemError::RevisionOverflow,
        ),
        (
            GroundItemsSnapshot {
                next_id: u64::MAX,
                ..empty_snapshot()
            },
            0,
            GroundItemError::IdOverflow,
        ),
        (
            GroundItemsSnapshot {
                tick: u64::MAX,
                ..empty_snapshot()
            },
            1,
            GroundItemError::AvailabilityOverflow,
        ),
    ] {
        let mut owner = GroundItems::from_snapshot(&source, 2, 8).map_err(show)?;
        assert_eq!(
            owner
                .prepare_spawn(source.revision, POSITION, value, delay)
                .err(),
            Some(error)
        );
        assert_eq!(owner.try_snapshot().map_err(show)?, source);
    }
    let source = GroundItemsSnapshot {
        tick: u64::MAX,
        ..empty_snapshot()
    };
    let mut owner = GroundItems::from_snapshot(&source, 2, 8).map_err(show)?;
    assert_eq!(
        owner.advance_tick(u64::MAX),
        Err(GroundItemError::TickOverflow)
    );
    assert_eq!(owner.try_snapshot().map_err(show)?, source);
    let candidate = owner.prepare_spawn(0, POSITION, value, 0).map_err(show)?;
    assert_eq!(candidate.preview()[0].available_at, u64::MAX);
    drop(candidate);
    assert_eq!(owner.try_snapshot().map_err(show)?, source);
    Ok(())
}

#[test]
fn take_refusals_verify_full_wear_stack_amount_id_and_revision_without_mutation() -> TestResult {
    let source = GroundItemsSnapshot {
        revision: 6,
        tick: 3,
        next_id: 2,
        entries: vec![entry(1, tool(4)?)],
    };
    let mut owner = GroundItems::from_snapshot(&source, 2, 8).map_err(show)?;
    for (revision, id, expected, amount, error) in [
        (
            5,
            1,
            tool(4)?,
            1,
            GroundItemError::StaleRevision {
                expected: 5,
                actual: 6,
            },
        ),
        (
            7,
            1,
            tool(4)?,
            1,
            GroundItemError::StaleRevision {
                expected: 7,
                actual: 6,
            },
        ),
        (6, 0, tool(4)?, 1, GroundItemError::InvalidId),
        (6, 2, tool(4)?, 1, GroundItemError::MissingItem),
        (6, 1, tool(5)?, 1, GroundItemError::StackChanged),
        (6, 1, tool(4)?, 0, GroundItemError::ZeroAmount),
        (
            6,
            1,
            tool(4)?,
            2,
            GroundItemError::InsufficientCount {
                requested: 2,
                available: 1,
            },
        ),
    ] {
        assert_eq!(
            owner.prepare_take(revision, id, expected, amount).err(),
            Some(error)
        );
        assert_eq!(owner.try_snapshot().map_err(show)?, source);
    }
    Ok(())
}

#[test]
fn future_availability_and_empty_restore_preserve_sequence_without_refill() -> TestResult {
    let source = GroundItemsSnapshot {
        revision: 11,
        tick: 4,
        next_id: 30,
        entries: vec![GroundItem {
            available_at: u64::MAX,
            position: BlockPos {
                x: i32::MIN,
                y: 0,
                z: i32::MAX,
            },
            ..entry(7, stack(3)?)
        }],
    };
    let mut owner = GroundItems::from_snapshot(&source, 2, 8).map_err(show)?;
    assert_eq!(owner.try_snapshot().map_err(show)?, source);
    assert_eq!(
        owner.prepare_take(11, 7, stack(3)?, 3).err(),
        Some(GroundItemError::PickupDelayed {
            now: 4,
            available_at: u64::MAX
        })
    );
    let empty = GroundItemsSnapshot {
        entries: Vec::new(),
        ..source
    };
    let mut restored = GroundItems::from_snapshot(&empty, 2, 8).map_err(show)?;
    assert_eq!(restored.total_count(), 0);
    assert!(restored.items().is_empty());
    let change = restored
        .prepare_spawn(11, POSITION, stack(2)?, 0)
        .map_err(show)?
        .commit();
    assert_eq!(
        change,
        GroundChange::Spawned(GroundItem {
            available_at: 4,
            ..entry(30, stack(2)?)
        })
    );
    assert_eq!(
        (restored.next_id(), restored.revision(), restored.tick()),
        (31, 12, 4)
    );
    Ok(())
}
