//! Focused tests for extended `ILRG v3` persistence, stack wear invariants,
//! `be_type = 2` disambiguation, and `AsyncRegionWriter` transient error recovery.

use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_storage::{
    actors::{StoredStack, StoredToolWear},
    host::async_region::{AsyncRegionError, AsyncRegionWriter},
    host::region::{RegionStore, RegionStoreError},
    region_checkpoint::{
        BLOCK_ENTITY_TYPE_CHEST, BLOCK_ENTITY_TYPE_TRAPPED_CHEST, BlockEntityDisambiguationV3,
        REGION_CHEST_SLOTS, REGION_INVENTORY_SLOTS, RegionCheckpointError, RegionCheckpointV1,
        RegionCheckpointV2, RegionCheckpointV3, StoredBlockEntityRecord, StoredBrewingBottleV3,
        StoredBrewingStandV3, StoredChestV3, StoredContainerKind, StoredContainerRecord,
        StoredDragonFightV3, StoredDragonRespawnV3, StoredDragonStateV3, StoredEndGatewayV3,
        StoredEntityInstanceV3, StoredEntityKindV3, StoredEntityRecord, StoredFluidTickV3,
        StoredFurnaceV3, StoredMovingPistonV3, StoredRedstoneBlockEventV3, StoredRedstoneStateV3,
        StoredRedstoneTickV3, StoredRegionGround, StoredRegionGroundItem, StoredRegionLedger,
        StoredScheduledTickV3, StoredStackV3, StoredTickKindV3, StoredTorchToggleV3,
        StoredWeatherV3, decode_region_checkpoint_v3_or_upgrade, disambiguate_block_entity_v3,
        encode_region_checkpoint_v2, encode_region_checkpoint_v3, parse_furnace_block_entity_nbt,
    },
};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Result<Self, String> {
        let base = fs::canonicalize(std::env::temp_dir()).map_err(|e| e.to_string())?;
        for _ in 0..32 {
            let candidate = base.join(format!(
                "ironleaf-v3-test-{label}-{}-{}",
                std::process::id(),
                NEXT_ID.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&candidate) {
                Ok(()) => return Ok(Self(candidate)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.to_string()),
            }
        }
        Err("exhausted temp dir attempts".to_owned())
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn base_v1(generation: u64) -> RegionCheckpointV1 {
    RegionCheckpointV1 {
        generation,
        seed: 987_654_321,
        center: ChunkPos { x: 0, z: 0 },
        world_revision: generation * 10,
        player_uuid: [0x12; 16],
        actor_position: BlockPos { x: 4, y: 65, z: 4 },
        selected_slot: 0,
        rotation: [0.0, 0.0],
        motion: None,
        inventory_max_count: 64,
        slots: [None; REGION_INVENTORY_SLOTS],
        cursor: None,
        ground: StoredRegionGround {
            revision: 1,
            tick: 10,
            next_id: 1,
            entries: Vec::new(),
        },
        ledger: StoredRegionLedger {
            material_state: 1,
            resource_item: 1,
            resource_stack_limit: 64,
            tool_item: 2,
            tool_durability: 59,
            revision: 1,
            material_budget: 0,
            destroyed_material: 0,
            tool_budget: 0,
            spent_wear: 0,
            broken_tools: 0,
            issued_wear: 0,
            broken_wear: 0,
        },
        block_deltas: vec![(BlockPos { x: 1, y: 64, z: 1 }, BlockState(5))],
    }
}

#[test]
fn async_writer_recovers_after_transient_validation_error_and_saves_worn_v3_stacks()
-> Result<(), String> {
    let dir = TempDir::new("async-v3-recovery")?;
    let (writer, loaded) =
        AsyncRegionWriter::open_v3(&dir.0, |b| b.0, |i| i).map_err(|e| format!("{e:?}"))?;
    assert!(loaded.is_none());

    let mut cp1 = RegionCheckpointV3::from_v1(&base_v1(1), |b| b.0, |i| i);
    cp1.players[0].slots[0] = Some(StoredStackV3 {
        item: 101,
        count: 1,
        wear: Some(StoredToolWear {
            damage: 59,
            maximum: 59,
        }),
        components_payload: vec![0x01],
    });
    cp1.players[0].slots[1] = Some(StoredStackV3 {
        item: 102,
        count: 99,
        wear: Some(StoredToolWear {
            damage: 5,
            maximum: 1,
        }),
        components_payload: Vec::new(),
    });
    writer
        .enqueue_v3(cp1.clone())
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(writer.flush().map_err(|e| format!("{e:?}"))?, 1);

    // Enqueue a transiently invalid snapshot (unsorted deltas).
    let mut bad_cp2 = cp1.clone();
    bad_cp2.generation = 2;
    bad_cp2.dimensions[0].block_deltas = vec![
        (BlockPos { x: 8, y: 64, z: 0 }, 1),
        (BlockPos { x: 2, y: 64, z: 0 }, 1),
    ];
    writer.enqueue_v3(bad_cp2).map_err(|e| format!("{e:?}"))?;
    let flush_res = writer.flush();
    assert!(matches!(
        flush_res,
        Err(AsyncRegionError::Store(ref err))
            if matches!(**err, RegionStoreError::Codec(RegionCheckpointError::UnsortedBlockDeltas))
    ));
    assert!(writer.poll_error().is_err());
    writer.poll_fatal_error().map_err(|e| format!("{e:?}"))?;

    // Subsequent valid V3 checkpoint still succeeds and persists durably.
    let mut cp3 = cp1;
    cp3.generation = 3;
    cp3.weather = StoredWeatherV3 {
        clear_weather_time: 0,
        rain_time: 1200,
        thunder_time: 600,
        raining: true,
        thundering: true,
        rain_level: 0.75,
        thunder_level: 0.5,
    };
    writer
        .enqueue_v3(cp3.clone())
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(writer.flush().map_err(|e| format!("{e:?}"))?, 3);
    writer.shutdown().map_err(|e| format!("{e:?}"))?;

    let (store, reopened) =
        RegionStore::load_v3_or_upgrade(&dir.0, |b| b.0, |i| i).map_err(|e| format!("{e:?}"))?;
    assert_eq!(store.current_generation(), 3);
    assert_eq!(reopened.as_ref(), Some(&cp3));
    Ok(())
}

#[test]
fn v2_upgrade_and_full_v3_containers_gateways_dragon_and_ticks_roundtrip() -> Result<(), String> {
    let mut v2 = RegionCheckpointV2::from_v1(&base_v1(4));
    v2.containers.push(StoredContainerRecord {
        position: BlockPos { x: 2, y: 64, z: 2 },
        kind: StoredContainerKind::Chest,
        burn_time: 0,
        cook_time: 0,
        slots: vec![Some(StoredStack {
            item: 17,
            count: 32,
            wear: None,
        })],
    });
    v2.containers.push(StoredContainerRecord {
        position: BlockPos { x: 3, y: 64, z: 2 },
        kind: StoredContainerKind::Furnace,
        burn_time: 200,
        cook_time: 80,
        slots: vec![
            Some(StoredStack {
                item: 15,
                count: 4,
                wear: None,
            }),
            None,
            None,
        ],
    });
    let v2_bytes = encode_region_checkpoint_v2(&v2).map_err(|e| format!("{e:?}"))?;
    let mut v3 = decode_region_checkpoint_v3_or_upgrade(&v2_bytes, |b| b.0, |i| i)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(v3.dimensions[0].chest_slots.len(), 1);
    assert_eq!(v3.dimensions[0].furnaces.len(), 1);
    assert_eq!(
        v3.dimensions[0].chest_slots[0].be_type,
        BLOCK_ENTITY_TYPE_CHEST
    );

    // Add trapped_chest alongside legacy ILC2 be_type=2 furnace record to verify disambiguation.
    let legacy_ilc2_furnace = StoredBlockEntityRecord {
        pos: BlockPos {
            x: 10,
            y: 64,
            z: 10,
        },
        be_type: 2,
        nbt_payload: vec![b'I', b'L', b'C', b'2', 1, 0, 0, 0, 0, 0, 0],
    };
    let real_trapped = StoredBlockEntityRecord {
        pos: BlockPos {
            x: 11,
            y: 64,
            z: 10,
        },
        be_type: BLOCK_ENTITY_TYPE_TRAPPED_CHEST,
        nbt_payload: vec![0x0a, 0x00],
    };
    assert_eq!(
        disambiguate_block_entity_v3(&legacy_ilc2_furnace),
        BlockEntityDisambiguationV3::Furnace
    );
    assert_eq!(
        disambiguate_block_entity_v3(&real_trapped),
        BlockEntityDisambiguationV3::TrappedChest
    );

    v3.generation = 5;
    v3.dragon_fight = StoredDragonFightV3 {
        dragon_killed: false,
        previously_killed: true,
        exit_portal: BlockPos { x: 0, y: 64, z: 0 },
        gateways: vec![0],
        remaining_gateways: vec![1, 2, 3],
        arena_initialized: true,
        crystals_alive: 10,
        dragon: Some(StoredDragonStateV3 {
            entity_id: 50,
            dragon_uuid: Some([0xAA; 16]),
            phase: 0,
            phase_ticks: 15,
            sitting_damage_received: 0.0,
            flame_cycles: 0,
            death_ticks: 0,
            xp_dropped: 0,
            nearest_crystal_id: Some(51),
            target_player_id: None,
            target_pos: [0.0, 80.0, 0.0],
            patrol_node_index: 2,
            fireball_cooldown: 10,
            flap_time: 0.5,
            rng_state: 42,
        }),
        respawn: Some(StoredDragonRespawnV3 {
            stage: 1,
            stage_ticks: 20,
            pillar_index: 0,
            crystal_ids: [1, 2, 3, 4],
        }),
        boss_uuid: [0xBB; 16],
        boss_progress: 0.9,
        boss_visible: true,
        ticks_since_crystal_scan: 5,
        ticks_since_dragon_seen: 2,
    };

    let dim = &mut v3.dimensions[0];
    dim.furnaces.push(StoredFurnaceV3 {
        pos: BlockPos { x: 4, y: 64, z: 2 },
        input: None,
        fuel: None,
        output: None,
        burn_time: 10,
        burn_duration: 100,
        cook_progress: 5,
        cook_total: 100,
        blast_or_smoker: 2,
    });
    dim.brewing_stands.push(StoredBrewingStandV3 {
        pos: BlockPos { x: 5, y: 64, z: 2 },
        bottles: [
            Some(StoredBrewingBottleV3 {
                item: 373,
                potion: 2,
            }),
            None,
            None,
        ],
        reagent: Some(372),
        fuel_points: 19,
        brew_time: 300,
        last_reagent: Some(372),
    });
    let mut trapped_slots: [Option<StoredStackV3>; REGION_CHEST_SLOTS] =
        core::array::from_fn(|_| None);
    trapped_slots[0] = Some(StoredStackV3::plain(264, 3));
    dim.chest_slots.push(StoredChestV3 {
        pos: BlockPos { x: 6, y: 64, z: 2 },
        be_type: BLOCK_ENTITY_TYPE_TRAPPED_CHEST,
        slots: trapped_slots,
    });
    dim.end_gateways.push(StoredEndGatewayV3 {
        pos: BlockPos { x: 96, y: 75, z: 0 },
        exit_portal: Some(BlockPos {
            x: 1024,
            y: 75,
            z: 0,
        }),
        exact_teleport: false,
        age: 1200,
        teleport_cooldown: 40,
    });
    dim.scheduled_ticks.push(StoredScheduledTickV3 {
        trigger_tick: 100,
        priority: 0,
        sequence: 1,
        pos: BlockPos { x: 1, y: 64, z: 1 },
        kind: StoredTickKindV3::FallingBlock,
    });
    dim.fluid_ticks.push(StoredFluidTickV3 {
        trigger_tick: 105,
        pos: BlockPos { x: 2, y: 64, z: 1 },
        fluid_id: 1,
        priority: -1,
    });
    dim.redstone = StoredRedstoneStateV3 {
        current_tick: 99,
        pending_ticks: vec![StoredRedstoneTickV3 {
            target_tick: 101,
            priority: -1,
            seq: 2,
            pos: BlockPos { x: 3, y: 64, z: 1 },
            block_id: 55,
        }],
        pending_block_events: vec![StoredRedstoneBlockEventV3 {
            pos: BlockPos { x: 4, y: 64, z: 1 },
            block_id: 33,
            event_id: 0,
            param: 1,
        }],
        torch_toggles: vec![StoredTorchToggleV3 {
            pos: BlockPos { x: 5, y: 64, z: 1 },
            when: 90,
        }],
        comparator_outputs: vec![(BlockPos { x: 6, y: 64, z: 1 }, 7)],
        hopper_cooldowns: vec![(BlockPos { x: 7, y: 64, z: 1 }, 4)],
        moving_pistons: vec![StoredMovingPistonV3 {
            pos: BlockPos { x: 8, y: 64, z: 1 },
            moved_state: 1,
            direction: 2,
            extending: true,
            is_source_piston: true,
            progress: 0.5,
        }],
    };
    dim.entities.push(StoredEntityRecord {
        type_id: 148,
        uuid: [0xCC; 16],
        position: [1.5, 65.0, 1.5],
        velocity: [0.0, 0.0, 0.0],
        rotation: [0.0, 0.0],
        health: 20.0,
        payload: Vec::new(),
        instance: Some(StoredEntityInstanceV3 {
            entity_id: 1,
            head_yaw: 0.0,
            max_health: 20.0,
            on_ground: true,
            horizontal_collision: false,
            vertical_collision: false,
            in_water: false,
            in_lava: false,
            air_ticks: 300,
            fire_ticks: 0,
            frozen_ticks: 0,
            invulnerable_ticks: 0,
            fall_distance: 0.0,
            age_ticks: 10,
            no_gravity: false,
            silent: false,
            riding_entity_id: None,
            passenger_ids: Vec::new(),
            pose: 0,
            custom_name: Some("Trader".to_owned()),
        }),
        kind: Some(StoredEntityKindV3::XpOrb { value: 25 }),
    });

    let encoded = encode_region_checkpoint_v3(&v3).map_err(|e| format!("{e:?}"))?;
    let decoded = decode_region_checkpoint_v3_or_upgrade(&encoded, |b| b.0, |i| i)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(decoded, v3);
    Ok(())
}

#[test]
fn region_store_roundtrips_v2_furnace_mc263_nbt_and_nonempty_ticks_redstone_ground()
-> Result<(), String> {
    let dir = TempDir::new("v3-ticks-redstone-ground")?;

    let mut v2 = RegionCheckpointV2::from_v1(&base_v1(1));
    v2.containers.push(StoredContainerRecord {
        position: BlockPos { x: 3, y: 64, z: 2 },
        kind: StoredContainerKind::Furnace,
        burn_time: 400,
        cook_time: 120,
        slots: vec![
            Some(StoredStack {
                item: 15,
                count: 2,
                wear: None,
            }),
            Some(StoredStack {
                item: 263,
                count: 1,
                wear: None,
            }),
            None,
        ],
    });
    v2.ground = StoredRegionGround {
        revision: 7,
        tick: 500,
        next_id: 20,
        entries: vec![StoredRegionGroundItem {
            id: 19,
            position: BlockPos { x: 5, y: 65, z: 5 },
            stack: StoredStack {
                item: 4,
                count: 12,
                wear: None,
            },
            available_at: 515,
        }],
    };
    let (mut store, loaded) =
        RegionStore::load_v2_or_upgrade(&dir.0).map_err(|e| format!("{e:?}"))?;
    assert!(loaded.is_none());
    store.commit_v2(&v2).map_err(|e| format!("{e:?}"))?;
    drop(store);

    let (mut v3_store, upgraded) =
        RegionStore::load_v3_or_upgrade(&dir.0, |b| b.0, |i| i).map_err(|e| format!("{e:?}"))?;
    let mut v3 = upgraded.ok_or("expected upgraded V2 checkpoint")?;
    assert_eq!(v3.dimensions[0].block_entities.len(), 1);
    let parsed_furnace =
        parse_furnace_block_entity_nbt(&v3.dimensions[0].block_entities[0].nbt_payload)
            .ok_or("expected MC 26.3 furnace NBT payload")?;
    assert_eq!(parsed_furnace.lit_time_remaining, 400);
    assert_eq!(parsed_furnace.lit_total_time, 400);
    assert_eq!(parsed_furnace.cooking_time_spent, 120);
    assert_eq!(parsed_furnace.cooking_total_time, 200);
    assert_eq!(parsed_furnace.speed_multiplier, 1.0);
    assert!(parsed_furnace.has_recipes_used);
    assert_eq!(v3.dimensions[0].ground, v2.ground);

    v3.generation = 2;
    let dim = &mut v3.dimensions[0];
    dim.ground.entries.push(StoredRegionGroundItem {
        id: 20,
        position: BlockPos { x: 6, y: 65, z: 5 },
        stack: StoredStack {
            item: 278,
            count: 1,
            wear: Some(StoredToolWear {
                damage: 45,
                maximum: 1561,
            }),
        },
        available_at: 530,
    });
    dim.ground.next_id = 21;
    dim.scheduled_ticks.push(StoredScheduledTickV3 {
        trigger_tick: 510,
        priority: -2,
        sequence: 1,
        pos: BlockPos { x: 1, y: 64, z: 1 },
        kind: StoredTickKindV3::Block,
    });
    dim.scheduled_ticks.push(StoredScheduledTickV3 {
        trigger_tick: 512,
        priority: 0,
        sequence: 2,
        pos: BlockPos { x: 2, y: 64, z: 1 },
        kind: StoredTickKindV3::Redstone,
    });
    dim.scheduled_ticks.push(StoredScheduledTickV3 {
        trigger_tick: 514,
        priority: 1,
        sequence: 3,
        pos: BlockPos { x: 3, y: 64, z: 1 },
        kind: StoredTickKindV3::Fire,
    });
    dim.fluid_ticks.push(StoredFluidTickV3 {
        trigger_tick: 520,
        pos: BlockPos { x: 4, y: 64, z: 1 },
        fluid_id: 2,
        priority: -1,
    });
    dim.redstone = StoredRedstoneStateV3 {
        current_tick: 500,
        pending_ticks: vec![StoredRedstoneTickV3 {
            target_tick: 502,
            priority: -1,
            seq: 9,
            pos: BlockPos { x: 5, y: 64, z: 1 },
            block_id: 76,
        }],
        pending_block_events: vec![StoredRedstoneBlockEventV3 {
            pos: BlockPos { x: 6, y: 64, z: 1 },
            block_id: 29,
            event_id: 0,
            param: 3,
        }],
        torch_toggles: vec![StoredTorchToggleV3 {
            pos: BlockPos { x: 7, y: 64, z: 1 },
            when: 498,
        }],
        comparator_outputs: vec![(BlockPos { x: 8, y: 64, z: 1 }, 14)],
        hopper_cooldowns: vec![(BlockPos { x: 9, y: 64, z: 1 }, 5)],
        moving_pistons: vec![StoredMovingPistonV3 {
            pos: BlockPos { x: 10, y: 64, z: 1 },
            moved_state: 1,
            direction: 4,
            extending: true,
            is_source_piston: false,
            progress: 0.25,
        }],
    };
    v3_store.commit_v3(&v3).map_err(|e| format!("{e:?}"))?;
    drop(v3_store);

    let (reopened_store, reopened) =
        RegionStore::load_v3_or_upgrade(&dir.0, |b| b.0, |i| i).map_err(|e| format!("{e:?}"))?;
    assert_eq!(reopened_store.current_generation(), 2);
    assert_eq!(reopened.as_ref(), Some(&v3));
    Ok(())
}
