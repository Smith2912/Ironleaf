//! Original inactive conversion acceptance; no native packet or disk claims.
use ironleaf_integration::{
    actors::ActorState,
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::{
        ControlledAction, ControlledMenuContext, ControlledMiningRules, ControlledRequest,
        ControlledSurvivalConfig, FractionalSurvival,
    },
    mining_progress::{MiningProgress, MiningTiming},
    survival_resources::{MaterialUnits, SurvivalResourceProfile, SurvivalResourceSnapshot},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_playtest_host::survival_bridge::{
    BridgeError, BridgeLimits, BridgePolicy, CaptureFence, ExternalGeneration, TrustedBridgeInput,
    capture_encoded, restore_record,
};
use ironleaf_sim::{
    crafting::{RecipeRules, SurvivalItems},
    crafting_grid::OwnedTableInputs,
    ground_items::GroundItemsSnapshot,
    inventory::{ClickButton, Inventory, InventoryAction, InventorySession, ItemId, Stack},
    player_motion::{MotionProfile, MotionSnapshot},
};
use ironleaf_storage::{
    actors::{ActorRecordLimits, StoredStack},
    playable::PlayableLimits,
    survival_record::{
        SurvivalLimits, SurvivalRecord, decode_survival_record_for, encode_survival_record,
        validate_survival_record,
    },
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos, snapshot::SnapshotLimits};
const WORLD: [u8; 16] = [1; 16];

#[test]
fn trusted_vertical_context_refuses_an_otherwise_well_formed_candidate_actor() -> Result<(), String>
{
    let owner = rich_progression()?;
    let policy = policy()?;
    let (_, mut record) = capture(&owner, &policy)?;
    record.playable.actors.entries[0].position.y = 16;
    validate_survival_record(&record, limits().record).map_err(show)?;
    let before = record.clone();
    assert!(matches!(
        restore_record(
            &record,
            &policy,
            ExternalGeneration::new(7, 7).map_err(show)?,
            limits(),
            None
        ),
        Err(BridgeError::Context)
    ));
    assert_eq!(record, before);
    Ok(())
}

#[test]
fn actual_uncollected_drop_keeps_id_stack_position_availability_and_can_be_picked_up_after_restore()
-> Result<(), String> {
    let mut owner = fresh()?;
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    owner
        .prepare_controlled_start(&mut progress, 1, LOGS[0])
        .map_err(show)?
        .commit()
        .map_err(show)?;
    for tick in 1..=2 {
        owner.prepare_controlled_tick(tick).map_err(show)?.commit();
    }
    owner
        .prepare_controlled_harvest(
            &mut progress,
            owner.controlled_request().map_err(show)?,
            Some(2),
            LOGS[0],
        )
        .map_err(show)?
        .commit();
    let policy = policy()?;
    let (_, record) = capture(&owner, &policy)?;
    assert_eq!(record.ground.entries.len(), 1);
    let drop = record.ground.entries[0];
    assert_eq!(drop.id, 1);
    assert_eq!(drop.position, LOGS[0]);
    assert_eq!(drop.available_at, 2);
    assert_eq!(drop.stack.item, items().log.0);
    assert_eq!(drop.stack.count, 1);
    assert_eq!(record.ground.next_id, 2);
    let mut restored = restore_record(
        &record,
        &policy,
        ExternalGeneration::new(7, 7).map_err(show)?,
        limits(),
        None,
    )
    .map_err(show)?;
    assert_eq!(physical(&restored)?, physical(&owner)?);
    let mut progress = restored.controlled_mining_progress().map_err(show)?;
    restored
        .prepare_controlled_pickup(
            &mut progress,
            restored.controlled_request().map_err(show)?,
            1,
        )
        .map_err(show)?
        .commit();
    assert_eq!(
        restored.actor().map_err(show)?.inventory.slots()[0].map(Stack::count),
        Some(1)
    );
    assert_eq!(
        restored
            .borrow_controlled_snapshot()
            .map_err(show)?
            .ground()
            .next_id(),
        2
    );
    Ok(())
}
#[test]
fn geometry_failure_after_private_restore_allocation_retains_the_original_record()
-> Result<(), String> {
    let owner = rich_progression()?;
    let policy = policy()?;
    let (_, mut record) = capture(&owner, &policy)?;
    record.playable.actors.entries[0].position = pos(8, 1, 9); // Inside the actual table.
    validate_survival_record(&record, limits().record).map_err(show)?;
    let before = record.clone();
    assert!(matches!(
        restore_record(
            &record,
            &policy,
            ExternalGeneration::new(7, 7).map_err(show)?,
            limits(),
            None
        ),
        Err(BridgeError::Authority(_))
    ));
    assert_eq!(record, before);
    Ok(())
}
const IDENTITY: [u8; 16] = [2; 16];
const RULES: [u8; 16] = [3; 16];
fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn pos(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos { x, y, z }
}
fn items() -> SurvivalItems {
    SurvivalItems {
        log: ItemId(101),
        planks: ItemId(102),
        stick: ItemId(103),
        table: ItemId(104),
        cobblestone: ItemId(105),
        wooden_pickaxe: ItemId(106),
        stone_pickaxe: ItemId(107),
    }
}
fn context() -> FlatContext {
    FlatContext {
        dimension_id: 0,
        biome_id: 0,
        minimum_y: 0,
        maximum_y: 15,
    }
}
fn config() -> Result<ControlledSurvivalConfig, String> {
    Ok(ControlledSurvivalConfig::new(
        SurvivalResourceProfile::new(
            items(),
            [
                BlockState(0),
                BlockState(10),
                BlockState(11),
                BlockState(12),
                BlockState(13),
                BlockState(14),
            ],
            RecipeRules::new(11, 19, 23).map_err(show)?,
            64,
        )
        .map_err(show)?
        .with_protected_solid(BlockState(99))
        .map_err(show)?,
    )
    .with_mining(ControlledMiningRules {
        log: MiningTiming::new(2, 2).map_err(show)?,
        wooden_stone: MiningTiming::new(9, 3).map_err(show)?,
        stone_stone: MiningTiming::new(9, 2).map_err(show)?,
        pickup_delay: 0,
    }))
}
fn protected() -> Vec<(LocalBlockPos, BlockState)> {
    let mut cells = Vec::new();
    for x in 0..16 {
        for z in 0..16 {
            cells.push((LocalBlockPos { x, y: 0, z }, BlockState(99)));
        }
    }
    cells
}
fn policy() -> Result<BridgePolicy, String> {
    BridgePolicy::new(
        TrustedBridgeInput {
            world_id: WORLD,
            identity: IDENTITY,
            rule_binding: RULES,
            config: config()?,
            context: context(),
            chunk: ChunkPos { x: 0, z: 0 },
            source_budget: MaterialUnits { wood: 24, stone: 4 },
        },
        &protected(),
    )
    .map_err(show)
}
fn limits() -> BridgeLimits {
    BridgeLimits {
        record: SurvivalLimits {
            maximum_bytes: 1_048_576,
            maximum_ground_items: 256,
            maximum_tool_durability: 23,
            playable: PlayableLimits {
                maximum_bytes: 1_048_576,
                maximum_identities: 1,
                world: SnapshotLimits {
                    maximum_bytes: 1_048_576,
                    maximum_entries: 4096,
                },
                actors: ActorRecordLimits {
                    maximum_bytes: 1_048_576,
                    maximum_actors: 1,
                    maximum_slots_per_actor: 42,
                    maximum_total_slots: 42,
                },
            },
        },
        capture_entries: 4096,
    }
}
const LOGS: [BlockPos; 3] = [
    BlockPos { x: 7, y: 1, z: 8 },
    BlockPos { x: 8, y: 1, z: 7 },
    BlockPos { x: 9, y: 1, z: 8 },
];
const STONE: [BlockPos; 4] = [
    BlockPos { x: 7, y: 1, z: 7 },
    BlockPos { x: 9, y: 1, z: 7 },
    BlockPos { x: 7, y: 1, z: 9 },
    BlockPos { x: 9, y: 1, z: 9 },
];
fn fresh() -> Result<FractionalSurvival, String> {
    let mut entries = protected();
    for (cells, state) in [(&LOGS[..], BlockState(10)), (&STONE[..], BlockState(11))] {
        for p in cells {
            entries.push((
                LocalBlockPos {
                    x: p.x as u8,
                    y: p.y,
                    z: p.z as u8,
                },
                state,
            ));
        }
    }
    entries.sort_by_key(|v| (v.0.x, v.0.y, v.0.z));
    let editor = ChunkEditor::new(
        ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: BlockState(0),
            entries,
        },
        4096,
    )
    .map_err(show)?;
    FractionalSurvival::new_controlled(
        editor,
        ActorState {
            position: pos(8, 1, 8),
            inventory: Inventory::new(41, 41, 64).map_err(show)?,
        },
        context(),
        config()?,
    )
    .map_err(show)
}
fn action(owner: &mut FractionalSurvival, action: ControlledAction) -> Result<(), String> {
    owner
        .prepare_controlled_inventory(owner.controlled_request().map_err(show)?, action)
        .map_err(show)?
        .commit();
    Ok(())
}
fn click(owner: &mut FractionalSurvival, slot: usize, right: bool) -> Result<(), String> {
    action(
        owner,
        ControlledAction::Inventory(InventoryAction::Click {
            slot,
            button: if right {
                ClickButton::Right
            } else {
                ClickButton::Left
            },
        }),
    )
}
fn harvest(
    owner: &mut FractionalSurvival,
    progress: &mut MiningProgress,
    sequence: &mut i32,
    target: BlockPos,
    duration: u64,
) -> Result<(), String> {
    *sequence += 1;
    owner
        .prepare_controlled_start(progress, *sequence, target)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    for _ in 0..duration {
        owner
            .prepare_controlled_tick(owner.controlled_tick().map_err(show)? + 1)
            .map_err(show)?
            .commit();
    }
    *sequence += 1;
    owner
        .prepare_controlled_harvest(
            progress,
            owner.controlled_request().map_err(show)?,
            Some(*sequence),
            target,
        )
        .map_err(show)?
        .commit();
    let id = owner
        .controlled_ground()
        .map_err(show)?
        .last()
        .ok_or("drop")?
        .id;
    owner
        .prepare_controlled_pickup(progress, owner.controlled_request().map_err(show)?, id)
        .map_err(show)?
        .commit();
    Ok(())
}
fn place(
    owner: &mut FractionalSurvival,
    progress: &mut MiningProgress,
    sequence: &mut i32,
    support: BlockPos,
) -> Result<(), String> {
    *sequence += 1;
    owner
        .prepare_controlled_placement(
            progress,
            owner.controlled_request().map_err(show)?,
            *sequence,
            support,
            1,
            false,
        )
        .map_err(show)?
        .commit();
    Ok(())
}
fn rich_progression() -> Result<FractionalSurvival, String> {
    let mut owner = fresh()?;
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    let mut seq = 0;
    for target in LOGS {
        harvest(&mut owner, &mut progress, &mut seq, target, 2)?;
    }
    click(&mut owner, 0, false)?;
    click(&mut owner, 36, false)?;
    for _ in 0..3 {
        action(&mut owner, ControlledAction::TakeRecipe)?;
    }
    click(&mut owner, 0, false)?;
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[0].map(Stack::count),
        Some(12)
    );
    click(&mut owner, 0, false)?;
    for cell in 36..40 {
        click(&mut owner, cell, true)?;
    }
    click(&mut owner, 0, false)?;
    action(&mut owner, ControlledAction::TakeRecipe)?;
    click(&mut owner, 1, false)?;
    progress.select_slot(1).map_err(show)?;
    place(&mut owner, &mut progress, &mut seq, pos(8, 0, 9))?;
    click(&mut owner, 0, false)?;
    for cell in [36, 38] {
        click(&mut owner, cell, true)?;
    }
    click(&mut owner, 0, false)?;
    action(&mut owner, ControlledAction::TakeRecipe)?;
    click(&mut owner, 2, false)?;
    action(&mut owner, ControlledAction::OpenTable(pos(8, 1, 9)))?;
    click(&mut owner, 0, false)?;
    for cell in [41, 42, 43] {
        click(&mut owner, cell, true)?;
    }
    click(&mut owner, 0, false)?;
    click(&mut owner, 2, false)?;
    for cell in [45, 48] {
        click(&mut owner, cell, true)?;
    }
    click(&mut owner, 2, false)?;
    action(&mut owner, ControlledAction::TakeRecipe)?;
    click(&mut owner, 1, false)?;
    action(&mut owner, ControlledAction::Close)?;
    for target in STONE {
        harvest(&mut owner, &mut progress, &mut seq, target, 3)?;
    }
    action(&mut owner, ControlledAction::OpenTable(pos(8, 1, 9)))?;
    click(&mut owner, 3, false)?;
    for cell in [41, 42, 43] {
        click(&mut owner, cell, true)?;
    }
    click(&mut owner, 3, false)?;
    click(&mut owner, 2, false)?;
    for cell in [45, 48] {
        click(&mut owner, cell, true)?;
    }
    action(&mut owner, ControlledAction::TakeRecipe)?;
    click(&mut owner, 4, false)?;
    action(&mut owner, ControlledAction::Close)?;
    progress.select_slot(3).map_err(show)?;
    place(&mut owner, &mut progress, &mut seq, pos(8, 0, 7))?;
    progress.select_slot(4).map_err(show)?;
    harvest(&mut owner, &mut progress, &mut seq, pos(8, 1, 7), 2)?;
    progress.select_slot(2).map_err(show)?;
    place(&mut owner, &mut progress, &mut seq, pos(8, 0, 7))?;
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[0].map(Stack::count),
        Some(3)
    );
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[1]
            .and_then(Stack::wear)
            .map(|v| v.damage()),
        Some(4)
    );
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[4]
            .and_then(Stack::wear)
            .map(|v| v.damage()),
        Some(1)
    );
    assert_eq!(
        owner.editor().block(pos(8, 0, 7)).map_err(show)?,
        BlockState(99)
    );
    assert_eq!(
        owner.editor().block(pos(8, 1, 7)).map_err(show)?,
        BlockState(12)
    );
    Ok(owner)
}
#[derive(Debug, PartialEq)]
struct Physical {
    position: BlockPos,
    inventory: Inventory,
    cursor: Option<Stack>,
    table: OwnedTableInputs,
    ground: GroundItemsSnapshot,
    resources: SurvivalResourceSnapshot,
    motion: Option<MotionSnapshot>,
    world: ChunkSnapshot,
}
fn physical(owner: &FractionalSurvival) -> Result<Physical, String> {
    let view = owner.borrow_controlled_snapshot().map_err(show)?;
    Ok(Physical {
        position: view.actor().position,
        inventory: view.actor().inventory.clone(),
        cursor: view.menu().cursor(),
        table: view.table().clone(),
        ground: view.ground().try_snapshot().map_err(show)?,
        resources: view.resources(),
        motion: view.motion(),
        world: view.world().capture_projection_source(4096).map_err(show)?,
    })
}
#[derive(Debug, PartialEq)]
struct Live {
    physical: Physical,
    request: ControlledRequest,
    menu: InventorySession,
    fence: CaptureFence,
    actions: u16,
}
fn live(owner: &FractionalSurvival) -> Result<Live, String> {
    Ok(Live {
        physical: physical(owner)?,
        request: owner.controlled_request().map_err(show)?,
        menu: owner
            .borrow_controlled_snapshot()
            .map_err(show)?
            .menu()
            .clone(),
        fence: CaptureFence::observe(&owner.borrow_controlled_snapshot().map_err(show)?),
        actions: owner.accepted_actions(),
    })
}
fn capture(
    owner: &FractionalSurvival,
    p: &BridgePolicy,
) -> Result<(Vec<u8>, SurvivalRecord), String> {
    let view = owner.borrow_controlled_snapshot().map_err(show)?;
    let bytes = capture_encoded(&view, p, CaptureFence::observe(&view), limits()).map_err(show)?;
    let value = decode_survival_record_for(&bytes, limits().record, WORLD, p.stored_profile())
        .map_err(show)?;
    Ok((bytes, value))
}

