//! End-to-end save and inventory regressions using disposable multiplayer roots.
use super::*;

struct SaveDir(std::path::PathBuf);

impl SaveDir {
    fn new(label: &str) -> Result<Self, String> {
        let dir = std::env::temp_dir().join(format!("ironleaf-{label}-{}", std::process::id()));
        std::fs::create_dir(&dir).map_err(|e| e.to_string())?;
        Ok(Self(dir))
    }

    fn open(&self) -> Result<MultiplayerWorld, String> {
        MultiplayerWorld::open_test_with_radius(
            &test_config()?.with_region_save_dir(Some(self.0.clone())),
            YardPolicy::Material64,
            4,
            0,
        )
    }
}

impl Drop for SaveDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn save(mut world: MultiplayerWorld) -> Result<u64, String> {
    world.coordinator.mark_dirty();
    world
        .coordinator
        .shutdown()
        .map_err(|e| format!("{e:?}"))?
        .ok_or_else(|| "expected persistent world".into())
}

fn stack(name: &str, count: u32) -> Result<RuntimeItemStack, String> {
    Ok(RuntimeItemStack::new(
        vanilla_items::item_from_name(name).ok_or("item")?,
        count.try_into().map_err(|_| "count")?,
    ))
}

fn balance(w: &MultiplayerWorld, name: &str) -> u32 {
    let p = &w.coordinator.runtime().players[&PLAYER];
    p.slots
        .iter()
        .flatten()
        .chain(p.cursor.iter())
        .chain(p.ender_chest.iter().flatten())
        .filter(|s| vanilla_items::item_name(s.item) == Some(name))
        .map(|s| u32::from(s.count))
        .sum::<u32>()
        + drops(w, name)
}

fn join(w: &mut MultiplayerWorld, uuid: [u8; 16], name: &str) -> Result<i32, String> {
    let id = w.admit_player(uuid, name.into(), Vec::new())?;
    send_accept_tp(w, id)?;
    w.coordinator
        .runtime_mut()
        .set_gamerule("spawn_mobs", "false")?;
    w.coordinator.runtime_mut().set_client_loaded(uuid);
    Ok(id)
}

fn use_on(w: &mut MultiplayerWorld, id: i32, pos: BlockPos, seq: i32) -> Result<(), String> {
    hand(w, id, pos, 0, 1, seq)
}

fn open(w: &mut MultiplayerWorld, id: i32, pos: BlockPos) -> Result<i32, String> {
    use_on(w, id, pos, 1)?;
    Ok(w.players[&id].open_container.ok_or("missing menu")?.0)
}

fn click(
    w: &mut MultiplayerWorld,
    id: i32,
    cid: i32,
    slot_num: i16,
    mode: ContainerClickMode,
) -> Result<(), String> {
    let data = multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ContainerClick {
        container_id: cid,
        state_id: w.players[&id].container_state_id,
        slot_num,
        button_num: 0,
        mode,
        changed_slots: Vec::new(),
        carried: None,
    })
    .map_err(|e| format!("{e:?}"))?;
    w.handle_client_packet(
        id,
        multiplayer_packets::SERVERBOUND_CONTAINER_CLICK_ID,
        &data,
    );
    Ok(())
}

fn close(w: &mut MultiplayerWorld, id: i32, cid: i32) -> Result<(), String> {
    let data = multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ContainerClose {
        container_id: cid,
    })
    .map_err(|e| format!("{e:?}"))?;
    w.handle_client_packet(
        id,
        multiplayer_packets::SERVERBOUND_CONTAINER_CLOSE_ID,
        &data,
    );
    Ok(())
}

fn replace(
    w: &mut MultiplayerWorld,
    pos: BlockPos,
    state: VanillaBlockState,
) -> Result<(), String> {
    w.coordinator
        .runtime_mut()
        .set_block(DIM, pos, state)
        .map_err(|e| format!("{e:?}"))?;
    Ok(())
}

