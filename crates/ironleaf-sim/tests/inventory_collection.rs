//! Original bounded collection fixtures; no client/reference execution.
use ironleaf_sim::inventory::{
    ClickButton, CollectionDirection, Inventory, InventoryAction, InventoryLayout,
    InventorySession, InventoryTransactionError, ItemId, Stack, ToolWear,
};

type TestResult = Result<(), String>;
fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn material(count: u32) -> Result<Stack, String> {
    Stack::new(ItemId(1), count).map_err(show)
}
fn set(inventory: &mut Inventory, slot: usize, count: u32) -> TestResult {
    inventory
        .set_slot(slot, Some(material(count)?))
        .map_err(show)?;
    Ok(())
}
fn apply(
    inventory: &mut Inventory,
    session: &mut InventorySession,
    layout: InventoryLayout,
    action: InventoryAction,
) -> TestResult {
    let revision = session.revision();
    session
        .prepare(inventory, layout, revision, action, layout.slot_count())
        .map_err(show)?
        .commit();
    Ok(())
}
fn collect(slot: usize, direction: CollectionDirection) -> InventoryAction {
    InventoryAction::CollectToCursor { slot, direction }
}
fn total(inventory: &Inventory, session: &InventorySession) -> u64 {
    inventory
        .slots()
        .iter()
        .copied()
        .chain([session.cursor()])
        .flatten()
        .map(|s| u64::from(s.count()))
        .sum()
}

#[test]
fn partial_sources_precede_full_sources_and_capacity_clips_the_last_source() -> TestResult {
    for capacity in [8, 64] {
        for direction in [CollectionDirection::Forward, CollectionDirection::Reverse] {
            let mut inventory = Inventory::new(41, 41, capacity).map_err(show)?;
            set(&mut inventory, 36, capacity)?; // earliest menu source is full
            set(&mut inventory, 40, capacity)?; // latest menu source is full
            set(&mut inventory, 9, 2)?;
            set(&mut inventory, 0, 3)?;
            let mut session = InventorySession::with_cursor(Some(material(capacity - 4)?));
            let before = total(&inventory, &session);
            apply(
                &mut inventory,
                &mut session,
                InventoryLayout::player_custody(),
                collect(10, direction),
            )?;
            assert_eq!(session.cursor(), Some(material(capacity)?));
            assert_eq!(inventory.slots()[36], Some(material(capacity)?));
            assert_eq!(inventory.slots()[40], Some(material(capacity)?));
            match direction {
                CollectionDirection::Forward => {
                    assert_eq!(inventory.slots()[9], None);
                    assert_eq!(inventory.slots()[0], Some(material(1)?));
                }
                CollectionDirection::Reverse => {
                    assert_eq!(inventory.slots()[0], None);
                    assert_eq!(inventory.slots()[9], Some(material(1)?));
                }
            }
            assert_eq!(total(&inventory, &session), before);
        }
    }
    Ok(())
}

#[test]
fn every_role_uses_logical_menu_order_and_reverse_reverses_the_entire_order() -> TestResult {
    // Cursor has room for exactly one of the partial sources. Internal index0
    // must follow ordinary index9, and inputs36..39 must precede both.
    for (direction, expected) in [
        (CollectionDirection::Forward, [36, 37, 9, 10, 0, 1, 40]),
        (CollectionDirection::Reverse, [40, 1, 0, 10, 9, 37, 36]),
    ] {
        let mut inventory = Inventory::new(41, 41, 8).map_err(show)?;
        for slot in [0, 1, 9, 10, 36, 37, 40] {
            set(&mut inventory, slot, 1)?;
        }
        for source in expected {
            let mut session = InventorySession::with_cursor(Some(material(7)?));
            apply(
                &mut inventory,
                &mut session,
                InventoryLayout::player_custody(),
                collect(11, direction),
            )?;
            assert_eq!(
                inventory.slots()[source],
                None,
                "source {source:?}, direction {direction:?}"
            );
            assert_eq!(session.cursor(), Some(material(8)?));
        }
        assert!(inventory.slots().iter().all(Option::is_none));
    }
    Ok(())
}