#[test]
fn same_profile_and_opaque_binding_cannot_mask_different_live_mining_configuration()
-> Result<(), String> {
    let mut owner = rich_progression()?;
    click(&mut owner, 0, false)?;
    click(&mut owner, 36, true)?;
    let expected = config()?;
    let correct = policy()?;
    let before = live(&owner)?;
    let (original_bytes, _) = capture(&owner, &correct)?;
    let mut variants = Vec::new();
    for index in 0..10 {
        let mut rules = ControlledMiningRules {
            log: MiningTiming::new(2, 2).map_err(show)?,
            wooden_stone: MiningTiming::new(9, 3).map_err(show)?,
            stone_stone: MiningTiming::new(9, 2).map_err(show)?,
            pickup_delay: 0,
        };
        match index {
            0 => rules.log = MiningTiming::new(3, 2).map_err(show)?,
            1 => rules.log = MiningTiming::new(2, 3).map_err(show)?,
            2 => rules.log = rules.log.with_delayed_completion(4, 3).map_err(show)?,
            3 => rules.wooden_stone = MiningTiming::new(10, 3).map_err(show)?,
            4 => rules.wooden_stone = MiningTiming::new(9, 4).map_err(show)?,
            5 => {
                rules.wooden_stone = rules
                    .wooden_stone
                    .with_delayed_completion(11, 5)
                    .map_err(show)?
            }
            6 => rules.stone_stone = MiningTiming::new(10, 2).map_err(show)?,
            7 => rules.stone_stone = MiningTiming::new(9, 3).map_err(show)?,
            8 => {
                rules.stone_stone = rules
                    .stone_stone
                    .with_delayed_completion(12, 4)
                    .map_err(show)?
            }
            9 => rules.pickup_delay = 1,
            _ => unreachable!(),
        }
        variants.push(ControlledSurvivalConfig::new(expected.profile()).with_mining(rules));
    }
    variants.push(ControlledSurvivalConfig::new(expected.profile()));
    for (index, different) in variants.into_iter().enumerate() {
        assert_ne!(different, expected, "variant {index}");
        assert_eq!(different.profile(), expected.profile());
        let wrong = BridgePolicy::new(
            TrustedBridgeInput {
                world_id: WORLD,
                identity: IDENTITY,
                rule_binding: RULES, // Deliberately identical opaque ID.
                config: different,
                context: context(),
                chunk: ChunkPos { x: 0, z: 0 },
                source_budget: MaterialUnits { wood: 24, stone: 4 },
            },
            &protected(),
        )
        .map_err(show)?;
        assert_eq!(wrong.stored_profile(), correct.stored_profile());
        {
            let view = owner.borrow_controlled_snapshot().map_err(show)?;
            assert_eq!(view.config(), expected);
            let fence = CaptureFence::observe(&view);
            let mut zero = limits();
            zero.capture_entries = 0;
            // The actual protected floor exceeds the zero capture quota. A
            // config mismatch must win before that fallible consumer work.
            assert!(
                matches!(
                    capture_encoded(&view, &wrong, fence, zero),
                    Err(BridgeError::Profile)
                ),
                "variant {index}: config must refuse before capture quota"
            );
            assert!(
                matches!(
                    capture_encoded(&view, &wrong, fence, limits()),
                    Err(BridgeError::Profile)
                ),
                "variant {index}: mismatch must not produce checkpoint bytes"
            );
            assert!(matches!(
                capture_encoded(&view, &correct, fence, zero),
                Err(BridgeError::Capture(_))
            ));
        }
        assert_eq!(live(&owner)?, before);
        assert_eq!(capture(&owner, &correct)?.0, original_bytes);
        assert_eq!(live(&owner)?, before);
    }
    // The same original request and owner still admit a legitimate operation.
    owner
        .prepare_controlled_inventory(
            before.request,
            ControlledAction::Inventory(InventoryAction::Click {
                slot: 0,
                button: ClickButton::Left,
            }),
        )
        .map_err(show)?
        .commit();
    assert!(owner.cursor().is_none());
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[0].map(Stack::count),
        Some(2)
    );
    let (_, record) = capture(&owner, &correct)?;
    assert_eq!(
        record.playable.actors.entries[0].inventory[0].map(|v| v.count),
        Some(2)
    );
    assert_eq!(
        record.playable.actors.entries[0].inventory[36].map(|v| v.count),
        Some(1)
    );
    Ok(())
}