#[test]
fn fresh_admissions_never_use_another_players_saved_kit() -> Result<(), String> {
    let inventory = |w: &MultiplayerWorld, uuid: [u8; 16]| {
        let p = &w.coordinator.runtime().players[&uuid];
        (
            p.slots.clone(),
            p.cursor.clone(),
            p.ender_chest.clone(),
            p.ledger.spent_wear,
            p.ledger.broken_tools,
        )
    };
    // V3 sorts records by UUID. Put either inventory first, and vary
    // disconnect order independently of the first admission after restart.
    for (owner, visitor) in [(PLAYER, [2; 16]), ([2; 16], PLAYER)] {
        let dir = SaveDir::new("kit")?;
        let mut world = dir.open()?;
        join(&mut world, owner, "Owner")?;
        let starter = inventory(&world, owner);
        join(&mut world, visitor, "Visitor")?;
        assert_eq!(starter, inventory(&world, visitor));
        for (uuid, count) in [(owner, 13), (visitor, 4)] {
            let player = world
                .coordinator
                .runtime_mut()
                .players
                .get_mut(&uuid)
                .ok_or("player")?;
            let mut tool = stack("iron_pickaxe", 1)?;
            tool.damage = 18 + count as u16;
            tool.with_enchantments(&[(EnchantmentId::EFFICIENCY, 3)], false);
            player.slots[..36].fill(Some(stack("stone", 64)?));
            player.slots[7] = Some(tool);
            player.slots[5] = Some(stack("diamond", count)?);
            player.slots[36] = Some(stack("iron_boots", 1)?);
            player.cursor = Some(stack("apple", count)?);
            player.ledger.broken_tools = u64::from(count);
            player.ender_chest[2] = Some(stack("emerald", count + 4)?);
            world
                .coordinator
                .player_mut(&uuid)
                .ok_or("coordinator player")?
                .ledger
                .spent_wear = count.into();
        }
        let mut a = inventory(&world, owner);
        let mut b = inventory(&world, visitor);
        a.3 = 13;
        b.3 = 4;
        // Snapshot active users, including their cursors. A normal
        // menu close would intentionally move cursors into the inventory.
        save(world)?;
        for _ in 0..2 {
            let mut world = dir.open()?;
            join(&mut world, [3; 16], "Newcomer")?;
            assert_eq!(inventory(&world, [3; 16]), starter);
            join(&mut world, owner, "Owner")?;
            join(&mut world, visitor, "Visitor")?;
            assert_eq!(inventory(&world, owner), a);
            assert_eq!(inventory(&world, visitor), b);
            assert_eq!(drops(&world, "apple"), 0);
            save(world)?;
        }
        let mut world = dir.open()?;
        world
            .coordinator
            .admit_player_at(owner, Some(ChunkPos { x: 0, z: 0 }))
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(inventory(&world, owner), a);
    }
    Ok(())
}

#[derive(Copy, Clone)]
enum FatalHit {
    Fall,
    Mob,
    Pvp,
}

#[test]
fn deaths_never_recreate_stored_consumed_or_equipped_items() -> Result<(), String> {
    for cause in [FatalHit::Pvp, FatalHit::Mob, FatalHit::Fall] {
        for keep in [false, true] {
            death_round_trip(cause, keep)?;
        }
    }
    Ok(())
}

fn death_round_trip(cause: FatalHit, keep: bool) -> Result<(), String> {
    let dir = SaveDir::new("death-record")?;
    let mut w = dir.open()?;
    let id = join(&mut w, PLAYER, "Walker")?;
    ticks(&mut w, 1)?;
    let p = w
        .coordinator
        .runtime_mut()
        .players
        .get_mut(&PLAYER)
        .ok_or("player")?;
    p.slots.fill(None);
    p.slots[5] = Some(stack("diamond", 13)?);
    p.slots[6] = Some(stack("apple", 2)?);
    p.slots[7] = Some(stack("iron_boots", 1)?);
    w.remove_player(id);
    w.coordinator.shutdown().map_err(|e| format!("{e:?}"))?;
    let mut w = dir.open()?;
    let id = join(&mut w, PLAYER, "Walker")?;
    ticks(&mut w, 1)?;
    for x in 4..=7 {
        replace(&mut w, BlockPos { x, y: 134, z: 8 }, block("stone")?)?;
    }
    let at = |w: &mut MultiplayerWorld, y: f64| -> Result<(), String> {
        let pos = [4.5, y, 8.5];
        w.coordinator
            .set_player_position(PLAYER, pos, [0.; 2])
            .map_err(|e| format!("{e:?}"))?;
        w.players.get_mut(&id).ok_or("player")?.position = pos;
        Ok(())
    };
    at(&mut w, 135.)?;
    prepare(&mut w, id, block("chest")?, None)?;
    let cid = open(&mut w, id, TARGET)?;
    click(&mut w, id, cid, 54 + 5, ContainerClickMode::QuickMove)?;
    close(&mut w, id, cid)?;
    let in_box = |w: &MultiplayerWorld| -> u32 {
        w.coordinator
            .runtime()
            .overworld
            .chest_slots
            .get(&TARGET)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|s| vanilla_items::item_name(s.item) == Some("diamond"))
            .map(|s| u32::from(s.count))
            .sum()
    };
    assert_eq!((in_box(&w), balance(&w, "diamond")), (13, 0));
    let rt = w.coordinator.runtime_mut();
    rt.set_keep_inventory(keep);
    let player = rt.players.get_mut(&PLAYER).ok_or("player")?;
    assert!(player.consume_item(stack("apple", 1)?.item, 2));
    player.slots[36] = player.slots[7].take();
    match cause {
        FatalHit::Pvp => {
            let attacker = [2; 16];
            let attacker_id = join(&mut w, attacker, "Opponent")?;
            w.coordinator
                .set_player_position(attacker, [5.5, 135., 8.5], [0.; 2])
                .map_err(|e| format!("{e:?}"))?;
            w.coordinator
                .apply_pvp_attack_with_damage(attacker, id, Some(50.))
                .map_err(|e| format!("{e:?}"))?;
            w.remove_player(attacker_id);
        }
        FatalHit::Mob => {
            let rt = w.coordinator.runtime_mut();
            rt.day_time = 18_000;
            rt.set_gamerule("natural_health_regeneration", "false")?;
            let rp = rt.players.get_mut(&PLAYER).ok_or("player")?;
            rp.health = 1.;
            rt.overworld
                .entities
                .get_mut(rp.entity_id)
                .ok_or("body")?
                .health = 1.;
            rt.spawn_mob(DIM, EntityTypeId::ZOMBIE, [5.65, 135., 8.5])
                .map_err(|e| format!("{e:?}"))?;
            w.coordinator
                .set_player_health_dead(PLAYER, 1.)
                .map_err(|e| format!("{e:?}"))?;
            w.players.get_mut(&id).ok_or("session")?.health = 1.;
            ticks(&mut w, 1)?;
            assert!(w.players[&id].dead);
        }
        FatalHit::Fall => {
            at(&mut w, 163.)?;
            let mut y = 163.0_f64;
            let mut v = 0.;
            for _ in 0..40 {
                v = (v + 0.08) * 0.98;
                y = (y - v).max(135.);
                send(
                    &mut w,
                    id,
                    ServerboundGameplay::Move(Movement {
                        position: Some([4.5, y, 8.5]),
                        rotation: None,
                        flags: u8::from(y == 135.),
                    }),
                )?;
                ticks(&mut w, 1)?;
                if y == 135. {
                    break;
                }
            }
            assert!(w.players[&id].dead);
        }
    }
    assert!(w.coordinator.runtime().players[&PLAYER].waiting_for_respawn);
    assert!(w.coordinator.ground_items().is_empty());
    let check = |w: &MultiplayerWorld| {
        assert_eq!(
            (in_box(w), balance(w, "diamond"), balance(w, "apple")),
            (13, 0, 0)
        );
        assert_eq!(balance(w, "iron_boots"), 1);
        assert_eq!(drops(w, "iron_boots"), u32::from(!keep));
        assert_eq!(
            w.coordinator.runtime().players[&PLAYER].slots[36].is_some(),
            keep
        );
    };
    check(&w);
    w.remove_player(id);
    for _ in 0..2 {
        save(w)?;
        w = dir.open()?;
        let id = join(&mut w, PLAYER, "Walker")?;
        check(&w);
        w.remove_player(id);
    }
    Ok(())
}