#[test]
fn full_sources_are_collected_after_all_partials_with_directional_remainders() -> TestResult {
    for direction in [CollectionDirection::Forward, CollectionDirection::Reverse] {
        let mut inventory = Inventory::new(41, 41, 8).map_err(show)?;
        set(&mut inventory, 36, 8)?;
        set(&mut inventory, 40, 8)?;
        set(&mut inventory, 9, 1)?;
        let mut session = InventorySession::with_cursor(Some(material(1)?));
        let before = total(&inventory, &session);
        apply(
            &mut inventory,
            &mut session,
            InventoryLayout::player_custody(),
            collect(10, direction),
        )?;
        let clipped = if direction == CollectionDirection::Forward {
            36
        } else {
            40
        };
        let untouched = if clipped == 36 { 40 } else { 36 };
        assert_eq!(inventory.slots()[9], None);
        assert_eq!(inventory.slots()[clipped], Some(material(2)?));
        assert_eq!(inventory.slots()[untouched], Some(material(8)?));
        assert_eq!(session.cursor(), Some(material(8)?));
        assert_eq!(total(&inventory, &session), before);
    }
    Ok(())
}

#[test]
fn valid_noops_advance_revision_without_changing_cursor_or_sources() -> TestResult {
    for capacity in [8, 64] {
        for cursor in [None, Some(material(capacity)?), Some(material(1)?)] {
            let mut inventory = Inventory::new(41, 41, capacity).map_err(show)?;
            set(&mut inventory, 9, 3)?;
            let mut session = InventorySession::with_cursor(cursor);
            let before = inventory.clone();
            let trigger = if cursor == Some(material(1)?) { 9 } else { 10 };
            apply(
                &mut inventory,
                &mut session,
                InventoryLayout::player_custody(),
                collect(trigger, CollectionDirection::Forward),
            )?;
            assert_eq!(inventory, before);
            assert_eq!(session.cursor(), cursor);
            assert_eq!(session.revision(), 1);
        }
    }
    Ok(())
}

#[test]
fn unrelated_items_and_wear_are_retained_and_singular_tools_never_combine() -> TestResult {
    let mut inventory = Inventory::new(41, 41, 64).map_err(show)?;
    let tool = Stack::tool(ItemId(2), ToolWear::new(3, 10).map_err(show)?);
    let other_tool = Stack::tool(ItemId(2), ToolWear::new(4, 10).map_err(show)?);
    inventory.set_slot(36, Some(tool)).map_err(show)?;
    inventory.set_slot(40, Some(other_tool)).map_err(show)?;
    inventory
        .set_slot(0, Some(Stack::new(ItemId(3), 7).map_err(show)?))
        .map_err(show)?;
    set(&mut inventory, 9, 3)?;
    let mut session = InventorySession::with_cursor(Some(material(1)?));
    apply(
        &mut inventory,
        &mut session,
        InventoryLayout::player_custody(),
        collect(10, CollectionDirection::Forward),
    )?;
    assert_eq!(session.cursor(), Some(material(4)?));
    assert_eq!(inventory.slots()[36], Some(tool));
    assert_eq!(inventory.slots()[40], Some(other_tool));
    assert_eq!(inventory.slots()[0].map(Stack::count), Some(7));
    let before = inventory.clone();
    let mut session = InventorySession::with_cursor(Some(tool));
    apply(
        &mut inventory,
        &mut session,
        InventoryLayout::player_custody(),
        collect(10, CollectionDirection::Reverse),
    )?;
    assert_eq!(session.cursor(), Some(tool));
    assert_eq!(inventory, before);
    Ok(())
}

#[test]
fn collection_keeps_pickup_origin_for_atomic_close_and_remainder_conservation() -> TestResult {
    let mut inventory = Inventory::new(41, 41, 8).map_err(show)?;
    set(&mut inventory, 20, 1)?;
    set(&mut inventory, 36, 2)?;
    set(&mut inventory, 0, 3)?;
    let mut session = InventorySession::new();
    let layout = InventoryLayout::player_custody();
    let before = total(&inventory, &session);
    apply(
        &mut inventory,
        &mut session,
        layout,
        InventoryAction::Click {
            slot: 20,
            button: ClickButton::Left,
        },
    )?;
    apply(
        &mut inventory,
        &mut session,
        layout,
        collect(20, CollectionDirection::Forward),
    )?;
    assert_eq!(session.cursor(), Some(material(6)?));
    apply(&mut inventory, &mut session, layout, InventoryAction::Close)?;
    assert_eq!(inventory.slots()[20], Some(material(6)?));
    assert_eq!(inventory.slots()[0], None);
    assert_eq!(inventory.slots()[36], None);
    assert_eq!(session.cursor(), None);
    assert_eq!(total(&inventory, &session), before);
    Ok(())
}

