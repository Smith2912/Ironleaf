//! Original custody fixtures; numeric wear bounds are test policy, not game facts.
use ironleaf_sim::inventory::{
    ClickButton, DistributionPolicy, DistributionTargets, Inventory, InventoryAction,
    InventoryError, InventoryLayout, InventorySession, InventoryTransactionError, ItemId, Stack,
    ToolWear,
};
use std::collections::BTreeMap;

type TestResult = Result<(), String>;
type Ledger = BTreeMap<(u32, Option<(u32, u32)>), u64>;

fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn tool(damage: u32) -> Result<Stack, String> {
    Ok(Stack::tool(
        ItemId(7),
        ToolWear::new(damage, 19).map_err(show)?,
    ))
}
fn inventory() -> Result<Inventory, String> {
    Inventory::new(41, 41, 8).map_err(show)
}
fn set(inventory: &mut Inventory, slot: usize, stack: Stack) -> TestResult {
    inventory.set_slot(slot, Some(stack)).map_err(show)?;
    Ok(())
}
fn apply(
    inventory: &mut Inventory,
    session: &mut InventorySession,
    action: InventoryAction,
) -> TestResult {
    session
        .prepare(
            inventory,
            InventoryLayout::player_custody(),
            session.revision(),
            action,
            41,
        )
        .map_err(show)?
        .commit();
    Ok(())
}
fn click(slot: usize, button: ClickButton) -> InventoryAction {
    InventoryAction::Click { slot, button }
}
fn ledger(inventory: &Inventory, session: &InventorySession) -> Ledger {
    let mut counts = Ledger::new();
    for stack in inventory
        .slots()
        .iter()
        .copied()
        .chain([session.cursor()])
        .flatten()
    {
        let wear = stack.wear().map(|wear| (wear.damage(), wear.maximum()));
        *counts.entry((stack.item().0, wear)).or_default() += u64::from(stack.count());
        assert!(stack.wear().is_none() || stack.count() == 1);
    }
    counts
}

#[test]
fn bounded_wear_and_count_constructors_preserve_plain_stack_behavior() -> TestResult {
    for (damage, maximum) in [(0, 0), (3, 3), (4, 3), (u32::MAX, u32::MAX)] {
        assert_eq!(
            ToolWear::new(damage, maximum),
            Err(InventoryError::InvalidToolWear)
        );
    }
    let boundary = ToolWear::new(u32::MAX - 1, u32::MAX).map_err(show)?;
    assert_eq!(boundary.damage(), u32::MAX - 1);
    assert_eq!(boundary.maximum(), u32::MAX);
    let value = tool(3)?;
    assert_eq!(value.count(), 1);
    assert_eq!(value.wear(), Some(ToolWear::new(3, 19).map_err(show)?));
    assert_eq!(value.with_count(0), Err(InventoryError::ZeroCount));
    assert_eq!(value.with_count(2), Err(InventoryError::ToolCountCapacity));
    assert_eq!(value.with_count(1), Ok(value));
    assert_eq!(value.effective_max_count(8), 1);
    let plain = Stack::new(ItemId(7), 5).map_err(show)?;
    assert_eq!(plain.wear(), None);
    assert_eq!(plain.with_count(0), Err(InventoryError::ZeroCount));
    assert_eq!(plain.with_count(8).map_err(show)?.count(), 8);
    assert_eq!(plain.effective_max_count(8), 8);
    assert!(!plain.same_item(value));
    assert!(!value.same_item(tool(4)?));
    assert!(!value.same_item(Stack::tool(ItemId(7), ToolWear::new(3, 20).map_err(show)?)));
    assert!(value.same_item(value));
    Ok(())
}

#[test]
fn direct_transfer_refuses_different_wear_and_equal_tool_stacking_atomically() -> TestResult {
    let mut inventory = inventory()?;
    let a = tool(3)?;
    let b = tool(4)?;
    set(&mut inventory, 0, a)?;
    set(&mut inventory, 1, b)?;
    let original = inventory.clone();
    assert_eq!(
        inventory.transfer(0, 1, 1),
        Err(InventoryError::ItemMismatch)
    );
    assert_eq!(inventory, original);
    set(&mut inventory, 1, a)?;
    let equal = inventory.clone();
    assert_eq!(
        inventory.transfer(0, 1, 1),
        Err(InventoryError::ToolCountCapacity)
    );
    assert_eq!(inventory, equal);
    let event = inventory.transfer(0, 2, 1).map_err(show)?;
    assert_eq!(event.source_after, None);
    assert_eq!(event.destination_after, a);
    assert_eq!(inventory.slots()[0], None);
    assert_eq!(inventory.slots()[2], Some(a));
    Ok(())
}

