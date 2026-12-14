//! Snapshot tests use the production encoder and a new runtime on every restore.
use super::*;

type TestResult = Result<(), Box<dyn std::error::Error>>;
const UUID: [u8; 16] = [42; 16];
const DIMENSIONS: [DimensionId; 3] = [
    DimensionId::Overworld,
    DimensionId::Nether,
    DimensionId::End,
];

fn config() -> WorldRuntimeConfig {
    WorldRuntimeConfig {
        seed: 303,
        overworld_radius: 1,
        secondary_radius: 1,
        ..WorldRuntimeConfig::default()
    }
}

#[expect(
    clippy::expect_used,
    reason = "a missing fixture item must fail the test"
)]
fn stack(name: &str, count: u8) -> RuntimeItemStack {
    RuntimeItemStack::new(items::item_from_name(name).expect("fixture item"), count)
}

fn tool() -> RuntimeItemStack {
    let mut tool = stack("iron_pickaxe", 1);
    tool.damage = 31;
    tool.with_custom_name(Some("Miner"));
    tool.with_enchantments(&[(EnchantmentId::EFFICIENCY, 3)], false);
    tool
}

fn reopen(
    world: &WorldRuntime,
    generation: u64,
) -> Result<WorldRuntime, Box<dyn std::error::Error>> {
    let checkpoint = world.to_checkpoint_v3(generation)?;
    assert!(
        checkpoint
            .dimensions
            .iter()
            .all(|dim| dim.ground.entries.is_empty())
    );
    let bytes = encode_region_checkpoint_v3(&checkpoint).map_err(|e| format!("{e:?}"))?;
    Ok(WorldRuntime::upgrade_and_restore(config(), &bytes)?)
}

#[test]
fn actor_first_restore_keeps_mounts_and_targets_linked_by_identity() -> TestResult {
    use ironleaf_sim::entities::MAX_NON_PLAYER_ENTITIES_PER_SHARD as LIMIT;

    let mut world = WorldRuntime::new(config())?;
    let dim = DimensionId::Overworld;
    let pos = [0.5, 115.0, 0.5];
    // Loot starts ahead of both ends of the mount. At 513 records it
    // moves behind the actors, changing all their runtime IDs.
    world.spawn_item_stack_entity(dim, pos, tool())?;
    let boat = world.spawn_mob(dim, EntityTypeId::OAK_BOAT, pos)?;
    let rider = world.spawn_mob(dim, EntityTypeId::COW, pos)?;
    let arrow = world.spawn_mob(dim, EntityTypeId::ARROW, pos)?;
    let shard = &mut world.overworld.entities;
    shard
        .mount_entity(rider, boat)
        .map_err(|e| format!("{e:?}"))?;
    let boat_uuid = shard.get(boat).ok_or("boat")?.uuid;
    let cow = shard.get_mut(rider).ok_or("rider")?;
    let rider_uuid = cow.uuid;
    let EntityKindState::Mob(brain) = &mut cow.kind else {
        return Err("expected mob".into());
    };
    brain.target_entity_id = Some(arrow);
    let EntityKindState::Projectile(shot) = &mut shard.get_mut(arrow).ok_or("arrow")?.kind else {
        return Err("expected projectile".into());
    };
    shot.owner_id = Some(rider);
    shot.target_id = Some(boat);
    for _ in shard.non_player_count()..LIMIT {
        world.spawn_mob(dim, EntityTypeId::PIG, pos)?;
    }
    world.spawn_item_stack_entity(dim, pos, tool())?;

    for generation in 1..=2 {
        world = reopen(&world, generation)?;
        let shard = &world.overworld.entities;
        assert_eq!(shard.persisted_entities().count(), LIMIT + 1);
        let vehicle = shard
            .entities()
            .iter()
            .find(|e| e.uuid == boat_uuid)
            .ok_or("lost boat")?;
        let cow = shard
            .entities()
            .iter()
            .find(|e| e.uuid == rider_uuid)
            .ok_or("lost rider")?;
        let arrow = shard
            .entities()
            .iter()
            .find(|e| e.type_id == EntityTypeId::ARROW)
            .ok_or("lost arrow")?;
        assert_ne!(vehicle.id, boat);
        assert_eq!(cow.riding_entity_id, Some(vehicle.id));
        assert_eq!(vehicle.passenger_ids, [cow.id]);
        let EntityKindState::Mob(brain) = &cow.kind else {
            return Err("lost mob state".into());
        };
        assert_eq!(brain.target_entity_id, Some(arrow.id));
        let EntityKindState::Projectile(shot) = &arrow.kind else {
            return Err("lost projectile state".into());
        };
        assert_eq!(shot.owner_id, Some(cow.id));
        assert_eq!(shot.target_id, Some(vehicle.id));
    }
    Ok(())
}

