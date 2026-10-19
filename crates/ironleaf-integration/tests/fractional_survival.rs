//! Original opaque fixtures; no Java packet or authenticated-host evidence.
use ironleaf_integration::{
    action_sequence::{ActionDecision, ActionSequence, SequenceError},
    actors::ActorState,
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::{FractionalError, FractionalFailure, FractionalSurvival},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::inventory::{Inventory, ItemId, Stack};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};
fn fixture() -> Result<FractionalSurvival, Box<dyn std::error::Error>> {
    // Fictional states/items, one-cell ground slab with bounded sparse entries.
    let mut entries = Vec::new();
    for x in 0..16 {
        for z in 0..16 {
            entries.push((LocalBlockPos { x, y: 0, z }, BlockState(9)));
        }
    }
    entries.sort_by_key(|e| (e.0.x, e.0.y, e.0.z));
    let editor = ChunkEditor::new(
        ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: BlockState(2),
            entries,
        },
        264,
    )
    .map_err(|e| format!("editor {e:?}"))?;
    let mut inventory = Inventory::new(1, 1, 8).map_err(|e| format!("inventory {e:?}"))?;
    inventory
        .set_slot(
            0,
            Some(Stack::new(ItemId(23), 8).map_err(|e| format!("stack {e:?}"))?),
        )
        .map_err(|e| format!("slot {e:?}"))?;
    FractionalSurvival::new(
        editor,
        ActorState {
            position: BlockPos { x: 8, y: 1, z: 8 },
            inventory,
        },
        FlatContext {
            dimension_id: 0,
            biome_id: 0,
            minimum_y: 0,
            maximum_y: 8,
        },
        BlockState(9),
        ItemId(23),
    )
    .map_err(|e| format!("owner {e:?}").into())
}
fn revision(owner: &FractionalSurvival) -> Result<u64, Box<dyn std::error::Error>> {
    Ok(owner.actor().map_err(|e| format!("view {e:?}"))?.revision)
}
fn action_error(e: FractionalFailure) -> Box<dyn std::error::Error> {
    format!("action {:?}", e.error).into()
}
#[test]
fn break_survives_same_cell_updates_and_still_applies_with_current_reach()
-> Result<(), Box<dyn std::error::Error>> {
    let mut owner = fixture()?;
    let mut sequence = ActionSequence::new();
    let target = BlockPos { x: 7, y: 0, z: 8 };
    sequence
        .stage_action(0, 0, target, 0, 0)
        .map_err(|e| format!("sequence {e:?}"))?
        .commit();
    for position in [[8.0, 1.0, 8.0], [8.75, 1.0, 8.25], [8.5, 1.0, 8.5]] {
        let report = owner.move_to(0, position).map_err(action_error)?;
        assert_eq!(report.actor_revision, 0);
        assert_eq!(owner.position(), position);
        assert_eq!(revision(&owner)?, 0);
    }
    let stop = sequence
        .stage_action(1, 3, target, revision(&owner)?, owner.editor().revision())
        .map_err(|e| format!("sequence {e:?}"))?;
    assert!(matches!(stop.decision(), ActionDecision::Break(_)));
    owner
        .break_block(0, 0, target, BlockState(9))
        .map_err(action_error)?;
    stop.commit();
    assert_eq!(sequence.attempt(), None);
    assert_eq!(sequence.take_tick_ack(), Some(1));
    assert_eq!(owner.accepted_actions(), 4);
    assert_eq!(
        owner
            .editor()
            .block(target)
            .map_err(|e| format!("block {e:?}"))?,
        BlockState(2)
    );
    Ok(())
}