fn hand(
    w: &mut MultiplayerWorld,
    id: i32,
    pos: BlockPos,
    hand: i32,
    face: u8,
    seq: i32,
) -> Result<(), String> {
    send(
        w,
        id,
        ServerboundGameplay::UseItemOn(UseItemOn {
            hand: hand.try_into().map_err(|_| "hand")?,
            packed_position: packed_position::pack(pos.x, pos.y, pos.z)
                .map_err(|e| format!("{e:?}"))?,
            face,
            relative_hit: [0.5, 0.5, 0.5],
            inside: false,
            world_border_hit: false,
            sequence: seq,
        }),
    )
}
fn item(w: &MultiplayerWorld, idx: usize) -> &'static str {
    w.coordinator.runtime().players[&PLAYER].slots[idx]
        .as_ref()
        .and_then(|s| vanilla_items::item_name(s.item))
        .unwrap_or("empty")
}
fn fill(w: &mut MultiplayerWorld, to: usize) -> Result<(), String> {
    let e = &mut w.coordinator.runtime_mut().overworld.entities;
    for i in e.non_player_count()..to {
        e.spawn_entity(
            EntityTypeId::COW,
            DIM,
            [(i % 13 + 1) as f64, 135.0, (i / 13 % 13 + 1) as f64],
        )
        .map_err(|e| format!("{e:?}"))?;
    }
    assert_eq!(e.non_player_count(), to);
    Ok(())
}

const FACES: [CardinalDirection; 6] = [
    CardinalDirection::Down,
    CardinalDirection::Up,
    CardinalDirection::North,
    CardinalDirection::South,
    CardinalDirection::West,
    CardinalDirection::East,
];

#[test]
fn bucket_packets_preserve_opposite_hand_and_target_every_face() -> Result<(), String> {
    let (mut w, id) = flat_mob_arena()?;
    let mut seq = 1;
    for creative in [false, true] {
        w.set_player_game_mode(
            id,
            if creative {
                GameModeWire::Creative
            } else {
                GameModeWire::Survival
            },
        );
        for (which, slot, other) in [(0, 3, 40), (1, 40, 3)] {
            for (face, direction) in FACES.into_iter().enumerate() {
                let target = direction.offset(TARGET);
                for (name, filled) in [("water", "water_bucket"), ("lava", "lava_bucket")] {
                    prepare(&mut w, id, block("stone")?, None)?;
                    replace(&mut w, target, VanillaBlockState::AIR)?;
                    let mut tool = stack("diamond_pickaxe", 1)?;
                    tool.damage = 34;
                    let p = w
                        .coordinator
                        .runtime_mut()
                        .players
                        .get_mut(&PLAYER)
                        .ok_or("player")?;
                    p.slots[other] = Some(tool.clone());
                    p.slots[slot] = Some(stack(filled, 1)?);
                    hand(&mut w, id, TARGET, which, face as u8, seq)?;
                    assert_eq!(
                        w.current_block_at_in_dim(DIM, target),
                        Some(block(name)?),
                        "{creative} {which} {direction:?} {name}"
                    );
                    assert_eq!(item(&w, slot), if creative { filled } else { "bucket" });
                    assert_eq!(
                        w.coordinator.runtime().players[&PLAYER].slots[other].as_ref(),
                        Some(&tool)
                    );
                    w.coordinator
                        .runtime_mut()
                        .players
                        .get_mut(&PLAYER)
                        .ok_or("player")?
                        .slots[slot] = Some(stack("bucket", 1)?);
                    hand(&mut w, id, target, which, face as u8, seq + 1)?;
                    assert_eq!(
                        w.current_block_at_in_dim(DIM, target),
                        Some(VanillaBlockState::AIR)
                    );
                    assert_eq!(item(&w, slot), if creative { "bucket" } else { filled });
                    assert_eq!(
                        w.coordinator.runtime().players[&PLAYER].slots[other].as_ref(),
                        Some(&tool)
                    );
                    assert_eq!(drops(&w, filled) + drops(&w, "bucket"), 0);
                    seq += 2;
                }
            }
        }
    }
    Ok(())
}