#[test]
fn clicks_hotbar_offhand_crafting_and_quick_move_preserve_every_wear_variant() -> TestResult {
    let mut inventory = inventory()?;
    let mut session = InventorySession::new();
    let a = tool(2)?;
    let b = tool(7)?;
    let c = tool(11)?;
    set(&mut inventory, 0, a)?;
    set(&mut inventory, 9, b)?;
    set(&mut inventory, 40, c)?;
    set(&mut inventory, 36, Stack::new(ItemId(1), 4).map_err(show)?)?;
    let before = ledger(&inventory, &session);
    apply(&mut inventory, &mut session, click(0, ClickButton::Right))?;
    assert_eq!(session.cursor(), Some(a)); // Splitting a tool takes its one item.
    apply(&mut inventory, &mut session, click(9, ClickButton::Left))?;
    assert_eq!(inventory.slots()[9], Some(a));
    assert_eq!(session.cursor(), Some(b)); // Different wear swaps, never merges.
    apply(
        &mut inventory,
        &mut session,
        InventoryAction::SwapHotbar {
            slot: 40,
            hotbar: 0,
        },
    )?;
    assert_eq!(inventory.slots()[0], Some(c));
    assert_eq!(session.cursor(), Some(b));
    apply(
        &mut inventory,
        &mut session,
        InventoryAction::SwapOffhand { slot: 9 },
    )?;
    assert_eq!(inventory.slots()[40], Some(a));
    apply(&mut inventory, &mut session, click(37, ClickButton::Right))?;
    assert_eq!(inventory.slots()[37], Some(b));
    assert_eq!(session.cursor(), None);
    apply(
        &mut inventory,
        &mut session,
        InventoryAction::QuickMove { slot: 37 },
    )?;
    assert_eq!(inventory.slots()[37], None);
    assert_eq!(inventory.slots()[9], Some(b));
    apply(&mut inventory, &mut session, InventoryAction::Close)?;
    assert_eq!(inventory.slots()[36], None);
    assert_eq!(inventory.slots()[40], Some(a));
    assert_eq!(ledger(&inventory, &session), before);
    Ok(())
}

#[test]
fn equal_tools_never_merge_in_click_quick_move_or_distribution() -> TestResult {
    let value = tool(5)?;
    let mut inventory = inventory()?;
    let mut session = InventorySession::with_cursor(Some(value));
    set(&mut inventory, 9, value)?;
    let before = ledger(&inventory, &session);
    apply(&mut inventory, &mut session, click(9, ClickButton::Left))?;
    assert_eq!(session.cursor(), Some(value));
    assert_eq!(inventory.slots()[9], Some(value));
    set(&mut inventory, 0, value)?;
    apply(
        &mut inventory,
        &mut session,
        InventoryAction::QuickMove { slot: 0 },
    )?;
    assert_eq!(inventory.slots()[9], Some(value));
    assert_eq!(inventory.slots()[10], Some(value));
    assert_eq!(inventory.slots()[0], None);
    let mut targets = DistributionTargets::EMPTY;
    targets.insert(9).map_err(show)?;
    let old_inventory = inventory.clone();
    let old_session = session.clone();
    assert_eq!(
        session
            .prepare(
                &mut inventory,
                InventoryLayout::player_custody(),
                old_session.revision(),
                InventoryAction::Distribute {
                    targets,
                    policy: DistributionPolicy::OneEach
                },
                41
            )
            .err(),
        Some(InventoryTransactionError::IneligibleDistributionTarget)
    );
    assert_eq!(inventory, old_inventory);
    assert_eq!(session, old_session);
    assert_eq!(
        ledger(&inventory, &session).values().sum::<u64>(),
        before.values().sum::<u64>() + 1
    );
    Ok(())
}

#[test]
fn one_target_drag_and_auxiliary_cursor_close_preserve_tool_metadata() -> TestResult {
    for policy in [DistributionPolicy::EvenEach, DistributionPolicy::OneEach] {
        let mut inventory = inventory()?;
        let value = tool(6)?;
        let mut session = InventorySession::with_cursor(Some(value));
        let mut targets = DistributionTargets::EMPTY;
        targets.insert(36).map_err(show)?;
        apply(
            &mut inventory,
            &mut session,
            InventoryAction::Distribute { targets, policy },
        )?;
        assert_eq!(inventory.slots()[36], Some(value));
        assert_eq!(session.cursor(), None);
        apply(&mut inventory, &mut session, click(36, ClickButton::Left))?;
        apply(&mut inventory, &mut session, InventoryAction::Close)?;
        assert_eq!(inventory.slots()[0], Some(value));
        assert_eq!(inventory.slots()[36], None);
        assert_eq!(session.cursor(), None);
    }
    let mut inventory = inventory()?;
    let mut session = InventorySession::with_cursor(Some(tool(6)?));
    let before = session.clone();
    let mut targets = DistributionTargets::EMPTY;
    targets.insert(9).map_err(show)?;
    targets.insert(10).map_err(show)?;
    assert_eq!(
        session
            .prepare(
                &mut inventory,
                InventoryLayout::player_custody(),
                0,
                InventoryAction::Distribute {
                    targets,
                    policy: DistributionPolicy::EvenEach
                },
                41
            )
            .err(),
        Some(InventoryTransactionError::DistributionTargetCount)
    );
    assert_eq!(session, before);
    assert!(inventory.slots().iter().all(Option::is_none));
    Ok(())
}