#[test]
fn same_cell_motion_cannot_grant_out_of_reach_break_or_stale_actor_access()
-> Result<(), Box<dyn std::error::Error>> {
    let mut owner = fixture()?;
    let mut sequence = ActionSequence::new();
    let target = BlockPos { x: 5, y: 0, z: 8 };
    sequence
        .stage_action(0, 0, target, 0, 0)
        .map_err(|e| format!("sequence {e:?}"))?
        .commit();
    owner.move_to(0, [8.25, 1.0, 8.0]).map_err(action_error)?;
    let stop = sequence
        .stage_action(1, 3, target, 0, 0)
        .map_err(|e| format!("sequence {e:?}"))?;
    assert!(matches!(stop.decision(), ActionDecision::Break(_)));
    assert!(matches!(
        owner.break_block(0, 0, target, BlockState(9)),
        Err(FractionalFailure {
            error: FractionalError::Reach,
            ..
        })
    ));
    stop.commit();
    assert_eq!(owner.editor().revision(), 0);
    assert_eq!(owner.accepted_actions(), 1);
    owner
        .place(0, 0, BlockPos { x: 9, y: 1, z: 8 }, BlockState(2))
        .map_err(action_error)?;
    assert_eq!(revision(&owner)?, 1);
    assert!(matches!(
        owner.move_to(0, owner.position()),
        Err(FractionalFailure {
            error: FractionalError::Actor(_),
            ..
        })
    ));
    assert_eq!(owner.accepted_actions(), 2);
    Ok(())
}