#[test]
fn sparse_restore_remaps_bobber_metadata_and_drops_unresolvable_player_links() -> TestResult {
    let mut world = WorldRuntime::new(config())?;
    let dim = DimensionId::Overworld;
    let pos = [0.5, 115.0, 0.5];
    let player = world.admit_or_get_player(UUID, "Rider".into()).entity_id;
    let boat = world.spawn_mob(dim, EntityTypeId::OAK_BOAT, pos)?;
    let bobber = world.spawn_mob(dim, EntityTypeId::FISHING_BOBBER, pos)?;
    let tnt = world.spawn_mob(dim, EntityTypeId::TNT, pos)?;
    let shard = &mut world.overworld.entities;
    shard
        .mount_entity(player, boat)
        .map_err(|e| format!("{e:?}"))?;
    let EntityKindState::FishingBobber(line) = &mut shard.get_mut(bobber).ok_or("bobber")?.kind
    else {
        return Err("expected bobber".into());
    };
    line.owner_id = player;
    line.hooked_entity = Some(boat);
    let EntityKindState::PrimedTnt(fuse) = &mut shard.get_mut(tnt).ok_or("tnt")?.kind else {
        return Err("expected primed tnt".into());
    };
    fuse.owner_id = Some(boat);

    let restored = reopen(&world, 1)?;
    let [vehicle, hook, explosive, ..] = restored.overworld.entities.entities() else {
        return Err("missing entities".into());
    };
    assert_eq!(vehicle.type_id, EntityTypeId::OAK_BOAT);
    assert_eq!(vehicle.id, player);
    assert!(vehicle.passenger_ids.is_empty());
    let EntityKindState::FishingBobber(line) = &hook.kind else {
        return Err("lost bobber".into());
    };
    assert_eq!(line.owner_id, 0);
    assert_eq!(line.hooked_entity, Some(vehicle.id));
    assert_eq!(
        hook.data.get(data_idx::FISHING_TARGET),
        Some(&EntityDataValue::Int(vehicle.id + 1))
    );
    assert!(
        matches!(&explosive.kind, EntityKindState::PrimedTnt(fuse) if fuse.owner_id == Some(vehicle.id))
    );
    Ok(())
}

#[test]
fn snapshot_only_drops_cannot_inherit_a_players_mount() -> TestResult {
    let mut world = WorldRuntime::new(config())?;
    let boat = world.spawn_mob(
        DimensionId::Overworld,
        EntityTypeId::OAK_BOAT,
        [0.5, 115., 0.5],
    )?;
    let rider = world.admit_or_get_player(UUID, "Rider".into()).entity_id;
    world
        .overworld
        .entities
        .mount_entity(rider, boat)
        .map_err(|e| format!("{e:?}"))?;
    // The player owns the next ID after the boat. A full inventory forces
    // the open crafting input into a snapshot-only item after the boat.
    let player = world.players.get_mut(&UUID).ok_or("player")?;
    player.slots[..36].fill(Some(stack("stone", 64)));
    player.cursor = Some(tool());
    world.click_container(UUID, 0, 1, 0, ContainerClickMode::Pickup, false)?;

    let restored = reopen(&world, 1)?;
    let shard = &restored.overworld.entities;
    assert_eq!(restored.overworld.dropped_stacks.get(&rider), Some(&tool()));
    assert!(shard.get(boat).ok_or("boat")?.passenger_ids.is_empty());
    Ok(())
}

#[test]
fn ritual_links_reject_unknown_ambiguous_and_unallocated_ids() -> TestResult {
    let mut ids = RestoredEntityIds::default();
    for (saved, live) in [(10, 1), (11, 2), (11, 3), (0, 4)] {
        ids.record(saved, live);
    }
    let mut fight = EndDragonFight::new(303);
    fight.respawn = Some(DragonRespawnState::new([10, 11, 12, 0]));
    ids.remap_fight(&mut fight);
    assert_eq!(
        fight.respawn.ok_or("lost ritual")?.crystal_ids,
        [1, 0, 0, 0]
    );
    Ok(())
}

