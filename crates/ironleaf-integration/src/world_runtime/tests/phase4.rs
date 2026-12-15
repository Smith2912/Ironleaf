//! Phase 4 uses independently opened ILRG checkpoints throughout.
use super::*;
use ironleaf_sim::entities::EntityCategory;
use ironleaf_sim::mob_behaviors::{
    NATURAL_SPAWN_MAGIC_NUMBER, NaturalSpawnRules, NaturalSpawner, category_index,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;
const DIM: DimensionId = DimensionId::Overworld;
const PLAYER: [u8; 16] = [7; 16];
fn config() -> WorldRuntimeConfig {
    WorldRuntimeConfig {
        seed: 303,
        overworld_radius: 1,
        secondary_radius: 1,
        ..WorldRuntimeConfig::default()
    }
}
fn reopen(rt: &WorldRuntime, generation: u64) -> Result<WorldRuntime, Box<dyn std::error::Error>> {
    let cp = rt.to_checkpoint_v3(generation)?;
    let bytes = encode_region_checkpoint_v3(&cp).map_err(|e| format!("{e:?}"))?;
    Ok(WorldRuntime::upgrade_and_restore(config(), &bytes)?)
}
#[test]
fn travel_past_saved_cows_and_return_without_spawning_over_the_local_cap() -> TestResult {
    let mut rt = WorldRuntime::new(config())?;
    let home = BlockPos {
        x: 800,
        y: 135,
        z: 0,
    };
    rt.ensure_chunk(DIM, ChunkPos { x: 50, z: 0 })?;
    rt.set_default_spawn(DIM, home);
    rt.admit_or_get_player(PLAYER, "Walker".into());
    for x in 800..810 {
        rt.spawn_mob(DIM, EntityTypeId::COW, [x as f64, 135., 0.])?;
    }
    let cows = |rt: &WorldRuntime| {
        rt.overworld
            .entities
            .entities()
            .iter()
            .filter(|e| e.type_id == EntityTypeId::COW && !e.removed && e.pos[0] >= 800.)
            .map(|e| e.uuid)
            .collect::<BTreeSet<_>>()
    };
    let original = cows(&rt);
    assert_eq!(original.len(), 10);
    rt.remove_player(PLAYER).ok_or("logout")?;
    rt = reopen(&rt, 1)?;
    assert_eq!(cows(&rt), original);
    assert!(
        !rt.dimensions
            .dimension(DIM)
            .store()
            .is_loaded(ChunkPos { x: 50, z: 0 })
    );
    rt.set_default_spawn(DIM, BlockPos { x: 0, y: 135, z: 0 });
    rt.admit_or_get_player(PLAYER, "Walker".into());
    let grass = blocks::default_state_by_name("grass_block").ok_or("grass")?;
    for x in 1..=5 {
        for z in -2..=1 {
            rt.ensure_chunk(DIM, ChunkPos { x, z })?;
        }
    }
    let state = rt.dimensions.dimension_mut(DIM);
    for x in 28..83 {
        for z in -21..22 {
            state
                .set_block_raw(BlockPos { x, y: 134, z }, grass)
                .map_err(|e| format!("{e:?}"))?;
        }
    }
    let points: Vec<_> = (40..70)
        .step_by(5)
        .map(|x| BlockPos { x, y: 135, z: 0 })
        .collect();
    let creature = category_index(EntityCategory::Creature);
    let dr = &mut rt.overworld;
    let mut bridge = DimWorldBridge::new(
        DIM,
        state,
        dr.adapter.as_mut(),
        &mut rt.edit_budget,
        &mut dr.block_deltas,
        &mut dr.block_entities,
        0,
        6000,
        0,
        &rt.gamerules,
    );
    assert_eq!(
        NaturalSpawner::category_counts(&dr.entities, &bridge)[creature],
        0
    );
    for cycle in 1..=9 {
        bridge.world_tick = cycle * 400;
        NaturalSpawner::spawn_for_positions_with_rules(
            &mut dr.entities,
            &bridge,
            None,
            None,
            &points,
            NaturalSpawnRules {
                spawnable_chunks: NATURAL_SPAWN_MAGIC_NUMBER,
                allow_monsters: false,
            },
            cycle,
        );
    }
    assert_eq!(
        NaturalSpawner::category_counts(&dr.entities, &bridge)[creature],
        10
    );
    assert_eq!(cows(&rt), original);
    rt.remove_player(PLAYER).ok_or("logout")?;
    rt = reopen(&rt, 2)?;
    assert_eq!(cows(&rt), original);
    rt.ensure_chunk(DIM, ChunkPos { x: 50, z: 0 })?;
    rt.set_default_spawn(DIM, home);
    rt.admit_or_get_player(PLAYER, "Walker".into());
    let world = rt.dimensions.world(DIM);
    assert_eq!(
        NaturalSpawner::category_counts(&rt.overworld.entities, &world)[creature],
        10
    );
    assert_eq!(
        rt.overworld
            .entities
            .entities()
            .iter()
            .filter(|e| !e.removed && e.meta().category == EntityCategory::Creature)
            .count(),
        20
    );
    Ok(())
}

#[test]
fn old_records_default_once_and_explicit_zero_stays_spent_on_refresh() -> TestResult {
    let mut rt = WorldRuntime::new(config())?;
    rt.admit_or_get_player(PLAYER, "Walker".into());
    rt.apply_status_effect_by_name(PLAYER, "absorption", 50, 0, false, true)?;
    let mut old = rt.to_checkpoint_v3(1)?;
    old.settings = None;
    old.players[0].gameplay = None;
    let legacy = encode_region_checkpoint_v3(&old).map_err(|e| format!("{e:?}"))?;
    let mut rt = WorldRuntime::upgrade_and_restore(config(), &legacy)?;
    assert_eq!(rt.players[&PLAYER].absorption, 4.);
    assert_eq!(rt.players[&PLAYER].game_mode_id(), 0);
    assert!(rt.rule_bool("block_drops"));
    assert!(!rt.keep_inventory());
    rt.players.get_mut(&PLAYER).ok_or("player")?.absorption = 0.;
    let mut rt = reopen(&rt, 2)?;
    assert_eq!(rt.players[&PLAYER].absorption, 0.);
    rt.apply_status_effect_by_name(PLAYER, "absorption", 80, 0, false, true)?;
    assert_eq!(rt.players[&PLAYER].absorption, 0.);
    rt.apply_status_effect_by_name(PLAYER, "absorption", 80, 1, false, true)?;
    assert_eq!(rt.players[&PLAYER].absorption, 4.);
    rt.clear_status_effects(PLAYER, Some("absorption"))?;
    rt.apply_status_effect_by_name(PLAYER, "absorption", 80, 0, false, true)?;
    assert_eq!(rt.players[&PLAYER].absorption, 4.);
    Ok(())
}

#[test]
fn consumed_absorption_is_spent_before_health_and_expires_on_the_last_tick() -> TestResult {
    let mut rt = WorldRuntime::new(config())?;
    rt.admit_or_get_player(PLAYER, "Keeper".into());
    let player = rt.players.get_mut(&PLAYER).ok_or("player")?;
    let grant = |duration, amplifier| ActiveEffect::new(EffectId::ABSORPTION, duration, amplifier);
    assert!(player.apply_consumed_effect(grant(50, 0)));
    assert_eq!(player.absorption, 4.);
    player.apply_consumed_vitals(0., 3.);
    assert_eq!((player.absorption, player.health), (1., 20.));
    assert!(player.apply_consumed_effect(grant(75, 0)));
    assert_eq!(player.absorption, 1.);
    assert!(player.apply_consumed_effect(grant(90, 1)));
    assert_eq!(player.absorption, 5.);
    assert!(!player.apply_consumed_effect(grant(120, 0)));
    assert_eq!(player.absorption, 5.);
    let mut rt = reopen(&rt, 1)?;
    rt.apply_status_effect_by_name(PLAYER, "instant_damage", 1, 0, false, true)?;
    let player = rt.players.get_mut(&PLAYER).ok_or("player")?;
    assert_eq!((player.absorption, player.health), (0., 19.));
    let clear = ironleaf_java::gameplay_inventory::ConsumeEffect::Clear(());
    assert!(player.consume_effects(&[clear], 0));
    assert!(player.apply_consumed_effect(grant(1, 0)));
    assert_eq!(player.absorption, 4.);
    rt.step_tick()?;
    let player = &rt.players[&PLAYER];
    assert!(!player.effects.has(EffectId::ABSORPTION));
    assert_eq!(player.absorption, 0.);
    let rt = reopen(&rt, 2)?;
    assert_eq!(rt.players[&PLAYER].absorption, 0.);
    Ok(())
}
