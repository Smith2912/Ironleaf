//! Opt-in repair of an old unloaded-terrain physics failure. No ordinary
//! death, population target, or elapsed-time threshold triggers a recovery.
use super::{AsyncRegionError, MultiplayerError, RegionCheckpointV3, RegionStore, WorldRuntime};
use ironleaf_model::{BlockPos, ChunkPos, DimensionId, blocks};
use ironleaf_sim::entities::{EntityCategory, EntityTypeId, MAX_NON_PLAYER_ENTITIES_PER_SHARD};
use ironleaf_storage::region_checkpoint::{
    StoredDimensionData, StoredEntityKindV3, StoredEntityRecord,
};
use std::collections::{BTreeMap, BTreeSet};

const OW: DimensionId = DimensionId::Overworld;
const MAX_CASES: usize = 64;
const MAX_CHUNKS: usize = 128;
const RADIUS: i32 = 48;

fn overworld_index(save: &RegionCheckpointV3) -> Option<usize> {
    let mut found = save
        .dimensions
        .iter()
        .enumerate()
        .filter(|(_, d)| DimensionId::from_key(&d.dimension_key) == Some(OW));
    let (index, dim) = found.next()?;
    (found.next().is_none() && dim.dimension_key == OW.as_str()).then_some(index)
}

fn identity_counts(save: &RegionCheckpointV3) -> BTreeMap<[u8; 16], usize> {
    let mut counts = BTreeMap::new();
    for id in save
        .dimensions
        .iter()
        .flat_map(|d| d.entities.iter().map(|e| e.uuid))
        .chain(save.players.iter().map(|p| p.player_uuid))
    {
        *counts.entry(id).or_default() += 1;
    }
    counts
}

// Old builds integrated gravity through an absent column until the swept
// collision query reached the world floor and stopped vertical motion.
// A legitimate long fall in a shaft has a velocity or an unobstructed path.
fn stalled(e: &StoredEntityRecord) -> bool {
    let (Some(m), Some(s)) = (EntityTypeId(e.type_id).meta(), e.instance.as_ref()) else {
        return false;
    };
    let [x, y, z] = e.position;
    let bottom = f64::from(OW.geometry().min_y);
    m.category == EntityCategory::Creature
        && m.mob
        && !m.fall_damage_immune
        && !m.is_aquatic
        && m.flying_speed == 0.0
        && m.width <= 2.0
        && m.height <= 3.0
        && matches!(
            e.kind,
            Some(StoredEntityKindV3::Mob(_) | StoredEntityKindV3::Mount(_))
        )
        && x.abs() < 29_999_950.0
        && z.abs() < 29_999_950.0
        && (1.0..1.5).contains(&(y - bottom))
        && e.velocity[1] == 0.0
        && s.fall_distance.is_finite()
        && s.fall_distance >= 96.0
        && s.fall_distance > e.health + 3.0
        && e.health > 0.0
        && !s.on_ground
        && !s.no_gravity
        && !s.in_water
        && !s.in_lava
        && s.passenger_ids.is_empty()
        && s.riding_entity_id.is_none()
}

#[derive(Default, Debug)]
struct Counts {
    flagged: usize,
    confirmed: usize,
    recovered: usize,
    relocated: usize,
    conflicts: usize,
    no_site: usize,
    full: usize,
    max_distance: f64,
}

// Bound the number of generated columns. Never infer air from an absent
// chunk. ensure_chunk replays the current world's edits before inspection.
#[derive(Default)]
struct Terrain {
    checked: BTreeSet<ChunkPos>,
    surfaces: BTreeMap<(i32, i32), Option<i32>>,
}

