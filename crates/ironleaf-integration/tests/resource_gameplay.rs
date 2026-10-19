//! Original owner-level resource flows; no packets, native login or game facts.
use ironleaf_integration::{
    action_sequence::SequenceError,
    actors::{ActorLimits, ActorState, Actors},
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::{
        FractionalError, FractionalRetirementError, FractionalSessionParts, FractionalSurvival,
        ResourceModeConfig,
    },
    mining_harvest::{HarvestError, HarvestPolicy},
    mining_progress::{MiningProgress, MiningRefusal, MiningTiming},
    mining_resources::{MiningResourceError, MiningResourceProfile, MiningResources, ResourceView},
    resource_custody::{ResourceCustodyError, ResourceSessionSnapshot},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    ground_items::{GroundItemError, GroundItems},
    inventory::{
        ClickButton, Inventory, InventoryAction, InventorySession, ItemId, Stack, ToolWear,
    },
    player_motion::{MotionProfile, MotionSnapshot},
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};
const TARGET: BlockPos = BlockPos { x: 9, y: 1, z: 8 };
const CONTEXT: FlatContext = FlatContext {
    dimension_id: 0,
    biome_id: 0,
    minimum_y: -4,
    maximum_y: 8,
};
fn show(e: impl core::fmt::Debug) -> String {
    format!("{e:?}")
}
fn profile() -> Result<MiningResourceProfile, String> {
    MiningResourceProfile::new(BlockState(9), ItemId(23), 8, ItemId(24), 10).map_err(show)
}
fn timing() -> Result<MiningTiming, String> {
    MiningTiming::new(4, 2).map_err(show)
}
fn config(capacity: usize) -> Result<ResourceModeConfig, String> {
    ResourceModeConfig::new(
        profile()?,
        timing()?,
        HarvestPolicy {
            wear_cost: 1,
            pickup_delay: 2,
            maximum_staged_slots: 41,
            maximum_staged_entries: 512,
        },
        capacity,
        4096,
        2.0,
    )
    .map_err(show)
}
fn physics() -> Result<MotionProfile, String> {
    MotionProfile::new(0.5, 0.125, 1.0, 4.0).map_err(show)
}
fn recapture(parts: &mut FractionalSessionParts, ground: &GroundItems) -> Result<(), String> {
    let ledger = MiningResources::fresh(
        profile()?,
        ResourceView {
            editor: &parts.editor,
            inventory: &parts.actor.inventory,
            cursor: parts.cursor.cursor(),
            ground: ground.items(),
        },
    )
    .map_err(show)?;
    parts.resources = Some(ResourceSessionSnapshot::capture(ground, &ledger).map_err(show)?);
    Ok(())
}
fn parts() -> Result<FractionalSessionParts, String> {
    let mut entries = Vec::new();
    for x in 0..16 {
        for z in 0..16 {
            entries.push((LocalBlockPos { x, y: 0, z }, BlockState(9)));
        }
    }
    entries.push((LocalBlockPos { x: 9, y: 1, z: 8 }, BlockState(9)));
    entries.sort_by_key(|e| e.0);
    let editor = ChunkEditor::new(
        ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: BlockState(2),
            entries,
        },
        512,
    )
    .map_err(show)?;
    let mut inventory = Inventory::new(41, 41, 8).map_err(show)?;
    inventory
        .set_slot(
            0,
            Some(Stack::tool(ItemId(24), ToolWear::new(0, 10).map_err(show)?)),
        )
        .map_err(show)?;
    for (slot, count) in [(1, 3), (36, 1), (40, 1)] {
        inventory
            .set_slot(slot, Some(Stack::new(ItemId(23), count).map_err(show)?))
            .map_err(show)?;
    }
    let mut parts = FractionalSessionParts {
        editor,
        actor: ActorState {
            position: BlockPos { x: 8, y: 1, z: 8 },
            inventory,
        },
        cursor: InventorySession::with_cursor(Some(Stack::new(ItemId(23), 2).map_err(show)?)),
        motion: None,
        resources: None,
    };
    recapture(&mut parts, &GroundItems::new(8, 4096).map_err(show)?)?;
    Ok(parts)
}
fn owner() -> Result<FractionalSurvival, String> {
    FractionalSurvival::restore_resource_mode(parts()?, CONTEXT, config(8)?, None).map_err(show)
}
#[derive(Debug, PartialEq)]
struct State {
    world: ChunkSnapshot,
    world_revision: u64,
    inventory: Inventory,
    actor_revision: u64,
    cursor: Option<Stack>,
    menu_revision: u64,
    position: [f64; 3],
    motion: Option<MotionSnapshot>,
    motion_tick: Option<u64>,
    resources: Option<ResourceSessionSnapshot>,
    actions: u16,
}
fn state(owner: &FractionalSurvival) -> Result<State, String> {
    let actor = owner.actor().map_err(show)?;
    Ok(State {
        world: owner
            .editor()
            .prepare_checkpoint()
            .map_err(show)?
            .snapshot()
            .clone(),
        world_revision: owner.editor().revision(),
        inventory: actor.inventory.clone(),
        actor_revision: actor.revision,
        cursor: owner.cursor(),
        menu_revision: owner.inventory_session_revision(),
        position: owner.position(),
        motion: owner.motion_snapshot(),
        motion_tick: owner.motion_tick(),
        resources: owner.resource_snapshot().map_err(show)?,
        actions: owner.accepted_actions(),
    })
}
fn progress() -> Result<MiningProgress, String> {
    Ok(MiningProgress::new(profile()?, timing()?))
}
fn tick(owner: &mut FractionalSurvival, next: u64) -> Result<(), String> {
    owner.prepare_resource_tick(next).map_err(show)?.commit();
    Ok(())
}
fn click(owner: &mut FractionalSurvival, slot: usize, button: ClickButton) -> Result<(), String> {
    owner
        .prepare_inventory(InventoryAction::Click { slot, button })
        .map_err(show)?
        .commit();
    Ok(())
}
#[test]
fn tool_to_delayed_drop_pickup_inventory_offhand_placement_and_terminal_restore()
-> Result<(), String> {
    let mut owner = owner()?;
    let mut progress = progress()?;
    let budget = owner
        .resource_snapshot()
        .map_err(show)?
        .ok_or("resource snapshot")?
        .ledger
        .material_budget;
    owner
        .prepare_mining_start(&mut progress, 1, TARGET)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    owner
        .prepare_mining_cancel(&mut progress, 0, TARGET)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    assert_eq!(progress.last_sequence(), Some(1));
    assert_eq!(progress.attempt(), None);
    owner
        .prepare_mining_start(&mut progress, 2, TARGET)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    let before = state(&owner)?;
    let early = owner.harvest_intent(3, TARGET).map_err(show)?;
    assert!(matches!(
        owner.prepare_resource_harvest(&mut progress, early),
        Err(FractionalError::Harvest(HarvestError::Mining(
            MiningRefusal::NotReady
        )))
    ));
    assert_eq!(state(&owner)?, before);
    assert_eq!(progress.last_sequence(), Some(2));
    tick(&mut owner, 1)?;
    tick(&mut owner, 2)?;
    let intent = owner.harvest_intent(3, TARGET).map_err(show)?;
    let report = owner
        .prepare_resource_harvest(&mut progress, intent)
        .map_err(show)?
        .commit();
    let drop = report.drop.ok_or("missing harvested resource")?;
    assert_eq!(drop.stack, Stack::new(ItemId(23), 1).map_err(show)?);
    assert_eq!(drop.available_at, 4);
    assert_eq!(report.tool.map(|t| t.spent), Some(1));
    assert_eq!(owner.editor().block(TARGET).map_err(show)?, BlockState(2));
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[0]
            .and_then(|s| s.wear())
            .map(|w| w.damage()),
        Some(1)
    );
    let pickup = owner.pickup_intent(drop.id).map_err(show)?;
    let before = state(&owner)?;
    assert!(owner.prepare_resource_pickup(pickup).is_err());
    assert_eq!(state(&owner)?, before);
    tick(&mut owner, 3)?;
    tick(&mut owner, 4)?;
    let pickup = owner.pickup_intent(drop.id).map_err(show)?;
    let report = owner
        .prepare_resource_pickup(pickup)
        .map_err(show)?
        .commit();
    assert_eq!(report.removed.count(), 1);
    assert!(owner.ground_items().is_empty());
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[1].map(|s| s.count()),
        Some(4)
    );
    assert_eq!(owner.cursor().map(|s| s.count()), Some(2));
    let after = state(&owner)?;
    assert!(owner.prepare_resource_pickup(pickup).is_err());
    assert_eq!(state(&owner)?, after);
    click(&mut owner, 2, ClickButton::Left)?;
    click(&mut owner, 1, ClickButton::Right)?;
    assert_eq!(owner.cursor().map(|s| s.count()), Some(2));
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[1].map(|s| s.count()),
        Some(2)
    );
    click(&mut owner, 1, ClickButton::Left)?;
    assert!(owner.cursor().is_none());
    owner
        .prepare_inventory(InventoryAction::SwapOffhand { slot: 2 })
        .map_err(show)?
        .commit();
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[40].map(|s| s.count()),
        Some(2)
    );
    let ar = owner.actor().map_err(show)?.revision;
    let wr = owner.editor().revision();
    owner
        .prepare_resource_placement(ar, wr, TARGET, BlockState(2), 2)
        .map_err(show)?
        .commit();
    assert_eq!(owner.editor().block(TARGET).map_err(show)?, BlockState(9));
    assert!(owner.actor().map_err(show)?.inventory.slots()[2].is_none());
    let saved = owner
        .resource_snapshot()
        .map_err(show)?
        .ok_or("lost ledger")?;
    assert_eq!(saved.ledger.material_budget, budget);
    assert_eq!(saved.ledger.spent_wear, 1);
    assert_eq!(saved.ground.tick, 4);
    assert_eq!(saved.ground.next_id, 2);
    let failed = owner
        .into_session_parts()
        .err()
        .ok_or("legacy extraction discarded resource custody")?;
    assert_eq!(
        failed.error,
        FractionalRetirementError::ResourceCustodyRequired
    );
    let before = state(&failed.owner)?;
    let retained = failed
        .owner
        .into_world_editor()
        .err()
        .ok_or("world-only extraction discarded resource custody")?;
    assert_eq!(state(&retained)?, before);
    let inventory = retained.actor().map_err(show)?.inventory.clone();
    let parts = retained.into_motion_session_parts().map_err(show)?;
    assert_eq!(parts.resources, Some(saved.clone()));
    let restored = FractionalSurvival::restore_resource_mode(parts, CONTEXT, config(8)?, None)
        .map_err(show)?;
    assert_eq!(restored.actor().map_err(show)?.inventory, &inventory);
    assert_eq!(restored.resource_snapshot().map_err(show)?, Some(saved));
    Ok(())
}
#[test]
fn output_discard_keeps_every_owner_revision_clock_action_and_attempt_unchanged()
-> Result<(), String> {
    let mut owner = owner()?;
    let mut progress = progress()?;
    let before = state(&owner)?;
    drop(owner.prepare_resource_tick(1).map_err(show)?);
    assert_eq!(state(&owner)?, before);
    drop(
        owner
            .prepare_mining_start(&mut progress, 1, TARGET)
            .map_err(show)?,
    );
    assert_eq!(progress.last_sequence(), None);
    assert!(progress.attempt().is_none());
    owner
        .prepare_mining_start(&mut progress, 1, TARGET)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    tick(&mut owner, 1)?;
    tick(&mut owner, 2)?;
    let before = state(&owner)?;
    let attempt = progress.attempt();
    let receipt = progress.pending_ack();
    let intent = owner.harvest_intent(2, TARGET).map_err(show)?;
    for _failure in ["encoding", "reservation"] {
        let guard = owner
            .prepare_resource_harvest(&mut progress, intent)
            .map_err(show)?;
        assert_eq!(guard.ground().len(), 1);
        assert_eq!(guard.report().tool.map(|t| t.spent), Some(1));
        drop(guard);
        assert_eq!(state(&owner)?, before);
        assert_eq!(progress.attempt(), attempt);
        assert_eq!(progress.pending_ack(), receipt);
        assert_eq!(progress.last_sequence(), Some(1));
    }
    let report = owner
        .prepare_resource_harvest(&mut progress, intent)
        .map_err(show)?
        .commit();
    tick(&mut owner, 3)?;
    tick(&mut owner, 4)?;
    let pickup = owner
        .pickup_intent(report.drop.ok_or("drop")?.id)
        .map_err(show)?;
    let before = state(&owner)?;
    let guard = owner.prepare_resource_pickup(pickup).map_err(show)?;
    assert!(guard.ground().is_empty());
    drop(guard);
    assert_eq!(state(&owner)?, before);
    let before = state(&owner)?;
    let guard = owner
        .prepare_inventory(InventoryAction::Close)
        .map_err(show)?;
    assert!(guard.cursor().is_none());
    drop(guard);
    assert_eq!(state(&owner)?, before);
    let ar = owner.actor().map_err(show)?.revision;
    let wr = owner.editor().revision();
    let guard = owner
        .prepare_resource_placement(ar, wr, TARGET, BlockState(2), 1)
        .map_err(show)?;
    assert_eq!(guard.inventory().slots()[1].map(|s| s.count()), Some(2));
    drop(guard);
    assert_eq!(state(&owner)?, before);
    Ok(())
}
#[test]
fn stale_replay_selection_and_inventory_changes_cannot_complete_old_mining() -> Result<(), String> {
    let mut owner = owner()?;
    let mut progress = progress()?;
    owner
        .prepare_mining_start(&mut progress, 1, TARGET)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    progress.select_slot(1).map_err(show)?;
    progress.select_slot(0).map_err(show)?;
    tick(&mut owner, 1)?;
    tick(&mut owner, 2)?;
    let before = state(&owner)?;
    let intent = owner.harvest_intent(2, TARGET).map_err(show)?;
    assert!(matches!(
        owner.prepare_resource_harvest(&mut progress, intent),
        Err(FractionalError::Harvest(HarvestError::Mining(
            MiningRefusal::MissingAttempt
        )))
    ));
    assert_eq!(state(&owner)?, before);
    assert_eq!(progress.last_sequence(), Some(1));
    owner
        .prepare_mining_start(&mut progress, 2, TARGET)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    tick(&mut owner, 3)?;
    tick(&mut owner, 4)?;
    owner
        .prepare_inventory(InventoryAction::SwapOffhand { slot: 3 })
        .map_err(show)?
        .commit();
    let before = state(&owner)?;
    let intent = owner.harvest_intent(3, TARGET).map_err(show)?;
    assert!(matches!(
        owner.prepare_resource_harvest(&mut progress, intent),
        Err(FractionalError::Harvest(HarvestError::Mining(
            MiningRefusal::Sequence(SequenceError::RevisionMismatch)
        )))
    ));
    assert_eq!(state(&owner)?, before);
    owner
        .prepare_mining_cancel(&mut progress, 0, TARGET)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    owner
        .prepare_mining_start(&mut progress, 3, TARGET)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    tick(&mut owner, 5)?;
    tick(&mut owner, 6)?;
    let intent = owner.harvest_intent(4, TARGET).map_err(show)?;
    for bad in [
        ironleaf_integration::mining_harvest::HarvestIntent {
            menu_revision: intent.menu_revision + 1,
            ..intent
        },
        ironleaf_integration::mining_harvest::HarvestIntent {
            ground_revision: intent.ground_revision + 1,
            ..intent
        },
        ironleaf_integration::mining_harvest::HarvestIntent {
            resource_revision: intent.resource_revision + 1,
            ..intent
        },
    ] {
        let before = state(&owner)?;
        assert!(owner.prepare_resource_harvest(&mut progress, bad).is_err());
        assert_eq!(state(&owner)?, before);
    }
    owner
        .prepare_resource_harvest(&mut progress, intent)
        .map_err(show)?
        .commit();
    let before = state(&owner)?;
    assert!(
        owner
            .prepare_resource_harvest(&mut progress, intent)
            .is_err()
    );
    assert_eq!(state(&owner)?, before);
    assert_eq!(progress.last_sequence(), Some(4));
    Ok(())
}
#[test]
fn capacity_and_invalid_placement_refusals_never_spill_into_auxiliary_slots() -> Result<(), String>
{
    let mut owner = FractionalSurvival::restore_resource_mode(parts()?, CONTEXT, config(0)?, None)
        .map_err(show)?;
    let mut progress = progress()?;
    owner
        .prepare_mining_start(&mut progress, 1, TARGET)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    tick(&mut owner, 1)?;
    tick(&mut owner, 2)?;
    let intent = owner.harvest_intent(2, TARGET).map_err(show)?;
    let before = state(&owner)?;
    assert!(matches!(
        owner.prepare_resource_harvest(&mut progress, intent),
        Err(FractionalError::Harvest(HarvestError::Ground(
            GroundItemError::ItemCapacity
        )))
    ));
    assert_eq!(state(&owner)?, before);
    assert_eq!(progress.last_sequence(), Some(1));
    let mut p = parts()?;
    p.actor.inventory.set_slot(36, None).map_err(show)?;
    p.actor.inventory.set_slot(40, None).map_err(show)?;
    for slot in 1..36 {
        p.actor
            .inventory
            .set_slot(slot, Some(Stack::new(ItemId(23), 8).map_err(show)?))
            .map_err(show)?;
    }
    let mut ground = GroundItems::new(8, 4096).map_err(show)?;
    ground
        .prepare_spawn(
            0,
            BlockPos { x: 8, y: 1, z: 8 },
            Stack::new(ItemId(23), 1).map_err(show)?,
            0,
        )
        .map_err(show)?
        .commit();
    recapture(&mut p, &ground)?;
    let mut owner =
        FractionalSurvival::restore_resource_mode(p, CONTEXT, config(8)?, None).map_err(show)?;
    let intent = owner.pickup_intent(1).map_err(show)?;
    let before = state(&owner)?;
    assert!(owner.prepare_resource_pickup(intent).is_err());
    assert_eq!(state(&owner)?, before);
    let ar = owner.actor().map_err(show)?.revision;
    let wr = owner.editor().revision();
    for (p, slot) in [
        (BlockPos { x: 10, y: 1, z: 8 }, 0),
        (BlockPos { x: 8, y: 1, z: 8 }, 1),
    ] {
        assert!(
            owner
                .prepare_resource_placement(ar, wr, p, BlockState(2), slot)
                .is_err()
        );
        assert_eq!(state(&owner)?, before);
    }
    Ok(())
}
#[test]
fn saved_resource_policy_limits_missing_mode_and_exhaustion_restore_without_refill()
-> Result<(), String> {
    let mut missing = parts()?;
    missing.resources = None;
    assert!(matches!(
        FractionalSurvival::restore_resource_mode(missing, CONTEXT, config(8)?, None),
        Err(FractionalError::ResourceModeRequired)
    ));
    let other =
        MiningResourceProfile::new(BlockState(9), ItemId(25), 8, ItemId(24), 10).map_err(show)?;
    let bad =
        ResourceModeConfig::new(other, timing()?, config(8)?.harvest(), 0, 0, 2.0).map_err(show)?;
    assert!(matches!(
        FractionalSurvival::restore_resource_mode(parts()?, CONTEXT, bad, None),
        Err(FractionalError::ResourceCustody(
            ResourceCustodyError::Ledger(MiningResourceError::ProfileMismatch)
        ))
    ));
    for radius in [f64::NAN, f64::INFINITY, -0.1, 2.1] {
        assert!(
            ResourceModeConfig::new(profile()?, timing()?, config(8)?.harvest(), 8, 4096, radius)
                .is_err()
        );
    }
    let mut p = parts()?;
    p.actor.inventory.set_slot(0, None).map_err(show)?;
    let mut ground = GroundItems::new(8, 4096).map_err(show)?;
    ground
        .prepare_spawn(0, TARGET, Stack::new(ItemId(23), 1).map_err(show)?, 99)
        .map_err(show)?
        .commit();
    ground.advance_tick(1).map_err(show)?;
    // Explicit fixture baseline. The restore under test never creates a new budget.
    recapture(&mut p, &ground)?;
    let saved = p.resources.clone();
    let mut owner =
        FractionalSurvival::restore_resource_mode(p, CONTEXT, config(8)?, None).map_err(show)?;
    assert!(owner.actor().map_err(show)?.inventory.slots()[0].is_none());
    assert_eq!(owner.resource_snapshot().map_err(show)?, saved);
    let before = state(&owner)?;
    assert!(owner.prepare_resource_tick(1).is_err());
    assert_eq!(state(&owner)?, before);
    let retained = owner.into_motion_session_parts().map_err(show)?;
    assert!(matches!(
        FractionalSurvival::restore_resource_mode(retained, CONTEXT, config(0)?, None),
        Err(FractionalError::ResourceCustody(
            ResourceCustodyError::Ground(GroundItemError::ItemCapacity)
        ))
    ));
    Ok(())
}
#[test]
fn shorter_foreign_timing_is_refused_at_start_and_harvest_before_any_owner_changes()
-> Result<(), String> {
    let p = parts()?;
    let mut foreign = MiningProgress::new(profile()?, MiningTiming::new(1, 1).map_err(show)?);
    // Same data, deliberately distinct Actors ownership; no private handle is fabricated.
    let mut actors = Actors::new(ActorLimits {
        maximum_actors: 1,
        maximum_inventory_slots: 41,
        maximum_stack_count: 8,
    })
    .map_err(show)?;
    let handle = actors
        .admit(ActorState {
            position: p.actor.position,
            inventory: p.actor.inventory.clone(),
        })
        .map_err(show)?;
    let ground =
        GroundItems::from_snapshot(&p.resources.as_ref().ok_or("resources")?.ground, 8, 4096)
            .map_err(show)?;
    foreign
        .prepare_start(1, TARGET, &actors, handle, &p.editor, &ground, CONTEXT)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    let mut owner =
        FractionalSurvival::restore_resource_mode(p, CONTEXT, config(8)?, None).map_err(show)?;
    let before = state(&owner)?;
    let attempt = foreign.attempt();
    assert!(matches!(
        owner.prepare_mining_start(&mut foreign, 2, TARGET),
        Err(FractionalError::InvalidStarter)
    ));
    assert_eq!(state(&owner)?, before);
    assert_eq!(foreign.attempt(), attempt);
    tick(&mut owner, 1)?;
    let before = state(&owner)?;
    let intent = owner.harvest_intent(2, TARGET).map_err(show)?;
    assert!(matches!(
        owner.prepare_resource_harvest(&mut foreign, intent),
        Err(FractionalError::InvalidStarter)
    ));
    assert_eq!(state(&owner)?, before);
    assert_eq!(foreign.last_sequence(), Some(1));
    assert_eq!(foreign.attempt(), attempt);
    Ok(())
}
#[test]
fn motion_and_resource_clock_commit_together_and_support_harvest_restores_midair()
-> Result<(), String> {
    let mut owner = FractionalSurvival::restore_resource_mode(
        parts()?,
        CONTEXT,
        config(8)?,
        Some((physics()?, 0)),
    )
    .map_err(show)?;
    let floor = BlockPos { x: 8, y: 0, z: 8 };
    let mut progress = progress()?;
    owner
        .prepare_mining_start(&mut progress, 1, floor)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    assert!(owner.prepare_resource_tick(1).is_err());
    for tick in 1..=2 {
        let before = state(&owner)?;
        let ar = owner.actor().map_err(show)?.revision;
        let wr = owner.editor().revision();
        drop(
            owner
                .prepare_motion_step(ar, wr, tick, [0.0, 0.0], 256)
                .map_err(show)?,
        );
        assert_eq!(state(&owner)?, before);
        owner
            .prepare_motion_step(ar, wr, tick, [0.0, 0.0], 256)
            .map_err(show)?
            .commit();
        assert_eq!(owner.motion_tick(), Some(tick));
        assert_eq!(owner.resource_tick(), Some(tick));
    }
    let intent = owner.harvest_intent(2, floor).map_err(show)?;
    let before = state(&owner)?;
    let guard = owner
        .prepare_resource_harvest(&mut progress, intent)
        .map_err(show)?;
    assert!(!guard.motion().ok_or("motion preview")?.grounded);
    drop(guard);
    assert_eq!(state(&owner)?, before);
    assert_eq!(progress.last_sequence(), Some(1));
    owner
        .prepare_resource_harvest(&mut progress, intent)
        .map_err(show)?
        .commit();
    assert!(!owner.motion_snapshot().ok_or("motion")?.grounded);
    assert_eq!(owner.motion_tick(), Some(2));
    assert_eq!(owner.resource_tick(), Some(2));
    let ar = owner.actor().map_err(show)?.revision;
    let wr = owner.editor().revision();
    owner
        .prepare_motion_step(ar, wr, 3, [0.0, 0.0], 256)
        .map_err(show)?
        .commit();
    assert_eq!(owner.position()[1], 1.0);
    assert_eq!(
        owner.motion_snapshot().ok_or("motion")?.vertical_velocity,
        -0.125
    );
    assert_eq!(owner.resource_tick(), Some(3));
    let ar = owner.actor().map_err(show)?.revision;
    owner
        .prepare_motion_step(ar, wr, 4, [0.0, 0.0], 256)
        .map_err(show)?
        .commit();
    assert_eq!(owner.position()[1], 0.875);
    assert_eq!(owner.resource_tick(), Some(4));
    let snapshot = owner.motion_snapshot();
    let resources = owner.resource_snapshot().map_err(show)?;
    let parts = owner.into_motion_session_parts().map_err(show)?;
    assert_eq!(parts.motion, snapshot);
    assert_eq!(parts.resources, resources);
    let restored = FractionalSurvival::restore_resource_mode(
        parts,
        CONTEXT,
        config(8)?,
        Some((physics()?, 4)),
    )
    .map_err(show)?;
    assert_eq!(restored.motion_snapshot(), snapshot);
    assert_eq!(restored.resource_tick(), Some(4));
    assert_eq!(restored.resource_snapshot().map_err(show)?, resources);
    Ok(())
}