#[test]
fn end_fight_uses_the_restored_dragon_and_crystal_ids() -> TestResult {
    let mut world = WorldRuntime::new(config())?;
    let dim = DimensionId::End;
    let pos = [0.5, 88.0, 0.5];
    // A player is omitted from the persisted shard, shifting both live IDs.
    let player = world.end.entities.spawn_player(UUID, dim, pos);
    let crystal = world.spawn_mob(dim, EntityTypeId::END_CRYSTAL, pos)?;
    let dragon = world
        .dragon_fight
        .spawn_dragon(&mut world.end.entities)
        .map_err(|e| format!("{e:?}"))?;
    world.dragon_arena_initialized = true;
    let fight = world.dragon_fight.dragon.as_mut().ok_or("no dragon")?;
    fight.nearest_crystal_id = Some(crystal);
    fight.target_player_id = Some(player);

    let restored = reopen(&world, 1)?;
    let fight = restored.dragon_fight.dragon.as_ref().ok_or("lost fight")?;
    let entities = &restored.end.entities;
    assert_ne!(fight.entity_id, dragon);
    assert_eq!(
        entities.get(fight.entity_id).ok_or("lost dragon")?.type_id,
        EntityTypeId::ENDER_DRAGON
    );
    assert_eq!(
        entities
            .get(fight.nearest_crystal_id.ok_or("no crystal")?)
            .ok_or("lost crystal")?
            .type_id,
        EntityTypeId::END_CRYSTAL
    );
    assert_eq!(fight.target_player_id, None);
    Ok(())
}

#[test]
fn item_entities_are_the_only_new_ground_records_in_all_dimensions() -> TestResult {
    let mut world = WorldRuntime::new(config())?;
    world.admit_or_get_player(UUID, "Saver".into());
    let pos = BlockPos { x: 3, y: 115, z: 3 };
    let stone = block_from_name("stone")
        .and_then(default_state)
        .ok_or("stone")?;
    for dim in DIMENSIONS {
        world.set_block(dim, pos, stone)?;
    }
    let original = DIMENSIONS.map(|dim| {
        world
            .dim_runtime(dim)
            .entities
            .entities()
            .iter()
            .filter(|entity| entity.type_id != EntityTypeId::PLAYER)
            .map(|entity| entity.uuid)
            .collect::<std::collections::BTreeSet<_>>()
    });
    let mut generation = 0;
    for count in [255, 256, 257, 512] {
        for dim in DIMENSIONS {
            for index in world.dim_runtime(dim).dropped_stacks.len()..count {
                world.spawn_item_stack_entity(
                    dim,
                    [0.5, 116.0, (index % 10) as f64 + 0.5],
                    tool(),
                )?;
            }
        }
        let reward = stack("emerald", (count % 16 + 1) as u8);
        world.players.get_mut(&UUID).ok_or("player")?.slots[3] = Some(reward.clone());
        for _ in 0..2 {
            generation += 1;
            world = reopen(&world, generation)?;
            for (dim, expected) in DIMENSIONS.into_iter().zip(&original) {
                let rt = world.dim_runtime(dim);
                assert_eq!(
                    rt.entities.non_player_count(),
                    (count + expected.len()).min(512)
                );
                let actual = rt
                    .entities
                    .entities()
                    .iter()
                    .filter(|entity| {
                        !matches!(entity.type_id, EntityTypeId::PLAYER | EntityTypeId::ITEM)
                    })
                    .map(|entity| entity.uuid)
                    .collect::<std::collections::BTreeSet<_>>();
                assert_eq!(&actual, expected);
                assert_eq!(
                    rt.entities
                        .persisted_entities()
                        .filter(|e| e.type_id == EntityTypeId::ITEM)
                        .count(),
                    count
                );
                assert_eq!(rt.dropped_stacks.len(), count);
                assert!(rt.dropped_stacks.values().all(|stack| stack == &tool()));
                assert_eq!(rt.block_deltas.get(&pos), Some(&stone));
            }
            assert_eq!(world.players[&UUID].slots[3].as_ref(), Some(&reward));
        }
    }
    Ok(())
}