impl Terrain {
    fn load(&mut self, world: &mut WorldRuntime, x: i32, z: i32) -> Result<bool, MultiplayerError> {
        let c = ChunkPos {
            x: x.div_euclid(16),
            z: z.div_euclid(16),
        };
        if world.dimensions.dimension(OW).store().is_loaded(c) {
            return Ok(true);
        }
        if self.checked.len() >= MAX_CHUNKS || !self.checked.insert(c) {
            return Ok(false);
        }
        world
            .ensure_chunk(OW, c)
            .map_err(MultiplayerError::Runtime)?;
        Ok(world.dimensions.dimension(OW).store().is_loaded(c))
    }

    fn blocked_fall(
        &mut self,
        world: &mut WorldRuntime,
        p: BlockPos,
        old_edits: &BTreeSet<BlockPos>,
    ) -> Result<bool, MultiplayerError> {
        if !self.load(world, p.x, p.z)? {
            return Ok(false);
        }
        // Require multiple naturally solid layers that were also present
        // before the player resumed. A mined drop shaft does not qualify.
        let edits = &world.dim_runtime(OW).block_deltas;
        let count = (p.y + 2..=0)
            .filter(|&y| {
                let b = BlockPos { y, ..p };
                !old_edits.contains(&b)
                    && !edits.contains_key(&b)
                    && world
                        .get_block(OW, b)
                        .is_ok_and(|s| blocks::is_solid(s) && blocks::blocks_motion(s))
            })
            .take(8)
            .count();
        Ok(count == 8)
    }

    fn find_site(
        &mut self,
        world: &mut WorldRuntime,
        origin: [f64; 3],
        wide: bool,
    ) -> Result<Option<[f64; 3]>, MultiplayerError> {
        // Visit the nearest possible landing sites first, including banks
        // up to three chunks away. Cache surface probes across herd members.
        let [ox, _, oz] = origin;
        let mut candidates = Vec::new();
        for dx in -RADIUS..=RADIUS {
            for dz in -RADIUS..=RADIUS {
                let x = ox.floor() as i32 + dx;
                let z = oz.floor() as i32 + dz;
                let d2 = (f64::from(x) + 0.5 - ox).powi(2) + (f64::from(z) + 0.5 - oz).powi(2);
                if d2 <= f64::from(RADIUS * RADIUS) {
                    candidates.push((d2, x, z));
                }
            }
        }
        candidates
            .sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        for (_, x, z) in candidates {
            if !self.load(world, x, z)? {
                continue;
            }
            let Some(y) = *self
                .surfaces
                .entry((x, z))
                .or_insert_with(|| surface(world, x, z))
            else {
                continue;
            };
            let pos = [f64::from(x) + 0.5, f64::from(y + 1), f64::from(z) + 0.5];
            if world.dim_runtime(OW).entities.entities().iter().any(|e| {
                !e.removed
                    && (e.pos[1] - pos[1]).abs() < 3.0
                    && (e.pos[0] - pos[0]).abs() < 2.0
                    && (e.pos[2] - pos[2]).abs() < 2.0
            }) {
                continue;
            }
            let mut clear = true;
            'neighborhood: for ox in -1..=1 {
                for oz in -1..=1 {
                    let (cx, cz) = (x + ox, z + oz);
                    if !self.load(world, cx, cz)?
                        || !clear_column(world, cx, y, cz, wide || (ox == 0 && oz == 0))
                    {
                        clear = false;
                        break 'neighborhood;
                    }
                }
            }
            if clear {
                return Ok(Some(pos));
            }
        }
        Ok(None)
    }
}

fn natural_floor(world: &WorldRuntime, p: BlockPos) -> bool {
    !world.dim_runtime(OW).block_deltas.contains_key(&p)
        && world
            .get_block(OW, p)
            .ok()
            .and_then(blocks::state_to_block)
            .and_then(blocks::block_meta)
            .is_some_and(|b| {
                matches!(
                    b.name,
                    "grass_block"
                        | "dirt"
                        | "coarse_dirt"
                        | "podzol"
                        | "stone"
                        | "sand"
                        | "gravel"
                        | "mycelium"
                        | "moss_block"
                        | "rooted_dirt"
                )
            })
}

