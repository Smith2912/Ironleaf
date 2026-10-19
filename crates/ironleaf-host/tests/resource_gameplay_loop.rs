//! Original finite model composition, not tool packets, authentication or a client run.
//! Opaque IDs and binary-fraction motion/timing policies are synthetic fixtures.
use ironleaf_host::{
    session_custody::{LIMITS, SessionCustody},
    slice::SliceHost,
};
use ironleaf_integration::{
    action_sequence::SequenceError,
    actors::{ActorError, ActorPickupError, ActorState},
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::{
        FractionalError, FractionalSessionParts, FractionalSurvival, ResourceModeConfig,
    },
    ground_pickup::PickupError,
    mining_harvest::{HarvestError, HarvestPolicy},
    mining_progress::{MiningProgress, MiningRefusal, MiningTiming},
    mining_resources::{MiningResourceProfile, MiningResources, ResourceView},
    resource_custody::ResourceSessionSnapshot,
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    ground_items::{GroundItemError, GroundItems},
    ground_locomotion::GroundControls,
    inventory::{
        ClickButton, Inventory, InventoryAction, InventorySession, ItemId, Stack, ToolWear,
    },
    player_motion::{MotionProfile, MotionSnapshot},
};
use ironleaf_storage::playable::{decode_playable_record, encode_playable_record};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

