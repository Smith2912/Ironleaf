//! Original opaque fixtures; no Java packet or authenticated-host evidence.
use ironleaf_integration::{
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
fn fractions_advance_real_revision_and_boundaries_correct_without_mutation()
-> Result<(), Box<dyn std::error::Error>> {
    let mut owner = fixture()?;
    owner.move_to(0, [8.75, 1.0, 8.25]).map_err(action_error)?;
    assert_eq!(revision(&owner)?, 1);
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
            .move_to(1, target)
            .err()
            .ok_or("missing original refusal")?;
        assert_eq!(refusal.correction, [8.75, 1.0, 8.25]);
        assert_eq!(owner.position(), refusal.correction);
        assert_eq!(revision(&owner)?, 1);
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
        &[None]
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