fn clear_above(world: &WorldRuntime, p: BlockPos) -> bool {
    world.get_block(OW, p).is_ok_and(|s| {
        blocks::is_air(s)
            || blocks::state_to_block(s)
                .and_then(blocks::block_meta)
                .is_some_and(|b| {
                    matches!(
                        b.name,
                        "short_grass"
                            | "tall_grass"
                            | "fern"
                            | "large_fern"
                            | "leaf_litter"
                            | "wildflowers"
                            | "dandelion"
                            | "poppy"
                    )
                })
    })
}

fn surface(world: &WorldRuntime, x: i32, z: i32) -> Option<i32> {
    // Only accept natural ground in the surface band, under an open sky.
    for y in (56..OW.geometry().max_y()).rev() {
        let p = BlockPos { x, y, z };
        if !clear_above(world, p) {
            return (y < OW.geometry().max_y() - 3 && natural_floor(world, p)).then_some(y);
        }
    }
    None
}

fn clear_column(world: &WorldRuntime, x: i32, y: i32, z: i32, full_support: bool) -> bool {
    let base = BlockPos { x, y, z };
    (natural_floor(world, base)
        || (!full_support
            && clear_above(world, base)
            && natural_floor(world, BlockPos { y: y - 1, ..base })))
        && (1..=3).all(|dy| clear_above(world, BlockPos { y: y + dy, ..base }))
}

fn place(e: &mut StoredEntityRecord, pos: [f64; 3]) {
    e.position = pos;
    e.velocity = [0.0; 3];
    if let Some(s) = &mut e.instance {
        s.on_ground = true;
        s.horizontal_collision = false;
        s.vertical_collision = false;
        s.fall_distance = 0.0;
    }
}

fn recover(
    world: &mut WorldRuntime,
    old: &StoredDimensionData,
    current: &mut StoredDimensionData,
    prior_ids: &BTreeMap<[u8; 16], usize>,
    live_ids: &BTreeMap<[u8; 16], usize>,
) -> Result<Counts, MultiplayerError> {
    let mut result = Counts::default();
    let mut terrain = Terrain::default();
    let old_edits = old.block_deltas.iter().map(|(p, _)| *p).collect();
    let mut next_id = current
        .entities
        .iter()
        .filter_map(|e| e.instance.as_ref().map(|s| s.entity_id))
        .max()
        .unwrap_or(0);
    for saved in old.entities.iter().filter(|e| stalled(e)).take(MAX_CASES) {
        result.flagged += 1;
        let id = saved.uuid;
        let at_limit = current.entities.len() >= MAX_NON_PLAYER_ENTITIES_PER_SHARD;
        let existing = current.entities.iter_mut().find(|e| e.uuid == id);
        if id == [0; 16]
            || prior_ids.get(&id) != Some(&1)
            || live_ids.get(&id).copied().unwrap_or(0) != usize::from(existing.is_some())
        {
            result.conflicts += 1;
            continue;
        }
        if let Some(e) = existing.as_deref() {
            if e.type_id != saved.type_id {
                result.conflicts += 1;
                continue;
            }
            // Never reset legitimate changes to an animal still in play.
            if e.position != saved.position || !stalled(e) {
                continue;
            }
        }
        let [x, y, z] = saved.position.map(|n| n.floor() as i32);
        let base = BlockPos { x, y, z };
        if !terrain.blocked_fall(world, base, &old_edits)? {
            continue;
        }
        result.confirmed += 1;
        if existing.is_none()
            && (at_limit
                || world.dim_runtime(OW).entities.non_player_count()
                    >= MAX_NON_PLAYER_ENTITIES_PER_SHARD)
        {
            result.full += 1;
            continue;
        }
        let wide = EntityTypeId(saved.type_id)
            .meta()
            .is_some_and(|m| m.width > 1.0);
        let Some(pos) = terrain.find_site(world, saved.position, wide)? else {
            result.no_site += 1;
            continue;
        };
        result.max_distance = result
            .max_distance
            .max((pos[0] - saved.position[0]).hypot(pos[2] - saved.position[2]));
        if let Some(e) = existing {
            let live = world
                .dim_runtime_mut(OW)
                .entities
                .entities_mut()
                .iter_mut()
                .find(|a| !a.removed && a.uuid == id && a.type_id.0 == saved.type_id)
                .ok_or(MultiplayerError::Configuration("missing stranded animal"))?;
            place(e, pos);
            live.pos = pos;
            live.vel = [0.0; 3];
            live.on_ground = true;
            live.horizontal_collision = false;
            live.vertical_collision = false;
            live.fall_distance = 0.0;
            result.relocated += 1;
        } else {
            let mut recovered = saved.clone();
            place(&mut recovered, pos);
            if let Some(s) = &mut recovered.instance {
                next_id = next_id
                    .checked_add(1)
                    .ok_or(MultiplayerError::Configuration("entity id exhausted"))?;
                s.entity_id = next_id;
            }
            // Runtime entity IDs are reassigned after a reload.
            if let Some(StoredEntityKindV3::Mob(m)) = &mut recovered.kind {
                m.target_entity_id = None;
            }
            world
                .restore_missing_creature(OW, &recovered)
                .map_err(MultiplayerError::Runtime)?;
            current.entities.push(recovered);
            result.recovered += 1;
        }
    }
    Ok(result)
}

