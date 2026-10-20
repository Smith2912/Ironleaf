//! Original controlled actor/physics/item sequences, without socket or game execution.
use ironleaf_integration::{
    actors::ActorState,
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::{FractionalError, FractionalRetirementError, FractionalSurvival},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    ground_locomotion::GroundControls,
    inventory::{ClickButton, Inventory, InventoryAction, ItemId, Stack},
    player_motion::{MotionError, MotionProfile},
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn profile() -> Result<MotionProfile, String> {
    MotionProfile::new(0.5, 0.125, 1.0, 4.0).map_err(show)
}
fn context() -> FlatContext {
    FlatContext {
        dimension_id: 0,
        biome_id: 0,
        minimum_y: 0,
        maximum_y: 8,
    }
}
fn fixture(unknown: bool) -> Result<FractionalSurvival, String> {
    let mut entries = Vec::new();
    for x in 0..16 {
        for z in 0..16 {
            entries.push((LocalBlockPos { x, y: 0, z }, BlockState(9)));
        }
    }
    if unknown {
        entries.push((LocalBlockPos { x: 8, y: 3, z: 8 }, BlockState(99)));
    }
    entries.sort_by_key(|(p, _)| (p.x, p.y, p.z));
    let editor = ChunkEditor::new(
        ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: BlockState(2),
            entries,
        },
        1024,
    )
    .map_err(show)?;
    let mut inventory = Inventory::new(41, 41, 8).map_err(show)?;
    inventory
        .set_slot(0, Some(Stack::new(ItemId(23), 8).map_err(show)?))
        .map_err(show)?;
    let mut owner = FractionalSurvival::new_player_custody(
        editor,
        ActorState {
            position: BlockPos { x: 8, y: 1, z: 8 },
            inventory,
        },
        context(),
        BlockState(9),
        ItemId(23),
    )
    .map_err(show)?;
    owner.enable_motion(profile()?).map_err(show)?;
    Ok(owner)
}
fn controls(owner: &mut FractionalSurvival, jump: bool) -> Result<(), String> {
    owner
        .prepare_motion_controls(GroundControls {
            jump_requested: jump,
            ..GroundControls::default()
        })
        .map_err(show)?
        .commit();
    Ok(())
}
fn step(owner: &mut FractionalSurvival, tick: u64, horizontal: [f64; 2]) -> Result<(), String> {
    let ar = owner.actor().map_err(show)?.revision;
    let wr = owner.editor().revision();
    owner
        .prepare_motion_step(ar, wr, tick, horizontal, 256)
        .map_err(show)?
        .commit();
    Ok(())
}
fn total(owner: &FractionalSurvival) -> Result<u32, String> {
    Ok(owner
        .actor()
        .map_err(show)?
        .inventory
        .slots()
        .iter()
        .copied()
        .chain([owner.cursor()])
        .flatten()
        .map(Stack::count)
        .sum())
}

#[test]
fn actor_jump_landing_inventory_selected_placement_and_break_share_original_owners()
-> Result<(), String> {
    let mut owner = fixture(false)?;
    for (slot, button) in [(0, ClickButton::Right), (1, ClickButton::Left)] {
        owner
            .prepare_inventory(InventoryAction::Click { slot, button })
            .map_err(show)?
            .commit();
    }
    assert_eq!(total(&owner)?, 8);
    controls(&mut owner, true)?;
    let before = owner.motion_snapshot();
    let ar = owner.actor().map_err(show)?.revision;
    let staged = owner
        .prepare_motion_step(ar, 0, 1, [0.1, 0.0], 256)
        .map_err(show)?;
    assert_eq!(staged.world_revision(), 0);
    assert!(staged.preview().motion.jumped);
    drop(staged); // Output construction/reservation failed: neither owner publishes.
    assert_eq!(owner.motion_snapshot(), before);
    assert_eq!(owner.actor().map_err(show)?.revision, ar);
    assert_eq!(owner.position(), [8.0, 1.0, 8.0]);
    assert_eq!(owner.motion_tick(), Some(0));
    for (i, y) in [1.5, 1.875, 2.125, 2.25, 2.25, 2.125, 1.875, 1.5, 1.0]
        .into_iter()
        .enumerate()
    {
        step(&mut owner, i as u64 + 1, [0.1, 0.0])?;
        assert_eq!(owner.position()[1], y);
        assert_eq!(owner.actor().map_err(show)?.position.y, y.floor() as i32);
        assert_eq!(total(&owner)?, 8);
    }
    assert!(owner.motion_snapshot().ok_or("missing motion")?.grounded);
    let target = BlockPos { x: 10, y: 1, z: 8 };
    let ar = owner.actor().map_err(show)?.revision;
    owner
        .place_from_slot(ar, 0, target, BlockState(2), 1)
        .map_err(show)?;
    assert_eq!(total(&owner)?, 7);
    assert_eq!(owner.editor().revision(), 1);
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[1].map(Stack::count),
        Some(3)
    );
    let ar = owner.actor().map_err(show)?.revision;
    owner
        .break_block(ar, 1, target, BlockState(9))
        .map_err(show)?;
    assert_eq!(owner.editor().block(target).map_err(show)?, BlockState(2));
    assert_eq!(total(&owner)?, 7); // Controlled breaking still has no drop/harvest implementation.
    Ok(())
}