#[test]
fn unmatched_legacy_ground_imports_once_including_wear() -> TestResult {
    use ironleaf_storage::{
        actors::{StoredStack, StoredToolWear},
        region_checkpoint::StoredRegionGroundItem,
    };
    let mut runtime = WorldRuntime::new(config())?;
    let item = tool();
    let mut other = item.clone();
    other.damage = 12;
    runtime.spawn_item_stack_entity(DimensionId::Overworld, [4.5, 115.25, 4.5], other.clone())?;
    let mut cp = runtime.to_checkpoint_v3(1)?;
    let ground = &mut cp.dimensions[0].ground;
    ground.next_id = 4;
    ground.entries.push(StoredRegionGroundItem {
        id: 1,
        position: BlockPos { x: 4, y: 115, z: 4 },
        available_at: 0,
        stack: StoredStack {
            item: item.item.0,
            count: 1,
            wear: Some(StoredToolWear {
                damage: 31,
                maximum: 250,
            }),
        },
    });
    let mut mirror = ground.entries[0];
    mirror.id = 2;
    mirror.stack = other.to_stored_v3().to_legacy();
    ground.entries.push(mirror);
    let stone = stack("stone", 1).item;
    ground.entries.push(StoredRegionGroundItem {
        id: 3,
        position: BlockPos { x: 4, y: 115, z: 4 },
        available_at: 0,
        stack: StoredStack {
            item: stone.0,
            count: 97,
            wear: None,
        },
    });
    let bytes = encode_region_checkpoint_v3(&cp).map_err(|e| format!("{e:?}"))?;
    let mut world = WorldRuntime::upgrade_and_restore(config(), &bytes)?;
    for generation in 2..=4 {
        assert_eq!(world.overworld.entities.non_player_count(), 4);
        let mut wear: Vec<_> = world
            .overworld
            .dropped_stacks
            .values()
            .map(|s| (s.item.0, s.damage))
            .collect();
        wear.sort_unstable();
        assert_eq!(wear, [(item.item.0, 12), (item.item.0, 31)]);
        let stones: u32 = world
            .overworld
            .entities
            .entities()
            .iter()
            .filter_map(|e| match &e.kind {
                EntityKindState::Item(it) if it.item == stone => Some(u32::from(it.count)),
                _ => None,
            })
            .sum();
        assert_eq!(stones, 97);
        world = reopen(&world, generation)?;
    }
    Ok(())
}

#[test]
fn full_workstation_snapshot_retains_only_inputs_with_components() -> TestResult {
    let mut world = WorldRuntime::new(config())?;
    world.admit_or_get_player(UUID, "Smith".into());
    let player = world.players.get_mut(&UUID).ok_or("player")?;
    player.slots[..36].fill(Some(stack("stone", 64)));
    player.cursor = Some(stack("apple", 2));
    player.open_container = Some((1, RuntimeContainerKind::SmithingTable, None));
    let mut menu = PlayerMenuSession::new(1, 17);
    menu.temp_slots = [
        Some(stack("diamond", 1)),
        Some(tool()),
        Some(stack("emerald", 3)),
        Some(stack("bedrock", 1)),
    ];
    world.player_menus.insert(UUID, menu.clone());
    let saved = reopen(&world, 1)?;
    assert_eq!(world.player_menus[&UUID].temp_slots, menu.temp_slots);
    assert_eq!(world.overworld.entities.non_player_count(), 0);
    let saved = reopen(&saved, 2)?;
    assert_eq!(saved.players[&UUID].cursor, Some(stack("apple", 2)));
    assert_eq!(saved.overworld.entities.non_player_count(), 3);
    assert_eq!(
        saved.overworld.dropped_stacks.values().next(),
        Some(&tool())
    );
    assert!(
        saved
            .overworld
            .entities
            .entities()
            .iter()
            .all(|e| !matches!(&e.kind,
        EntityKindState::Item(s) if s.item == stack("bedrock",1).item))
    );
    world.close_container(UUID);
    assert_eq!(world.overworld.entities.non_player_count(), 4);
    assert!(world.players[&UUID].cursor.is_none());
    Ok(())
}

