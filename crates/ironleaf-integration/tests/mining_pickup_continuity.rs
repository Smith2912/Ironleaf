//! Original staged-owner fixtures. Explicit preexisting drops are trusted test
//! inputs included in the initial ledger, not an item-grant gameplay shortcut.
use ironleaf_integration::{
    actors::ActorState,
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::{FractionalSessionParts, FractionalSurvival, ResourceModeConfig},
    mining_harvest::HarvestPolicy,
    mining_progress::{MiningProgress, MiningTiming},
    mining_resources::{MiningResourceProfile, MiningResources, ResourceView},
    resource_custody::ResourceSessionSnapshot,
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    ground_items::GroundItems,
    inventory::{
        ClickButton, Inventory, InventoryAction, InventorySession, ItemId, Stack, ToolWear,
    },
    player_motion::MotionProfile,
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

const TARGET: BlockPos = BlockPos { x: 10, y: 1, z: 8 };
fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn fixture(tool: bool, full: bool) -> Result<(FractionalSurvival, MiningProgress), String> {
    fixture_with_drop(tool, full, false)
}
fn fixture_with_drop(
    tool: bool,
    full: bool,
    tool_drop: bool,
) -> Result<(FractionalSurvival, MiningProgress), String> {
    let mut entries = Vec::new();
    for x in 0..16 {
        for z in 0..16 {
            entries.push((LocalBlockPos { x, y: 0, z }, BlockState(9)));
        }
    }
    entries.push((LocalBlockPos { x: 10, y: 1, z: 8 }, BlockState(9)));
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
    if full {
        for slot in 0..36 {
            inventory
                .set_slot(slot, Some(Stack::new(ItemId(23), 8).map_err(show)?))
                .map_err(show)?;
        }
    }
    inventory
        .set_slot(
            0,
            Some(if tool {
                Stack::tool(ItemId(24), ToolWear::new(3, 10).map_err(show)?)
            } else {
                Stack::new(ItemId(23), 1).map_err(show)?
            }),
        )
        .map_err(show)?;
    if !full {
        inventory
            .set_slot(1, Some(Stack::new(ItemId(23), 2).map_err(show)?))
            .map_err(show)?;
    }
    let mut ground = GroundItems::new(8, 64).map_err(show)?;
    ground
        .prepare_spawn(
            0,
            BlockPos { x: 8, y: 1, z: 8 },
            if tool_drop {
                Stack::tool(ItemId(24), ToolWear::new(5, 10).map_err(show)?)
            } else {
                Stack::new(ItemId(23), 3).map_err(show)?
            },
            1,
        )
        .map_err(show)?
        .commit();
    let profile =
        MiningResourceProfile::new(BlockState(9), ItemId(23), 8, ItemId(24), 10).map_err(show)?;
    let timing = MiningTiming::new(4, 2)
        .and_then(|timing| timing.with_delayed_completion(6, 3))
        .map_err(show)?;
    let config = ResourceModeConfig::new(
        profile,
        timing,
        HarvestPolicy {
            wear_cost: 1,
            pickup_delay: 1,
            maximum_staged_slots: 41,
            maximum_staged_entries: 512,
        },
        8,
        64,
        2.0,
    )
    .map_err(show)?;
    let ledger = MiningResources::fresh(
        profile,
        ResourceView {
            editor: &editor,
            inventory: &inventory,
            cursor: None,
            ground: ground.items(),
        },
    )
    .map_err(show)?;
    let owner = FractionalSurvival::restore_resource_mode(
        FractionalSessionParts {
            editor,
            actor: ActorState {
                position: BlockPos { x: 8, y: 1, z: 8 },
                inventory,
            },
            cursor: InventorySession::new(),
            motion: None,
            resources: Some(ResourceSessionSnapshot::capture(&ground, &ledger).map_err(show)?),
        },
        FlatContext {
            dimension_id: 0,
            biome_id: 0,
            minimum_y: -4,
            maximum_y: 8,
        },
        config,
        Some((MotionProfile::new(0.5, 0.125, 1.0, 4.0).map_err(show)?, 0)),
    )
    .map_err(show)?;
    Ok((owner, MiningProgress::new(profile, timing)))
}
fn start(owner: &mut FractionalSurvival, progress: &mut MiningProgress) -> Result<(), String> {
    owner
        .prepare_mining_start(progress, 1, TARGET)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    Ok(())
}
fn tick(owner: &mut FractionalSurvival) -> Result<(), String> {
    let actor = owner.actor().map_err(show)?.revision;
    let world = owner.editor().revision();
    let next = owner.motion_tick().ok_or("motion")? + 1;
    owner
        .prepare_motion_step(actor, world, next, [0.0; 2], 256)
        .map_err(show)?
        .commit();
    Ok(())
}
type Physical = (
    ChunkSnapshot,
    u64,
    Inventory,
    Option<Stack>,
    Option<ResourceSessionSnapshot>,
);
#[test]
fn legitimate_tool_pickup_still_succeeds_without_refreshing_material_attempt() -> Result<(), String>
{
    let (mut owner, mut progress) = fixture_with_drop(false, false, true)?;
    start(&mut owner, &mut progress)?;
    let attempt = progress.attempt();
    tick(&mut owner)?;
    let intent = owner.pickup_intent(1).map_err(show)?;
    owner
        .prepare_resource_pickup_with_mining(&mut progress, intent)
        .map_err(show)?
        .commit();
    assert!(owner.ground_items().is_empty());
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[2]
            .and_then(Stack::wear)
            .map(ToolWear::damage),
        Some(5)
    );
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[0].map(Stack::count),
        Some(1)
    );
    assert_eq!(progress.attempt(), attempt);
    assert_ne!(
        owner.actor().map_err(show)?.revision,
        attempt.ok_or("attempt")?.custody().actor_revision
    );
    for _ in 0..4 {
        tick(&mut owner)?;
    }
    let before = physical(&owner)?;
    let intent = owner.harvest_intent(2, TARGET).map_err(show)?;
    assert!(
        owner
            .prepare_resource_harvest(&mut progress, intent)
            .is_err()
    );
    assert_eq!(physical(&owner)?, before);
    Ok(())
}
fn physical(owner: &FractionalSurvival) -> Result<Physical, String> {
    Ok((
        owner
            .editor()
            .capture_projection_source(512)
            .map_err(show)?,
        owner.actor().map_err(show)?.revision,
        owner.actor().map_err(show)?.inventory.clone(),
        owner.cursor(),
        owner.resource_snapshot().map_err(show)?,
    ))
}