#[test]
fn stale_revisions_ticks_budget_unknown_world_and_legacy_move_preserve_motion_and_items()
-> Result<(), String> {
    let mut owner = fixture(false)?;
    controls(&mut owner, true)?;
    let before = owner.motion_snapshot();
    let actions = owner.accepted_actions();
    assert!(matches!(
        owner.prepare_motion_step(1, 0, 1, [0.0; 2], 256),
        Err(FractionalError::Actor(_))
    ));
    assert!(matches!(
        owner.prepare_motion_step(0, 1, 1, [0.0; 2], 256),
        Err(FractionalError::StaleWorld)
    ));
    for tick in [0, 2, u64::MAX] {
        assert!(matches!(
            owner.prepare_motion_step(0, 0, tick, [0.0; 2], 256),
            Err(FractionalError::Motion(MotionError::UnexpectedTick { .. }))
        ));
    }
    let required = owner
        .prepare_motion_step(0, 0, 1, [0.1, 0.0], 256)
        .map_err(show)?
        .preview()
        .motion
        .queries;
    for budget in 0..required {
        assert!(
            owner
                .prepare_motion_step(0, 0, 1, [0.1, 0.0], budget)
                .is_err()
        );
    }
    assert!(
        matches!(owner.move_to(0,[8.1,1.0,8.0]),Err(failure) if matches!(failure.error,FractionalError::Unsupported))
    );
    assert_eq!(owner.motion_snapshot(), before);
    assert_eq!(owner.motion_tick(), Some(0));
    assert_eq!(owner.accepted_actions(), actions);
    assert_eq!(total(&owner)?, 8);
    let mut unknown = fixture(true)?;
    controls(&mut unknown, true)?;
    let before = unknown.motion_snapshot();
    assert!(matches!(
        unknown.prepare_motion_step(0, 0, 1, [0.0; 2], 256),
        Err(FractionalError::Motion(MotionError::Geometry(_)))
    ));
    assert_eq!(unknown.motion_snapshot(), before);
    assert_eq!(unknown.actor().map_err(show)?.revision, 0);
    Ok(())
}

#[test]
fn terminal_legacy_refusal_and_exact_airborne_restore_retain_cursor_and_phase() -> Result<(), String>
{
    let mut owner = fixture(false)?;
    owner
        .prepare_inventory(InventoryAction::Click {
            slot: 0,
            button: ClickButton::Left,
        })
        .map_err(show)?
        .commit();
    controls(&mut owner, true)?;
    step(&mut owner, 1, [0.1, 0.0])?;
    step(&mut owner, 2, [0.1, 0.0])?;
    let saved = owner.motion_snapshot();
    let position = owner.position();
    let failure = owner
        .into_session_parts()
        .err()
        .ok_or("legacy extraction silently lost motion")?;
    assert_eq!(
        failure.error,
        FractionalRetirementError::MotionCustodyRequired
    );
    assert_eq!(failure.owner.motion_snapshot(), saved);
    assert_eq!(failure.owner.motion_tick(), Some(2));
    assert_eq!(failure.owner.cursor().map(Stack::count), Some(8));
    let parts = failure.owner.into_motion_session_parts().map_err(show)?;
    assert_eq!(parts.motion, saved);
    assert_eq!(
        parts.actor.position,
        BlockPos {
            x: position[0].floor() as i32,
            y: 1,
            z: 8
        }
    );
    let mut restored = FractionalSurvival::restore_with_motion(
        parts,
        context(),
        BlockState(9),
        ItemId(23),
        profile()?,
        100,
    )
    .map_err(show)?;
    assert_eq!(restored.position(), position);
    assert_eq!(restored.motion_snapshot(), saved);
    // Restoring a physical snapshot starts a new process-local jump delay.
    // Held input remains held: after landing it can begin another jump.
    for (i, y) in [2.125, 2.25, 2.25, 2.125, 1.875, 1.5, 1.0, 1.5]
        .into_iter()
        .enumerate()
    {
        step(&mut restored, 101 + i as u64, [0.0; 2])?;
        assert_eq!(restored.position()[1], y);
        assert_eq!(restored.cursor().map(Stack::count), Some(8));
        assert_eq!(total(&restored)?, 8);
    }
    Ok(())
}

