//! Public original resource/motion composition tests. Synthetic trusted intervals;
//! no native client, authentication, listener, filesystem or reference execution.
use ironleaf_host::{
    gameplay_slice::{GameplayMapping, GameplaySlice, GameplaySliceLimits, ToolProjection},
    slice::SliceHost,
};
use ironleaf_integration::{
    actors::ActorState,
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::{FractionalSessionParts, ResourceModeConfig},
    mining_harvest::HarvestPolicy,
    mining_progress::MiningTiming,
    mining_resources::{MiningResourceProfile, MiningResources, ResourceView},
    resource_custody::ResourceSessionSnapshot,
};
use ironleaf_java::{gameplay::GameplayLimits, gameplay_inventory::InventoryLimits};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    ground_items::GroundItems,
    inventory::{Inventory, InventorySession, ItemId, Stack, ToolWear},
    player_motion::MotionProfile,
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn fixture() -> Result<GameplaySlice, String> {
    fixture_with_sprint(false)
}
fn fixture_with_sprint(sprint: bool) -> Result<GameplaySlice, String> {
    let mut entries = Vec::new();
    for x in 0..16 {
        for z in 0..16 {
            entries.push((LocalBlockPos { x, y: 0, z }, BlockState(9)));
        }
    }
    entries.push((LocalBlockPos { x: 10, y: 1, z: 8 }, BlockState(9)));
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
    let mut inventory = Inventory::new(41, 41, 64).map_err(show)?;
    inventory
        .set_slot(
            0,
            Some(Stack::tool(
                ItemId(24),
                ToolWear::new(7, 131).map_err(show)?,
            )),
        )
        .map_err(show)?;
    inventory
        .set_slot(1, Some(Stack::new(ItemId(23), 3).map_err(show)?))
        .map_err(show)?;
    let ground = GroundItems::new(8, 128).map_err(show)?;
    let profile =
        MiningResourceProfile::new(BlockState(9), ItemId(23), 64, ItemId(24), 131).map_err(show)?;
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
    let config = ResourceModeConfig::new(
        profile,
        MiningTiming::new(139, 10)
            .and_then(|t| t.with_delayed_completion(199, 14))
            .map_err(show)?,
        HarvestPolicy {
            wear_cost: 1,
            pickup_delay: 2,
            maximum_staged_slots: 41,
            maximum_staged_entries: 512,
        },
        8,
        128,
        2.0,
    )
    .map_err(show)?;
    let host = SliceHost::restore_resource_mode(
        FractionalSessionParts {
            editor,
            actor: ActorState {
                position: BlockPos { x: 8, y: 1, z: 8 },
                inventory,
            },
            cursor: InventorySession::new(),
            motion: Some(ironleaf_sim::player_motion::MotionSnapshot {
                position: [8.5, 1.0, 8.5],
                vertical_velocity: 0.0,
                grounded: true,
                jump_held: false,
                jump_delay: 0,
                controls: ironleaf_sim::ground_locomotion::GroundControls {
                    sprinting: sprint,
                    ..Default::default()
                },
            }),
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
    let mut owner = GameplaySlice::new_resource_motion(
        host,
        GameplayMapping {
            default_state: BlockState(2),
            fill_state: BlockState(9),
            default_id: 0,
            fill_id: 14,
            item: ItemId(23),
            item_id: 62,
        },
        ToolProjection {
            item: ItemId(24),
            item_id: 1037,
            durability: 131,
        },
        GameplaySliceLimits {
            gameplay: GameplayLimits {
                maximum_payload_bytes: 64,
            },
            inventory: InventoryLimits {
                maximum_payload_bytes: 512,
            },
        },
        1,
    )
    .map_err(show)?;
    drain(&mut owner);
    Ok(owner)
}
fn drain(owner: &mut GameplaySlice) -> Vec<i32> {
    std::iter::from_fn(|| owner.pop_output())
        .map(|p| p.id)
        .collect()
}
fn finish(owner: &mut GameplaySlice) -> Result<Vec<i32>, String> {
    let mut packets = drain(owner);
    owner.continue_tick().map_err(show)?;
    packets.extend(drain(owner));
    Ok(packets)
}
fn movement(owner: &mut GameplaySlice, x: f64) -> Result<(), String> {
    let mut bytes = Vec::new();
    for coordinate in [x, 1.0, 8.5] {
        bytes.extend_from_slice(&coordinate.to_be_bytes());
    }
    bytes.push(1);
    owner.trusted_payload(0x1e, &bytes).map_err(show)?;
    Ok(())
}
fn arm(owner: &mut GameplaySlice) -> Result<(), String> {
    let packed = ((10_i64 & 0x3ff_ffff) << 38) | ((8_i64 & 0x3ff_ffff) << 12) | 1;
    for (action, sequence) in [(0, 1), (3, 2)] {
        let mut bytes = vec![action];
        bytes.extend_from_slice(&packed.to_be_bytes());
        bytes.extend([1, sequence]);
        owner.trusted_payload(0x29, &bytes).map_err(show)?;
        drain(owner);
    }
    for next in 1..=14 {
        owner.tick().map_err(show)?;
        finish(owner)?;
        assert_eq!(owner.host().motion_tick(), Some(next));
    }
    Ok(())
}

#[test]
fn one_reserved_interval_completes_after_harvest_and_cannot_be_minted_by_drains_or_packets()
-> Result<(), String> {
    let mut owner = fixture()?;
    for _ in 0..16 {
        assert!(!owner.continue_tick().map_err(show)?);
        assert_eq!(owner.host().motion_tick(), Some(0));
    }
    arm(&mut owner)?;
    movement(&mut owner, 8.7)?;
    owner.tick().map_err(show)?;
    assert!(owner.tick_pending());
    assert_eq!(owner.host().motion_tick(), Some(14));
    assert!(owner.continue_tick().is_err()); // Complete resource output is retained.
    assert!(owner.tick().is_err());
    let before = owner.host().resource_snapshot().map_err(show)?;
    assert!(owner.trusted_payload(0x0c, &[]).is_err()); // Unsupported command grants no tick.
    let packets = finish(&mut owner)?;
    assert_eq!(&packets[..6], &[0, 8, 0x12, 1, 0x65, 0]);
    assert_eq!(owner.host().motion_tick(), Some(15));
    assert_eq!(owner.host().position(), [8.7, 1.0, 8.5]);
    assert!(!owner.tick_pending());
    assert_eq!(
        owner.host().resource_snapshot().map_err(show)?,
        before.map(|mut s| {
            s.ground.tick = 15;
            s
        })
    );
    for _ in 0..16 {
        assert!(drain(&mut owner).is_empty());
        assert!(!owner.continue_tick().map_err(show)?);
    }
    assert_eq!(owner.host().motion_tick(), Some(15));
    movement(&mut owner, 8.9)?;
    owner.tick().map_err(show)?;
    finish(&mut owner)?;
    assert_eq!(owner.host().motion_tick(), Some(16));
    assert_eq!(owner.host().position(), [8.9, 1.0, 8.5]);
    assert!(owner.pending_teleport().is_none());
    assert_eq!(owner.host().ground_items().len(), 1);
    assert_eq!(
        owner.host().actor().map_err(show)?.inventory.slots()[0]
            .and_then(Stack::wear)
            .map(ToolWear::damage),
        Some(8)
    );
    // Two reports with NO intervening trusted interval never grant extra travel.
    movement(&mut owner, 9.1)?;
    movement(&mut owner, 9.3)?;
    assert!(owner.pending_teleport().is_none());
    assert_eq!(owner.host().position(), [8.9, 1.0, 8.5]);
    assert_eq!(owner.host().motion_tick(), Some(16));
    for (tick, x) in [(17, 9.1), (18, 9.3)] {
        owner.tick().map_err(show)?;
        finish(&mut owner)?;
        assert_eq!(owner.host().position(), [x, 1.0, 8.5]);
        assert_eq!(owner.host().motion_tick(), Some(tick));
        assert!(owner.pending_teleport().is_none());
        assert!(!owner.continue_tick().map_err(show)?);
    }
    let before = owner.host().motion_snapshot();
    let resources = owner.host().resource_snapshot().map_err(show)?;
    let inventory = owner.host().actor().map_err(show)?.inventory.clone();
    movement(&mut owner, 9.8)?; // Still beyond the original walking allowance.
    assert!(owner.pending_teleport().is_some());
    assert_eq!(owner.host().motion_snapshot(), before);
    assert_eq!(owner.host().motion_tick(), Some(18));
    assert_eq!(owner.host().resource_snapshot().map_err(show)?, resources);
    assert_eq!(owner.host().actor().map_err(show)?.inventory, &inventory);
    Ok(())
}

#[test]
fn handback_during_backpressure_retains_one_committed_harvest_and_no_clock_refill()
-> Result<(), String> {
    let mut owner = fixture()?;
    arm(&mut owner)?;
    movement(&mut owner, 8.7)?;
    owner.tick().map_err(show)?;
    assert!(owner.tick_pending());
    let before = owner
        .host()
        .resource_snapshot()
        .map_err(show)?
        .ok_or("resources")?;
    assert_eq!(before.ground.tick, 14);
    assert_eq!(before.ledger.spent_wear, 8);
    assert_eq!(owner.host().ground_items().len(), 1);
    // Terminal transfer can occur before output/continuation. The existing
    // physical custody is retained; no transient token becomes a restored tick.
    let parts = owner.into_session_parts().map_err(show)?;
    assert_eq!(parts.resources.ok_or("resources")?, before);
    assert_eq!(
        parts.actor.inventory.slots()[0]
            .and_then(Stack::wear)
            .map(ToolWear::damage),
        Some(8)
    );
    assert_eq!(parts.motion.ok_or("motion")?.position, [8.5, 1.0, 8.5]);
    assert_eq!(
        parts
            .editor
            .block(BlockPos { x: 10, y: 1, z: 8 })
            .map_err(show)?,
        BlockState(2)
    );
    Ok(())
}

#[test]
fn flat_walk_and_sprint_keep_one_bounded_step_per_trusted_interval() -> Result<(), String> {
    for sprint in [false, true] {
        let mut owner = fixture_with_sprint(sprint)?;
        let mut interval = 0;
        let distance = if sprint { 0.4 } else { 0.2 };
        for _ in 0..8 {
            for x in [8.5 + distance, 8.5] {
                movement(&mut owner, x)?;
                assert_eq!(owner.host().motion_tick(), Some(interval));
                owner.tick().map_err(show)?;
                finish(&mut owner)?;
                interval += 1;
                assert_eq!(owner.host().position(), [x, 1.0, 8.5]);
                assert_eq!(owner.host().motion_tick(), Some(interval));
                assert!(owner.pending_teleport().is_none());
                assert!(!owner.continue_tick().map_err(show)?);
            }
        }
        let before = owner.host().motion_snapshot();
        // Walk (0.35) refuses a 0.50-block step; sprint (0.62) permits 0.57-block sprint-jump
        // while still refusing a 0.70-block step.
        let too_far = if sprint { 9.2 } else { 9.0 };
        movement(&mut owner, too_far)?;
        assert!(owner.pending_teleport().is_some());
        assert_eq!(owner.host().motion_snapshot(), before);
        assert_eq!(owner.host().motion_tick(), Some(interval));
    }
    Ok(())
}

#[test]
fn sprint_jump_allows_057_horizontal_step_without_rubber_band() -> Result<(), String> {
    let mut owner = fixture_with_sprint(true)?;
    movement(&mut owner, 9.07)?;
    assert!(owner.pending_teleport().is_none());
    owner.tick().map_err(show)?;
    finish(&mut owner)?;
    assert!(owner.pending_teleport().is_none());
    assert_eq!(owner.host().position(), [9.07, 1.0, 8.5]);
    Ok(())
}