#[test]
fn discarded_pickup_preserves_proof_and_commit_preserves_timing_sequence_and_one_harvest()
-> Result<(), String> {
    let (mut owner, mut progress) = fixture(true, false)?;
    start(&mut owner, &mut progress)?;
    tick(&mut owner)?;
    let attempt = progress.attempt().ok_or("attempt")?;
    let before = physical(&owner)?;
    let sequence = progress.last_sequence();
    let ack = progress.pending_ack();
    let intent = owner.pickup_intent(1).map_err(show)?;
    let prepared = owner
        .prepare_resource_pickup_with_mining(&mut progress, intent)
        .map_err(show)?;
    assert_eq!(prepared.inventory().slots()[1].map(Stack::count), Some(5));
    drop(prepared); // Complete host output preencoding may refuse here.
    assert_eq!(physical(&owner)?, before);
    assert_eq!(progress.attempt(), Some(attempt));
    owner
        .prepare_resource_pickup_with_mining(&mut progress, intent)
        .map_err(show)?
        .commit();
    let rebased = progress.attempt().ok_or("attempt")?;
    assert_eq!(
        rebased.custody().actor_revision,
        attempt.custody().actor_revision + 1
    );
    assert_eq!(
        rebased.custody().actor_revision,
        owner.actor().map_err(show)?.revision
    );
    assert_eq!(
        (rebased.custody().target, rebased.custody().world_revision),
        (attempt.custody().target, attempt.custody().world_revision)
    );
    assert_eq!(
        (
            rebased.started_at(),
            rebased.ready_at(),
            rebased.completion_at(),
            rebased.selected_slot(),
            rebased.held()
        ),
        (
            attempt.started_at(),
            attempt.ready_at(),
            attempt.completion_at(),
            attempt.selected_slot(),
            attempt.held()
        )
    );
    assert_eq!(
        (progress.last_sequence(), progress.pending_ack()),
        (sequence, ack)
    );
    // The lower sequence attempt must have the same new revision too.
    progress
        .prepare_direction(
            0,
            TARGET,
            owner.actor().map_err(show)?.revision,
            owner.editor().revision(),
        )
        .map_err(show)?
        .commit()
        .map_err(show)?;
    let committed = physical(&owner)?;
    assert!(
        owner
            .prepare_resource_pickup_with_mining(&mut progress, intent)
            .is_err()
    );
    assert_eq!(physical(&owner)?, committed);
    assert_eq!(progress.attempt(), Some(rebased));
    tick(&mut owner)?;
    let intent = owner.harvest_intent(2, TARGET).map_err(show)?;
    owner
        .prepare_resource_harvest(&mut progress, intent)
        .map_err(show)?
        .commit();
    assert_eq!(owner.editor().block(TARGET).map_err(show)?, BlockState(2));
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[0]
            .and_then(Stack::wear)
            .map(ToolWear::damage),
        Some(4)
    );
    assert_eq!(owner.ground_items().len(), 1);
    assert_eq!(owner.ground_items()[0].id, 2);
    let after = physical(&owner)?;
    assert!(
        owner
            .prepare_resource_harvest(&mut progress, intent)
            .is_err()
    );
    assert_eq!(physical(&owner)?, after);
    Ok(())
}

