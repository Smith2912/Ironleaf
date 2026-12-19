//! Read an exported ILRG v3 file on stdin. Restore and re-encode twice
//! in memory without opening a save directory or advancing simulation.
#![forbid(unsafe_code)]

use ironleaf_integration::world_runtime::{WorldRuntime, WorldRuntimeConfig};
use ironleaf_sim::entities::{EntityCategory, EntityTypeId};
use ironleaf_storage::region_checkpoint::{
    MAX_REGION_CHECKPOINT_BYTES, RegionCheckpointV3, StoredDimensionData, StoredEntityKindV3,
    StoredEntityRecord, decode_region_checkpoint_v3, encode_region_checkpoint_v3,
};
use std::{collections::BTreeMap, io::Read};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn animals(dim: &StoredDimensionData) -> Vec<&StoredEntityRecord> {
    let mut records: Vec<_> = dim
        .entities
        .iter()
        .filter(|e| {
            EntityTypeId(e.type_id)
                .meta()
                .is_some_and(|m| m.category == EntityCategory::Creature)
        })
        .collect();
    records.sort_unstable_by_key(|e| e.uuid);
    records
}

// Compare persistent ownership and equipment. Transient entity IDs
// (e.g. the brain's current target) may change on a restore.
fn animal_matches(before: &StoredEntityRecord, after: &StoredEntityRecord) -> bool {
    fn name(e: &StoredEntityRecord) -> Option<&str> {
        e.instance.as_ref()?.custom_name.as_deref()
    }
    before.uuid == after.uuid
        && before.type_id == after.type_id
        && before.position == after.position
        && before.health == after.health
        && (before.instance.is_none() || name(before) == name(after))
        && match (&before.kind, &after.kind) {
            (Some(StoredEntityKindV3::Mob(a)), Some(StoredEntityKindV3::Mob(b))) => {
                a.tamed_owner == b.tamed_owner
                    && a.sitting == b.sitting
                    && a.persistent == b.persistent
                    && a.collar_color == b.collar_color
                    && a.wool_color == b.wool_color
                    && a.sheared == b.sheared
                    && a.is_baby == b.is_baby
            }
            (Some(StoredEntityKindV3::Mount(a)), Some(StoredEntityKindV3::Mount(b))) => a == b,
            (None, _) => true, // Earlier records did not store a brain.
            _ => before.kind == after.kind,
        }
}