#[test]
fn bucket_use_collects_the_source_at_eye_level_before_the_next_source() -> Result<(), String> {
    let (mut w, id) = flat_mob_arena()?;
    let origin = BlockPos { x: 4, y: 136, z: 8 };
    let ahead = CardinalDirection::South.offset(origin);
    let water = block("water")?;
    prepare(&mut w, id, block("stone")?, Some("bucket"))?;
    replace(&mut w, origin, water)?;
    replace(&mut w, ahead, water)?;
    send(
        &mut w,
        id,
        ServerboundGameplay::UseItem(gameplay::UseItem {
            hand: 0,
            sequence: 1,
            rotation: [0.0; 2],
        }),
    )?;
    assert_eq!(item(&w, 3), "water_bucket");
    assert_eq!(
        w.current_block_at_in_dim(DIM, origin),
        Some(VanillaBlockState::AIR)
    );
    assert_eq!(w.current_block_at_in_dim(DIM, ahead), Some(water));
    Ok(())
}

#[test]
fn bucket_raycast_only_collects_sources_in_the_eye_cell() -> Result<(), String> {
    let eye = [-0.25, 12.0, -1.0];
    let origin = BlockPos {
        x: -1,
        y: 12,
        z: -1,
    };
    let dir = [0.0, 0.0, -1.0];
    let next = CardinalDirection::North.offset(origin);
    let water = block("water")?;
    let stone = block("stone")?;
    let wet_slab = vanilla_blocks::with_waterlogged(block("oak_slab")?, true).ok_or("slab")?;
    for source in [water, block("lava")?, wet_slab] {
        let hit = bucket_hit(eye, dir, true, |p| {
            assert_eq!(p, origin);
            Some(source)
        });
        assert_eq!(hit.map(|(pos, _)| pos), Some(origin));
        let hit = bucket_hit(eye, dir, false, |p| {
            Some(if p == origin { source } else { stone })
        });
        assert_eq!(hit, Some((next, CardinalDirection::South)));
    }
    for state in [
        vanilla_blocks::with_property(water, "level", "1").ok_or("flowing")?,
        vanilla_blocks::with_property(water, "level", "8").ok_or("falling")?,
        block("seagrass")?,
    ] {
        let hit = bucket_hit(eye, dir, true, |p| {
            Some(if p == origin { state } else { water })
        });
        assert_eq!(hit, Some((next, CardinalDirection::South)));
    }
    Ok(())
}

#[test]
fn bucket_raycast_tracks_the_entered_face_and_stops_at_solid_blocks() -> Result<(), String> {
    let water = block("water")?;
    let stone = block("stone")?;
    for face in FACES {
        let pos = face.offset(TARGET);
        let eye = [
            f64::from(pos.x) + 0.5,
            f64::from(pos.y) + 0.5,
            f64::from(pos.z) + 0.5,
        ];
        let dir = [
            f64::from(TARGET.x - pos.x),
            f64::from(TARGET.y - pos.y),
            f64::from(TARGET.z - pos.z),
        ];
        for (empty, state) in [(true, water), (false, stone)] {
            let hit = bucket_hit(eye, dir, empty, |p| (p == TARGET).then_some(state));
            assert_eq!(hit, Some((TARGET, face)));
        }
        assert!(
            bucket_hit(eye, dir, true, |p| Some(if p == pos {
                VanillaBlockState::AIR
            } else if p == TARGET {
                stone
            } else {
                water
            }))
            .is_none()
        );
    }
    Ok(())
}

#[test]
fn stacked_empty_bucket_overflow_is_conserved_or_refused_before_fluid_changes() -> Result<(), String>
{
    let (mut w, id) = flat_mob_arena()?;
    for full in [false, true] {
        prepare(&mut w, id, block("water")?, None)?;
        if full {
            fill(
                &mut w,
                ironleaf_sim::entities::MAX_NON_PLAYER_ENTITIES_PER_SHARD,
            )?;
        }
        let p = w
            .coordinator
            .runtime_mut()
            .players
            .get_mut(&PLAYER)
            .ok_or("player")?;
        p.slots[..36].fill(Some(stack("stone", 64)?));
        p.slots[40] = Some(stack("bucket", 2)?);
        hand(&mut w, id, TARGET, 1, 0, 1)?;
        let p = &w.coordinator.runtime().players[&PLAYER];
        assert_eq!(
            p.slots[40].as_ref().map(|s| s.count),
            Some(if full { 2 } else { 1 })
        );
        assert_eq!(p.slots[3], Some(stack("stone", 64)?));
        assert_eq!(drops(&w, "water_bucket"), 1);
        assert_eq!(
            w.current_block_at_in_dim(DIM, TARGET),
            Some(if full {
                block("water")?
            } else {
                VanillaBlockState::AIR
            })
        );
    }
    Ok(())
}