#[test]
fn source_water_and_chest_contents_survive_reload_and_intentional_break() -> TestResult {
    let mut world = WorldRuntime::new(config())?;
    let dim = DimensionId::Overworld;
    let source = block_from_name("water")
        .and_then(default_state)
        .ok_or("water")?;
    let stone = block_from_name("stone")
        .and_then(default_state)
        .ok_or("stone")?;
    world.admit_or_get_player(UUID, "Builder".into());
    for (x, name) in [(2, "oak_slab"), (3, "oak_stairs"), (4, "chest")] {
        let pos = BlockPos { x, y: 110, z: 2 };
        let ground = CardinalDirection::Down.offset(pos);
        world.set_block(dim, ground, stone)?;
        world.set_block(dim, pos, source)?;
        world.players.get_mut(&UUID).ok_or("player")?.slots[0] = Some(stack(name, 1));
        assert!(
            world
                .place_block_oriented_by_player(UUID, ground, 1, 0.5, false)?
                .is_some()
        );
        assert!(blocks::is_waterlogged(world.get_block(dim, pos)?));
        assert!(world.place_block_by_player(UUID, pos, stone)?.is_empty());
    }
    let chest = BlockPos { x: 4, y: 110, z: 2 };
    world.overworld.chest_slots.get_mut(&chest).ok_or("chest")?[1] = Some(stack("emerald", 9));
    let mut world = reopen(&world, 1)?;
    for x in 2..=4 {
        assert!(blocks::is_waterlogged(
            world.get_block(dim, BlockPos { x, ..chest })?
        ));
    }
    assert_eq!(
        world.overworld.chest_slots[&chest][1],
        Some(stack("emerald", 9))
    );
    world.break_block_by_player(UUID, chest)?;
    let world = reopen(&world, 2)?;
    assert!(!world.overworld.chest_slots.contains_key(&chest));
    assert_eq!(
        world
            .overworld
            .entities
            .persisted_entities()
            .filter_map(|e| match &e.kind {
                EntityKindState::Item(s) if s.item == stack("emerald", 1).item =>
                    Some(u32::from(s.count)),
                _ => None,
            })
            .sum::<u32>(),
        9
    );
    Ok(())
}

#[test]
fn player_death_and_logout_preserve_xp_components_and_every_animal_at_cap() -> TestResult {
    let dim = DimensionId::Overworld;
    for count in [0, 511, 512] {
        let mut world = WorldRuntime::new(config())?;
        world.admit_or_get_player(UUID, "Saver".into());
        let player = world.players.get_mut(&UUID).ok_or("player")?;
        player.slots[..36].fill(Some(stack("stone", 64)));
        player.slots[0] = Some(stack("diamond", 4));
        player.slots[1] = Some(stack("emerald", 5));
        player.slots[2] = Some(tool());
        player.cursor = Some(stack("apple", 2));
        player.xp_level = 12;
        player.xp_total = 216;
        for index in 0..count {
            world
                .overworld
                .entities
                .spawn_entity(
                    EntityTypeId::COW,
                    dim,
                    [(index % 16) as f64, 115., (index / 16) as f64],
                )
                .map_err(|e| format!("{e:?}"))?;
        }
        let animals = |world: &WorldRuntime| {
            world
                .overworld
                .entities
                .entities()
                .iter()
                .filter(|e| e.type_id == EntityTypeId::COW)
                .map(|e| e.uuid)
                .collect::<BTreeSet<_>>()
        };
        let original = animals(&world);
        assert_eq!(original.len(), count);
        world.handle_player_death(UUID)?;
        world.handle_player_death(UUID)?;
        let record = world.remove_player(UUID).ok_or("logout")?;
        assert!(record.slots.iter().all(Option::is_none) && record.cursor.is_none());
        assert_eq!(record.xp_total, 0);
        for generation in 1..=2 {
            world = reopen(&world, generation)?;
            let shard = &world.overworld.entities;
            assert!(shard.non_player_count() <= 512);
            assert_eq!(animals(&world), original);
            assert_eq!(
                world.overworld.dropped_stacks.values().next(),
                Some(&tool())
            );
            let mut xp = 0;
            let mut contents = BTreeMap::new();
            for e in shard.persisted_entities() {
                match &e.kind {
                    EntityKindState::XpOrb(orb) => xp += orb.value,
                    EntityKindState::Item(st) => {
                        *contents
                            .entry(items::item_name(st.item).ok_or("item")?)
                            .or_insert(0u32) += u32::from(st.count)
                    }
                    _ => {}
                }
            }
            assert_eq!(xp, 84);
            assert_eq!(
                contents,
                BTreeMap::from([
                    ("stone", 33 * 64),
                    ("diamond", 4),
                    ("emerald", 5),
                    ("iron_pickaxe", 1),
                    ("apple", 2)
                ])
            );
        }
        if count == 512 {
            let shard = &mut world.overworld.entities;
            let item = shard
                .persisted_entities()
                .find(|e| e.type_id == EntityTypeId::ITEM)
                .ok_or("pending")?
                .id;
            assert!(shard.get(item).is_none());
            // Free an item slot in a separate synthetic shard below. No
            // animal has to be removed to satisfy this test.
            assert_eq!(shard.activate_next_loot(), None);
        }
    }
    Ok(())
}

