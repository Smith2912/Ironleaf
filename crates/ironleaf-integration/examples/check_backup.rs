//! Read an exported ILRG v3 file on stdin. Restore and re-encode twice
//! in memory without opening a save directory or advancing simulation.
#![forbid(unsafe_code)]

use ironleaf_integration::world_runtime::{WorldRuntime, WorldRuntimeConfig};
use ironleaf_sim::entities::{EntityCategory, EntityTypeId};
use ironleaf_storage::region_checkpoint::{
    MAX_REGION_CHECKPOINT_BYTES, RegionCheckpointV3, StoredDimensionData,
    decode_region_checkpoint_v3, encode_region_checkpoint_v3,
};
use std::{collections::BTreeMap, io::Read};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn animals(dim: &StoredDimensionData) -> Vec<([u8; 16], u16)> {
    let mut ids: Vec<_> = dim
        .entities
        .iter()
        .filter(|e| {
            EntityTypeId(e.type_id)
                .meta()
                .is_some_and(|m| m.category == EntityCategory::Creature)
        })
        .map(|e| (e.uuid, e.type_id))
        .collect();
    ids.sort_unstable();
    ids
}

fn reconcile(original: &RegionCheckpointV3, next: &RegionCheckpointV3) -> Result<()> {
    if next.seed != original.seed
        || next.dimensions.len() != original.dimensions.len()
        || next.players.len() != original.players.len()
    {
        return Err("seed, dimension count or player count changed".into());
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
        {
            return Err("inventory, cursor, ender chest or XP changed".into());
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
        if animals(dim) != animals(current) {
            return Err("animal identities or types changed".into());
        }
    }
    Ok(())
}

fn check(bytes: &[u8], seed: i64, generation: u64, expected_animals: usize) -> Result<()> {
    let original =
        decode_region_checkpoint_v3(bytes).map_err(|e| format!("decode failed {e:?}"))?;
    let count: usize = original.dimensions.iter().map(|d| animals(d).len()).sum();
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
    let mut current = original.clone();
    for _ in 0..2 {
        let world = WorldRuntime::from_checkpoint_v3(config.clone(), &current)?;
        let next = current
            .generation
            .checked_add(1)
            .ok_or("generation exhausted")?;
        let encoded = encode_region_checkpoint_v3(&world.to_checkpoint_v3(next)?)
            .map_err(|e| format!("encode failed {e:?}"))?;
        current =
            decode_region_checkpoint_v3(&encoded).map_err(|e| format!("reopen failed {e:?}"))?;
        if current.generation != next {
            return Err("generation did not advance".into());
        }
        reconcile(&original, &current)?;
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
    let mut data = encode_region_checkpoint_v3(&world.to_checkpoint_v3(21)?)
        .map_err(|e| format!("encode failed {e:?}"))?;
    check(&data, 17, 21, 1)?;
    assert!(check(&data, 17, 21, 2).is_err());
    assert!(check(&data, 17, 22, 1).is_err());
    assert!(check(&data, 18, 21, 1).is_err());
    data.pop();
    assert!(check(&data, 17, 21, 1).is_err());
    Ok(())
}