#[test]
fn placement_refuses_dry_and_waterlogged_solids_and_preserves_chest_contents() -> Result<(), String>
{
    let (mut w, id) = flat_mob_arena()?;
    let ground = CardinalDirection::Down.offset(TARGET);
    for name in ["chest", "oak_slab", "oak_stairs"] {
        for wet in [false, true] {
            let state =
                vanilla_blocks::with_waterlogged(block(name)?, wet).ok_or("waterlogging")?;
            for (which, active, other) in [(0, 3, 40), (1, 40, 3)] {
                prepare(&mut w, id, state, None)?;
                let p = w
                    .coordinator
                    .runtime_mut()
                    .players
                    .get_mut(&PLAYER)
                    .ok_or("player")?;
                p.slots[active] = Some(stack("stone", 12)?);
                p.slots[other] = Some(stack("diamond_pickaxe", 1)?);
                if name == "chest" {
                    w.coordinator
                        .runtime_mut()
                        .overworld
                        .chest_slots
                        .get_mut(&TARGET)
                        .ok_or("chest")?[0] = Some(stack("emerald", 9)?);
                }
                let before = w.coordinator.runtime().players[&PLAYER].slots.clone();
                hand(&mut w, id, ground, which, 1, 1)?;
                assert_eq!(w.current_block_at_in_dim(DIM, TARGET), Some(state));
                assert_eq!(w.coordinator.runtime().players[&PLAYER].slots, before);
                if name == "chest" {
                    assert_eq!(
                        w.coordinator.runtime().overworld.chest_slots[&TARGET][0],
                        Some(stack("emerald", 9)?)
                    );
                    assert_eq!(balance(&w, "emerald"), 0);
                }
            }
        }
    }
    for name in ["air", "water"] {
        prepare(&mut w, id, block(name)?, Some("oak_slab"))?;
        use_on(&mut w, id, ground, 2)?;
        let state = w.current_block_at_in_dim(DIM, TARGET).ok_or("slab")?;
        assert_eq!(
            vanilla_blocks::state_to_block(state),
            vanilla_blocks::state_to_block(block("oak_slab")?)
        );
        assert_eq!(vanilla_blocks::is_waterlogged(state), name == "water");
    }
    Ok(())
}

#[test]
fn scheduled_autosave_and_logout_each_preserve_grid_and_cursor_once() -> Result<(), String> {
    let live = SaveDir::new("active-grid")?;
    let copy = SaveDir::new("grid-copy")?;
    let mut world = live.open()?;
    let id = join(&mut world, PLAYER, "Crafter")?;
    ticks(&mut world, 1)?;
    let p = world
        .coordinator
        .runtime_mut()
        .players
        .get_mut(&PLAYER)
        .ok_or("player")?;
    p.slots[9] = Some(stack("nether_star", 3)?);
    p.slots[10] = Some(stack("emerald", 2)?);
    for slot in [9, 1, 10] {
        click(&mut world, id, 0, slot, ContainerClickMode::Pickup)?;
    }
    let snapshot = world
        .coordinator
        .runtime()
        .menu_slots(PLAYER, 0)
        .ok_or("menu")?;
    assert_eq!(snapshot[1], Some(stack("nether_star", 3)?));
    assert_eq!(
        world.coordinator.runtime().players[&PLAYER].cursor,
        Some(stack("emerald", 2)?)
    );
    ticks(&mut world, 99)?;
    assert_eq!(
        world
            .coordinator
            .persistence_status()
            .ok_or("writer")?
            .last_enqueued_generation,
        1
    );
    world
        .coordinator
        .flush_persistence()
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        world.coordinator.runtime().menu_slots(PLAYER, 0),
        Some(snapshot)
    );
    assert_eq!(
        world.coordinator.runtime().players[&PLAYER].cursor,
        Some(stack("emerald", 2)?)
    );
    std::fs::copy(live.0.join("region.ilrg"), copy.0.join("region.ilrg"))
        .map_err(|e| e.to_string())?;
    world.remove_player(id);
    save(world)?;
    for dir in [&copy, &live] {
        for _ in 0..2 {
            let mut world = dir.open()?;
            let id = join(&mut world, PLAYER, "Crafter")?;
            assert_eq!(balance(&world, "nether_star"), 3);
            assert_eq!(balance(&world, "emerald"), 2);
            world.remove_player(id);
            save(world)?;
        }
    }
    Ok(())
}