#[test]
fn fractional_head_and_footprint_placement_refuse_before_debit_or_world_change()
-> Result<(), String> {
    let mut owner = fixture(false)?;
    controls(&mut owner, true)?;
    step(&mut owner, 1, [0.0; 2])?;
    assert_eq!(owner.position()[1], 1.5);
    for target in [BlockPos { x: 8, y: 3, z: 8 }, BlockPos { x: 7, y: 3, z: 8 }] {
        let ar = owner.actor().map_err(show)?.revision;
        assert!(
            matches!(owner.place_from_slot(ar,0,target,BlockState(2),0),Err(failure) if matches!(failure.error,FractionalError::Occupied))
        );
        assert_eq!(total(&owner)?, 8);
        assert_eq!(owner.editor().revision(), 0);
    }
    Ok(())
}

#[test]
fn removing_all_real_support_reconciles_in_edit_and_disconnect_then_falls() -> Result<(), String> {
    let mut owner = fixture(false)?;
    for x in 7..=8 {
        for z in 7..=8 {
            let ar = owner.actor().map_err(show)?.revision;
            let wr = owner.editor().revision();
            owner
                .break_block(ar, wr, BlockPos { x, y: 0, z }, BlockState(9))
                .map_err(show)?;
        }
    }
    let before = owner.motion_snapshot();
    assert!(!before.ok_or("missing reconciled phase")?.grounded);
    assert_eq!(owner.motion_tick(), Some(0));
    owner
        .prepare_motion_controls(GroundControls::default())
        .map_err(show)?
        .commit();
    assert_eq!(owner.motion_snapshot(), before);
    // Disconnect before any tick is now a complete, restorable world/phase pair.
    let parts = owner.into_motion_session_parts().map_err(show)?;
    let mut owner = FractionalSurvival::restore_with_motion(
        parts,
        context(),
        BlockState(9),
        ItemId(23),
        profile()?,
        0,
    )
    .map_err(show)?;
    step(&mut owner, 1, [0.0; 2])?;
    assert_eq!(owner.position()[1], 1.0);
    step(&mut owner, 2, [0.0; 2])?;
    assert_eq!(owner.position()[1], 0.875);
    assert_eq!(owner.actor().map_err(show)?.position.y, 0);
    assert_eq!(total(&owner)?, 8);
    Ok(())
}

#[test]
fn placing_support_settles_world_and_phase_before_an_immediate_disconnect() -> Result<(), String> {
    let owner = fixture(false)?;
    let mut parts = owner.into_motion_session_parts().map_err(show)?;
    parts.actor.position.y = 2;
    let mut snapshot = parts.motion.ok_or("missing snapshot")?;
    snapshot.position[1] = 2.0;
    snapshot.vertical_velocity = -0.125;
    snapshot.grounded = false;
    parts.motion = Some(snapshot);
    let mut owner = FractionalSurvival::restore_with_motion(
        parts,
        context(),
        BlockState(9),
        ItemId(23),
        profile()?,
        10,
    )
    .map_err(show)?;
    assert!(
        !owner
            .motion_snapshot()
            .ok_or("missing airborne state")?
            .grounded
    );
    owner
        .place_from_slot(0, 0, BlockPos { x: 8, y: 1, z: 8 }, BlockState(2), 0)
        .map_err(show)?;
    let settled = owner.motion_snapshot().ok_or("missing settled state")?;
    assert!(settled.grounded);
    assert_eq!(settled.vertical_velocity, 0.0);
    assert_eq!(owner.motion_tick(), Some(10));
    assert_eq!(total(&owner)?, 7);
    let parts = owner.into_motion_session_parts().map_err(show)?;
    let owner = FractionalSurvival::restore_with_motion(
        parts,
        context(),
        BlockState(9),
        ItemId(23),
        profile()?,
        0,
    )
    .map_err(show)?;
    assert_eq!(owner.motion_snapshot(), Some(settled));
    assert_eq!(total(&owner)?, 7);
    Ok(())
}
