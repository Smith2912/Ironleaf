//! Original offline fixtures; no game executable or reference implementation.
use ironleaf_sim::inventory::{
    ClickButton, Inventory, InventoryAction, InventoryLayout, InventorySession,
    InventoryTransactionError, ItemId, Stack,
};

type TestResult = Result<(), String>;

fn stack(item: u32, count: u32) -> Result<Stack, String> {
    Stack::new(ItemId(item), count).map_err(|error| format!("{error:?}"))
}

fn fixture(
    slots: usize,
    limit: u32,
) -> Result<(Inventory, InventorySession, InventoryLayout), String> {
    let inventory = Inventory::new(slots, slots, limit).map_err(|error| format!("{error:?}"))?;
    let layout = InventoryLayout::new(slots, 0..slots, 0..slots.min(2))
        .map_err(|error| format!("{error:?}"))?;
    Ok((inventory, InventorySession::new(), layout))
}

fn set(inventory: &mut Inventory, slot: usize, item: u32, count: u32) -> TestResult {
    inventory
        .set_slot(slot, Some(stack(item, count)?))
        .map_err(|error| format!("{error:?}"))?;
    Ok(())
}

fn apply(
    inventory: &mut Inventory,
    session: &mut InventorySession,
    layout: InventoryLayout,
    action: InventoryAction,
) -> TestResult {
    let revision = session.revision();
    let prepared = session
        .prepare(inventory, layout, revision, action, 36)
        .map_err(|error| format!("{error:?}"))?;
    let _ = prepared.commit();
    Ok(())
}

fn click(slot: usize, button: ClickButton) -> InventoryAction {
    InventoryAction::Click { slot, button }
}

fn totals(inventory: &Inventory, session: &InventorySession) -> [u64; 2] {
    let mut result = [0; 2];
    for stack in inventory
        .slots()
        .iter()
        .copied()
        .chain([session.cursor()])
        .flatten()
    {
        let index = if stack.item() == ItemId(1) { 0 } else { 1 };
        result[index] += u64::from(stack.count());
    }
    result
}

#[test]
fn pickup_split_single_place_partial_merge_and_move() -> TestResult {
    let (mut inventory, mut session, layout) = fixture(4, 8)?;
    set(&mut inventory, 0, 1, 7)?;
    set(&mut inventory, 2, 1, 7)?;
    let total = totals(&inventory, &session);
    apply(
        &mut inventory,
        &mut session,
        layout,
        click(0, ClickButton::Right),
    )?;
    assert_eq!(session.cursor(), Some(stack(1, 4)?));
    assert_eq!(inventory.slots()[0], Some(stack(1, 3)?));
    apply(
        &mut inventory,
        &mut session,
        layout,
        click(1, ClickButton::Right),
    )?;
    assert_eq!(inventory.slots()[1], Some(stack(1, 1)?));
    assert_eq!(session.cursor(), Some(stack(1, 3)?));
    apply(
        &mut inventory,
        &mut session,
        layout,
        click(2, ClickButton::Left),
    )?;
    assert_eq!(inventory.slots()[2], Some(stack(1, 8)?));
    assert_eq!(session.cursor(), Some(stack(1, 2)?));
    apply(
        &mut inventory,
        &mut session,
        layout,
        click(3, ClickButton::Left),
    )?;
    assert_eq!(inventory.slots()[3], Some(stack(1, 2)?));
    assert_eq!(session.cursor(), None);
    apply(
        &mut inventory,
        &mut session,
        layout,
        click(0, ClickButton::Left),
    )?;
    apply(
        &mut inventory,
        &mut session,
        layout,
        click(1, ClickButton::Left),
    )?;
    assert_eq!(inventory.slots()[0], None);
    assert_eq!(inventory.slots()[1], Some(stack(1, 4)?));
    assert_eq!(totals(&inventory, &session), total);
    assert_eq!(session.revision(), 6);
    Ok(())
}

#[test]
fn mismatched_items_swap_and_hotbar_swaps_preserve_cursor() -> TestResult {
    let (mut inventory, mut session, layout) = fixture(4, 8)?;
    set(&mut inventory, 0, 1, 7)?;
    set(&mut inventory, 2, 2, 3)?;
    let total = totals(&inventory, &session);
    apply(
        &mut inventory,
        &mut session,
        layout,
        click(0, ClickButton::Left),
    )?;
    apply(
        &mut inventory,
        &mut session,
        layout,
        click(2, ClickButton::Right),
    )?;
    assert_eq!(inventory.slots()[2], Some(stack(1, 7)?));
    assert_eq!(session.cursor(), Some(stack(2, 3)?));
    apply(
        &mut inventory,
        &mut session,
        layout,
        InventoryAction::SwapHotbar { slot: 2, hotbar: 1 },
    )?;
    assert_eq!(inventory.slots()[1], Some(stack(1, 7)?));
    assert_eq!(inventory.slots()[2], None);
    assert_eq!(session.cursor(), Some(stack(2, 3)?));
    apply(&mut inventory, &mut session, layout, InventoryAction::Close)?;
    assert_eq!(inventory.slots()[2], Some(stack(2, 3)?));
    assert_eq!(session.cursor(), None);
    assert_eq!(totals(&inventory, &session), total);
    Ok(())
}