#[test]
fn live_mining_none_refuses_some_policy_but_matching_none_capture_and_restore_work()
-> Result<(), String> {
    let expected = ControlledSurvivalConfig::new(config()?.profile());
    let parts = rich_progression()?
        .into_controlled_parts()
        .map_err(|_| "parts")?;
    let owner = FractionalSurvival::restore_controlled(parts, context(), expected).map_err(show)?;
    let before = live(&owner)?;
    let correct = BridgePolicy::new(
        TrustedBridgeInput {
            world_id: WORLD,
            identity: IDENTITY,
            rule_binding: RULES,
            config: expected,
            context: context(),
            chunk: ChunkPos { x: 0, z: 0 },
            source_budget: MaterialUnits { wood: 24, stone: 4 },
        },
        &protected(),
    )
    .map_err(show)?;
    let wrong = policy()?;
    assert_eq!(correct.stored_profile(), wrong.stored_profile());
    {
        let view = owner.borrow_controlled_snapshot().map_err(show)?;
        assert_eq!(view.config(), expected);
        let mut zero = limits();
        zero.capture_entries = 0;
        assert!(matches!(
            capture_encoded(&view, &wrong, CaptureFence::observe(&view), zero),
            Err(BridgeError::Profile)
        ));
    }
    assert_eq!(live(&owner)?, before);
    let (_, record) = capture(&owner, &correct)?;
    let restored = restore_record(
        &record,
        &correct,
        ExternalGeneration::new(7, 7).map_err(show)?,
        limits(),
        None,
    )
    .map_err(show)?;
    assert_eq!(
        restored
            .borrow_controlled_snapshot()
            .map_err(show)?
            .config(),
        expected
    );
    assert_eq!(physical(&restored)?, before.physical);
    assert!(restored.controlled_mining_progress().is_err());
    assert_eq!(live(&owner)?, before);
    Ok(())
}