const A: BlockPos = BlockPos { x: 9, y: 1, z: 8 };
const B: BlockPos = BlockPos { x: 9, y: 1, z: 9 };
const CONTEXT: FlatContext = FlatContext {
    dimension_id: 0,
    biome_id: 0,
    minimum_y: -4,
    maximum_y: 8,
};
const ID: [u8; 16] = [7; 16];
const WORLD: [u8; 16] = [3; 16];
fn show(value: impl core::fmt::Debug) -> String {
    format!("{value:?}")
}
fn profile() -> Result<MiningResourceProfile, String> {
    MiningResourceProfile::new(BlockState(9), ItemId(23), 8, ItemId(24), 10).map_err(show)
}
fn timing() -> Result<MiningTiming, String> {
    MiningTiming::new(4, 2).map_err(show)
}
fn physics() -> Result<MotionProfile, String> {
    MotionProfile::new(0.5, 0.125, 1.0, 4.0).map_err(show)
}
fn config() -> Result<ResourceModeConfig, String> {
    ResourceModeConfig::new(
        profile()?,
        timing()?,
        HarvestPolicy {
            wear_cost: 1,
            pickup_delay: 2,
            maximum_staged_slots: 41,
            maximum_staged_entries: 512,
        },
        8,
        4096,
        2.0,
    )
    .map_err(show)
}
fn stack(count: u32) -> Result<Stack, String> {
    Stack::new(ItemId(23), count).map_err(show)
}
fn parts(full: bool) -> Result<FractionalSessionParts, String> {
    let mut entries = Vec::new();
    for x in 0..16 {
        for z in 0..16 {
            entries.push((LocalBlockPos { x, y: 0, z }, BlockState(9)));
        }
    }
    for p in [A, B] {
        entries.push((
            LocalBlockPos {
                x: p.x as u8,
                y: p.y,
                z: p.z as u8,
            },
            BlockState(9),
        ));
    }
    entries.sort_by_key(|entry| entry.0);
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
            Some(Stack::tool(ItemId(24), ToolWear::new(8, 10).map_err(show)?)),
        )
        .map_err(show)?;
    if full {
        for slot in 1..36 {
            inventory.set_slot(slot, Some(stack(8)?)).map_err(show)?;
        }
    } else {
        for (slot, count) in [(1, 3), (36, 1), (40, 1)] {
            inventory
                .set_slot(slot, Some(stack(count)?))
                .map_err(show)?;
        }
    }
    let cursor = InventorySession::with_cursor(if full { None } else { Some(stack(2)?) });
    let mut ground = GroundItems::new(8, 4096).map_err(show)?;
    if full {
        // An existing captured two-unit drop permits a real partial pickup.
        ground
            .prepare_spawn(0, A, stack(2)?, 0)
            .map_err(show)?
            .commit();
    }
    let ledger = MiningResources::fresh(
        profile()?,
        ResourceView {
            editor: &editor,
            inventory: &inventory,
            cursor: cursor.cursor(),
            ground: ground.items(),
        },
    )
    .map_err(show)?;
    Ok(FractionalSessionParts {
        editor,
        actor: ActorState {
            position: BlockPos { x: 8, y: 1, z: 8 },
            inventory,
        },
        cursor,
        motion: None,
        resources: Some(ResourceSessionSnapshot::capture(&ground, &ledger).map_err(show)?),
    })
}
fn host() -> Result<SliceHost, String> {
    SliceHost::restore_resource_mode(parts(false)?, CONTEXT, config()?, Some((physics()?, 0)))
        .map_err(show)
}
fn progress() -> Result<MiningProgress, String> {
    Ok(MiningProgress::new(profile()?, timing()?))
}
#[derive(Debug, PartialEq)]
struct State {
    world: ChunkSnapshot,
    world_revision: u64,
    inventory: Inventory,
    actor_revision: u64,
    cursor: Option<Stack>,
    menu_revision: u64,
    motion: Option<MotionSnapshot>,
    tick: Option<u64>,
    resources: Option<ResourceSessionSnapshot>,
    actions: u16,
}
fn host_state(owner: &SliceHost) -> Result<State, String> {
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
        motion: owner.motion_snapshot(),
        tick: owner.motion_tick(),
        resources: owner.resource_snapshot().map_err(show)?,
        actions: owner.accepted_actions(),
    })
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
        motion: owner.motion_snapshot(),
        tick: owner.motion_tick(),
        resources: owner.resource_snapshot().map_err(show)?,
        actions: owner.accepted_actions(),
    })
}
fn step(owner: &mut FractionalSurvival, next: u64) -> Result<(), String> {
    let ar = owner.actor().map_err(show)?.revision;
    let wr = owner.editor().revision();
    owner
        .prepare_motion_step(ar, wr, next, [0.0; 2], 256)
        .map_err(show)?
        .commit();
    assert_eq!(owner.resource_tick(), Some(next));
    Ok(())
}
fn click(owner: &mut FractionalSurvival, slot: usize, button: ClickButton) -> Result<(), String> {
    owner
        .prepare_inventory(InventoryAction::Click { slot, button })
        .map_err(show)?
        .commit();
    Ok(())
}
fn roundtrip(parts: FractionalSessionParts) -> Result<SessionCustody, String> {
    let custody = SessionCustody::from_motion_parts(parts, ID);
    let record = custody.record(WORLD).map_err(show)?;
    let bytes = encode_playable_record(&record, LIMITS).map_err(show)?;
    assert_eq!(bytes.get(4), Some(&3));
    let decoded = decode_playable_record(&bytes, LIMITS).map_err(show)?;
    assert_eq!(decoded, record);
    assert_eq!(
        encode_playable_record(&decoded, LIMITS).map_err(show)?,
        bytes
    );
    let saved = SessionCustody::from_record(&decoded, 1).map_err(show)?;
    assert!(saved.matches_identity(&ID)); // Synthetic binding, never authentication.
    assert_eq!(saved.record(WORLD).map_err(show)?, record);
    Ok(saved)
}
fn conserved(
    owner: &FractionalSurvival,
    material: u64,
    spent: u64,
    broken: u64,
) -> Result<(), String> {
    conserved_state(&state(owner)?, material, spent, broken)
}
fn conserved_state(view: &State, material: u64, spent: u64, broken: u64) -> Result<(), String> {
    let saved = view.resources.as_ref().ok_or("missing ledger")?;
    let stacks = view
        .inventory
        .slots()
        .iter()
        .copied()
        .chain([view.cursor])
        .flatten()
        .chain(saved.ground.entries.iter().map(|item| item.stack));
    let mut resources = 0u64;
    let mut tools = 0u64;
    let mut remaining = 0u64;
    for stack in stacks {
        if stack.item() == ItemId(23) {
            assert!(stack.wear().is_none());
            resources += u64::from(stack.count());
        } else {
            assert_eq!(stack.item(), ItemId(24));
            assert_eq!(stack.count(), 1);
            let wear = stack.wear().ok_or("lost tool wear")?;
            tools += 1;
            remaining += u64::from(wear.maximum() - wear.damage());
        }
    }
    let blocks = view
        .world
        .entries
        .iter()
        .filter(|entry| entry.1 == BlockState(9))
        .count() as u64;
    assert_eq!(
        blocks + resources + saved.ledger.destroyed_material,
        material
    );
    assert_eq!(saved.ledger.material_budget, material);
    assert_eq!(saved.ledger.destroyed_material, 0);
    assert_eq!(tools + broken, 1);
    assert_eq!(remaining + spent, 10);
    assert_eq!(saved.ledger.tool_budget, 1);
    assert_eq!(saved.ledger.spent_wear, spent);
    assert_eq!(saved.ledger.broken_tools, broken);
    Ok(())
}