#[test]
fn prepare_preview_output_failures_and_discard_preserve_live_owners() -> TestResult {
    let (mut inventory, mut session, layout) = fixture(3, 8)?;
    set(&mut inventory, 0, 1, 5)?;
    let before_inventory = inventory.clone();
    let before_session = session.clone();
    // Model separate encoding and queue rejection points: both discard the
    // preview guard, with no callback or live mutation needed for rollback.
    for _failure in ["encode", "output-admission"] {
        let prepared = session
            .prepare(&mut inventory, layout, 0, click(0, ClickButton::Right), 3)
            .map_err(|error| format!("{error:?}"))?;
        assert_eq!(prepared.inventory().slots()[0], Some(stack(1, 2)?));
        assert_eq!(prepared.cursor(), Some(stack(1, 3)?));
        assert_eq!(prepared.revision(), 1);
        drop(prepared);
        assert_eq!(inventory, before_inventory);
        assert_eq!(session, before_session);
    }
    apply(
        &mut inventory,
        &mut session,
        layout,
        click(0, ClickButton::Left),
    )?;
    let cursor_before = session.clone();
    let storage_before = inventory.clone();
    let revision = session.revision();
    let prepared = session
        .prepare(&mut inventory, layout, revision, InventoryAction::Close, 3)
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(prepared.cursor(), None);
    drop(prepared);
    assert_eq!(session, cursor_before);
    assert_eq!(inventory, storage_before);
    Ok(())
}

#[test]
fn stale_future_and_replayed_revisions_change_nothing() -> TestResult {
    let (mut inventory, mut session, layout) = fixture(3, 8)?;
    set(&mut inventory, 0, 1, 5)?;
    apply(
        &mut inventory,
        &mut session,
        layout,
        click(0, ClickButton::Left),
    )?;
    let before_inventory = inventory.clone();
    let before_session = session.clone();
    for revision in [0, 2, u64::MAX] {
        assert_eq!(
            session
                .prepare(
                    &mut inventory,
                    layout,
                    revision,
                    click(1, ClickButton::Left),
                    3
                )
                .err(),
            Some(InventoryTransactionError::StaleRevision {
                expected: revision,
                actual: 1
            })
        );
        assert_eq!(inventory, before_inventory);
        assert_eq!(session, before_session);
    }
    Ok(())
}

#[test]
fn close_and_disconnect_return_origin_then_merge_then_empty_slots() -> TestResult {
    let (mut inventory, mut session, layout) = fixture(4, 8)?;
    set(&mut inventory, 0, 1, 7)?;
    set(&mut inventory, 1, 1, 6)?;
    apply(
        &mut inventory,
        &mut session,
        layout,
        click(0, ClickButton::Left),
    )?;
    // A trusted external writer occupied the origin; close must preserve its
    // item and distribute carried storage into a merge and a free slot.
    set(&mut inventory, 0, 2, 8)?;
    let total = totals(&inventory, &session);
    apply(&mut inventory, &mut session, layout, InventoryAction::Close)?;
    assert_eq!(inventory.slots()[0], Some(stack(2, 8)?));
    assert_eq!(inventory.slots()[1], Some(stack(1, 8)?));
    assert_eq!(inventory.slots()[2], Some(stack(1, 5)?));
    assert_eq!(session.cursor(), None);
    assert_eq!(totals(&inventory, &session), total);
    Ok(())
}

#[test]
fn failed_close_preserves_cursor_and_every_partial_candidate_merge() -> TestResult {
    let (mut inventory, mut session, layout) = fixture(2, 8)?;
    set(&mut inventory, 0, 1, 7)?;
    set(&mut inventory, 1, 1, 7)?;
    apply(
        &mut inventory,
        &mut session,
        layout,
        click(0, ClickButton::Left),
    )?;
    set(&mut inventory, 0, 2, 8)?;
    let before_inventory = inventory.clone();
    let before_session = session.clone();
    assert_eq!(
        session
            .prepare(&mut inventory, layout, 1, InventoryAction::Close, 2)
            .err(),
        Some(InventoryTransactionError::CursorReturnCapacity)
    );
    assert_eq!(inventory, before_inventory);
    assert_eq!(session, before_session);
    // The caller retains both owners on disconnect; capacity can be recovered
    // without losing the cursor and the exact same revision can close later.
    inventory
        .set_slot(0, None)
        .map_err(|error| format!("{error:?}"))?;
    let total = totals(&inventory, &session);
    apply(&mut inventory, &mut session, layout, InventoryAction::Close)?;
    assert_eq!(totals(&inventory, &session), total);
    Ok(())
}

