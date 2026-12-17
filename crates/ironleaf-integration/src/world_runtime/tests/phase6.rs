//! Test the runtime with synthetic worlds only. No disk or network access.
use super::*;
use ironleaf_sim::entities::{
    EntityCategory, MAX_NON_PLAYER_ENTITIES_PER_SHARD, MAX_PENDING_LOOT_PER_SHARD,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn config() -> WorldRuntimeConfig {
    WorldRuntimeConfig {
        seed: 303,
        overworld_radius: 1,
        secondary_radius: 1,
        ..WorldRuntimeConfig::default()
    }
}

#[test]
fn resident_animals_pause_outside_simulation_and_resume_for_any_viewer() -> TestResult {
    let mut rt = WorldRuntime::new(config())?;
    let dim = DimensionId::Overworld;
    let home = ChunkPos { x: 0, z: 0 };
    let away = ChunkPos { x: -20, z: 0 };
    rt.ensure_chunk(dim, home)?;
    rt.set_gamerule("spawn_mobs", "false")?;
    let cow = rt.spawn_mob(dim, EntityTypeId::COW, [1., 180., 1.])?;
    let horse = rt.spawn_mob(dim, EntityTypeId::HORSE, [8., 180., 8.])?;
    let ages = |rt: &WorldRuntime| {
        [cow, horse].map(|id| rt.overworld.entities.get(id).map(|e| e.age_ticks))
    };
    let step = |rt: &mut WorldRuntime, centers: &[ChunkPos], spawn| -> TestResult {
        let state = rt.dimensions.dimension_mut(dim);
        state.prioritize_simulation_chunks(centers, 12, 2, spawn);
        assert!(state.store().is_loaded(home));
        rt.step_tick()?;
        Ok(())
    };
    step(&mut rt, &[away], Some(home))?;
    assert_eq!(ages(&rt), [Some(0); 2]);
    step(&mut rt, &[away, home], Some(home))?;
    assert_eq!(ages(&rt), [Some(1); 2]);
    step(&mut rt, &[], None)?;
    step(&mut rt, &[away], None)?;
    assert_eq!(ages(&rt), [Some(1); 2]);
    step(&mut rt, &[home], None)?;
    assert_eq!(ages(&rt), [Some(2); 2]);
    Ok(())
}

#[test]
fn over_limit_herds_and_pending_rewards_survive_two_full_world_reopens() -> TestResult {
    let mut rt = WorldRuntime::new(config())?;
    let dims = [
        DimensionId::Overworld,
        DimensionId::Nether,
        DimensionId::End,
    ];
    let armor = items::item_from_name("diamond_horse_armor").ok_or("armor")?;
    let emerald = items::item_from_name("emerald").ok_or("emerald")?;
    let animals = |rt: &WorldRuntime, dim| {
        rt.dim_runtime(dim)
            .entities
            .entities()
            .iter()
            .filter(|e| e.meta().category == EntityCategory::Creature)
            .map(|e| (e.uuid, (e.type_id, e.pos, e.health, e.custom_name.clone())))
            .collect::<BTreeMap<_, _>>()
    };
    for dim in dims {
        for i in 0..MAX_NON_PLAYER_ENTITIES_PER_SHARD {
            let ty = if i == 0 {
                EntityTypeId::HORSE
            } else {
                EntityTypeId::COW
            };
            let id = rt.spawn_mob(dim, ty, [500. + 2. * i as f64, 90., 0.])?;
            if i == 0 {
                let horse = rt
                    .dim_runtime_mut(dim)
                    .entities
                    .get_mut(id)
                    .ok_or("horse")?;
                horse.custom_name = Some("Scout".into());
                let EntityKindState::Mount(m) = &mut horse.kind else {
                    return Err("missing mount".into());
                };
                m.owner_uuid = Some([7; 16]);
                m.tamed = true;
                m.saddled = true;
                m.armor_item = Some(armor);
            }
        }
        for _ in 0..MAX_PENDING_LOOT_PER_SHARD / 2 {
            rt.spawn_item_stack_entity(dim, [2., 90., 2.], RuntimeItemStack::new(emerald, 3))?;
            rt.spawn_loot_xp(dim, [3., 90., 3.], 7)?;
        }
        assert!(!rt.can_drop_now(dim));
        assert!(rt.spawn_loot_xp(dim, [3., 90., 3.], 1).is_err());
    }
    let original = dims.map(|dim| animals(&rt, dim));
    for generation in 1..=2 {
        let cp = rt.to_checkpoint_v3(generation)?;
        let bytes = encode_region_checkpoint_v3(&cp).map_err(|e| format!("{e:?}"))?;
        rt = WorldRuntime::upgrade_and_restore(config(), &bytes)
            .map_err(|e| format!("reopen {generation}: {e:?}"))?;
        for (dim, expected) in dims.into_iter().zip(&original) {
            assert_eq!(expected.len(), 512);
            assert_eq!(&animals(&rt, dim), expected);
            let shard = &rt.dim_runtime(dim).entities;
            assert_eq!(shard.pending_loot_count(), MAX_PENDING_LOOT_PER_SHARD);
            let horse = shard
                .entities()
                .iter()
                .find(|e| e.type_id == EntityTypeId::HORSE)
                .ok_or("horse")?;
            let EntityKindState::Mount(m) = &horse.kind else {
                return Err("missing mount".into());
            };
            assert!(m.tamed && m.saddled);
            assert_eq!(m.owner_uuid, Some([7; 16]));
            assert_eq!(m.armor_item, Some(armor));
            let (mut xp, mut items) = (0, 0);
            for e in shard.persisted_entities() {
                match &e.kind {
                    EntityKindState::XpOrb(orb) => xp += orb.value,
                    EntityKindState::Item(stack) => {
                        assert_eq!(stack.item, emerald);
                        items += u32::from(stack.count);
                    }
                    _ => {}
                }
            }
            assert_eq!((items, xp), (768, 1792));
            assert_eq!(shard.loot_capacity(), 0);
        }
    }
    Ok(())
}

#[test]
fn arena_waits_for_all_eleven_slots_and_initializes_once() -> TestResult {
    let mut rt = WorldRuntime::new(config())?;
    let dim = DimensionId::End;
    let center = ChunkPos { x: 0, z: 0 };
    for _ in 0..501 {
        rt.spawn_mob(dim, EntityTypeId::COW, [800., 90., 1.])?;
    }
    let temporary = rt.spawn_mob(dim, EntityTypeId::SNOWBALL, [1., 90., 1.])?;
    for _ in 0..2 {
        rt.ensure_dimension_adapter(dim, center)?;
        assert!(!rt.dragon_arena_initialized);
        assert_eq!(rt.end.entities.non_player_count(), 502);
    }
    rt.end
        .entities
        .remove_entity(temporary)
        .ok_or("temporary projectile")?;
    for _ in 0..2 {
        rt.ensure_dimension_adapter(dim, center)?;
        assert!(rt.dragon_arena_initialized);
        assert_eq!(rt.end.entities.non_player_count(), 512);
        let count = |kind| {
            rt.end
                .entities
                .entities()
                .iter()
                .filter(|e| e.type_id == kind)
                .count()
        };
        assert_eq!(count(EntityTypeId::COW), 501);
        assert_eq!(count(EntityTypeId::END_CRYSTAL), 10);
        assert_eq!(count(EntityTypeId::ENDER_DRAGON), 1);
    }
    Ok(())
}