#[test]
fn worn_tool_mining_drop_midair_save_pickup_inventory_and_placement_form_one_budget()
-> Result<(), String> {
    let mut host = host()?;
    let mut progress = progress()?;
    let budget = host
        .resource_snapshot()
        .map_err(show)?
        .ok_or("ledger")?
        .ledger
        .material_budget;
    assert_eq!(budget, 265);
    conserved_state(&host_state(&host)?, budget, 8, 0)?;
    let ar = host.actor().map_err(show)?.revision;
    host.prepare_motion_step(ar, host.editor().revision(), 1, [0.1, 0.0], 256)
        .map_err(show)?
        .commit();
    assert_eq!(host.position(), [8.6, 1.0, 8.5]);
    host.prepare_mining_start(&mut progress, 1, A)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    host.prepare_mining_cancel(&mut progress, 0, A)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    host.prepare_mining_start(&mut progress, 2, A)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    let early = host.harvest_intent(3, A).map_err(show)?;
    let before = host_state(&host)?;
    assert!(matches!(
        host.prepare_resource_harvest(&mut progress, early).err(),
        Some(FractionalError::Harvest(HarvestError::Mining(
            MiningRefusal::NotReady
        )))
    ));
    assert_eq!(host_state(&host)?, before);
    assert_eq!(progress.last_sequence(), Some(2));
    progress.select_slot(1).map_err(show)?;
    progress.select_slot(0).map_err(show)?;
    assert!(progress.attempt().is_none());
    host.prepare_mining_start(&mut progress, 3, A)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    // An inventory action invalidates the actor revision captured by this start.
    host.prepare_inventory(InventoryAction::SwapHotbar { slot: 2, hotbar: 3 })
        .map_err(show)?
        .commit();
    for tick in 2..=3 {
        let ar = host.actor().map_err(show)?.revision;
        host.prepare_motion_step(ar, host.editor().revision(), tick, [0.0; 2], 256)
            .map_err(show)?
            .commit();
    }
    let stale = host.harvest_intent(4, A).map_err(show)?;
    let before = host_state(&host)?;
    assert!(matches!(
        host.prepare_resource_harvest(&mut progress, stale).err(),
        Some(FractionalError::Harvest(HarvestError::Mining(
            MiningRefusal::Sequence(SequenceError::RevisionMismatch)
        )))
    ));
    assert_eq!(host_state(&host)?, before);
    host.prepare_mining_cancel(&mut progress, 0, A)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    host.prepare_mining_start(&mut progress, 4, A)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    for tick in 4..=5 {
        let ar = host.actor().map_err(show)?.revision;
        host.prepare_motion_step(ar, host.editor().revision(), tick, [0.0; 2], 256)
            .map_err(show)?
            .commit();
    }
    let finish = host.harvest_intent(5, A).map_err(show)?;
    let before = host_state(&host)?;
    let attempt = progress.attempt();
    let receipt = progress.pending_ack();
    let guard = host
        .prepare_resource_harvest(&mut progress, finish)
        .map_err(show)?;
    assert_eq!(guard.ground().len(), 1);
    assert_eq!(guard.report().tool.map(|tool| tool.spent), Some(1));
    drop(guard); // Simulated encoding/output admission failure, before publication.
    assert_eq!(host_state(&host)?, before);
    assert_eq!(progress.attempt(), attempt);
    assert_eq!(progress.pending_ack(), receipt);
    assert_eq!(progress.last_sequence(), Some(4));
    conserved_state(&host_state(&host)?, budget, 8, 0)?;
    let harvested = host
        .prepare_resource_harvest(&mut progress, finish)
        .map_err(show)?
        .commit()
        .drop
        .ok_or("tool harvest must produce resource")?;
    assert_eq!(harvested.available_at, 7);
    assert_eq!(harvested.stack, stack(1)?);
    let after = host_state(&host)?;
    assert!(matches!(
        host.prepare_resource_harvest(&mut progress, finish),
        Err(FractionalError::Harvest(HarvestError::StaleGround))
    ));
    let replay = host.harvest_intent(5, A).map_err(show)?;
    assert!(matches!(
        host.prepare_resource_harvest(&mut progress, replay),
        Err(FractionalError::Harvest(HarvestError::Sequence(
            SequenceError::StaleSequence
        )))
    ));
    assert_eq!(host_state(&host)?, after);
    conserved_state(&after, budget, 9, 0)?;
    host.prepare_mining_start(&mut progress, 6, B)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    host.prepare_motion_controls(GroundControls {
        jump_requested: true,
        ..Default::default()
    })
    .map_err(show)?
    .commit();
    let ar = host.actor().map_err(show)?.revision;
    host.prepare_motion_step(ar, host.editor().revision(), 6, [0.0; 2], 256)
        .map_err(show)?
        .commit();
    assert_eq!(
        progress.attempt().map(|attempt| attempt.ready_at()),
        Some(7)
    );
    let motion = host.motion_snapshot().ok_or("motion")?;
    assert_eq!(motion.position[1], 1.5);
    assert_eq!(motion.vertical_velocity, 0.375);
    let resources = host.resource_snapshot().map_err(show)?.ok_or("resources")?;
    let saved = roundtrip(host.into_motion_session_parts().map_err(show)?)?;
    assert_eq!(saved.motion_snapshot(), Some(motion));
    assert_eq!(saved.resource_snapshot(), Some(&resources));
    assert_eq!(
        saved.actor().inventory.slots()[0]
            .and_then(|s| s.wear())
            .map(|wear| wear.damage()),
        Some(9)
    );
    let mut owner = FractionalSurvival::restore_resource_mode(
        saved.into_parts(),
        CONTEXT,
        config()?,
        Some((physics()?, 6)),
    )
    .map_err(show)?;
    conserved(&owner, budget, 9, 0)?;
    let delayed = owner.pickup_intent(harvested.id).map_err(show)?;
    let before = state(&owner)?;
    assert!(matches!(
        owner.prepare_resource_pickup(delayed),
        Err(FractionalError::Harvest(HarvestError::Pickup(
            PickupError::Ground(GroundItemError::PickupDelayed {
                now: 6,
                available_at: 7
            })
        )))
    ));
    assert_eq!(state(&owner)?, before);
    // Mining connection receipts/attempts are not persisted. A new connection
    // requires a fresh timed start; the old MiningProgress is not rebound.
    let mut progress = self::progress()?;
    let absent = owner.harvest_intent(1, B).map_err(show)?;
    assert!(matches!(
        owner.prepare_resource_harvest(&mut progress, absent).err(),
        Some(FractionalError::Harvest(HarvestError::Mining(
            MiningRefusal::MissingAttempt
        )))
    ));
    step(&mut owner, 7)?;
    assert_eq!(owner.position()[1], 1.875);
    assert_eq!(
        owner.motion_snapshot().map(|m| m.vertical_velocity),
        Some(0.25)
    );
    let pickup = owner.pickup_intent(harvested.id).map_err(show)?;
    let before = state(&owner)?;
    drop(owner.prepare_resource_pickup(pickup).map_err(show)?);
    assert_eq!(state(&owner)?, before);
    owner
        .prepare_resource_pickup(pickup)
        .map_err(show)?
        .commit();
    let before = state(&owner)?;
    assert!(matches!(owner.prepare_resource_pickup(pickup),
        Err(FractionalError::Actor(ActorError::RevisionMismatch { expected, actual }))
        if expected == pickup.actor_revision && actual == before.actor_revision));
    assert_eq!(state(&owner)?, before);
    conserved(&owner, budget, 9, 0)?;
    for tick in 8..=14 {
        step(&mut owner, tick)?;
    }
    assert!(owner.motion_snapshot().is_some_and(|m| m.grounded));
    owner
        .prepare_mining_start(&mut progress, 1, B)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    step(&mut owner, 15)?;
    step(&mut owner, 16)?;
    let finish = owner.harvest_intent(2, B).map_err(show)?;
    let report = owner
        .prepare_resource_harvest(&mut progress, finish)
        .map_err(show)?
        .commit();
    assert!(report.tool.is_some_and(|tool| tool.after.is_none()));
    let second = report.drop.ok_or("final tool use lost drop")?;
    conserved(&owner, budget, 10, 1)?;
    step(&mut owner, 17)?;
    step(&mut owner, 18)?;
    let pickup = owner.pickup_intent(second.id).map_err(show)?;
    owner
        .prepare_resource_pickup(pickup)
        .map_err(show)?
        .commit();
    // Store the original cursor, split/merge, move through hotbar and swap offhand.
    click(&mut owner, 2, ClickButton::Left)?;
    click(&mut owner, 1, ClickButton::Right)?;
    click(&mut owner, 3, ClickButton::Left)?;
    click(&mut owner, 1, ClickButton::Left)?;
    click(&mut owner, 3, ClickButton::Left)?;
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[3],
        Some(stack(5)?)
    );
    owner
        .prepare_inventory(InventoryAction::SwapHotbar { slot: 3, hotbar: 4 })
        .map_err(show)?
        .commit();
    owner
        .prepare_inventory(InventoryAction::SwapOffhand { slot: 2 })
        .map_err(show)?
        .commit();
    progress.select_slot(4).map_err(show)?;
    let ar = owner.actor().map_err(show)?.revision;
    let wr = owner.editor().revision();
    let before = state(&owner)?;
    drop(
        owner
            .prepare_resource_placement(ar, wr, A, BlockState(2), 4)
            .map_err(show)?,
    );
    assert_eq!(state(&owner)?, before);
    owner
        .prepare_resource_placement(ar, wr, A, BlockState(2), 4)
        .map_err(show)?
        .commit();
    assert_eq!(owner.editor().block(A).map_err(show)?, BlockState(9));
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[4],
        Some(stack(4)?)
    );
    owner
        .prepare_inventory(InventoryAction::Close)
        .map_err(show)?
        .commit();
    assert!(owner.cursor().is_none());
    assert!(owner.actor().map_err(show)?.inventory.slots()[36].is_none());
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[40],
        Some(stack(2)?)
    );
    conserved(&owner, budget, 10, 1)?;
    let resources = owner.resource_snapshot().map_err(show)?;
    let motion = owner.motion_snapshot();
    let saved = roundtrip(owner.into_motion_session_parts().map_err(show)?)?;
    let owner = FractionalSurvival::restore_resource_mode(
        saved.into_parts(),
        CONTEXT,
        config()?,
        Some((physics()?, 18)),
    )
    .map_err(show)?;
    assert_eq!(owner.motion_snapshot(), motion);
    assert_eq!(owner.resource_snapshot().map_err(show)?, resources);
    conserved(&owner, budget, 10, 1)?;
    Ok(())
}

