//! Original offline fixtures; no game executable or reference implementation.
use ironleaf_sim::inventory::{
    ClickButton, DistributionPolicy, DistributionTargets, Inventory, InventoryAction,
    InventoryLayout, InventorySession, InventorySlotRole, InventoryTransactionError, ItemId, Stack,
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

fn distribution(slots: &[usize], policy: DistributionPolicy) -> Result<InventoryAction, String> {
    let mut targets = DistributionTargets::EMPTY;
    for slot in slots {
        targets
            .insert(*slot)
            .map_err(|error| format!("{error:?}"))?;
    }
    Ok(InventoryAction::Distribute { targets, policy })
}

fn custody_fixture() -> Result<(Inventory, InventorySession, InventoryLayout), String> {
    Ok((
        Inventory::new(41, 41, 8).map_err(|error| format!("{error:?}"))?,
        InventorySession::new(),
        InventoryLayout::player_custody(),
    ))
}

fn custody_apply(
    inventory: &mut Inventory,
    session: &mut InventorySession,
    layout: InventoryLayout,
    action: InventoryAction,
) -> TestResult {
    let revision = session.revision();
    session
        .prepare(inventory, layout, revision, action, 41)
        .map_err(|error| format!("{error:?}"))?
        .commit();
    Ok(())
}

#[test]
fn custody_roles_and_mapping_are_bijective_without_changing_legacy_admission() -> TestResult {
    let layout = InventoryLayout::player_custody();
    assert_eq!(layout.slot_count(), 41);
    assert_eq!(layout.ordinary_storage(), 0..36);
    assert_eq!(layout.crafting_inputs(), 36..40);
    assert_eq!(layout.offhand_slot(), Some(40));
    for slot in 0..41 {
        let role = match slot {
            0..=8 => InventorySlotRole::Hotbar,
            9..=35 => InventorySlotRole::Storage,
            36..=39 => InventorySlotRole::CraftingInput,
            _ => InventorySlotRole::Offhand,
        };
        assert_eq!(layout.role(slot), Some(role));
        let menu = InventoryLayout::player_custody_menu_index(slot)
            .map_err(|error| format!("{error:?}"))?;
        assert_eq!(InventoryLayout::player_custody_slot(menu), Ok(slot));
    }
    for menu in [-999, -1, 0, 5, 6, 7, 8, 46, i16::MAX] {
        assert_eq!(
            InventoryLayout::player_custody_slot(menu),
            Err(InventoryTransactionError::UnsupportedSlot)
        );
    }
    for slot in [41, 255, usize::MAX] {
        assert_eq!(layout.role(slot), None);
        assert_eq!(
            InventoryLayout::player_custody_menu_index(slot),
            Err(InventoryTransactionError::UnsupportedSlot)
        );
    }
    let legacy = InventoryLayout::player_storage();
    assert_eq!(legacy.slot_count(), 36);
    assert!(legacy.crafting_inputs().is_empty());
    assert_eq!(legacy.offhand_slot(), None);
    for slot in 36..41 {
        assert_eq!(legacy.role(slot), None);
    }
    for menu in [1, 2, 3, 4, 45] {
        assert_eq!(
            InventoryLayout::player_menu_slot(menu),
            Err(InventoryTransactionError::UnsupportedSlot)
        );
    }
    Ok(())
}

#[test]
fn auxiliary_layout_validation_refuses_overlap_empty_and_out_of_bounds_roles() -> TestResult {
    let base = InventoryLayout::new(41, 0..36, 0..9).map_err(|error| format!("{error:?}"))?;
    for (inputs, offhand) in [
        (35..40, 40),
        (36..41, 40),
        (36..40, 35),
        (36..42, 40),
        (36..36, 40),
        (std::ops::Range { start: 40, end: 36 }, 40),
        (36..40, 41),
        (36..40, usize::MAX),
    ] {
        assert_eq!(
            base.with_auxiliary_roles(inputs, offhand),
            Err(InventoryTransactionError::InvalidLayout)
        );
        assert_eq!(base.crafting_inputs(), 0..0);
        assert_eq!(base.offhand_slot(), None);
    }
    let generic = InventoryLayout::new(8, 1..4, 1..2)
        .and_then(|layout| layout.with_auxiliary_roles(4..6, 7))
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(generic.role(0), None);
    assert_eq!(generic.role(6), None);
    assert_eq!(generic.role(4), Some(InventorySlotRole::CraftingInput));
    assert_eq!(generic.role(7), Some(InventorySlotRole::Offhand));
    let mut inventory = Inventory::new(8, 8, 8).map_err(|error| format!("{error:?}"))?;
    let mut session = InventorySession::new();
    let before = inventory.clone();
    for action in [
        click(6, ClickButton::Left),
        InventoryAction::SwapOffhand { slot: 6 },
        InventoryAction::QuickMove { slot: 0 },
    ] {
        assert_eq!(
            session.prepare(&mut inventory, generic, 0, action, 8).err(),
            Some(InventoryTransactionError::UnsupportedSlot)
        );
        assert_eq!(inventory, before);
        assert_eq!(session, InventorySession::new());
    }
    Ok(())
}

#[test]
fn auxiliary_click_split_merge_drag_and_swaps_conserve_both_item_identities() -> TestResult {
    let (mut inventory, mut session, layout) = custody_fixture()?;
    set(&mut inventory, 0, 1, 7)?;
    set(&mut inventory, 40, 2, 3)?;
    let total = totals(&inventory, &session);
    for action in [
        click(0, ClickButton::Right),
        click(36, ClickButton::Right),
        click(40, ClickButton::Left),
        click(37, ClickButton::Left),
        InventoryAction::SwapHotbar {
            slot: 36,
            hotbar: 1,
        },
        InventoryAction::SwapOffhand { slot: 37 },
        click(40, ClickButton::Left),
        click(9, ClickButton::Left),
        click(0, ClickButton::Left),
        distribution(&[36, 38, 40], DistributionPolicy::OneEach)?,
    ] {
        custody_apply(&mut inventory, &mut session, layout, action)?;
        assert_eq!(totals(&inventory, &session), total);
    }
    assert_eq!(session.cursor(), None);
    assert_eq!(inventory.slots()[36], Some(stack(1, 1)?));
    assert_eq!(inventory.slots()[38], Some(stack(1, 1)?));
    assert_eq!(inventory.slots()[40], Some(stack(1, 1)?));
    assert_eq!(inventory.slots()[9], Some(stack(2, 3)?));
    Ok(())
}

#[test]
fn offhand_and_hotbar_swaps_preserve_carried_cursor_and_its_ordinary_origin() -> TestResult {
    let (mut inventory, mut session, layout) = custody_fixture()?;
    set(&mut inventory, 9, 1, 4)?;
    set(&mut inventory, 36, 2, 3)?;
    set(&mut inventory, 40, 1, 2)?;
    let total = totals(&inventory, &session);
    for action in [
        click(9, ClickButton::Left),
        InventoryAction::SwapOffhand { slot: 36 },
        InventoryAction::SwapHotbar {
            slot: 36,
            hotbar: 0,
        },
    ] {
        custody_apply(&mut inventory, &mut session, layout, action)?;
        assert_eq!(session.cursor(), Some(stack(1, 4)?));
    }
    custody_apply(&mut inventory, &mut session, layout, InventoryAction::Close)?;
    assert_eq!(inventory.slots()[0], Some(stack(1, 2)?));
    assert_eq!(inventory.slots()[9], Some(stack(1, 4)?));
    assert_eq!(inventory.slots()[40], Some(stack(2, 3)?));
    assert_eq!(totals(&inventory, &session), total);
    let revision = session.revision();
    let before = inventory.clone();
    custody_apply(
        &mut inventory,
        &mut session,
        layout,
        InventoryAction::SwapOffhand { slot: 40 },
    )?;
    assert_eq!(inventory, before);
    assert_eq!(session.revision(), revision + 1);
    let (mut legacy_inventory, mut legacy_session, legacy_layout) = fixture(4, 8)?;
    assert_eq!(
        legacy_session
            .prepare(
                &mut legacy_inventory,
                legacy_layout,
                0,
                InventoryAction::SwapOffhand { slot: 0 },
                4
            )
            .err(),
        Some(InventoryTransactionError::UnsupportedSlot)
    );
    Ok(())
}

#[test]
fn auxiliary_quick_move_prefers_main_then_hotbar_merges_and_never_targets_auxiliary() -> TestResult
{
    for source in 36..41 {
        let (mut inventory, mut session, layout) = custody_fixture()?;
        set(&mut inventory, source, 1, 5)?;
        set(&mut inventory, 0, 1, 7)?;
        set(&mut inventory, 10, 1, 7)?;
        let total = totals(&inventory, &session);
        custody_apply(
            &mut inventory,
            &mut session,
            layout,
            InventoryAction::QuickMove { slot: source },
        )?;
        assert_eq!(inventory.slots()[10], Some(stack(1, 8)?));
        assert_eq!(inventory.slots()[0], Some(stack(1, 8)?));
        assert_eq!(inventory.slots()[9], Some(stack(1, 3)?));
        assert_eq!(inventory.slots()[1], None);
        assert!(inventory.slots()[36..41].iter().all(Option::is_none));
        assert_eq!(totals(&inventory, &session), total);
    }
    // Full ordinary destinations cannot spill into empty inputs or offhand.
    for source in [0, 9] {
        let (mut inventory, mut session, layout) = custody_fixture()?;
        for slot in 0..36 {
            set(&mut inventory, slot, 2, 8)?;
        }
        set(&mut inventory, source, 1, 5)?;
        let before = inventory.clone();
        custody_apply(
            &mut inventory,
            &mut session,
            layout,
            InventoryAction::QuickMove { slot: source },
        )?;
        assert_eq!(inventory, before);
    }
    Ok(())
}

#[test]
fn close_returns_cursor_and_every_input_exactly_to_ordinary_storage_and_retains_offhand()
-> TestResult {
    let (mut inventory, _, layout) = custody_fixture()?;
    for slot in 0..36 {
        set(&mut inventory, slot, 1, 8)?;
    }
    inventory
        .set_slot(0, None)
        .map_err(|error| format!("{error:?}"))?;
    set(&mut inventory, 1, 1, 5)?;
    for (slot, count) in [(36, 2), (37, 2), (38, 1), (39, 3)] {
        set(&mut inventory, slot, 1, count)?;
    }
    set(&mut inventory, 40, 2, 5)?;
    let mut session = InventorySession::with_cursor(Some(stack(1, 3)?));
    let total = totals(&inventory, &session);
    custody_apply(&mut inventory, &mut session, layout, InventoryAction::Close)?;
    assert!(inventory.slots()[..36].iter().all(|value| value.is_some_and(|stack| stack.item() == ItemId(1) && stack.count() == 8)));
    assert!(inventory.slots()[36..40].iter().all(Option::is_none));
    assert_eq!(inventory.slots()[40], Some(stack(2, 5)?));
    assert_eq!(session.cursor(), None);
    assert_eq!(totals(&inventory, &session), total);
    let before = inventory.clone();
    custody_apply(&mut inventory, &mut session, layout, InventoryAction::Close)?;
    assert_eq!(inventory, before);
    Ok(())
}

#[test]
fn auxiliary_origin_cursor_never_returns_to_an_input_or_offhand_on_close() -> TestResult {
    for source in 36..41 {
        let (mut inventory, mut session, layout) = custody_fixture()?;
        set(&mut inventory, source, 1, 3)?;
        let total = totals(&inventory, &session);
        custody_apply(
            &mut inventory,
            &mut session,
            layout,
            click(source, ClickButton::Right),
        )?;
        custody_apply(&mut inventory, &mut session, layout, InventoryAction::Close)?;
        assert_eq!(
            inventory.slots()[0],
            Some(stack(1, if source == 40 { 2 } else { 3 })?)
        );
        assert_eq!(
            inventory.slots()[source],
            if source == 40 {
                Some(stack(1, 1)?)
            } else {
                None
            }
        );
        assert_eq!(session.cursor(), None);
        assert_eq!(totals(&inventory, &session), total);
    }
    Ok(())
}

#[test]
fn close_overflow_and_preview_failure_retain_all_auxiliary_cursor_origin_and_revisions()
-> TestResult {
    let (mut inventory, mut session, layout) = custody_fixture()?;
    set(&mut inventory, 36, 1, 3)?;
    custody_apply(
        &mut inventory,
        &mut session,
        layout,
        click(36, ClickButton::Left),
    )?;
    for slot in 0..36 {
        set(&mut inventory, slot, 1, 8)?;
    }
    inventory
        .set_slot(0, None)
        .map_err(|error| format!("{error:?}"))?;
    set(&mut inventory, 1, 1, 6)?; // Only10 free places, cursor+inputs require11.
    for (slot, count) in [(36, 2), (37, 2), (38, 1), (39, 3)] {
        set(&mut inventory, slot, 1, count)?;
    }
    set(&mut inventory, 40, 2, 5)?;
    let before_inventory = inventory.clone();
    let before_session = session.clone();
    assert_eq!(
        session
            .prepare(&mut inventory, layout, 1, InventoryAction::Close, 41)
            .err(),
        Some(InventoryTransactionError::CraftingReturnCapacity)
    );
    assert_eq!(inventory, before_inventory);
    assert_eq!(session, before_session);
    inventory
        .set_slot(2, None)
        .map_err(|error| format!("{error:?}"))?;
    let before_inventory = inventory.clone();
    let total = totals(&inventory, &session);
    for _failure in ["encode", "output-admission"] {
        let prepared = session
            .prepare(&mut inventory, layout, 1, InventoryAction::Close, 41)
            .map_err(|error| format!("{error:?}"))?;
        assert_eq!(prepared.cursor(), None);
        assert!(
            prepared.inventory().slots()[36..40]
                .iter()
                .all(Option::is_none)
        );
        assert_eq!(prepared.inventory().slots()[40], Some(stack(2, 5)?));
        drop(prepared);
        assert_eq!(inventory, before_inventory);
        assert_eq!(session, before_session);
    }
    for (revision, budget, expected) in [
        (
            0,
            41,
            InventoryTransactionError::StaleRevision {
                expected: 0,
                actual: 1,
            },
        ),
        (1, 40, InventoryTransactionError::StagingLimit),
        (1, 257, InventoryTransactionError::StagingLimit),
    ] {
        assert_eq!(
            session
                .prepare(
                    &mut inventory,
                    layout,
                    revision,
                    InventoryAction::Close,
                    budget
                )
                .err(),
            Some(expected)
        );
        assert_eq!(inventory, before_inventory);
        assert_eq!(session, before_session);
    }
    custody_apply(&mut inventory, &mut session, layout, InventoryAction::Close)?;
    assert_eq!(totals(&inventory, &session), total);
    Ok(())
}

#[test]
fn finite_role_action_pairs_conserve_each_item_through_close() -> TestResult {
    let roles = [0, 9, 36, 37, 38, 39, 40];
    let mut actions = Vec::new();
    for slot in roles {
        actions.extend([
            click(slot, ClickButton::Left),
            click(slot, ClickButton::Right),
            InventoryAction::QuickMove { slot },
            InventoryAction::SwapOffhand { slot },
        ]);
    }
    actions.extend([
        InventoryAction::SwapHotbar {
            slot: 36,
            hotbar: 1,
        },
        distribution(&[36, 40], DistributionPolicy::EvenEach)?,
        InventoryAction::Close,
    ]);
    for other_item in [1, 2] {
        for first in &actions {
            for second in &actions {
                let (mut inventory, mut session, layout) = custody_fixture()?;
                set(&mut inventory, 0, 1, 3)?;
                set(&mut inventory, 9, other_item, 3)?;
                set(&mut inventory, 36, 1, 1)?;
                set(&mut inventory, 40, other_item, 1)?;
                let total = totals(&inventory, &session);
                for action in [*first, *second, InventoryAction::Close] {
                    let before_inventory = inventory.clone();
                    let before_session = session.clone();
                    let revision = session.revision();
                    match session.prepare(&mut inventory, layout, revision, action, 41) {
                        Ok(prepared) => {
                            prepared.commit();
                        }
                        Err(
                            InventoryTransactionError::EmptyCursor
                            | InventoryTransactionError::DistributionTargetCount
                            | InventoryTransactionError::IneligibleDistributionTarget,
                        ) => {
                            assert_eq!(inventory, before_inventory);
                            assert_eq!(session, before_session);
                        }
                        Err(error) => return Err(format!("{error:?}")),
                    }
                    assert_eq!(totals(&inventory, &session), total);
                }
                assert!(inventory.slots()[36..40].iter().all(Option::is_none));
                assert_eq!(session.cursor(), None);
            }
        }
    }
    Ok(())
}

#[test]
fn quick_move_merges_before_earlier_empty_slots_in_both_directions() -> TestResult {
    for (source, merge, empty) in [(3, 1, 0), (0, 3, 2)] {
        let (mut inventory, mut session, layout) = fixture(4, 8)?;
        set(&mut inventory, source, 1, 5)?;
        set(&mut inventory, merge, 1, 7)?;
        let total = totals(&inventory, &session);
        apply(
            &mut inventory,
            &mut session,
            layout,
            InventoryAction::QuickMove { slot: source },
        )?;
        assert_eq!(inventory.slots()[merge], Some(stack(1, 8)?));
        assert_eq!(inventory.slots()[empty], Some(stack(1, 4)?));
        assert_eq!(inventory.slots()[source], None);
        assert_eq!(session.cursor(), None);
        assert_eq!(session.revision(), 1);
        assert_eq!(totals(&inventory, &session), total);
    }
    Ok(())
}

#[test]
fn quick_move_partial_capacity_keeps_source_remainder_and_other_items() -> TestResult {
    let (mut inventory, mut session, layout) = fixture(4, 8)?;
    set(&mut inventory, 0, 2, 6)?;
    set(&mut inventory, 1, 1, 7)?;
    set(&mut inventory, 3, 1, 5)?;
    let total = totals(&inventory, &session);
    apply(
        &mut inventory,
        &mut session,
        layout,
        InventoryAction::QuickMove { slot: 3 },
    )?;
    assert_eq!(
        inventory.slots(),
        &[
            Some(stack(2, 6)?),
            Some(stack(1, 8)?),
            None,
            Some(stack(1, 4)?)
        ]
    );
    assert_eq!(totals(&inventory, &session), total);
    Ok(())
}

#[test]
fn quick_move_preserves_cursor_and_its_original_close_destination() -> TestResult {
    let (mut inventory, mut session, layout) = fixture(5, 8)?;
    set(&mut inventory, 3, 1, 5)?;
    set(&mut inventory, 4, 2, 3)?;
    let total = totals(&inventory, &session);
    apply(
        &mut inventory,
        &mut session,
        layout,
        click(4, ClickButton::Left),
    )?;
    apply(
        &mut inventory,
        &mut session,
        layout,
        InventoryAction::QuickMove { slot: 3 },
    )?;
    assert_eq!(inventory.slots()[0], Some(stack(1, 5)?));
    assert_eq!(session.cursor(), Some(stack(2, 3)?));
    apply(&mut inventory, &mut session, layout, InventoryAction::Close)?;
    assert_eq!(inventory.slots()[4], Some(stack(2, 3)?));
    assert_eq!(inventory.slots()[3], None);
    assert_eq!(totals(&inventory, &session), total);
    Ok(())
}

#[test]
fn quick_move_empty_full_and_absent_other_region_are_revisioned_noops() -> TestResult {
    for source_empty in [false, true] {
        let (mut inventory, _, layout) = fixture(4, 8)?;
        set(&mut inventory, 0, 1, 8)?;
        set(&mut inventory, 1, 2, 8)?;
        if !source_empty {
            set(&mut inventory, 3, 1, 5)?;
        }
        let mut session = InventorySession::with_cursor(Some(stack(2, 3)?));
        let before = inventory.clone();
        apply(
            &mut inventory,
            &mut session,
            layout,
            InventoryAction::QuickMove { slot: 3 },
        )?;
        assert_eq!(inventory, before);
        assert_eq!(session.cursor(), Some(stack(2, 3)?));
        assert_eq!(session.revision(), 1);
    }
    let (mut inventory, mut session, layout) = fixture(2, 8)?;
    set(&mut inventory, 0, 1, 5)?;
    let before = inventory.clone();
    apply(
        &mut inventory,
        &mut session,
        layout,
        InventoryAction::QuickMove { slot: 0 },
    )?;
    assert_eq!(inventory, before);
    assert_eq!(session.revision(), 1);
    Ok(())
}

#[test]
fn quick_move_nonzero_layout_bounds_exclude_reserved_source_and_destinations() -> TestResult {
    let mut inventory = Inventory::new(6, 6, 8).map_err(|error| format!("{error:?}"))?;
    let layout = InventoryLayout::new(6, 1..5, 2..4).map_err(|error| format!("{error:?}"))?;
    let mut session = InventorySession::new();
    set(&mut inventory, 0, 1, 7)?;
    set(&mut inventory, 1, 1, 5)?;
    set(&mut inventory, 5, 2, 8)?;
    let total = totals(&inventory, &session);
    apply(
        &mut inventory,
        &mut session,
        layout,
        InventoryAction::QuickMove { slot: 1 },
    )?;
    assert_eq!(inventory.slots()[2], Some(stack(1, 5)?));
    assert_eq!(inventory.slots()[3], None);
    apply(
        &mut inventory,
        &mut session,
        layout,
        InventoryAction::QuickMove { slot: 2 },
    )?;
    assert_eq!(inventory.slots()[1], Some(stack(1, 5)?));
    assert_eq!(inventory.slots()[0], Some(stack(1, 7)?));
    assert_eq!(inventory.slots()[5], Some(stack(2, 8)?));
    let before_inventory = inventory.clone();
    let before_session = session.clone();
    for slot in [0, 5, 6, 255, usize::MAX] {
        assert_eq!(
            session
                .prepare(
                    &mut inventory,
                    layout,
                    2,
                    InventoryAction::QuickMove { slot },
                    6
                )
                .err(),
            Some(InventoryTransactionError::UnsupportedSlot)
        );
        assert_eq!(inventory, before_inventory);
        assert_eq!(session, before_session);
    }
    assert_eq!(totals(&inventory, &session), total);
    Ok(())
}

#[test]
fn quick_move_preview_drop_budget_and_stale_replay_preserve_owners() -> TestResult {
    let (mut inventory, _, layout) = fixture(4, 8)?;
    set(&mut inventory, 1, 1, 7)?;
    set(&mut inventory, 3, 1, 5)?;
    let mut session = InventorySession::with_cursor(Some(stack(2, 3)?));
    let before_inventory = inventory.clone();
    let before_session = session.clone();
    let action = InventoryAction::QuickMove { slot: 3 };
    for _failure in ["encode", "output-admission"] {
        let prepared = session
            .prepare(&mut inventory, layout, 0, action, 4)
            .map_err(|error| format!("{error:?}"))?;
        assert_eq!(
            prepared.inventory().slots(),
            &[Some(stack(1, 4)?), Some(stack(1, 8)?), None, None]
        );
        assert_eq!(prepared.cursor(), Some(stack(2, 3)?));
        drop(prepared);
        assert_eq!(inventory, before_inventory);
        assert_eq!(session, before_session);
    }
    for budget in [3, 257] {
        assert_eq!(
            session
                .prepare(&mut inventory, layout, 0, action, budget)
                .err(),
            Some(InventoryTransactionError::StagingLimit)
        );
        assert_eq!(inventory, before_inventory);
        assert_eq!(session, before_session);
    }
    apply(&mut inventory, &mut session, layout, action)?;
    let before_inventory = inventory.clone();
    let before_session = session.clone();
    for revision in [0, 2, u64::MAX] {
        assert_eq!(
            session
                .prepare(&mut inventory, layout, revision, action, 4)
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
fn finite_quick_moves_conserve_each_item_with_mixed_destinations_and_cursor() -> TestResult {
    for source in [0, 3] {
        for source_item in [1, 2] {
            for count in [1, 5, 8] {
                for first in [None, Some(stack(1, 7)?), Some(stack(2, 8)?)] {
                    for second in [None, Some(stack(1, 8)?), Some(stack(2, 3)?)] {
                        for cursor in [None, Some(stack(2, 3)?)] {
                            let (mut inventory, _, layout) = fixture(4, 8)?;
                            let destinations = if source == 0 { [2, 3] } else { [0, 1] };
                            for (slot, value) in destinations.into_iter().zip([first, second]) {
                                inventory
                                    .set_slot(slot, value)
                                    .map_err(|error| format!("{error:?}"))?;
                            }
                            set(&mut inventory, source, source_item, count)?;
                            let mut session = InventorySession::with_cursor(cursor);
                            let total = totals(&inventory, &session);
                            apply(
                                &mut inventory,
                                &mut session,
                                layout,
                                InventoryAction::QuickMove { slot: source },
                            )?;
                            assert_eq!(totals(&inventory, &session), total);
                            assert_eq!(session.cursor(), cursor);
                            assert!(
                                inventory
                                    .slots()
                                    .iter()
                                    .flatten()
                                    .all(|value| (1..=8).contains(&value.count()))
                            );
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

#[test]
fn quick_move_uses_the_full_256_slot_bound_without_count_overflow() -> TestResult {
    let mut inventory = Inventory::new(256, 256, u32::MAX).map_err(|error| format!("{error:?}"))?;
    let layout =
        InventoryLayout::new(256, 0..256, 252..256).map_err(|error| format!("{error:?}"))?;
    set(&mut inventory, 0, 1, u32::MAX)?;
    set(&mut inventory, 253, 1, u32::MAX - 1)?;
    let mut session = InventorySession::with_cursor(Some(stack(2, 3)?));
    let total = totals(&inventory, &session);
    session
        .prepare(
            &mut inventory,
            layout,
            0,
            InventoryAction::QuickMove { slot: 0 },
            256,
        )
        .map_err(|error| format!("{error:?}"))?
        .commit();
    assert_eq!(inventory.slots()[0], None);
    assert_eq!(inventory.slots()[252], Some(stack(1, u32::MAX - 1)?));
    assert_eq!(inventory.slots()[253], Some(stack(1, u32::MAX)?));
    assert_eq!(inventory.slots()[254], None);
    assert_eq!(inventory.slots()[255], None);
    assert_eq!(session.cursor(), Some(stack(2, 3)?));
    assert_eq!(totals(&inventory, &session), total);
    Ok(())
}

#[test]
fn distribution_mask_is_unique_bounded_and_covers_all_four_words() -> TestResult {
    let mut targets = DistributionTargets::EMPTY;
    assert!(targets.is_empty());
    for slot in [0, 63, 64, 127, 128, 191, 192, 255] {
        assert_eq!(targets.insert(slot), Ok(true));
        assert_eq!(targets.insert(slot), Ok(false));
        assert!(targets.contains(slot));
    }
    assert_eq!(targets.len(), 8);
    let before = targets;
    for slot in [256, usize::MAX] {
        assert_eq!(
            targets.insert(slot),
            Err(InventoryTransactionError::UnsupportedSlot)
        );
        assert!(!targets.contains(slot));
        assert_eq!(targets, before);
    }
    assert_eq!(DistributionTargets::from_mask(targets.mask()), targets);
    let (mut inventory, _, layout) = fixture(256, 256)?;
    let mut session = InventorySession::with_cursor(Some(stack(1, 256)?));
    let total = totals(&inventory, &session);
    let action = InventoryAction::Distribute {
        targets: DistributionTargets::from_mask([u64::MAX; 4]),
        policy: DistributionPolicy::OneEach,
    };
    session
        .prepare(&mut inventory, layout, 0, action, 256)
        .map_err(|error| format!("{error:?}"))?
        .commit();
    let each = Some(stack(1, 1)?);
    assert!(inventory.slots().iter().all(|value| *value == each));
    assert_eq!(session.cursor(), None);
    assert_eq!(totals(&inventory, &session), total);
    Ok(())
}

#[test]
fn even_distribution_uses_initial_portions_and_keeps_clipped_remainder() -> TestResult {
    for (existing, expected, left) in [([0, 0, 0], [2, 2, 2], 2), ([0, 7, 3], [2, 8, 5], 3)] {
        let (mut inventory, _, layout) = fixture(4, 8)?;
        for (slot, count) in existing.into_iter().enumerate() {
            if count != 0 {
                set(&mut inventory, slot, 1, count)?;
            }
        }
        set(&mut inventory, 3, 2, 7)?;
        let mut session = InventorySession::with_cursor(Some(stack(1, 8)?));
        let total = totals(&inventory, &session);
        apply(
            &mut inventory,
            &mut session,
            layout,
            distribution(&[2, 0, 1], DistributionPolicy::EvenEach)?,
        )?;
        for (slot, count) in expected.into_iter().enumerate() {
            assert_eq!(inventory.slots()[slot], Some(stack(1, count)?));
        }
        assert_eq!(inventory.slots()[3], Some(stack(2, 7)?));
        assert_eq!(session.cursor(), Some(stack(1, left)?));
        assert_eq!(session.revision(), 1);
        assert_eq!(totals(&inventory, &session), total);
    }
    Ok(())
}

#[test]
fn one_each_and_exact_even_exhaustion_conserve_cursor_and_storage() -> TestResult {
    for (policy, carried, existing, expected, cursor) in [
        (DistributionPolicy::OneEach, 5, 7, [1, 8, 1], Some(2)),
        (DistributionPolicy::OneEach, 3, 0, [1, 1, 1], None),
        (DistributionPolicy::EvenEach, 6, 0, [2, 2, 2], None),
    ] {
        let (mut inventory, _, layout) = fixture(3, 8)?;
        if existing != 0 {
            set(&mut inventory, 1, 1, existing)?;
        }
        let mut session = InventorySession::with_cursor(Some(stack(1, carried)?));
        let total = totals(&inventory, &session);
        apply(
            &mut inventory,
            &mut session,
            layout,
            distribution(&[0, 1, 2], policy)?,
        )?;
        for (slot, count) in expected.into_iter().enumerate() {
            assert_eq!(inventory.slots()[slot], Some(stack(1, count)?));
        }
        assert_eq!(session.cursor().map(|value| value.count()), cursor);
        assert_eq!(totals(&inventory, &session), total);
    }
    Ok(())
}

#[test]
fn invalid_distribution_targets_and_counts_leave_both_owners_unchanged() -> TestResult {
    let mut inventory = Inventory::new(5, 5, 8).map_err(|error| format!("{error:?}"))?;
    let layout = InventoryLayout::new(5, 1..4, 1..2).map_err(|error| format!("{error:?}"))?;
    set(&mut inventory, 2, 2, 1)?;
    set(&mut inventory, 3, 1, 8)?;
    let mut session = InventorySession::with_cursor(Some(stack(1, 2)?));
    let before_inventory = inventory.clone();
    let before_session = session.clone();
    for policy in [DistributionPolicy::EvenEach, DistributionPolicy::OneEach] {
        for (slots, expected) in [
            (vec![], InventoryTransactionError::DistributionTargetCount),
            (
                vec![1, 2, 3],
                InventoryTransactionError::DistributionTargetCount,
            ),
            (vec![1, 0], InventoryTransactionError::UnsupportedSlot),
            (vec![1, 4], InventoryTransactionError::UnsupportedSlot),
            (vec![1, 5], InventoryTransactionError::UnsupportedSlot),
            (vec![1, 255], InventoryTransactionError::UnsupportedSlot),
            (
                vec![1, 2],
                InventoryTransactionError::IneligibleDistributionTarget,
            ),
            (
                vec![1, 3],
                InventoryTransactionError::IneligibleDistributionTarget,
            ),
        ] {
            assert_eq!(
                session
                    .prepare(&mut inventory, layout, 0, distribution(&slots, policy)?, 5)
                    .err(),
                Some(expected)
            );
            assert_eq!(inventory, before_inventory);
            assert_eq!(session, before_session);
        }
    }
    session = InventorySession::new();
    assert_eq!(
        session
            .prepare(
                &mut inventory,
                layout,
                0,
                distribution(&[1], DistributionPolicy::OneEach)?,
                5
            )
            .err(),
        Some(InventoryTransactionError::EmptyCursor)
    );
    assert_eq!(inventory, before_inventory);
    assert_eq!(session, InventorySession::new());
    Ok(())
}

#[test]
fn distribution_preview_drop_stale_replay_and_staging_limits_are_atomic() -> TestResult {
    let (mut inventory, _, layout) = fixture(3, 8)?;
    let mut session = InventorySession::with_cursor(Some(stack(1, 5)?));
    let action = distribution(&[0, 1], DistributionPolicy::EvenEach)?;
    let before_inventory = inventory.clone();
    let before_session = session.clone();
    for _failure in ["encode", "output-admission"] {
        let prepared = session
            .prepare(&mut inventory, layout, 0, action, 3)
            .map_err(|error| format!("{error:?}"))?;
        assert_eq!(
            prepared.inventory().slots(),
            &[Some(stack(1, 2)?), Some(stack(1, 2)?), None]
        );
        assert_eq!(prepared.cursor(), Some(stack(1, 1)?));
        assert_eq!(prepared.revision(), 1);
        drop(prepared);
        assert_eq!(inventory, before_inventory);
        assert_eq!(session, before_session);
    }
    for budget in [2, 257] {
        assert_eq!(
            session
                .prepare(&mut inventory, layout, 0, action, budget)
                .err(),
            Some(InventoryTransactionError::StagingLimit)
        );
        assert_eq!(inventory, before_inventory);
        assert_eq!(session, before_session);
    }
    for revision in [1, u64::MAX] {
        assert_eq!(
            session
                .prepare(&mut inventory, layout, revision, action, 3)
                .err(),
            Some(InventoryTransactionError::StaleRevision {
                expected: revision,
                actual: 0
            })
        );
        assert_eq!(inventory, before_inventory);
        assert_eq!(session, before_session);
    }
    apply(&mut inventory, &mut session, layout, action)?;
    let committed_inventory = inventory.clone();
    let committed_session = session.clone();
    assert_eq!(
        session.prepare(&mut inventory, layout, 0, action, 3).err(),
        Some(InventoryTransactionError::StaleRevision {
            expected: 0,
            actual: 1
        })
    );
    assert_eq!(inventory, committed_inventory);
    assert_eq!(session, committed_session);
    Ok(())
}

#[test]
fn distribution_remainder_keeps_pickup_origin_for_close() -> TestResult {
    let (mut inventory, mut session, layout) = fixture(4, 8)?;
    set(&mut inventory, 3, 1, 5)?;
    let total = totals(&inventory, &session);
    apply(
        &mut inventory,
        &mut session,
        layout,
        click(3, ClickButton::Left),
    )?;
    apply(
        &mut inventory,
        &mut session,
        layout,
        distribution(&[0, 1], DistributionPolicy::EvenEach)?,
    )?;
    assert_eq!(session.cursor(), Some(stack(1, 1)?));
    apply(&mut inventory, &mut session, layout, InventoryAction::Close)?;
    assert_eq!(
        inventory.slots(),
        &[
            Some(stack(1, 2)?),
            Some(stack(1, 2)?),
            None,
            Some(stack(1, 1)?)
        ]
    );
    assert_eq!(session.cursor(), None);
    assert_eq!(totals(&inventory, &session), total);
    Ok(())
}

#[test]
fn finite_distribution_capacities_and_masks_conserve_each_item() -> TestResult {
    for policy in [DistributionPolicy::EvenEach, DistributionPolicy::OneEach] {
        for carried in 1..=8 {
            for first in 0..=8 {
                for second in 0..=8 {
                    for mask in 1..8 {
                        let (mut inventory, _, layout) = fixture(4, 8)?;
                        if first != 0 {
                            set(&mut inventory, 0, 1, first)?;
                        }
                        if second != 0 {
                            set(&mut inventory, 1, 1, second)?;
                        }
                        set(&mut inventory, 3, 2, 7)?;
                        let mut session = InventorySession::with_cursor(Some(stack(1, carried)?));
                        let total = totals(&inventory, &session);
                        let before_inventory = inventory.clone();
                        let before_session = session.clone();
                        let action = InventoryAction::Distribute {
                            targets: DistributionTargets::from_mask([mask, 0, 0, 0]),
                            policy,
                        };
                        match session.prepare(&mut inventory, layout, 0, action, 4) {
                            Ok(prepared) => {
                                prepared.commit();
                            }
                            Err(
                                InventoryTransactionError::DistributionTargetCount
                                | InventoryTransactionError::IneligibleDistributionTarget,
                            ) => {
                                assert_eq!(inventory, before_inventory);
                                assert_eq!(session, before_session);
                            }
                            Err(error) => return Err(format!("{error:?}")),
                        }
                        assert_eq!(totals(&inventory, &session), total);
                        assert_eq!(inventory.slots()[3], Some(stack(2, 7)?));
                        assert!(
                            inventory
                                .slots()
                                .iter()
                                .flatten()
                                .all(|value| (1..=8).contains(&value.count()))
                        );
                    }
                }
            }
        }
    }
    Ok(())
}