#[test]
fn pending_delayed_finish_keeps_original_deadline_and_receipt_through_pickup() -> Result<(), String>
{
    let (mut owner, mut progress) = fixture(true, false)?;
    start(&mut owner, &mut progress)?;
    owner
        .prepare_pending_mining_finish(&mut progress, 2, TARGET)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    let (sequence, attempt) = progress.pending_finish().ok_or("pending")?;
    tick(&mut owner)?;
    let intent = owner.pickup_intent(1).map_err(show)?;
    owner
        .prepare_resource_pickup_with_mining(&mut progress, intent)
        .map_err(show)?
        .commit();
    let (next_sequence, next) = progress.pending_finish().ok_or("pending")?;
    assert_eq!(next_sequence, sequence);
    assert_eq!(next.started_at(), attempt.started_at());
    assert_eq!(next.completion_at(), Some(3));
    assert_eq!(progress.last_sequence(), Some(2));
    assert_eq!(progress.pending_ack(), Some(2));
    tick(&mut owner)?;
    let intent = owner.harvest_intent(2, TARGET).map_err(show)?;
    assert!(
        owner
            .prepare_delayed_resource_harvest(&mut progress, intent)
            .is_err()
    );
    tick(&mut owner)?;
    let intent = owner.harvest_intent(2, TARGET).map_err(show)?;
    owner
        .prepare_delayed_resource_harvest(&mut progress, intent)
        .map_err(show)?
        .commit();
    assert_eq!(progress.pending_finish(), None);
    assert_eq!(progress.last_sequence(), Some(2));
    assert_eq!(progress.pending_ack(), Some(2));
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[0]
            .and_then(Stack::wear)
            .map(ToolWear::damage),
        Some(4)
    );
    Ok(())
}