#[test]
fn pending_loot_activates_in_order_and_full_queue_falls_back_to_owned_inventory() -> TestResult {
    use ironleaf_sim::entities::{
        MAX_NON_PLAYER_ENTITIES_PER_SHARD as LIMIT, MAX_PENDING_LOOT_PER_SHARD as RESERVE,
    };
    let mut world = WorldRuntime::new(config())?;
    let dim = DimensionId::Overworld;
    let mut ids = Vec::new();
    for _ in 0..LIMIT + RESERVE {
        ids.push(world.spawn_item_stack_entity(dim, [1., 120., 1.], stack("emerald", 1))?);
    }
    assert!(
        world
            .spawn_item_stack_entity(dim, [1., 120., 1.], tool())
            .is_err()
    );
    world.admit_or_get_player(UUID, "Saver".into());
    let player = world.players.get_mut(&UUID).ok_or("player")?;
    player.slots[0] = Some(tool());
    player.xp_level = 12;
    player.xp_total = 216;
    world.handle_player_death(UUID)?;
    assert_eq!(world.players[&UUID].slots[0], Some(tool()));
    assert_eq!(world.players[&UUID].xp_total, 216);
    let shard = &mut world.overworld.entities;
    shard.remove_entity(ids[0]);
    assert_eq!(shard.activate_next_loot(), Some(ids[LIMIT]));
    assert_eq!(shard.non_player_count(), LIMIT);
    assert_eq!(shard.activate_next_loot(), None);
    Ok(())
}

#[test]
fn byte_limit_spans_dimensions_and_preserves_headroom_for_player_progress() -> TestResult {
    use ironleaf_storage::region_checkpoint::{
        MAX_REGION_CHECKPOINT_BYTES, MAX_REGION_DELTAS, REGION_V3_DELTA_BYTES,
        RegionCheckpointError,
    };
    let mut world = WorldRuntime::new(config())?;
    world.admit_or_get_player(UUID, "Builder".into());
    let mut cp = world.to_checkpoint_v3(1)?;
    let stone = block_from_name("stone")
        .and_then(default_state)
        .ok_or("stone")?;
    let encode = |cp: &RegionCheckpointV3| encode_region_checkpoint_v3(cp);
    let base = encode(&cp).map_err(|e| format!("{e:?}"))?.len();
    // Reach the aggregate payload limit independently of either map limit.
    let fit = (MAX_REGION_CHECKPOINT_BYTES - base) / REGION_V3_DELTA_BYTES;
    assert!(fit < MAX_REGION_DELTAS * 2 - 2);
    for idx in 0..2 {
        let len = (fit + idx) / 2;
        cp.dimensions[idx].block_deltas = (0..len)
            .map(|n| {
                (
                    BlockPos {
                        x: (n / 4096) as i32 + 48,
                        y: ((n / 64) % 64) as i32 + 16,
                        z: (n % 64) as i32 + 48,
                    },
                    stone.0,
                )
            })
            .collect();
    }
    let bytes = encode(&cp).map_err(|e| format!("{e:?}"))?;
    assert_eq!(bytes.len(), base + fit * REGION_V3_DELTA_BYTES);
    for x in 200..203 {
        cp.dimensions[1]
            .block_deltas
            .push((BlockPos { x, y: 70, z: 0 }, stone.0));
    }
    assert_eq!(encode(&cp).err(), Some(RegionCheckpointError::ByteLimit));
    // Use a previous valid snapshot with room for inventory, but too
    // little headroom to admit further unique terrain edits.
    cp.dimensions[1]
        .block_deltas
        .truncate(fit.div_ceil(2) - 1024);
    let bytes = encode(&cp).map_err(|e| format!("{e:?}"))?;
    let mut world = WorldRuntime::upgrade_and_restore(config(), &bytes)?;
    assert!(world.edit_pressure().is_some());
    let extra = BlockPos { x: 4, y: 113, z: 2 };
    let player = world.players.get_mut(&UUID).ok_or("player")?;
    player.slots[0] = Some(tool());
    let dim = DimensionId::Overworld;
    assert!(world.set_block(dim, extra, stone).is_err());
    assert!(world.set_block(DimensionId::Nether, extra, stone).is_err());
    assert_eq!(world.players[&UUID].slots[0], Some(tool()));
    let existing = cp.dimensions[0].block_deltas[0].0;
    world.set_block(dim, existing, VanillaBlockState::AIR)?;
    let after = reopen(&world, 2)?;
    assert_eq!(after.players[&UUID].slots[0], Some(tool()));
    assert_eq!(
        after.overworld.block_deltas[&existing],
        VanillaBlockState::AIR
    );
    assert_eq!(
        after.overworld.block_deltas.len(),
        cp.dimensions[0].block_deltas.len()
    );
    assert_eq!(
        after.nether.block_deltas.len(),
        cp.dimensions[1].block_deltas.len()
    );
    Ok(())
}

