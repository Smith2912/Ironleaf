//! Original positive-removal custody fixtures, without a drop or network owner.
use ironleaf_sim::inventory::{
    ClickButton, Inventory, InventoryAction, InventoryExtraction, InventoryLayout,
    InventorySession, InventorySource, InventoryTransactionError, ItemId, Stack, ToolWear,
};
type TestResult = Result<(), String>;
fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn material(count: u32) -> Result<Stack, String> {
    Stack::new(ItemId(1), count).map_err(show)
}
fn extraction(source: InventorySource, expected_stack: Stack, count: u32) -> InventoryExtraction {
    InventoryExtraction {
        source,
        expected_stack,
        count,
    }
}
fn total(inventory: &Inventory, cursor: Option<Stack>) -> u64 {
    inventory
        .slots()
        .iter()
        .copied()
        .chain([cursor])
        .flatten()
        .map(|s| u64::from(s.count()))
        .sum()
}
fn click(inventory: &mut Inventory, session: &mut InventorySession, slot: usize) -> TestResult {
    let revision = session.revision();
    session
        .prepare(
            inventory,
            InventoryLayout::player_custody(),
            revision,
            InventoryAction::Click {
                slot,
                button: ClickButton::Left,
            },
            41,
        )
        .map_err(show)?
        .commit();
    Ok(())
}

#[test]
fn one_and_all_slot_or_cursor_removals_at_both_capacities_have_exact_reports() -> TestResult {
    for capacity in [8, 64] {
        for source in [InventorySource::Slot(9), InventorySource::Cursor] {
            for count in [1, capacity] {
                let mut inventory = Inventory::new(41, 41, capacity).map_err(show)?;
                inventory
                    .set_slot(9, Some(material(capacity)?))
                    .map_err(show)?;
                inventory
                    .set_slot(40, Some(Stack::new(ItemId(2), 2).map_err(show)?))
                    .map_err(show)?;
                let mut session = InventorySession::with_cursor(Some(material(capacity)?));
                let initial_inventory = inventory.clone();
                let initial_total = total(&inventory, session.cursor());
                let guard = session
                    .prepare_extraction(
                        &mut inventory,
                        InventoryLayout::player_custody(),
                        0,
                        extraction(source, material(capacity)?, count),
                        41,
                    )
                    .map_err(show)?;
                assert_eq!(guard.removed(), material(count)?);
                assert_eq!(guard.revision(), 1);
                assert_eq!(
                    total(guard.inventory(), guard.cursor()) + u64::from(count),
                    initial_total
                );
                let after = if count == capacity {
                    None
                } else {
                    Some(material(capacity - count)?)
                };
                match source {
                    InventorySource::Slot(_) => {
                        assert_eq!(guard.inventory().slots()[9], after);
                        assert_eq!(guard.cursor(), Some(material(capacity)?));
                    }
                    InventorySource::Cursor => {
                        assert_eq!(guard.inventory(), &initial_inventory);
                        assert_eq!(guard.cursor(), after);
                    }
                }
                assert_eq!(guard.inventory().slots()[40], initial_inventory.slots()[40]);
                let report = guard.commit();
                assert_eq!(report.removed, material(count)?);
                assert_eq!(report.transaction.revision, 1);
                assert_eq!(report.transaction.cursor, session.cursor());
                assert_eq!(
                    total(&inventory, session.cursor()) + u64::from(report.removed.count()),
                    initial_total
                );
            }
        }
    }
    Ok(())
}

#[test]
fn each_owned_slot_role_and_cursor_retain_complete_singular_tool_wear() -> TestResult {
    let tool = Stack::tool(ItemId(2), ToolWear::new(7, 10).map_err(show)?);
    for source in [
        InventorySource::Slot(0),
        InventorySource::Slot(9),
        InventorySource::Slot(36),
        InventorySource::Slot(40),
        InventorySource::Cursor,
    ] {
        let mut inventory = Inventory::new(41, 41, 64).map_err(show)?;
        inventory.set_slot(10, Some(material(64)?)).map_err(show)?;
        let mut session = InventorySession::new();
        match source {
            InventorySource::Slot(slot) => {
                inventory.set_slot(slot, Some(tool)).map_err(show)?;
            }
            InventorySource::Cursor => session = InventorySession::with_cursor(Some(tool)),
        }
        let guard = session
            .prepare_extraction(
                &mut inventory,
                InventoryLayout::player_custody(),
                0,
                extraction(source, tool, 1),
                41,
            )
            .map_err(show)?;
        assert_eq!(guard.removed(), tool);
        assert_eq!(guard.inventory().slots()[10], Some(material(64)?));
        assert!(guard.cursor().is_none());
        let report = guard.commit();
        assert_eq!(
            report.removed.wear(),
            Some(ToolWear::new(7, 10).map_err(show)?)
        );
        assert_eq!(report.removed.count(), 1);
        assert_eq!(
            total(&inventory, session.cursor()) + u64::from(report.removed.count()),
            65
        );
    }
    Ok(())
}