#[test]
fn unsupported_slots_limits_and_revision_overflow_are_atomic() -> TestResult {
    let mut inventory = Inventory::new(5, 5, 8).map_err(|error| format!("{error:?}"))?;
    let layout = InventoryLayout::new(5, 1..5, 1..3).map_err(|error| format!("{error:?}"))?;
    let mut session = InventorySession::new();
    set(&mut inventory, 0, 2, 8)?;
    set(&mut inventory, 1, 1, 7)?;
    let before = inventory.clone();
    for action in [
        click(0, ClickButton::Left),
        click(5, ClickButton::Right),
        InventoryAction::SwapHotbar { slot: 1, hotbar: 2 },
    ] {
        assert_eq!(
            session.prepare(&mut inventory, layout, 0, action, 5).err(),
            Some(InventoryTransactionError::UnsupportedSlot)
        );
        assert_eq!(inventory, before);
        assert_eq!(session, InventorySession::new());
    }
    assert_eq!(
        session
            .prepare(&mut inventory, layout, 0, InventoryAction::Close, 4)
            .err(),
        Some(InventoryTransactionError::StagingLimit)
    );
    assert_eq!(
        session
            .prepare(&mut inventory, layout, 0, InventoryAction::Close, 257)
            .err(),
        Some(InventoryTransactionError::StagingLimit)
    );
    session = InventorySession::at_revision(u64::MAX);
    assert_eq!(
        session
            .prepare(&mut inventory, layout, u64::MAX, InventoryAction::Close, 5)
            .err(),
        Some(InventoryTransactionError::RevisionOverflow)
    );
    assert_eq!(
        session.advance_revision(u64::MAX),
        Err(InventoryTransactionError::RevisionOverflow)
    );
    assert_eq!(inventory, before);
    assert_eq!(session.revision(), u64::MAX);
    Ok(())
}

#[test]
fn explicit_layout_and_player_menu_mapping_exclude_non_storage_slots() -> TestResult {
    for slot in 9..=35 {
        assert_eq!(InventoryLayout::player_menu_slot(slot), Ok(slot as usize));
    }
    for slot in 36..=44 {
        assert_eq!(
            InventoryLayout::player_menu_slot(slot),
            Ok((slot - 36) as usize)
        );
    }
    for slot in [-999, -1, 0, 1, 5, 8, 45, 46, i16::MAX] {
        assert_eq!(
            InventoryLayout::player_menu_slot(slot),
            Err(InventoryTransactionError::UnsupportedSlot)
        );
    }
    for index in 0..9 {
        assert_eq!(
            InventoryLayout::player_storage().hotbar_slot(index),
            Ok(index)
        );
    }
    assert_eq!(
        InventoryLayout::player_storage().hotbar_slot(9),
        Err(InventoryTransactionError::UnsupportedSlot)
    );
    for (count, storage, hotbar) in [
        (257, 0..257, 0..9),
        (36, 0..37, 0..9),
        (36, 0..0, 0..0),
        (36, 9..36, 0..9),
        (36, 0..36, std::ops::Range { start: 9, end: 8 }),
    ] {
        assert_eq!(
            InventoryLayout::new(count, storage, hotbar),
            Err(InventoryTransactionError::InvalidLayout)
        );
    }
    Ok(())
}

#[test]
fn full_stack_noop_and_empty_noop_advance_revision_against_replay() -> TestResult {
    let (mut inventory, mut session, layout) = fixture(3, 8)?;
    set(&mut inventory, 0, 1, 8)?;
    set(&mut inventory, 1, 1, 8)?;
    apply(
        &mut inventory,
        &mut session,
        layout,
        click(0, ClickButton::Left),
    )?;
    let before_inventory = inventory.clone();
    let before_cursor = session.cursor();
    apply(
        &mut inventory,
        &mut session,
        layout,
        click(1, ClickButton::Right),
    )?;
    assert_eq!(inventory, before_inventory);
    assert_eq!(session.cursor(), before_cursor);
    assert_eq!(session.revision(), 2);
    apply(&mut inventory, &mut session, layout, InventoryAction::Close)?;
    apply(
        &mut inventory,
        &mut session,
        layout,
        click(2, ClickButton::Left),
    )?;
    assert_eq!(session.revision(), 4);
    Ok(())
}