#[test]
fn full_mixed_storage_close_rolls_back_cursor_inputs_offhand_and_revision() -> TestResult {
    let mut inventory = inventory()?;
    let block = Stack::new(ItemId(1), 8).map_err(show)?;
    for slot in 0..36 {
        set(&mut inventory, slot, block)?;
    }
    set(&mut inventory, 36, tool(3)?)?;
    set(&mut inventory, 40, tool(4)?)?;
    let mut session = InventorySession::with_cursor(Some(tool(5)?));
    let before_inventory = inventory.clone();
    let before_session = session.clone();
    assert_eq!(
        session
            .prepare(
                &mut inventory,
                InventoryLayout::player_custody(),
                0,
                InventoryAction::Close,
                41
            )
            .err(),
        Some(InventoryTransactionError::CursorReturnCapacity)
    );
    assert_eq!(inventory, before_inventory);
    assert_eq!(session, before_session);

    inventory.set_slot(0, None).map_err(show)?;
    let before_inventory = inventory.clone();
    let before_ledger = ledger(&inventory, &session);
    assert_eq!(
        session
            .prepare(
                &mut inventory,
                InventoryLayout::player_custody(),
                0,
                InventoryAction::Close,
                41
            )
            .err(),
        Some(InventoryTransactionError::CraftingReturnCapacity)
    );
    assert_eq!(inventory, before_inventory); // Cursor had fit in the private candidate.
    assert_eq!(session, before_session);
    inventory.set_slot(1, None).map_err(show)?;
    let removed = u64::from(block.count());
    apply(&mut inventory, &mut session, InventoryAction::Close)?;
    assert_eq!(inventory.slots()[0], Some(tool(5)?));
    assert_eq!(inventory.slots()[1], Some(tool(3)?));
    assert_eq!(inventory.slots()[36], None);
    assert_eq!(inventory.slots()[40], Some(tool(4)?));
    assert_eq!(session.cursor(), None);
    let after = ledger(&inventory, &session);
    for (key, count) in before_ledger {
        assert_eq!(after[&key], count - if key.0 == 1 { removed } else { 0 });
    }
    Ok(())
}

#[test]
fn discarded_preview_stale_revision_and_staging_failure_retain_complete_tool_custody() -> TestResult
{
    let mut inventory = inventory()?;
    set(&mut inventory, 36, tool(8)?)?;
    let mut session = InventorySession::new();
    let original_inventory = inventory.clone();
    let original_session = session.clone();
    let prepared = session
        .prepare(
            &mut inventory,
            InventoryLayout::player_custody(),
            0,
            click(36, ClickButton::Left),
            41,
        )
        .map_err(show)?;
    assert_eq!(prepared.cursor(), Some(tool(8)?));
    assert_eq!(prepared.inventory().slots()[36], None);
    drop(prepared); // Output admission failed.
    assert_eq!(inventory, original_inventory);
    assert_eq!(session, original_session);
    assert_eq!(
        session
            .prepare(
                &mut inventory,
                InventoryLayout::player_custody(),
                1,
                click(36, ClickButton::Left),
                41
            )
            .err(),
        Some(InventoryTransactionError::StaleRevision {
            expected: 1,
            actual: 0
        })
    );
    assert_eq!(
        session
            .prepare(
                &mut inventory,
                InventoryLayout::player_custody(),
                0,
                click(36, ClickButton::Left),
                40
            )
            .err(),
        Some(InventoryTransactionError::StagingLimit)
    );
    assert_eq!(inventory, original_inventory);
    assert_eq!(session, original_session);
    let mut exhausted = InventorySession::at_revision(u64::MAX);
    assert_eq!(
        exhausted
            .prepare(
                &mut inventory,
                InventoryLayout::player_custody(),
                u64::MAX,
                click(36, ClickButton::Left),
                41
            )
            .err(),
        Some(InventoryTransactionError::RevisionOverflow)
    );
    assert_eq!(exhausted.revision(), u64::MAX);
    assert_eq!(inventory, original_inventory);
    Ok(())
}