#[test]
fn partial_cursor_retains_origin_and_exhaustion_clears_it() -> TestResult {
    let layout = InventoryLayout::player_custody();
    let mut inventory = Inventory::new(41, 41, 8).map_err(show)?;
    inventory.set_slot(20, Some(material(7)?)).map_err(show)?;
    let mut session = InventorySession::new();
    click(&mut inventory, &mut session, 20)?;
    let removed = session
        .prepare_extraction(
            &mut inventory,
            layout,
            1,
            extraction(InventorySource::Cursor, material(7)?, 2),
            41,
        )
        .map_err(show)?
        .commit()
        .removed;
    assert_eq!(removed, material(2)?);
    session
        .prepare(&mut inventory, layout, 2, InventoryAction::Close, 41)
        .map_err(show)?
        .commit();
    assert_eq!(inventory.slots()[20], Some(material(5)?));
    assert_eq!(inventory.slots()[0], None); // Origin preference survived removal.
    click(&mut inventory, &mut session, 20)?;
    let revision = session.revision();
    session
        .prepare_extraction(
            &mut inventory,
            layout,
            revision,
            extraction(InventorySource::Cursor, material(5)?, 5),
            41,
        )
        .map_err(show)?
        .commit();
    assert_eq!(session, InventorySession::at_revision(revision + 1));
    Ok(())
}

#[test]
fn slot_extraction_preserves_live_cursor_origin_and_discard_retains_every_field() -> TestResult {
    let layout = InventoryLayout::player_custody();
    let mut inventory = Inventory::new(41, 41, 8).map_err(show)?;
    inventory.set_slot(20, Some(material(3)?)).map_err(show)?;
    inventory.set_slot(9, Some(material(7)?)).map_err(show)?;
    let mut session = InventorySession::new();
    click(&mut inventory, &mut session, 20)?;
    let before = (inventory.clone(), session.clone());
    for source in [InventorySource::Slot(9), InventorySource::Cursor] {
        let expected = if source == InventorySource::Cursor {
            material(3)?
        } else {
            material(7)?
        };
        let guard = session
            .prepare_extraction(
                &mut inventory,
                layout,
                1,
                extraction(source, expected, 1),
                41,
            )
            .map_err(show)?;
        assert_eq!(guard.removed(), material(1)?);
        drop(guard); // Simulated failed output/destination admission.
        assert_eq!((&inventory, &session), (&before.0, &before.1));
    }
    let mut expected_session = session.clone();
    expected_session.advance_revision(1).map_err(show)?;
    session
        .prepare_extraction(
            &mut inventory,
            layout,
            1,
            extraction(InventorySource::Slot(9), material(7)?, 1),
            41,
        )
        .map_err(show)?
        .commit();
    assert_eq!(session, expected_session); // Includes private origin equality.
    session
        .prepare(&mut inventory, layout, 2, InventoryAction::Close, 41)
        .map_err(show)?
        .commit();
    assert_eq!(inventory.slots()[20], Some(material(3)?));
    Ok(())
}

