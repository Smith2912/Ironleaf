//! Exact actor/cursor extraction custody without destination or wire authority.
use super::*;
use ironleaf_sim::inventory::{InventoryExtraction, InventorySource};
fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn fixture(capacity: u32) -> Result<(Actors, ActorHandle, InventorySession, Stack), String> {
    let mut actors = Actors::new(ActorLimits {
        maximum_actors: 1,
        maximum_inventory_slots: 41,
        maximum_stack_count: capacity,
    })
    .map_err(show)?;
    let stack = Stack::new(ItemId(23), capacity).map_err(show)?;
    let mut inventory = Inventory::new(41, 41, capacity).map_err(show)?;
    inventory.set_slot(9, Some(stack)).map_err(show)?;
    let handle = actors
        .admit(ActorState {
            position: BlockPos { x: 8, y: 1, z: 8 },
            inventory,
        })
        .map_err(|e| show(e.error))?;
    actors.dirty = false;
    actors.persisted_generation = Some(3);
    Ok((
        actors,
        handle,
        InventorySession::with_cursor(Some(stack)),
        stack,
    ))
}
#[derive(Debug, PartialEq, Eq)]
struct State {
    inventory: Inventory,
    revision: u64,
    change: u64,
    dirty: bool,
    persisted: Option<u64>,
    session: InventorySession,
}
fn state(
    actors: &Actors,
    handle: ActorHandle,
    session: &InventorySession,
) -> Result<State, String> {
    let actor = actors.view(handle).map_err(show)?;
    Ok(State {
        inventory: actor.inventory.clone(),
        revision: actor.revision,
        change: actors.change_revision,
        dirty: actors.dirty,
        persisted: actors.persisted_generation,
        session: session.clone(),
    })
}
fn request(source: InventorySource, expected_stack: Stack, count: u32) -> InventoryExtraction {
    InventoryExtraction {
        source,
        expected_stack,
        count,
    }
}

#[test]
fn slot_and_cursor_extraction_commit_exact_reports_and_actor_checkpoint_metadata()
-> Result<(), String> {
    for capacity in [8, 64] {
        for source in [InventorySource::Slot(9), InventorySource::Cursor] {
            for count in [1, capacity] {
                let (mut actors, handle, mut session, stack) = fixture(capacity)?;
                let before = state(&actors, handle, &session)?;
                let guard = actors
                    .prepare_extraction(
                        handle,
                        0,
                        &mut session,
                        request(source, stack, count),
                        InventoryLayout::player_custody(),
                        0,
                        41,
                    )
                    .map_err(show)?;
                assert_eq!(guard.removed(), stack.with_count(count).map_err(show)?);
                assert_eq!(guard.actor_revision(), 1);
                assert_eq!(guard.menu_revision(), 1);
                let remainder = if count == capacity {
                    None
                } else {
                    Some(stack.with_count(capacity - count).map_err(show)?)
                };
                assert_eq!(
                    guard.cursor(),
                    if source == InventorySource::Cursor {
                        remainder
                    } else {
                        Some(stack)
                    }
                );
                assert_eq!(
                    guard.inventory().slots()[9],
                    if source == InventorySource::Slot(9) {
                        remainder
                    } else {
                        Some(stack)
                    }
                );
                let report = guard.commit();
                assert_eq!(report.inventory.handle, handle);
                assert_eq!(report.inventory.revision, 1);
                assert_eq!(report.inventory.change_revision, before.change + 1);
                assert_eq!(report.inventory.menu_revision, 1);
                assert_eq!(report.inventory.cursor, session.cursor());
                assert_eq!(report.removed, stack.with_count(count).map_err(show)?);
                assert!(actors.dirty);
                assert_eq!(actors.persisted_generation, Some(3));
                assert_eq!(actors.view(handle).map_err(show)?.revision, 1);
            }
        }
    }
    Ok(())
}

#[test]
fn discarded_extraction_preserves_dirty_persisted_actor_and_cursor_state() -> Result<(), String> {
    for source in [InventorySource::Slot(9), InventorySource::Cursor] {
        let (mut actors, handle, mut session, stack) = fixture(64)?;
        let before = state(&actors, handle, &session)?;
        let guard = actors
            .prepare_extraction(
                handle,
                0,
                &mut session,
                request(source, stack, 1),
                InventoryLayout::player_custody(),
                0,
                41,
            )
            .map_err(show)?;
        assert_eq!(guard.removed().count(), 1);
        drop(guard);
        assert_eq!(state(&actors, handle, &session)?, before);
    }
    Ok(())
}