#[test]
fn cell_crossings_and_world_changes_still_invalidate_captured_break_custody()
-> Result<(), Box<dyn std::error::Error>> {
    let target = BlockPos { x: 7, y: 0, z: 8 };
    for change_world in [false, true] {
        let mut owner = fixture()?;
        let mut sequence = ActionSequence::new();
        sequence
            .stage_action(0, 0, target, 0, 0)
            .map_err(|e| format!("sequence {e:?}"))?
            .commit();
        if change_world {
            owner
                .break_block(0, 0, BlockPos { x: 9, y: 0, z: 8 }, BlockState(9))
                .map_err(action_error)?;
            assert_eq!(revision(&owner)?, 0);
            assert_eq!(owner.editor().revision(), 1);
        } else {
            owner.move_to(0, [9.0, 1.0, 8.0]).map_err(action_error)?;
            assert_eq!(revision(&owner)?, 1);
            assert_eq!(owner.editor().revision(), 0);
        }
        let before = (
            sequence.attempt(),
            sequence.pending_ack(),
            sequence.last_sequence(),
        );
        assert_eq!(
            sequence
                .stage_action(1, 3, target, revision(&owner)?, owner.editor().revision())
                .err(),
            Some(SequenceError::RevisionMismatch)
        );
        assert_eq!(
            (
                sequence.attempt(),
                sequence.pending_ack(),
                sequence.last_sequence()
            ),
            before
        );
    }
    Ok(())
}
#[test]
fn same_cell_fractions_retain_revision_and_boundaries_correct_without_mutation()
-> Result<(), Box<dyn std::error::Error>> {
    let mut owner = fixture()?;
    owner.move_to(0, [8.75, 1.0, 8.25]).map_err(action_error)?;
    assert_eq!(revision(&owner)?, 0);
    assert_eq!(
        owner.actor().map_err(|e| format!("view {e:?}"))?.position,
        BlockPos { x: 8, y: 1, z: 8 }
    );
    for target in [
        [f64::NAN, 1.0, 8.0],
        [8.0, 2.0, 8.0],
        [10.0, 1.0, 8.0],
        [-0.1, 1.0, 8.0],
    ] {
        let refusal = owner
            .move_to(0, target)
            .err()
            .ok_or("missing original refusal")?;
        assert_eq!(refusal.correction, [8.75, 1.0, 8.25]);
        assert_eq!(owner.position(), refusal.correction);
        assert_eq!(revision(&owner)?, 0);
    }
    Ok(())
}
#[test]
fn placement_debits_and_break_has_no_drops_with_stale_custody()
-> Result<(), Box<dyn std::error::Error>> {
    let mut owner = fixture()?;
    let p = BlockPos { x: 9, y: 1, z: 8 };
    let placed = owner.place(0, 0, p, BlockState(2)).map_err(action_error)?;
    assert_eq!(placed.remaining_items, 7);
    assert_eq!(placed.actor_revision, 1);
    assert_eq!(owner.editor().revision(), 1);
    assert!(matches!(
        owner.place(0, 1, BlockPos { x: 10, ..p }, BlockState(2)),
        Err(FractionalFailure {
            error: FractionalError::Actor(_),
            ..
        })
    ));
    let broken = owner
        .break_block(1, 1, p, BlockState(9))
        .map_err(action_error)?;
    assert_eq!(broken.remaining_items, 7);
    assert_eq!(broken.actor_revision, 1);
    assert_eq!(owner.editor().revision(), 2);
    assert_eq!(
        owner
            .editor()
            .block(p)
            .map_err(|e| format!("block {e:?}"))?,
        BlockState(2)
    );
    Ok(())
}
#[test]
fn swept_corner_collision_support_and_body_refusals_preserve_all_live_fields()
-> Result<(), Box<dyn std::error::Error>> {
    let mut owner = fixture()?;
    owner
        .place(0, 0, BlockPos { x: 9, y: 1, z: 8 }, BlockState(2))
        .map_err(action_error)?;
    assert!(matches!(
        owner.move_to(1, [9.0, 1.0, 9.0]),
        Err(FractionalFailure {
            error: FractionalError::Collision,
            ..
        })
    ));
    assert_eq!(owner.position(), [8.0, 1.0, 8.0]);
    assert_eq!(revision(&owner)?, 1);
    assert!(matches!(
        owner.place(1, 1, BlockPos { x: 8, y: 2, z: 8 }, BlockState(2)),
        Err(FractionalFailure {
            error: FractionalError::Occupied,
            ..
        })
    ));
    assert!(matches!(
        owner.break_block(1, 1, BlockPos { x: 8, y: 0, z: 8 }, BlockState(9)),
        Err(FractionalFailure {
            error: FractionalError::Unsupported,
            ..
        })
    ));
    owner
        .break_block(1, 1, BlockPos { x: 8, y: 0, z: 9 }, BlockState(9))
        .map_err(action_error)?;
    assert!(matches!(
        owner.move_to(1, [8.0, 1.0, 9.0]),
        Err(FractionalFailure {
            error: FractionalError::Unsupported,
            ..
        })
    ));
    assert_eq!(owner.position(), [8.0, 1.0, 8.0]);
    assert_eq!(owner.editor().revision(), 2);
    assert_eq!(revision(&owner)?, 1);
    Ok(())
}
#[test]
fn finite_allowance_and_exact_eight_item_exhaustion() -> Result<(), Box<dyn std::error::Error>> {
    let mut owner = fixture()?;
    for y in 1..=2 {
        for x in 9..=10 {
            for z in 8..=9 {
                owner
                    .place(
                        revision(&owner)?,
                        owner.editor().revision(),
                        BlockPos { x, y, z },
                        BlockState(2),
                    )
                    .map_err(action_error)?;
            }
        }
    }
    assert_eq!(
        owner
            .actor()
            .map_err(|e| format!("view {e:?}"))?
            .inventory
            .slots(),
        &[None; 36]
    );
    assert!(
        owner
            .place(8, 8, BlockPos { x: 9, y: 3, z: 8 }, BlockState(2))
            .is_err()
    );
    for _ in 8..256 {
        owner
            .move_to(revision(&owner)?, [8.0, 1.0, 8.0])
            .map_err(action_error)?;
    }
    assert_eq!(owner.accepted_actions(), 256);
    assert!(matches!(
        owner.move_to(revision(&owner)?, [8.0, 1.0, 8.0]),
        Err(FractionalFailure {
            error: FractionalError::ActionLimit,
            ..
        })
    ));
    assert_eq!(owner.accepted_actions(), 256);
    Ok(())
}

#[test]
fn railway_model_allowance_keeps_exact_fixed_limit_and_no_late_policy_reset()
-> Result<(), Box<dyn std::error::Error>> {
    let mut owner = fixture()?
        .with_policy(ironleaf_session_policy::SessionPolicy::Railway60)
        .map_err(|e| format!("{e:?}"))?;
    for _ in 0..8192 {
        owner
            .move_to(revision(&owner)?, [8.0, 1.0, 8.0])
            .map_err(action_error)?;
    }
    assert_eq!(owner.accepted_actions(), 8192);
    assert!(owner.move_to(revision(&owner)?, [8.0, 1.0, 8.0]).is_err());
    assert_eq!(owner.accepted_actions(), 8192);
    assert!(
        owner
            .with_policy(ironleaf_session_policy::SessionPolicy::Railway60)
            .is_err()
    );
    Ok(())
}