#[test]
fn actual_two_pick_progression_captures_bytes_and_restores_exact_physical_custody()
-> Result<(), String> {
    let mut owner = rich_progression()?;
    let policy = policy()?;
    // Actual remaining planks become both owned player input and actual cursor.
    click(&mut owner, 0, false)?;
    click(&mut owner, 36, true)?;
    let before = live(&owner)?;
    let (bytes, record) = capture(&owner, &policy)?;
    assert_eq!(record.playable.actors.entries[0].slot, 0);
    assert_eq!(record.playable.actors.entries[0].revision, 0);
    assert_eq!(record.playable.identities[0].key, IDENTITY);
    assert_eq!(
        record.playable.actors.entries[0].inventory[36].map(|s| s.count),
        Some(1)
    );
    assert_eq!(
        record.playable.actors.entries[0].inventory[41].map(|s| s.count),
        Some(2)
    );
    assert_eq!(record.ground.next_id, 9);
    assert_eq!(record.ground.tick, 20);
    assert!(record.ground.entries.is_empty());
    assert_eq!(record.ledger.source.wood, 24);
    assert_eq!(record.ledger.source.stone, 4);
    assert_eq!(record.ledger.tools[0].spent_wear, 4);
    assert_eq!(record.ledger.tools[1].spent_wear, 1);
    assert_eq!(
        encode_survival_record(&record, limits().record).map_err(show)?,
        bytes
    );
    assert_eq!(live(&owner)?, before);
    let restored = restore_record(
        &record,
        &policy,
        ExternalGeneration::new(7, 7).map_err(show)?,
        limits(),
        Some(MotionProfile::new(0.42, 0.08, 0.98, 1.2).map_err(show)?),
    )
    .map_err(show)?;
    assert_eq!(physical(&restored)?, before.physical);
    assert!(restored.motion_snapshot().is_none());
    assert_eq!(restored.inventory_session_revision(), 0);
    assert_eq!(restored.actor().map_err(show)?.revision, 0);
    assert_eq!(restored.editor().persisted_generation(), Some(7));
    assert_ne!(restored.controlled_request().map_err(show)?, before.request);
    assert_eq!(live(&owner)?, before);
    Ok(())
}
#[test]
fn actual_capture_and_encode_quota_failures_preserve_source_and_next_legitimate_action()
-> Result<(), String> {
    let mut owner = rich_progression()?;
    let policy = policy()?;
    let before = live(&owner)?;
    {
        let view = owner.borrow_controlled_snapshot().map_err(show)?;
        let fence = CaptureFence::observe(&view);
        let mut small = limits();
        small.capture_entries = 1;
        assert!(matches!(
            capture_encoded(&view, &policy, fence, small),
            Err(BridgeError::Capture(_))
        ));
        let mut bytes = limits();
        bytes.record.maximum_bytes = 500;
        bytes.record.playable.maximum_bytes = 500;
        assert!(matches!(
            capture_encoded(&view, &policy, fence, bytes),
            Err(BridgeError::Record(_))
        ));
        let mut stale = fence;
        stale.actor_revision += 1;
        assert!(matches!(
            capture_encoded(&view, &policy, stale, limits()),
            Err(BridgeError::Fence)
        ));
    }
    assert_eq!(live(&owner)?, before);
    click(&mut owner, 0, true)?;
    assert_eq!(owner.cursor().map(Stack::count), Some(2));
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[0].map(Stack::count),
        Some(1)
    );
    Ok(())
}
#[test]
fn protected_positions_reject_balanced_moved_missing_and_added_cells_without_touching_record()
-> Result<(), String> {
    let owner = rich_progression()?;
    let policy = policy()?;
    let (_, original) = capture(&owner, &policy)?;
    for variant in 0..3 {
        let mut record = original.clone();
        let index = record
            .playable
            .world
            .entries
            .iter()
            .position(|v| v.0 == LocalBlockPos { x: 0, y: 0, z: 0 })
            .ok_or("floor")?;
        match variant {
            0 => record.playable.world.entries[index].0.y = 1,
            1 => {
                record.playable.world.entries.remove(index);
            }
            _ => record
                .playable
                .world
                .entries
                .push((LocalBlockPos { x: 0, y: 1, z: 0 }, BlockState(99))),
        };
        record
            .playable
            .world
            .entries
            .sort_by_key(|v| (v.0.x, v.0.y, v.0.z));
        validate_survival_record(&record, limits().record).map_err(show)?;
        let before = record.clone();
        assert!(matches!(
            restore_record(
                &record,
                &policy,
                ExternalGeneration::new(7, 7).map_err(show)?,
                limits(),
                None
            ),
            Err(BridgeError::ProtectedPositions)
        ));
        assert_eq!(record, before);
    }
    Ok(())
}
#[test]
fn binding_identity_source_dual_grid_and_per_type_wear_failures_retain_borrowed_data()
-> Result<(), String> {
    let mut owner = rich_progression()?;
    click(&mut owner, 0, false)?;
    click(&mut owner, 36, true)?;
    let policy = policy()?;
    let (_, original) = capture(&owner, &policy)?;
    for variant in 0..8 {
        let mut record = original.clone();
        match variant {
            0 => record.playable.identities[0].key = [4; 16],
            1 => record.playable.world_id = [4; 16],
            2 => record.profile.binding = [4; 16],
            3 => {
                record.ledger.source.wood += 1;
                record.playable.actors.entries[0].inventory[10] = Some(StoredStack {
                    item: items().stick.0,
                    count: 1,
                    wear: None,
                });
            }
            4 => {
                record.playable.actors.entries[0].inventory[41]
                    .as_mut()
                    .ok_or("cursor")?
                    .count = 1;
                record.table[0] = Some(StoredStack {
                    item: items().planks.0,
                    count: 1,
                    wear: None,
                });
            }
            5 => {
                record.playable.actors.entries[0].revision = 1;
                record.playable.identities[0].revision = 1;
            }
            6 => {
                record.playable.actors.entries[0].inventory[1]
                    .as_mut()
                    .ok_or("wood tool")?
                    .wear
                    .as_mut()
                    .ok_or("wear")?
                    .damage = 3;
                record.playable.actors.entries[0].inventory[4]
                    .as_mut()
                    .ok_or("stone tool")?
                    .wear
                    .as_mut()
                    .ok_or("wear")?
                    .damage = 2;
            }
            _ => {
                record
                    .playable
                    .world
                    .entries
                    .push((LocalBlockPos { x: 0, y: 1, z: 0 }, BlockState(77)));
                record
                    .playable
                    .world
                    .entries
                    .sort_by_key(|v| (v.0.x, v.0.y, v.0.z));
            }
        }
        let before = record.clone();
        assert!(
            restore_record(
                &record,
                &policy,
                ExternalGeneration::new(7, 7).map_err(show)?,
                limits(),
                None
            )
            .is_err(),
            "variant{variant}"
        );
        assert_eq!(record, before);
    }
    assert!(matches!(
        ExternalGeneration::new(0, 0),
        Err(BridgeError::Generation)
    ));
    assert!(matches!(
        ExternalGeneration::new(7, 6),
        Err(BridgeError::Generation)
    ));
    Ok(())
}
#[test]
fn exact_midair_motion_and_owned_clock_require_explicit_policy_and_no_new_jump_edge()
-> Result<(), String> {
    let policy = policy()?;
    let original = rich_progression()?;
    let (_, record) = capture(&original, &policy)?;
    let mut owner = restore_record(
        &record,
        &policy,
        ExternalGeneration::new(7, 7).map_err(show)?,
        limits(),
        None,
    )
    .map_err(show)?;
    let profile = MotionProfile::new(0.42, 0.08, 0.98, 1.2).map_err(show)?;
    owner.enable_motion(profile).map_err(show)?;
    owner
        .prepare_motion_controls(ironleaf_sim::ground_locomotion::GroundControls {
            jump_requested: true,
            ..Default::default()
        })
        .map_err(show)?
        .commit();
    owner
        .prepare_motion_step(
            owner.actor().map_err(show)?.revision,
            owner.editor().revision(),
            21,
            [0.1, 0.0],
            256,
        )
        .map_err(show)?
        .commit();
    let expected = physical(&owner)?;
    let (_, record) = capture(&owner, &policy)?;
    let before = record.clone();
    assert!(matches!(
        restore_record(
            &record,
            &policy,
            ExternalGeneration::new(8, 8).map_err(show)?,
            limits(),
            None
        ),
        Err(BridgeError::MissingMotionPolicy)
    ));
    assert_eq!(record, before);
    let mut restored = restore_record(
        &record,
        &policy,
        ExternalGeneration::new(8, 8).map_err(show)?,
        limits(),
        Some(profile),
    )
    .map_err(show)?;
    assert_eq!(physical(&restored)?, expected);
    assert_eq!(restored.motion_tick(), Some(21));
    restored
        .prepare_motion_step(
            restored.actor().map_err(show)?.revision,
            restored.editor().revision(),
            22,
            [0.1, 0.0],
            256,
        )
        .map_err(show)?
        .commit();
    assert_eq!(restored.motion_tick(), Some(22));
    assert_eq!(restored.controlled_tick().map_err(show)?, 22);
    Ok(())
}
#[test]
fn retained_table_and_cursor_reopen_as_withdrawal_only_without_recipe_or_old_permission()
-> Result<(), String> {
    let mut owner = rich_progression()?;
    action(&mut owner, ControlledAction::OpenTable(pos(8, 1, 9)))?;
    click(&mut owner, 0, false)?;
    click(&mut owner, 49, true)?;
    let policy = policy()?;
    let expected = physical(&owner)?;
    let old = owner.controlled_request().map_err(show)?;
    let (_, record) = capture(&owner, &policy)?;
    let mut restored = restore_record(
        &record,
        &policy,
        ExternalGeneration::new(7, 7).map_err(show)?,
        limits(),
        None,
    )
    .map_err(show)?;
    assert_eq!(physical(&restored)?, expected);
    assert_eq!(
        restored.controlled_context().map_err(show)?,
        ControlledMenuContext::RetainedTable
    );
    assert!(
        restored
            .controlled_recipe_preview()
            .map_err(show)?
            .is_none()
    );
    assert!(
        restored
            .prepare_controlled_inventory(old, ControlledAction::TakeRecipe)
            .is_err()
    );
    action(&mut restored, ControlledAction::Close)?;
    assert!(restored.controlled_table().map_err(show)?.is_empty());
    assert!(restored.cursor().is_none());
    Ok(())
}