#[test]
fn unrelated_cursor_mutation_or_changed_held_count_never_refreshes_stale_proof()
-> Result<(), String> {
    for held_changes in [false, true] {
        let (mut owner, mut progress) = fixture(!held_changes, false)?;
        start(&mut owner, &mut progress)?;
        let original = progress.attempt().ok_or("attempt")?;
        if !held_changes {
            owner
                .prepare_inventory(InventoryAction::Click {
                    slot: 1,
                    button: ClickButton::Left,
                })
                .map_err(show)?
                .commit();
        }
        tick(&mut owner)?;
        let intent = owner.pickup_intent(1).map_err(show)?;
        owner
            .prepare_resource_pickup_with_mining(&mut progress, intent)
            .map_err(show)?
            .commit();
        assert_eq!(progress.attempt(), Some(original));
        assert_ne!(
            owner.actor().map_err(show)?.revision,
            original.custody().actor_revision
        );
        for _ in 0..4 {
            tick(&mut owner)?;
        }
        let before = physical(&owner)?;
        let intent = owner.harvest_intent(2, TARGET).map_err(show)?;
        assert!(
            owner
                .prepare_resource_harvest(&mut progress, intent)
                .is_err()
        );
        assert_eq!(physical(&owner)?, before);
    }
    Ok(())
}

#[test]
fn full_delayed_wrong_actor_selection_cancel_and_world_changes_cannot_mint_proof()
-> Result<(), String> {
    let (mut owner, mut progress) = fixture(true, true)?;
    start(&mut owner, &mut progress)?;
    let attempt = progress.attempt();
    let before = physical(&owner)?;
    let intent = owner.pickup_intent(1).map_err(show)?;
    assert!(
        owner
            .prepare_resource_pickup_with_mining(&mut progress, intent)
            .is_err()
    );
    assert_eq!(physical(&owner)?, before);
    assert_eq!(progress.attempt(), attempt);
    tick(&mut owner)?;
    let before = physical(&owner)?;
    let intent = owner.pickup_intent(1).map_err(show)?;
    assert!(
        owner
            .prepare_resource_pickup_with_mining(&mut progress, intent)
            .is_err()
    );
    assert_eq!(physical(&owner)?, before);
    assert_eq!(progress.attempt(), attempt);
    for mode in 0..5 {
        let (mut owner, mut progress) = fixture(true, false)?;
        start(&mut owner, &mut progress)?;
        let original = progress.attempt();
        match mode {
            0 => {
                let (mut foreign, mut other) = fixture(true, false)?;
                start(&mut foreign, &mut other)?;
                progress = other;
            }
            1 => {
                progress.select_slot(1).map_err(show)?;
                progress.select_slot(0).map_err(show)?;
            }
            2 => progress.cancel(),
            3 => {
                let actor = owner.actor().map_err(show)?.revision;
                let world = owner.editor().revision();
                owner
                    .prepare_resource_placement(
                        actor,
                        world,
                        BlockPos { x: 9, y: 1, z: 9 },
                        BlockState(2),
                        1,
                    )
                    .map_err(show)?
                    .commit();
            }
            _ => {
                for _ in 0..2 {
                    let actor = owner.actor().map_err(show)?.revision;
                    let world = owner.editor().revision();
                    let next = owner.motion_tick().ok_or("motion")? + 1;
                    owner
                        .prepare_motion_step(actor, world, next, [0.3, 0.0], 256)
                        .map_err(show)?
                        .commit();
                }
            }
        }
        let before_attempt = progress.attempt();
        tick(&mut owner)?;
        let intent = owner.pickup_intent(1).map_err(show)?;
        owner
            .prepare_resource_pickup_with_mining(&mut progress, intent)
            .map_err(show)?
            .commit();
        assert_eq!(progress.attempt(), before_attempt);
        if mode == 3 {
            assert_eq!(progress.attempt(), original);
        }
        let before = physical(&owner)?;
        let intent = owner.harvest_intent(2, TARGET).map_err(show)?;
        assert!(
            owner
                .prepare_resource_harvest(&mut progress, intent)
                .is_err()
        );
        assert_eq!(physical(&owner)?, before);
    }
    Ok(())
}