#[test]
fn external_revision_invalidation_preserves_cursor_and_rejects_old_revision() -> TestResult {
    let (mut inventory, mut session, layout) = fixture(3, 8)?;
    set(&mut inventory, 0, 1, 5)?;
    apply(
        &mut inventory,
        &mut session,
        layout,
        click(0, ClickButton::Left),
    )?;
    let before_cursor = session.cursor();
    assert_eq!(session.advance_revision(1), Ok(2));
    assert_eq!(session.cursor(), before_cursor);
    assert_eq!(
        session.advance_revision(1),
        Err(InventoryTransactionError::StaleRevision {
            expected: 1,
            actual: 2
        })
    );
    assert_eq!(
        session
            .prepare(&mut inventory, layout, 1, InventoryAction::Close, 3)
            .err(),
        Some(InventoryTransactionError::StaleRevision {
            expected: 1,
            actual: 2
        })
    );
    Ok(())
}

#[test]
fn cursor_cannot_enter_a_different_lower_count_policy() -> TestResult {
    let (mut inventory, mut session, layout) = fixture(2, 8)?;
    set(&mut inventory, 0, 1, 5)?;
    apply(
        &mut inventory,
        &mut session,
        layout,
        click(0, ClickButton::Left),
    )?;
    let mut smaller = Inventory::new(2, 2, 1).map_err(|error| format!("{error:?}"))?;
    assert_eq!(
        session
            .prepare(&mut smaller, layout, 1, click(1, ClickButton::Left), 2)
            .err(),
        Some(InventoryTransactionError::CursorCountCapacity)
    );
    assert_eq!(session.cursor(), Some(stack(1, 5)?));
    assert_eq!(smaller.slots(), &[None, None]);
    Ok(())
}

#[test]
fn exhaustive_short_click_sequences_conserve_each_item_and_close_without_loss() -> TestResult {
    let actions = [
        click(0, ClickButton::Left),
        click(0, ClickButton::Right),
        click(1, ClickButton::Left),
        click(1, ClickButton::Right),
        click(2, ClickButton::Left),
        click(2, ClickButton::Right),
        InventoryAction::SwapHotbar { slot: 2, hotbar: 0 },
        InventoryAction::Close,
    ];
    // 2 item identities x 4 count pairs x 8^4 finite action traces.
    for second_item in [1, 2] {
        for first_count in [1, 3] {
            for second_count in [1, 3] {
                for encoded in 0..8usize.pow(4) {
                    let (mut inventory, mut session, layout) = fixture(3, 3)?;
                    set(&mut inventory, 0, 1, first_count)?;
                    set(&mut inventory, 1, second_item, second_count)?;
                    let total = totals(&inventory, &session);
                    let mut selection = encoded;
                    for _ in 0..4 {
                        let action = actions[selection % 8];
                        let before_inventory = inventory.clone();
                        let before_session = session.clone();
                        let revision = session.revision();
                        match session.prepare(&mut inventory, layout, revision, action, 3) {
                            Ok(prepared) => {
                                let _ = prepared.commit();
                            }
                            Err(InventoryTransactionError::CursorReturnCapacity)
                                if action == InventoryAction::Close =>
                            {
                                assert_eq!(inventory, before_inventory);
                                assert_eq!(session, before_session);
                            }
                            Err(error) => return Err(format!("{error:?}")),
                        }
                        selection /= 8;
                        assert_eq!(totals(&inventory, &session), total);
                        assert!(
                            inventory
                                .slots()
                                .iter()
                                .flatten()
                                .all(|stack| (1..=3).contains(&stack.count()))
                        );
                        assert!(
                            session
                                .cursor()
                                .is_none_or(|stack| (1..=3).contains(&stack.count()))
                        );
                    }
                    let before_inventory = inventory.clone();
                    let before_session = session.clone();
                    let revision = session.revision();
                    match session.prepare(
                        &mut inventory,
                        layout,
                        revision,
                        InventoryAction::Close,
                        3,
                    ) {
                        Ok(prepared) => {
                            let _ = prepared.commit();
                            assert_eq!(session.cursor(), None);
                        }
                        Err(InventoryTransactionError::CursorReturnCapacity) => {
                            // Fully fragmented storage can retain another item
                            // on the cursor. Disconnect must retain both owners.
                            assert_eq!(inventory, before_inventory);
                            assert_eq!(session, before_session);
                        }
                        Err(error) => return Err(format!("{error:?}")),
                    }
                    assert_eq!(totals(&inventory, &session), total);
                }
            }
        }
    }
    Ok(())
}