#[test]
fn voluntary_drops_and_mining_conserve_stacks_at_capacity() -> Result<(), String> {
    let cap = ironleaf_sim::entities::MAX_NON_PLAYER_ENTITIES_PER_SHARD;
    for start in [0, cap - 1, cap] {
        let (mut w, id) = flat_mob_arena()?;
        prepare(&mut w, id, block("stone")?, Some("wooden_pickaxe"))?;
        dig(&mut w, id, 0, 1, 1)?;
        ticks(&mut w, 23)?;
        fill(&mut w, start)?;
        dig(&mut w, id, 3, 1, 2)?;
        assert_eq!(
            w.current_block_at_in_dim(DIM, TARGET),
            Some(VanillaBlockState::AIR)
        );
        let shard = &w.coordinator.runtime().overworld.entities;
        let earned: u32 = shard
            .persisted_entities()
            .filter_map(|e| match &e.kind {
                EntityKindState::Item(st)
                    if vanilla_items::item_name(st.item) == Some("cobblestone") =>
                {
                    Some(u32::from(st.count))
                }
                _ => None,
            })
            .sum();
        assert_eq!(earned, 1);
        assert!(shard.non_player_count() <= cap);
        let p = w
            .coordinator
            .runtime_mut()
            .players
            .get_mut(&PLAYER)
            .ok_or("player")?;
        p.slots[3] = Some(stack("diamond", 7)?);
        dig(&mut w, id, 5, 1, 3)?;
        assert_eq!(balance(&w, "diamond"), 7);
        dig(&mut w, id, 4, 1, 4)?;
        assert_eq!(balance(&w, "diamond"), 7);
        assert_eq!(drops(&w, "diamond"), if start == 0 { 7 } else { 0 });
        if start > 0 {
            let p = w
                .coordinator
                .runtime_mut()
                .players
                .get_mut(&PLAYER)
                .ok_or("player")?;
            p.cursor = Some(stack("emerald", 4)?);
            click(&mut w, id, 0, -999, ContainerClickMode::Pickup)?;
            click(&mut w, id, 0, 39, ContainerClickMode::Throw)?;
            assert_eq!(
                w.coordinator.runtime().players[&PLAYER].cursor,
                Some(stack("emerald", 4)?)
            );
            assert_eq!(balance(&w, "diamond"), 7);
            assert_eq!(drops(&w, "diamond"), 0);
        }
    }
    Ok(())
}

#[test]
fn edit_limit_refuses_new_positions_and_keeps_deliberate_air_and_player_progress()
-> Result<(), String> {
    use ironleaf_storage::region_checkpoint::MAX_REGION_DELTAS as LIMIT;
    let dir = SaveDir::new("edit-limit")?;
    let mut world = dir.open()?;
    let _id = join(&mut world, PLAYER, "Builder")?;
    let runtime = world.coordinator.runtime_mut();
    let stone = block("stone")?;
    // Populate the cold part of the map without generating 262,143 blocks.
    let edits = &mut runtime.overworld.block_deltas;
    for n in 0..LIMIT - 1 {
        edits.insert(
            BlockPos {
                x: 48 + (n / 4096) as i32,
                y: 150 + (n % 64) as i32,
                z: 48 + (n / 64 % 64) as i32,
            },
            stone,
        );
    }
    assert_eq!(edits.len(), LIMIT - 1);
    assert!(runtime.edit_pressure().is_some());
    let p = runtime.players.get_mut(&PLAYER).ok_or("player")?;
    p.selected_slot = 3;
    p.slots[3] = Some(stack("wooden_pickaxe", 1)?);
    let before = p.slots.clone();
    let refused = BlockPos { x: 4, y: 140, z: 4 };
    let prior = runtime.get_block(DIM, refused).map_err(|e| e.to_string())?;
    // A two-block operation cannot use the final slot and leave half a structure.
    assert!(
        runtime
            .fill_blocks_by_name(DIM, TARGET, CardinalDirection::Up.offset(TARGET), "stone")
            .is_err()
    );
    assert_eq!(runtime.overworld.block_deltas.len(), LIMIT - 1);
    let other = BlockPos {
        x: TARGET.x + 1,
        ..TARGET
    };
    let original_state = world.current_block_at_in_dim(DIM, TARGET);
    for mode in [FillMode::Hollow, FillMode::Outline, FillMode::Destroy] {
        assert!(
            world
                .fill_blocks_with_mode(DIM, PLAYER, TARGET, other, "stone", mode)
                .is_err()
        );
        assert_eq!(world.current_block_at_in_dim(DIM, TARGET), original_state);
        assert_eq!(
            world.coordinator.runtime().overworld.block_deltas.len(),
            LIMIT - 1
        );
    }
    replace(&mut world, TARGET, stone)?;
    world.coordinator.mark_dirty();
    let first = world
        .coordinator
        .flush_persistence()
        .map_err(|e| format!("{e:?}"))?
        .ok_or("save")?;
    let runtime = world.coordinator.runtime_mut();
    assert_eq!(runtime.overworld.block_deltas.len(), LIMIT);
    assert!(runtime.set_block(DIM, refused, stone).is_err());
    assert_eq!(
        runtime.get_block(DIM, refused).map_err(|e| e.to_string())?,
        prior
    );
    assert_eq!(runtime.players[&PLAYER].slots, before);
    assert!(!runtime.overworld.block_deltas.contains_key(&refused));
    assert!(
        runtime
            .edit_pressure()
            .is_some_and(|(_, _, refused)| refused >= 2)
    );
    // Replacing an existing key is legal, even at the exact format ceiling.
    replace(&mut world, TARGET, VanillaBlockState::AIR)?;
    world
        .coordinator
        .runtime_mut()
        .players
        .get_mut(&PLAYER)
        .ok_or("player")?
        .slots[6] = Some(stack("emerald", 4)?);
    let last = save(world)?;
    assert!(last > first);
    let mut reopened = dir.open()?;
    let restored = &reopened.coordinator.runtime().overworld.block_deltas;
    assert_eq!(restored.len(), LIMIT);
    assert_eq!(restored.get(&TARGET), Some(&VanillaBlockState::AIR));
    assert!(!restored.contains_key(&refused));
    join(&mut reopened, PLAYER, "Builder")?;
    assert_eq!(balance(&reopened, "emerald"), 4);
    assert_eq!(
        reopened
            .coordinator
            .loaded_checkpoint()
            .ok_or("save")?
            .generation,
        last
    );
    Ok(())
}