pub(super) fn recover_once(
    generation: u64,
    store: &mut RegionStore,
    active: &mut RegionCheckpointV3,
    world: &mut WorldRuntime,
) -> Result<(), MultiplayerError> {
    let Some(source) = store
        .animal_recovery_source(generation)
        .map_err(AsyncRegionError::from)?
    else {
        println!(
            "Ironleaf animal_recovery=skipped source={generation} reason=unavailable_or_already_used"
        );
        return Ok(());
    };
    let Some((src, dst)) = overworld_index(&source).zip(overworld_index(active)) else {
        return Err(MultiplayerError::Configuration(
            "ambiguous recovery dimensions",
        ));
    };
    if source.seed != active.seed
        || source.world_time > active.world_time
        || source.players.iter().any(|p| {
            !active
                .players
                .iter()
                .any(|c| p.player_uuid == c.player_uuid)
        })
    {
        return Err(MultiplayerError::Configuration(
            "unrelated animal recovery source",
        ));
    }
    let mut updated = active.clone();
    let r = recover(
        world,
        &source.dimensions[src],
        &mut updated.dimensions[dst],
        &identity_counts(&source),
        &identity_counts(active),
    )?;
    let before = active.generation;
    if r.recovered + r.relocated > 0 {
        let mut counts = BTreeMap::new();
        for e in world
            .dim_runtime(OW)
            .entities
            .entities()
            .iter()
            .filter(|e| !e.removed)
        {
            *counts.entry((e.uuid, e.type_id.0)).or_insert(0usize) += 1;
        }
        for e in &updated.dimensions[dst].entities {
            let Some(n) = counts.get_mut(&(e.uuid, e.type_id)).filter(|n| **n > 0) else {
                return Err(MultiplayerError::Configuration(
                    "incomplete entity recovery",
                ));
            };
            *n -= 1;
        }
        updated.generation = store.next_generation().map_err(AsyncRegionError::from)?;
        store
            .commit_animal_recovery(generation, active, &updated)
            .map_err(AsyncRegionError::from)?;
        *active = updated;
    }
    println!(
        "Ironleaf animal_recovery=checked source={generation} before={before} after={} flagged={} confirmed={} recovered={} relocated={} conflicts={} no_site={} full={} max_distance={:.1}",
        active.generation,
        r.flagged,
        r.confirmed,
        r.recovered,
        r.relocated,
        r.conflicts,
        r.no_site,
        r.full,
        r.max_distance
    );
    Ok(())
}