#[test]
fn stale_budget_invalid_trigger_overflow_and_discard_preserve_all_custody() -> TestResult {
    let layout = InventoryLayout::player_custody();
    let mut inventory = Inventory::new(41, 41, 8).map_err(show)?;
    set(&mut inventory, 9, 4)?;
    let mut session = InventorySession::with_cursor(Some(material(2)?));
    let before = (inventory.clone(), session.clone());
    for (revision, action, budget, expected) in [
        (
            1,
            collect(10, CollectionDirection::Forward),
            41,
            InventoryTransactionError::StaleRevision {
                expected: 1,
                actual: 0,
            },
        ),
        (
            0,
            collect(10, CollectionDirection::Forward),
            40,
            InventoryTransactionError::StagingLimit,
        ),
        (
            0,
            collect(41, CollectionDirection::Forward),
            41,
            InventoryTransactionError::UnsupportedSlot,
        ),
        (
            0,
            collect(usize::MAX, CollectionDirection::Reverse),
            41,
            InventoryTransactionError::UnsupportedSlot,
        ),
    ] {
        let error = session
            .prepare(&mut inventory, layout, revision, action, budget)
            .err()
            .ok_or("expected refusal")?;
        assert_eq!(error, expected);
        assert_eq!((&inventory, &session), (&before.0, &before.1));
    }
    let prepared = session
        .prepare(
            &mut inventory,
            layout,
            0,
            collect(10, CollectionDirection::Forward),
            41,
        )
        .map_err(show)?;
    assert_eq!(prepared.cursor(), Some(material(6)?));
    assert_eq!(prepared.inventory().slots()[9], None);
    drop(prepared); // Simulated rejected output admission.
    assert_eq!((&inventory, &session), (&before.0, &before.1));
    let mut overflow = InventorySession::at_revision(u64::MAX);
    assert_eq!(
        overflow
            .prepare(
                &mut inventory,
                layout,
                u64::MAX,
                collect(10, CollectionDirection::Forward),
                41
            )
            .err(),
        Some(InventoryTransactionError::RevisionOverflow)
    );
    assert_eq!(overflow, InventorySession::at_revision(u64::MAX));
    assert_eq!(inventory, before.0);
    Ok(())
}

#[test]
fn generic_layout_collection_is_bounded_and_does_not_duplicate_auxiliary_roles() -> TestResult {
    let layout = InventoryLayout::new(256, 20..200, 50..100)
        .map_err(show)?
        .with_auxiliary_roles(0..20, 255)
        .map_err(show)?;
    let mut inventory = Inventory::new(256, 256, 64).map_err(show)?;
    for slot in [0, 19, 20, 49, 50, 99, 100, 199, 255] {
        set(&mut inventory, slot, 1)?;
    }
    set(&mut inventory, 220, 5)?; // Shape exists, but no owned role.
    let mut session = InventorySession::with_cursor(Some(material(1)?));
    let before = total(&inventory, &session);
    apply(
        &mut inventory,
        &mut session,
        layout,
        collect(21, CollectionDirection::Forward),
    )?;
    assert_eq!(session.cursor(), Some(material(10)?));
    assert_eq!(inventory.slots()[220], Some(material(5)?));
    assert_eq!(total(&inventory, &session), before);
    let previous = session.clone();
    assert_eq!(
        session
            .prepare(
                &mut inventory,
                layout,
                previous.revision(),
                collect(220, CollectionDirection::Forward),
                256
            )
            .err(),
        Some(InventoryTransactionError::UnsupportedSlot)
    );
    assert_eq!(session, previous);
    Ok(())
}