#[cfg(feature = "railway-playtest")]
fn enqueue_invalid_snapshot(world: &mut MultiplayerWorld) -> Result<u64, String> {
    use ironleaf_storage::region_checkpoint::MAX_REGION_DELTAS as LIMIT;
    let stone = block("stone")?;
    // Bypass admission to inject a bad snapshot, not a player edit.
    let map = &mut world.coordinator.runtime_mut().nether.block_deltas;
    let valid = std::mem::take(map);
    for n in 0..=LIMIT {
        map.insert(
            BlockPos {
                x: n as i32,
                y: 70,
                z: 0,
            },
            stone,
        );
    }
    let bad = world
        .coordinator
        .enqueue_checkpoint()
        .map_err(|e| format!("{e:?}"))?
        .ok_or("writer")?;
    world.coordinator.runtime_mut().nether.block_deltas = valid;
    Ok(bad)
}

#[cfg(feature = "railway-playtest")]
#[test]
fn tick_observes_rejection_without_flush_and_recovers_after_durable_retry() -> Result<(), String> {
    use ironleaf_storage::region_checkpoint::RegionCheckpointError;
    let dir = SaveDir::new("rejected")?;
    let mut world = dir.open()?;
    let _ = join(&mut world, PLAYER, "Builder")?;
    world.coordinator.mark_dirty();
    let prior = world
        .coordinator
        .flush_persistence()
        .map_err(|e| format!("{e:?}"))?
        .ok_or("save")?;
    let file = dir.0.join("region.ilrg");
    let before = std::fs::read(&file).map_err(|e| e.to_string())?;
    let mut monitor = runtime_server::SaveMonitor::default();
    let bad = enqueue_invalid_snapshot(&mut world)?;
    let wait = |world: &MultiplayerWorld| -> Result<_, String> {
        let started = std::time::Instant::now();
        loop {
            let status = world.coordinator.persistence_status().ok_or("writer")?;
            if status.in_flight_generation.is_none() && status.queued_generation.is_none() {
                return Ok(status);
            }
            if started.elapsed().as_secs() > 10 {
                return Err("writer did not finish".into());
            }
            std::thread::yield_now();
        }
    };
    let failed = wait(&world)?;
    assert_eq!(
        failed.validation_error,
        Some(RegionCheckpointError::BlockDeltaLimit)
    );
    assert_eq!(failed.failed_generation, Some(bad));
    assert_eq!(failed.last_committed_generation, prior);
    assert!(failed.has_error);
    assert_eq!(monitor.observe(failed, false), Some("failed"));
    ticks(&mut world, 1)?;
    assert_eq!(std::fs::read(&file).map_err(|e| e.to_string())?, before);
    let still = world.coordinator.persistence_status().ok_or("status")?;
    assert_eq!(monitor.observe(still, true), Some("failed"));
    let good = world
        .coordinator
        .enqueue_checkpoint()
        .map_err(|e| format!("{e:?}"))?
        .ok_or("writer")?;
    let durable = wait(&world)?;
    assert!(good > bad);
    assert_eq!(durable.last_committed_generation, good);
    assert_eq!(monitor.observe(durable, false), Some("recovered"));
    assert_eq!(monitor.observe(durable, false), None);

    // An idle server can have an old save. Only an outstanding write
    // starts the stall timer, and only a durable write clears the alert.
    let mut delayed = durable;
    delayed.durable_age = std::time::Duration::from_secs(3600);
    assert_eq!(monitor.observe(delayed, true), None);
    delayed.last_enqueued_generation += 1;
    delayed.outstanding_age = Some(std::time::Duration::from_secs(29));
    assert_eq!(monitor.observe(delayed, false), None);
    delayed.outstanding_age = Some(std::time::Duration::from_secs(30));
    assert_eq!(monitor.observe(delayed, false), Some("stalled"));
    delayed.outstanding_age = None;
    assert_eq!(monitor.observe(delayed, false), None);
    delayed.last_committed_generation = delayed.last_enqueued_generation;
    assert_eq!(monitor.observe(delayed, false), Some("recovered"));
    assert_eq!(
        durable.committed_bytes as u64,
        std::fs::metadata(file).map_err(|e| e.to_string())?.len()
    );
    Ok(())
}