#[test]
fn invalid_counts_empty_sources_and_exact_identity_or_wear_mismatches_are_atomic() -> TestResult {
    let layout = InventoryLayout::player_custody();
    let tool = Stack::tool(ItemId(2), ToolWear::new(3, 10).map_err(show)?);
    let changed = Stack::tool(ItemId(2), ToolWear::new(4, 10).map_err(show)?);
    let mut inventory = Inventory::new(41, 41, 64).map_err(show)?;
    inventory.set_slot(9, Some(material(8)?)).map_err(show)?;
    inventory.set_slot(40, Some(tool)).map_err(show)?;
    let mut session = InventorySession::with_cursor(Some(material(2)?));
    let before = (inventory.clone(), session.clone());
    for (request, expected) in [
        (
            extraction(InventorySource::Slot(9), material(8)?, 0),
            InventoryTransactionError::InvalidExtractionCount {
                requested: 0,
                available: 8,
            },
        ),
        (
            extraction(InventorySource::Slot(9), material(8)?, 9),
            InventoryTransactionError::InvalidExtractionCount {
                requested: 9,
                available: 8,
            },
        ),
        (
            extraction(InventorySource::Cursor, material(2)?, 3),
            InventoryTransactionError::InvalidExtractionCount {
                requested: 3,
                available: 2,
            },
        ),
        (
            extraction(InventorySource::Slot(40), tool, 2),
            InventoryTransactionError::InvalidExtractionCount {
                requested: 2,
                available: 1,
            },
        ),
        (
            extraction(InventorySource::Slot(10), material(1)?, 1),
            InventoryTransactionError::EmptyExtractionSource,
        ),
        (
            extraction(InventorySource::Slot(9), material(7)?, 1),
            InventoryTransactionError::ExtractionStackChanged {
                expected: material(7)?,
                actual: Some(material(8)?),
            },
        ),
        (
            extraction(InventorySource::Slot(40), changed, 1),
            InventoryTransactionError::ExtractionStackChanged {
                expected: changed,
                actual: Some(tool),
            },
        ),
        (
            extraction(InventorySource::Cursor, tool, 1),
            InventoryTransactionError::ExtractionStackChanged {
                expected: tool,
                actual: Some(material(2)?),
            },
        ),
    ] {
        assert_eq!(
            session
                .prepare_extraction(&mut inventory, layout, 0, request, 41)
                .err(),
            Some(expected)
        );
        assert_eq!((&inventory, &session), (&before.0, &before.1));
    }
    let mut empty = InventorySession::new();
    assert_eq!(
        empty
            .prepare_extraction(
                &mut inventory,
                layout,
                0,
                extraction(InventorySource::Cursor, material(1)?, 1),
                41
            )
            .err(),
        Some(InventoryTransactionError::EmptyExtractionSource)
    );
    assert_eq!(empty, InventorySession::new());
    Ok(())
}

#[test]
fn bounded_shape_roles_revision_and_staging_guards_precede_publication() -> TestResult {
    let layout = InventoryLayout::new(6, 1..4, 1..2).map_err(show)?;
    let mut inventory = Inventory::new(6, 6, 8).map_err(show)?;
    inventory.set_slot(2, Some(material(8)?)).map_err(show)?;
    let mut session = InventorySession::new();
    let before = inventory.clone();
    let request = extraction(InventorySource::Slot(2), material(8)?, 1);
    for (revision, source, budget, expected) in [
        (
            1,
            InventorySource::Slot(2),
            6,
            InventoryTransactionError::StaleRevision {
                expected: 1,
                actual: 0,
            },
        ),
        (
            0,
            InventorySource::Slot(2),
            5,
            InventoryTransactionError::StagingLimit,
        ),
        (
            0,
            InventorySource::Slot(2),
            257,
            InventoryTransactionError::StagingLimit,
        ),
        (
            0,
            InventorySource::Slot(0),
            6,
            InventoryTransactionError::UnsupportedSlot,
        ),
        (
            0,
            InventorySource::Slot(6),
            6,
            InventoryTransactionError::UnsupportedSlot,
        ),
        (
            0,
            InventorySource::Slot(usize::MAX),
            6,
            InventoryTransactionError::UnsupportedSlot,
        ),
    ] {
        assert_eq!(
            session
                .prepare_extraction(
                    &mut inventory,
                    layout,
                    revision,
                    InventoryExtraction { source, ..request },
                    budget
                )
                .err(),
            Some(expected)
        );
        assert_eq!(inventory, before);
        assert_eq!(session, InventorySession::new());
    }
    assert_eq!(
        session
            .prepare_extraction(
                &mut inventory,
                InventoryLayout::player_storage(),
                0,
                request,
                36
            )
            .err(),
        Some(InventoryTransactionError::InventoryShape)
    );
    let mut exhausted = InventorySession::at_revision(u64::MAX);
    assert_eq!(
        exhausted
            .prepare_extraction(&mut inventory, layout, u64::MAX, request, 6)
            .err(),
        Some(InventoryTransactionError::RevisionOverflow)
    );
    assert_eq!(exhausted, InventorySession::at_revision(u64::MAX));
    session
        .prepare_extraction(&mut inventory, layout, 0, request, 6)
        .map_err(show)?
        .commit();
    let after = (inventory.clone(), session.clone());
    assert_eq!(
        session
            .prepare_extraction(&mut inventory, layout, 0, request, 6)
            .err(),
        Some(InventoryTransactionError::StaleRevision {
            expected: 0,
            actual: 1
        })
    );
    assert_eq!((&inventory, &session), (&after.0, &after.1));
    Ok(())
}