#[test]
fn full_storage_partial_pickup_and_v3_resume_preserve_cursor_auxiliary_and_remainder()
-> Result<(), String> {
    let mut owner = FractionalSurvival::restore_resource_mode(
        parts(true)?,
        CONTEXT,
        config()?,
        Some((physics()?, 0)),
    )
    .map_err(show)?;
    let budget = owner
        .resource_snapshot()
        .map_err(show)?
        .ok_or("ledger")?
        .ledger
        .material_budget;
    let pickup = owner.pickup_intent(1).map_err(show)?;
    let before = state(&owner)?;
    assert!(matches!(
        owner.prepare_resource_pickup(pickup),
        Err(FractionalError::Harvest(HarvestError::Pickup(
            PickupError::Inventory(ActorPickupError::Full)
        )))
    ));
    assert_eq!(state(&owner)?, before);
    conserved(&owner, budget, 8, 0)?;
    // Empty auxiliary slots cannot absorb a full ordinary-storage pickup.
    assert!(
        owner.actor().map_err(show)?.inventory.slots()[36..]
            .iter()
            .all(Option::is_none)
    );
    click(&mut owner, 1, ClickButton::Left)?;
    click(&mut owner, 1, ClickButton::Right)?;
    assert_eq!(owner.cursor(), Some(stack(7)?));
    let pickup = owner.pickup_intent(1).map_err(show)?;
    let before = state(&owner)?;
    let candidate = owner.prepare_resource_pickup(pickup).map_err(show)?;
    assert_eq!(candidate.report().removed, stack(2)?);
    // There are seven spaces, so this candidate takes the complete two-unit drop.
    drop(candidate);
    assert_eq!(state(&owner)?, before);
    // Return six cursor units to leave exactly one ordinary-storage space.
    for _ in 0..6 {
        click(&mut owner, 1, ClickButton::Right)?;
    }
    assert_eq!(owner.cursor(), Some(stack(1)?));
    let pickup = owner.pickup_intent(1).map_err(show)?;
    let partial = owner
        .prepare_resource_pickup(pickup)
        .map_err(show)?
        .commit();
    assert_eq!(partial.removed, stack(1)?);
    assert_eq!(partial.after.map(|item| item.stack), Some(stack(1)?));
    assert_eq!(owner.cursor(), Some(stack(1)?));
    conserved(&owner, budget, 8, 0)?;
    let retained = owner.resource_snapshot().map_err(show)?;
    let saved = roundtrip(owner.into_motion_session_parts().map_err(show)?)?;
    let mut owner = FractionalSurvival::restore_resource_mode(
        saved.into_parts(),
        CONTEXT,
        config()?,
        Some((physics()?, 0)),
    )
    .map_err(show)?;
    assert_eq!(owner.resource_snapshot().map_err(show)?, retained);
    assert_eq!(owner.cursor(), Some(stack(1)?));
    owner
        .prepare_inventory(InventoryAction::SwapOffhand { slot: 2 })
        .map_err(show)?
        .commit();
    let pickup = owner.pickup_intent(1).map_err(show)?;
    owner
        .prepare_resource_pickup(pickup)
        .map_err(show)?
        .commit();
    assert!(owner.ground_items().is_empty());
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[2],
        Some(stack(1)?)
    );
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[40],
        Some(stack(8)?)
    );
    owner
        .prepare_inventory(InventoryAction::Close)
        .map_err(show)?
        .commit();
    assert!(owner.cursor().is_none());
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[2],
        Some(stack(2)?)
    );
    conserved(&owner, budget, 8, 0)?;
    Ok(())
}