#[test]
fn no_space_for_harvest_keeps_the_block_contents_tool_and_loot_roll() -> TestResult {
    let mut world = WorldRuntime::new(config())?;
    world.admit_or_get_player(UUID, "Miner".into());
    let dim = DimensionId::Overworld;
    let pos = BlockPos { x: 4, y: 110, z: 3 };
    let chest = block_from_name("chest")
        .and_then(default_state)
        .ok_or("chest")?;
    world.set_block(dim, pos, chest)?;
    world.overworld.chest_slots.get_mut(&pos).ok_or("slots")?[7] = Some(stack("emerald", 9));
    world.players.get_mut(&UUID).ok_or("player")?.slots[0] = Some(tool());
    let seed = world.rng_seed;
    let limit = world.overworld.entities.loot_capacity();
    for _ in 1..limit {
        world.spawn_item_stack_entity(dim, [1., 110., 1.], stack("stone", 1))?;
    }
    // The block and its contents require two slots. Never partially spill.
    assert!(world.break_block_by_player(UUID, pos).is_err());
    assert_eq!(world.rng_seed, seed);
    assert_eq!(world.overworld.entities.loot_capacity(), 1);
    for generation in 1..=2 {
        world = reopen(&world, generation)?;
        assert_eq!(world.get_block(dim, pos)?, chest);
        assert_eq!(
            world.overworld.chest_slots[&pos][7],
            Some(stack("emerald", 9))
        );
        assert_eq!(world.players[&UUID].slots[0], Some(tool()));
        assert_eq!(world.overworld.entities.loot_capacity(), 1);
    }
    Ok(())
}

#[test]
fn concurrent_loot_cannot_consume_room_for_a_forced_grid_close() -> TestResult {
    let mut world = WorldRuntime::new(config())?;
    world.admit_or_get_player(UUID, "Builder".into());
    let dim = DimensionId::Overworld;
    let player = world.players.get_mut(&UUID).ok_or("player")?;
    player.slots[..36].fill(Some(stack("stone", 64)));
    player.cursor = Some(tool());
    world.click_container(UUID, 0, 1, 0, ContainerClickMode::Pickup, false)?;
    assert_eq!(world.player_menus[&UUID].craft_slots[0], Some(tool()));
    world.players.get_mut(&UUID).ok_or("player")?.cursor = Some(stack("diamond", 3));
    let limit = world.overworld.entities.loot_capacity();
    for _ in 0..limit {
        world.spawn_item_stack_entity(dim, [1., 110., 1.], stack("stone", 1))?;
    }
    assert!(
        world
            .spawn_item_stack_entity(dim, [1., 110., 1.], tool())
            .is_err()
    );
    let before = reopen(&world, 1)?;
    assert_eq!(before.players[&UUID].cursor, Some(stack("diamond", 3)));
    assert_eq!(
        before
            .overworld
            .dropped_stacks
            .values()
            .filter(|s| **s == tool())
            .count(),
        1
    );
    world.close_container(UUID);
    assert_eq!(world.overworld.entities.loot_capacity(), 3);
    assert!(world.players[&UUID].cursor.is_none());
    for generation in 2..=3 {
        world = reopen(&world, generation)?;
        assert_eq!(world.overworld.entities.loot_capacity(), 3);
        assert_eq!(
            world
                .overworld
                .dropped_stacks
                .values()
                .filter(|s| **s == tool())
                .count(),
            1
        );
        assert_eq!(
            world
                .overworld
                .entities
                .persisted_entities()
                .filter_map(|e| match &e.kind {
                    EntityKindState::Item(i) if items::item_name(i.item) == Some("diamond") =>
                        Some(u32::from(i.count)),
                    _ => None,
                })
                .sum::<u32>(),
            3
        );
    }
    Ok(())
}