fn reconcile(original: &RegionCheckpointV3, next: &RegionCheckpointV3) -> Result<()> {
    if next.seed != original.seed
        || next.dimensions.len() != original.dimensions.len()
        || next.players.len() != original.players.len()
    {
        return Err("seed, dimension count or player count changed".into());
    }
    if original.spawn_pos != next.spawn_pos
        || original.spawn_dimension != next.spawn_dimension
        || original.surveys != next.surveys
        || (original.settings.is_some() && original.settings != next.settings)
    {
        return Err("world spawn, settings or map data changed".into());
    }
    for player in &original.players {
        let current = next
            .players
            .iter()
            .find(|p| p.player_uuid == player.player_uuid)
            .ok_or("missing player")?;
        if player.slots != current.slots
            || player.ender_chest != current.ender_chest
            || player.cursor != current.cursor
            || player.xp_total != current.xp_total
            || player.xp_level != current.xp_level
            || player.xp_progress != current.xp_progress
        {
            return Err("inventory, cursor, ender chest or XP changed".into());
        }
        if player.dimension_key != current.dimension_key
            || player.position != current.position
            || player.food != current.food
            || player.health != current.health
        {
            return Err("player position, dimension or vitals changed".into());
        }
        if player.respawn != current.respawn
            || (player.gameplay.is_some() && player.gameplay != current.gameplay)
        {
            return Err("personal spawn, mode or remaining absorption changed".into());
        }
    }
    for dim in &original.dimensions {
        let current = next
            .dimensions
            .iter()
            .find(|d| d.dimension_key == dim.dimension_key)
            .ok_or("missing dimension")?;
        let blocks =
            |d: &StoredDimensionData| d.block_deltas.iter().copied().collect::<BTreeMap<_, _>>();
        if dim.block_deltas.len() != current.block_deltas.len()
            || blocks(dim) != blocks(current)
            || dim.chest_slots != current.chest_slots
            || dim.furnaces != current.furnaces
            || dim.brewing_stands != current.brewing_stands
        {
            return Err("terrain or storage changed".into());
        }
        // The active list and queued rewards share one ordered stream.
        // Legacy ground entries can append new stacks during the first import.
        let rewards = |e: &&StoredEntityRecord| {
            matches!(
                EntityTypeId(e.type_id),
                EntityTypeId::ITEM | EntityTypeId::EXPERIENCE_ORB
            )
        };
        let mut restored = current.entities.iter().filter(rewards);
        for original in dim.entities.iter().filter(rewards) {
            let reward = restored.next().ok_or("missing item or XP")?;
            if original.uuid != reward.uuid
                || original.type_id != reward.type_id
                || original.position != reward.position
                || (original.kind.is_some() && original.kind != reward.kind)
                || original.payload != reward.payload
            {
                return Err("item or XP identity, order, position or contents changed".into());
            }
        }
        if dim.ground.entries.is_empty() && restored.next().is_some() {
            return Err("unexpected item or XP".into());
        }
        let before = animals(dim);
        let after = animals(current);
        if before.len() != after.len()
            || before.iter().zip(after).any(|(a, b)| !animal_matches(a, b))
        {
            return Err(
                "animal identity, species, location, health or saved traits changed".into(),
            );
        }
    }
    Ok(())
}