#[cfg(feature = "railway-playtest")]
#[test]
fn isolated_backup_restore_verifies_animals_terrain_inventory_and_next_commit()
-> Result<(), Box<dyn std::error::Error>> {
    use ironleaf_storage::region_checkpoint::decode_region_checkpoint_v3;
    let original = SaveDir::new("backup-source")?;
    let copy = SaveDir::new("backup-isolated")?;
    let mut world = original.open()?;
    join(&mut world, PLAYER, "Keeper")?;
    let pos = BlockPos { x: 5, y: 110, z: 6 };
    let mut tool = stack("diamond_pickaxe", 1)?;
    tool.damage = 29;
    tool.with_enchantments(&[(EnchantmentId::EFFICIENCY, 3)], false);
    let rt = world.coordinator.runtime_mut();
    let player = rt.players.get_mut(&PLAYER).ok_or("player")?;
    player.slots[6] = Some(tool.clone());
    player.ender_chest[3] = Some(stack("emerald", 17)?);
    let dims = [
        (DIM, "stone", 200),
        (VanillaDimensionId::Nether, "dirt", 10),
        (VanillaDimensionId::End, "oak_planks", 6),
    ];
    for (dim, name, count) in dims {
        rt.set_block(dim, pos, block(name)?)?;
        for n in 0..count {
            rt.dim_runtime_mut(dim)
                .entities
                .spawn_entity(
                    if n % 2 == 0 {
                        EntityTypeId::COW
                    } else {
                        EntityTypeId::HORSE
                    },
                    dim,
                    [f64::from(n % 16) + 0.5, 111., f64::from(n / 16) + 0.5],
                )
                .map_err(|e| format!("{e:?}"))?;
        }
    }
    let original_generation = save(world)?;
    let source = original.0.join("region.ilrg");
    let snapshot = std::fs::read(&source)?;
    let initial = decode_region_checkpoint_v3(&snapshot).map_err(|e| format!("{e:?}"))?;
    assert_eq!(initial.generation, original_generation);
    std::fs::copy(&source, copy.0.join("region.ilrg"))?;
    let mut generation = original_generation;
    for pass in 0..3 {
        let mut restored = copy.open()?;
        let cp = restored
            .coordinator
            .loaded_checkpoint()
            .ok_or("missing checkpoint")?;
        assert_eq!(cp.generation, generation);
        assert_eq!(cp.seed, initial.seed);
        let sample = runtime_server::sample_animals(&restored.coordinator);
        assert_eq!(
            (sample.saved, sample.matched, sample.current),
            (216, 216, [200, 10, 6])
        );
        for (dim, name, _) in dims {
            assert_eq!(
                restored.coordinator.runtime().get_block(dim, pos)?,
                block(name)?
            );
            let actors = |checkpoint: &ironleaf_storage::region_checkpoint::RegionCheckpointV3| {
                checkpoint
                    .dimensions
                    .iter()
                    .filter(|d| d.dimension_key == dim.as_str())
                    .flat_map(|d| &d.entities)
                    .map(|e| (e.uuid, e.type_id))
                    .collect::<std::collections::BTreeSet<_>>()
            };
            assert_eq!(actors(&initial), actors(cp));
        }
        join(&mut restored, PLAYER, "Keeper")?;
        let p = restored
            .coordinator
            .runtime_mut()
            .players
            .get_mut(&PLAYER)
            .ok_or("player")?;
        assert_eq!(p.slots[6].as_ref(), Some(&tool));
        assert_eq!(
            p.ender_chest[3],
            Some(stack("emerald", if pass == 0 { 17 } else { 18 })?)
        );
        if pass == 0 {
            p.ender_chest[3] = Some(stack("emerald", 18)?);
            let failed = enqueue_invalid_snapshot(&mut restored)?;
            assert!(restored.coordinator.flush_persistence().is_err());
            let status = restored.coordinator.persistence_status().ok_or("writer")?;
            assert_eq!(status.failed_generation, Some(failed));
            assert_eq!(status.last_committed_generation, original_generation);
            assert_eq!(std::fs::read(copy.0.join("region.ilrg"))?, snapshot);
            generation = save(restored)?;
            assert!(generation > failed);
        }
    }
    assert_eq!(std::fs::read(&source)?, snapshot);
    assert_eq!(std::fs::read(copy.0.join("region.ilrg.safety"))?, snapshot);
    Ok(())
}

#[test]
fn a_stacked_drink_must_have_room_for_the_returned_bottle() -> Result<(), String> {
    use ironleaf_sim::entities::{MAX_NON_PLAYER_ENTITIES_PER_SHARD, MAX_PENDING_LOOT_PER_SHARD};
    let (mut world, id) = flat_mob_arena()?;
    let slot = usize::from(world.players[&id].selected_slot);
    let player = world
        .coordinator
        .runtime_mut()
        .players
        .get_mut(&PLAYER)
        .ok_or("player")?;
    player.slots[..36].fill(Some(stack("stone", 64)?));
    player.slots[slot] = Some(stack("honey_bottle", 2)?);
    fill(&mut world, MAX_NON_PLAYER_ENTITIES_PER_SHARD)?;
    world
        .coordinator
        .runtime_mut()
        .overworld
        .entities
        .reserve_loot(MAX_PENDING_LOOT_PER_SHARD)
        .map_err(|e| format!("{e:?}"))?;
    for (sequence, expected) in [(1, 2), (2, 1)] {
        world.handle_use_item(id, Hand::Main, sequence);
        world.world_tick += 40;
        world.sync_open_machines_and_active_actions();
        let rt = world.coordinator.runtime_mut();
        assert_eq!(
            rt.players[&PLAYER].slots[slot],
            Some(stack("honey_bottle", expected)?)
        );
        let bottles = rt.overworld.entities.persisted_entities().filter(|e| matches!(&e.kind, EntityKindState::Item(st) if vanilla_items::item_name(st.item) == Some("glass_bottle"))).count();
        assert_eq!(bottles, (2 - expected) as usize);
        if sequence == 1 {
            rt.overworld
                .entities
                .release_loot(MAX_PENDING_LOOT_PER_SHARD);
        }
    }
    Ok(())
}