#[test]
fn actor_menu_change_overflow_stale_identity_and_failed_candidate_publish_nothing()
-> Result<(), String> {
    for failure in 0..8 {
        let (mut actors, handle, mut session, stack) = fixture(8)?;
        let mut expected_actor = 0;
        let mut expected_menu = 0;
        let mut budget = 41;
        let mut expected_stack = stack;
        let error = match failure {
            0 => {
                expected_actor = 1;
                ActorInventoryError::Actor(ActorError::RevisionMismatch {
                    expected: 1,
                    actual: 0,
                })
            }
            1 => {
                expected_menu = 1;
                ActorInventoryError::Transaction(InventoryTransactionError::StaleRevision {
                    expected: 1,
                    actual: 0,
                })
            }
            2 => {
                actors.slots[handle.slot]
                    .actor
                    .as_mut()
                    .ok_or("actor")?
                    .revision = u64::MAX;
                expected_actor = u64::MAX;
                ActorInventoryError::Actor(ActorError::RevisionOverflow)
            }
            3 => {
                actors.change_revision = u64::MAX;
                ActorInventoryError::Actor(ActorError::ChangeRevisionOverflow)
            }
            4 => {
                session = InventorySession::at_revision(u64::MAX);
                expected_menu = u64::MAX;
                ActorInventoryError::Transaction(InventoryTransactionError::RevisionOverflow)
            }
            5 => {
                budget = 40;
                ActorInventoryError::Transaction(InventoryTransactionError::StagingLimit)
            }
            6 => {
                expected_stack = stack.with_count(7).map_err(show)?;
                ActorInventoryError::Transaction(
                    InventoryTransactionError::ExtractionStackChanged {
                        expected: expected_stack,
                        actual: Some(stack),
                    },
                )
            }
            _ => ActorInventoryError::Transaction(
                InventoryTransactionError::InvalidExtractionCount {
                    requested: 0,
                    available: 8,
                },
            ),
        };
        let before = state(&actors, handle, &session)?;
        let count = if failure == 7 { 0 } else { 1 };
        assert_eq!(
            actors
                .prepare_extraction(
                    handle,
                    expected_actor,
                    &mut session,
                    request(InventorySource::Slot(9), expected_stack, count),
                    InventoryLayout::player_custody(),
                    expected_menu,
                    budget
                )
                .err(),
            Some(error)
        );
        assert_eq!(state(&actors, handle, &session)?, before);
    }
    let (mut actors, handle, mut session, stack) = fixture(8)?;
    let (other, foreign, _, _) = fixture(8)?;
    let before = state(&actors, handle, &session)?;
    assert_eq!(
        actors
            .prepare_extraction(
                foreign,
                0,
                &mut session,
                request(InventorySource::Cursor, stack, 1),
                InventoryLayout::player_custody(),
                0,
                41
            )
            .err(),
        Some(ActorInventoryError::Actor(ActorError::InvalidHandle))
    );
    assert_eq!(state(&actors, handle, &session)?, before);
    assert_eq!(other.view(foreign).map_err(show)?.revision, 0);
    Ok(())
}

#[test]
fn worn_cursor_extraction_advances_actor_revision_without_touching_unrelated_slots()
-> Result<(), String> {
    let (mut actors, handle, _, _) = fixture(64)?;
    let tool = Stack::tool(ItemId(24), ToolWear::new(9, 10).map_err(show)?);
    let mut session = InventorySession::with_cursor(Some(tool));
    let original = actors.view(handle).map_err(show)?.inventory.clone();
    let report = actors
        .prepare_extraction(
            handle,
            0,
            &mut session,
            request(InventorySource::Cursor, tool, 1),
            InventoryLayout::player_custody(),
            0,
            41,
        )
        .map_err(show)?
        .commit();
    assert_eq!(report.removed, tool);
    assert_eq!(report.inventory.revision, 1);
    assert_eq!(report.inventory.menu_revision, 1);
    assert_eq!(session.cursor(), None);
    assert_eq!(actors.view(handle).map_err(show)?.inventory, &original);
    let after = state(&actors, handle, &session)?;
    assert_eq!(
        actors
            .prepare_extraction(
                handle,
                0,
                &mut session,
                request(InventorySource::Cursor, tool, 1),
                InventoryLayout::player_custody(),
                1,
                41
            )
            .err(),
        Some(ActorInventoryError::Actor(ActorError::RevisionMismatch {
            expected: 0,
            actual: 1
        }))
    );
    assert_eq!(state(&actors, handle, &session)?, after);
    Ok(())
}