fn check(bytes: &[u8], seed: i64, generation: u64, expected_animals: usize) -> Result<()> {
    let original =
        decode_region_checkpoint_v3(bytes).map_err(|e| format!("decode failed {e:?}"))?;
    let mut seen = std::collections::BTreeSet::new();
    // Each dimension allocates its own deterministic IDs. Match the
    // server's restore check and reject duplicates within that dimension.
    for dim in &original.dimensions {
        for animal in animals(dim) {
            if !seen.insert((&dim.dimension_key, animal.uuid)) {
                return Err("duplicate animal identity in dimension".into());
            }
        }
    }
    let count = seen.len();
    if original.generation != generation
        || original.seed != seed
        || count != expected_animals
        || original.dimensions.len() != 3
    {
        return Err("unexpected generation, seed, animal count or dimension count".into());
    }
    let config = WorldRuntimeConfig {
        seed,
        overworld_radius: 1,
        secondary_radius: 1,
        ..Default::default()
    };
    let mut current = original;
    for _ in 0..2 {
        let world = WorldRuntime::from_checkpoint_v3(config.clone(), &current)?;
        let next = current
            .generation
            .checked_add(1)
            .ok_or("generation exhausted")?;
        let encoded = encode_region_checkpoint_v3(&world.to_checkpoint_v3(next)?)
            .map_err(|e| format!("encode failed {e:?}"))?;
        let reopened =
            decode_region_checkpoint_v3(&encoded).map_err(|e| format!("reopen failed {e:?}"))?;
        if reopened.generation != next {
            return Err("generation did not advance".into());
        }
        // Compare adjacent checkpoints so defaults supplied for legacy
        // records are also verified on the second reopen.
        reconcile(&current, &reopened)?;
        current = reopened;
        println!(
            "verified in memory generation={next} bytes={} players={} animals={count} dimensions=3",
            encoded.len(),
            current.players.len()
        );
    }
    Ok(())
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let usage =
        "supply expected seed, generation and animal count with an exported ILRG v3 file on stdin";
    let seed = args.next().ok_or(usage)?.parse()?;
    let generation = args.next().ok_or(usage)?.parse()?;
    let count = args.next().ok_or(usage)?.parse()?;
    if args.next().is_some() {
        return Err(usage.into());
    }
    // ILRG v3 has a 21-byte header in addition to the bounded payload.
    let limit = MAX_REGION_CHECKPOINT_BYTES + 21;
    let mut bytes = Vec::new();
    std::io::stdin()
        .lock()
        .take((limit + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err("oversized checkpoint".into());
    }
    check(&bytes, seed, generation, count)
}

#[test]
fn verifies_two_reopens_and_refuses_mismatched_or_corrupt_input() -> Result<()> {
    use ironleaf_integration::world_runtime::RuntimeItemStack;
    use ironleaf_model::{BlockPos, DimensionId, blocks, items};
    let mut world = WorldRuntime::new(WorldRuntimeConfig {
        seed: 17,
        overworld_radius: 1,
        secondary_radius: 1,
        ..Default::default()
    })?;
    let id = [7; 16];
    world.admit_or_get_player(id, "Keeper".into());
    let player = world.players.get_mut(&id).ok_or("player")?;
    player.slots[3] = Some(RuntimeItemStack::new(
        items::item_from_name("emerald").ok_or("emerald")?,
        6,
    ));
    world.set_block(
        DimensionId::Overworld,
        BlockPos { x: 3, y: 114, z: 3 },
        blocks::default_state_by_name("chest").ok_or("chest")?,
    )?;
    world.spawn_mob(DimensionId::Overworld, EntityTypeId::HORSE, [4., 115., 4.])?;
    world.set_gamerule("keep_inventory", "true")?;
    world.set_default_spawn(
        DimensionId::Overworld,
        BlockPos {
            x: 25,
            y: 116,
            z: 2,
        },
    );
    world.set_difficulty(3)?;
    world.set_difficulty_locked(true);
    world.apply_status_effect_by_name(id, "absorption", 120, 0, false, true)?;
    let p = world.players.get_mut(&id).ok_or("player")?;
    p.creative = true;
    p.absorption = 1.;
    world
        .surveys
        .push(ironleaf_storage::region_checkpoint::StoredSurvey {
            dim: DimensionId::Overworld,
            origin: ironleaf_model::ChunkPos { x: -4, z: -4 },
            colors: vec![42; ironleaf_storage::region_checkpoint::SURVEY_PIXELS],
        });
    let mut original = world.to_checkpoint_v3(21)?;
    let dim = original
        .dimensions
        .iter_mut()
        .find(|dim| !animals(dim).is_empty())
        .ok_or("animal dimension")?;
    let horse = dim
        .entities
        .iter_mut()
        .find(|e| EntityTypeId(e.type_id) == EntityTypeId::HORSE)
        .ok_or("horse")?;
    horse.instance.as_mut().ok_or("instance")?.custom_name = Some("Juniper".into());
    let Some(StoredEntityKindV3::Mount(mount)) = &mut horse.kind else {
        return Err("missing mount state".into());
    };
    mount.tamed = true;
    mount.owner_uuid = Some(id);
    mount.saddled = true;
    let duplicate = horse.clone();
    let mut altered = original.clone();
    altered.settings = None;
    assert!(reconcile(&original, &altered).is_err());
    altered = original.clone();
    altered.players[0]
        .gameplay
        .as_mut()
        .ok_or("player state")?
        .absorption = 4.;
    assert!(reconcile(&original, &altered).is_err());
    altered = original.clone();
    altered.surveys[0].colors[0] = 0;
    assert!(reconcile(&original, &altered).is_err());
    altered = original.clone();
    altered.players[0].health -= 1.;
    assert!(reconcile(&original, &altered).is_err());
    for change in 0..4 {
        let mut changed = original.clone();
        let horse = changed
            .dimensions
            .iter_mut()
            .flat_map(|d| &mut d.entities)
            .find(|e| EntityTypeId(e.type_id) == EntityTypeId::HORSE)
            .ok_or("horse")?;
        match change {
            0 => horse.position[2] += 1.,
            1 => horse.health -= 1.,
            2 => horse.instance.as_mut().ok_or("instance")?.custom_name = Some("Changed".into()),
            _ => {
                let Some(StoredEntityKindV3::Mount(mount)) = &mut horse.kind else {
                    return Err("missing mount state".into());
                };
                mount.owner_uuid = None;
                mount.saddled = false;
            }
        }
        assert!(reconcile(&original, &changed).is_err());
    }
    let mut repeated = original.clone();
    repeated.dimensions[0].entities.push(duplicate);
    if let Ok(bytes) = encode_region_checkpoint_v3(&repeated) {
        assert!(check(&bytes, 17, 21, 2).is_err());
    }
    let mut data =
        encode_region_checkpoint_v3(&original).map_err(|e| format!("encode failed {e:?}"))?;
    check(&data, 17, 21, 1)?;
    assert!(check(&data, 17, 21, 2).is_err());
    assert!(check(&data, 17, 22, 1).is_err());
    assert!(check(&data, 18, 21, 1).is_err());
    data.pop();
    assert!(check(&data, 17, 21, 1).is_err());
    Ok(())
}

#[test]
fn crowded_dimensions_keep_local_identities_and_ordered_rewards() -> Result<()> {
    use ironleaf_integration::world_runtime::RuntimeItemStack;
    use ironleaf_model::{DimensionId, items};
    use ironleaf_sim::entities::{EntityKindState, MAX_NON_PLAYER_ENTITIES_PER_SHARD};
    let mut world = WorldRuntime::new(WorldRuntimeConfig {
        seed: 27,
        overworld_radius: 1,
        secondary_radius: 1,
        ..Default::default()
    })?;
    let pos = [41., 76., -20.];
    let dim = DimensionId::Overworld;
    for d in [dim, DimensionId::Nether, DimensionId::End] {
        world.spawn_mob(d, EntityTypeId::HORSE, pos)?;
    }
    for _ in 1..MAX_NON_PLAYER_ENTITIES_PER_SHARD {
        world.spawn_mob(dim, EntityTypeId::COW, pos)?;
    }
    let mut tool = RuntimeItemStack::new(items::item_from_name("wooden_pickaxe").ok_or("tool")?, 1);
    tool.damage = 7;
    world.spawn_item_stack_entity(dim, pos, tool)?;
    let shard = &mut world.overworld.entities;
    let xp = shard
        .spawn_loot(EntityTypeId::EXPERIENCE_ORB, dim, pos)
        .map_err(|e| format!("{e:?}"))?;
    let EntityKindState::XpOrb(orb) = &mut shard.initializing_entity(xp).ok_or("orb")?.kind else {
        return Err("orb".into());
    };
    orb.value = 43;
    assert_eq!(shard.pending_loot_count(), 2);
    let original = world.to_checkpoint_v3(45)?;
    let bytes = encode_region_checkpoint_v3(&original).map_err(|e| format!("{e:?}"))?;
    check(&bytes, 27, 45, MAX_NON_PLAYER_ENTITIES_PER_SHARD + 2)?;
    for change in 0..4 {
        let mut damaged = original.clone();
        let records = &mut damaged
            .dimensions
            .iter_mut()
            .find(|d| d.dimension_key == dim.as_str())
            .ok_or("overworld")?
            .entities;
        let item = records
            .iter()
            .position(|e| EntityTypeId(e.type_id) == EntityTypeId::ITEM)
            .ok_or("item")?;
        match change {
            0 => {
                records.remove(item);
            }
            1 => records[item].payload.clear(),
            2 => records[item + 1].kind = Some(StoredEntityKindV3::XpOrb { value: 42 }),
            _ => records.swap(item, item + 1),
        }
        assert!(
            reconcile(&original, &damaged).is_err(),
            "reward change {change}"
        );
    }
    Ok(())
}