#[test]
fn mob_rewards_at_capacity_are_paid_once_or_refused_before_death() -> TestResult {
    use ironleaf_sim::entities::{MAX_NON_PLAYER_ENTITIES_PER_SHARD, MAX_PENDING_LOOT_PER_SHARD};
    let mut world = WorldRuntime::new(config())?;
    let dim = DimensionId::Overworld;
    world.admit_or_get_player(UUID, "Keeper".into());
    let pos = [3.5, 114., 3.5];
    let target = world.spawn_mob(dim, EntityTypeId::ZOMBIE, pos)?;
    let shard = &mut world.overworld.entities;
    for _ in 1..MAX_NON_PLAYER_ENTITIES_PER_SHARD {
        shard
            .spawn_entity(EntityTypeId::COW, dim, pos)
            .map_err(|e| format!("{e:?}"))?;
    }
    let hp = shard.get(target).ok_or("zombie")?.health;
    let seed = world.rng_seed;
    shard
        .reserve_loot(MAX_PENDING_LOOT_PER_SHARD)
        .map_err(|e| format!("{e:?}"))?;
    assert!(!world.attack_entity(UUID, target, Some(100.))?);
    assert_eq!(
        world.overworld.entities.get(target).ok_or("zombie")?.health,
        hp
    );
    assert_eq!(world.rng_seed, seed);
    world
        .overworld
        .entities
        .release_loot(MAX_PENDING_LOOT_PER_SHARD);
    assert!(world.attack_entity(UUID, target, Some(100.))?);
    let verify = |world: &WorldRuntime| {
        let shard = &world.overworld.entities;
        assert_eq!(
            shard
                .persisted_entities()
                .filter(|e| !e.removed && e.type_id == EntityTypeId::COW)
                .count(),
            MAX_NON_PLAYER_ENTITIES_PER_SHARD - 1
        );
        assert_eq!(
            shard
                .persisted_entities()
                .filter_map(|e| match &e.kind {
                    EntityKindState::XpOrb(orb) => Some(orb.value),
                    _ => None,
                })
                .sum::<u32>(),
            5
        );
        shard
            .persisted_entities()
            .filter(|e| !e.removed && e.type_id == EntityTypeId::ITEM)
            .count()
    };
    let drops = verify(&world);
    for generation in 1..=2 {
        world = reopen(&world, generation)?;
        assert_eq!(verify(&world), drops);
    }
    Ok(())
}

#[test]
fn reeling_in_does_not_split_a_catch_from_its_xp() -> TestResult {
    use ironleaf_sim::entities::{MAX_NON_PLAYER_ENTITIES_PER_SHARD, MAX_PENDING_LOOT_PER_SHARD};
    let mut world = WorldRuntime::new(config())?;
    world.admit_or_get_player(UUID, "Fisher".into());
    let rod = stack("fishing_rod", 1);
    world.players.get_mut(&UUID).ok_or("player")?.slots[0] = Some(rod.clone());
    let id = world.cast_or_reel_fishing_rod(UUID)?.ok_or("bobber")?;
    let shard = &mut world.overworld.entities;
    if let EntityKindState::FishingBobber(fish) =
        &mut shard.get_mut(id).ok_or("missing bobber")?.kind
    {
        fish.biting = true;
    }
    for _ in 1..MAX_NON_PLAYER_ENTITIES_PER_SHARD {
        shard
            .spawn_entity(EntityTypeId::COW, DimensionId::Overworld, [2., 110., 2.])
            .map_err(|e| format!("{e:?}"))?;
    }
    shard
        .reserve_loot(MAX_PENDING_LOOT_PER_SHARD)
        .map_err(|e| format!("{e:?}"))?;
    assert!(world.cast_or_reel_fishing_rod(UUID).is_err());
    assert!(world.overworld.entities.get(id).is_some());
    assert_eq!(world.players[&UUID].slots[0], Some(rod));
    world
        .overworld
        .entities
        .release_loot(MAX_PENDING_LOOT_PER_SHARD);
    world.cast_or_reel_fishing_rod(UUID)?;
    let saved = reopen(&world, 1)?;
    let shard = &saved.overworld.entities;
    assert!(
        shard
            .persisted_entities()
            .any(|e| matches!(e.kind, EntityKindState::Item(_)))
    );
    assert_eq!(
        shard
            .persisted_entities()
            .filter_map(|e| match &e.kind {
                EntityKindState::XpOrb(orb) => Some(orb.value),
                _ => None,
            })
            .sum::<u32>(),
        3
    );
    Ok(())
}
