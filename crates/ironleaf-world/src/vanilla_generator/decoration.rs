//! Carved terrain is immutable. Four adjacent feature sources form a
//! fixed 2×2 group. Each can see earlier work inside that group, so
//! placements can depend on a neighbor without unbounded recursion.
//! Every destination replays all nine sources that can write into it.
//! Eviction and worker order affect cost only.
use super::*;
use crate::vanilla_features::{BlockTagId, block_in_tag};
use std::collections::BTreeSet;
use std::sync::{Mutex, Weak, mpsc};

const MAX_SOURCES: usize = 1024;
const MAX_BYTES: usize = 16 * 1024 * 1024;

// A generator uses just one nine-chunk decoration window at a time.
// Retain its block allocations (at most 9 × 384 KiB). A fork starts
// empty. Changed bases or write histories overwrite all prior edits,
// including writes above terrain. No live world data enters the window.
#[derive(Default)]
pub(super) struct Window {
    chunks: [Vec<VanillaBlockState>; 9],
    inputs: [Weak<ProtoChunkData>; 9],
    applied: Vec<Weak<Decoration>>,
    occupied: usize,
}

impl Window {
    // Adjacent sources of a group have six input chunks in common.
    // Reuse a buffer only with the exact same immutable base and the
    // exact same ordered write history. Weak handles never pin a cache.
    fn align(&mut self, target: ChunkPos, earlier: &[Arc<Decoration>]) {
        let previous = earlier.last().filter(|_| {
            self.applied.len() == earlier.len()
                && self
                    .applied
                    .iter()
                    .zip(earlier)
                    .all(|(old, current)| old.ptr_eq(&Arc::downgrade(current)))
        });
        self.applied.clear();
        let Some(previous) = previous else {
            self.inputs.fill_with(Weak::new);
            return;
        };
        let dx = (target.x - previous.source.x).rem_euclid(3) as usize;
        let dz = (target.z - previous.source.z).rem_euclid(3) as usize;
        self.inputs.rotate_left(3 * dz);
        self.chunks.rotate_left(3 * dz);
        for row in self.inputs.as_chunks_mut::<3>().0 {
            row.rotate_left(dx);
        }
        for row in self.chunks.as_chunks_mut::<3>().0 {
            row.rotate_left(dx);
        }
    }

    fn load(&mut self, slot: usize, data: &ProtoChunkData, height: usize) {
        let dst = &mut self.chunks[slot];
        dst.resize(data.blocks_y_fast.len(), BLOCK_AIR);
        let end = data.occupied;
        for (to, from) in dst
            .chunks_exact_mut(height)
            .zip(data.blocks_y_fast.chunks_exact(height))
        {
            to[..end].copy_from_slice(&from[..end]);
            if self.occupied > end {
                to[end..self.occupied].fill(BLOCK_AIR);
            }
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct DecorationCache {
    sources: BTreeMap<ChunkPos, Arc<Decoration>>,
    order: VecDeque<ChunkPos>,
    bytes: usize,
}

// At most one entry per shared column (34 × 34). Weak identities
// cannot keep block buffers or feature writes alive after eviction.
// Each source sees nine exact inputs and up to three prior writes.
pub(super) struct Shared {
    versions: [Weak<overlap::Column>; 9],
    previous: Box<[Weak<Decoration>]>,
    result: Weak<Decoration>,
}

impl Shared {
    fn matching(
        &self,
        versions: &[Weak<overlap::Column>; 9],
        earlier: &[Arc<Decoration>],
    ) -> Option<Arc<Decoration>> {
        if self.previous.len() != earlier.len()
            || !self.versions.iter().zip(versions).all(|(a, b)| a.ptr_eq(b))
            || !self
                .previous
                .iter()
                .zip(earlier)
                .all(|(a, b)| a.ptr_eq(&Arc::downgrade(b)))
        {
            return None;
        }
        self.result.upgrade()
    }
}

struct Decoration {
    source: ChunkPos,
    fragments: [Fragment; 9],
}

struct Fragment {
    blocks: Box<[(u32, VanillaBlockState)]>,
    extra: Extras,
}

#[derive(Default)]
pub(super) struct Extras {
    pub(super) fluid_updates: Vec<[i32; 3]>,
    pub(super) loot_chests: Vec<PlacedLootChestMeta>,
    pub(super) spawners: Vec<PlacedSpawnerMeta>,
    pub(super) structure_bes: Vec<PlacedBlockEntityMeta>,
    pub(super) feature_block_entities: Vec<BlockEntityRecord>,
    pub(super) entities: Vec<PlacedEntityMeta>,
}

pub(super) struct Composed {
    pub(super) blocks_y_fast: Vec<VanillaBlockState>,
    pub(super) biome_sections: Vec<[i32; 64]>,
    pub(super) extra: Extras,
}

impl Decoration {
    fn slot(&self, target: ChunkPos) -> Option<usize> {
        let dx = target.x.checked_sub(self.source.x)?;
        let dz = target.z.checked_sub(self.source.z)?;
        if (-1..=1).contains(&dx) && (-1..=1).contains(&dz) {
            Some(((dz + 1) * 3 + dx + 1) as usize)
        } else {
            None
        }
    }

    fn get_mut(&mut self, target: ChunkPos) -> Option<&mut Extras> {
        let slot = self.slot(target)?;
        Some(&mut self.fragments[slot].extra)
    }

    fn bytes(&self) -> usize {
        fn allocation<T>(v: &Vec<T>) -> usize {
            v.capacity() * size_of::<T>()
        }
        let mut n = size_of::<Self>();
        for fragment in &self.fragments {
            let extra = &fragment.extra;
            n += std::mem::size_of_val(&*fragment.blocks)
                + allocation(&extra.fluid_updates)
                + allocation(&extra.loot_chests)
                + allocation(&extra.spawners)
                + allocation(&extra.structure_bes)
                + allocation(&extra.feature_block_entities)
                + allocation(&extra.entities);
            for be in &extra.feature_block_entities {
                n += be.nbt_payload.capacity();
            }
        }
        n
    }
}

impl DecorationCache {
    fn remember(&mut self, source: Decoration) -> Arc<Decoration> {
        self.insert(Arc::new(source))
    }

    fn insert(&mut self, entry: Arc<Decoration>) -> Arc<Decoration> {
        let n = entry.bytes();
        // Keep even a very large source complete for its caller. The cache
        // is optional and does not set a limit on the generated terrain.
        if n <= MAX_BYTES {
            while self.bytes + n > MAX_BYTES || self.sources.len() >= MAX_SOURCES {
                let Some(old) = self.order.pop_front() else {
                    break;
                };
                if let Some(v) = self.sources.remove(&old) {
                    self.bytes -= v.bytes();
                }
            }
            self.bytes += n;
            self.order.push_back(entry.source);
            self.sources.insert(entry.source, Arc::clone(&entry));
        }
        entry
    }
}

impl Composed {
    fn apply(&mut self, fragment: &Fragment, owners: &mut [u8], group: u8) {
        for &(index, state) in &fragment.blocks {
            let i = index as usize;
            let current = &mut self.blocks_y_fast[i];
            // Writes inside a group already saw their predecessors. A
            // different group only saw carved terrain: its ore or soil
            // cannot replace a neighboring fossil, trunk or building.
            if owners[i] != 0
                && owners[i] != group
                && !blocks::is_air(*current)
                && !blocks::is_replaceable(*current)
                && !(block_in_tag(*current, BlockTagId::Leaves)
                    && block_in_tag(state, BlockTagId::Logs))
                && resolve_block_entity_id(state).is_none()
            {
                continue;
            }
            owners[i] = group;
            *current = state;
        }
        let extra = &fragment.extra;
        self.extra
            .fluid_updates
            .extend_from_slice(&extra.fluid_updates);
        self.extra.loot_chests.extend_from_slice(&extra.loot_chests);
        self.extra.spawners.extend_from_slice(&extra.spawners);
        self.extra
            .structure_bes
            .extend_from_slice(&extra.structure_bes);
        self.extra
            .feature_block_entities
            .extend_from_slice(&extra.feature_block_entities);
        self.extra.entities.extend_from_slice(&extra.entities);
    }

    fn deduplicate(&mut self) {
        let extra = &mut self.extra;
        let mut ticks = BTreeSet::new();
        extra.fluid_updates.retain(|&p| ticks.insert(p));
        // Keep the final source's record on repeated writes to the same
        // location. Entities need not have distinct coordinates.
        fn keep_last<T>(records: &mut Vec<T>, pos: impl Fn(&T) -> [i32; 3]) {
            if records.len() > 1 {
                let mut seen = BTreeSet::new();
                records.reverse();
                records.retain(|v| seen.insert(pos(v)));
                records.reverse();
            }
        }
        keep_last(&mut extra.loot_chests, |v| v.pos);
        keep_last(&mut extra.spawners, |v| v.pos);
        keep_last(&mut extra.structure_bes, |v| v.pos);
        keep_last(&mut extra.feature_block_entities, |v| {
            [v.pos.x, v.pos.y, v.pos.z]
        });
    }
}

/// Walk the west column south, then the east column north. Using
/// parity keeps membership fixed for negative coordinates as well.
fn source_group(source: ChunkPos) -> [ChunkPos; 4] {
    let x = source.x & !1;
    let z = source.z - i32::from(source.z & 1 == 0);
    [
        ChunkPos { x, z },
        ChunkPos { x, z: z + 1 },
        ChunkPos { x: x + 1, z: z + 1 },
        ChunkPos { x: x + 1, z },
    ]
}

fn sources(chunk: ChunkPos) -> impl Iterator<Item = (u8, ChunkPos)> {
    [(-1, -1), (-1, 1), (1, -1), (1, 1)]
        .into_iter()
        .enumerate()
        .flat_map(move |(group, (dx, dz))| {
            source_group(ChunkPos {
                x: chunk.x + dx,
                z: chunk.z + dz,
            })
            .into_iter()
            .filter(move |s| s.x.abs_diff(chunk.x) <= 1 && s.z.abs_diff(chunk.z) <= 1)
            .map(move |s| (group as u8 + 1, s))
        })
}

// At most one 6x6 source window's worth of independent terrain is in
// flight per worker, even when looking ahead across multiple destinations.
// Each reply has its own slot. A failed or abandoned batch cannot stall
// the helper or leave its reply queued for the next view.
const MAX_PLANS: usize = 36;
type Finished = Result<ProtoChunkData, GeneratorError>;
type Work = Mutex<Option<(ProtoPlan, mpsc::SyncSender<Finished>)>>;

fn run_one(work: &Work) -> bool {
    let task = work.lock().unwrap_or_else(|e| e.into_inner()).take();
    let Some((plan, reply)) = task else {
        return false;
    };
    // The lock is released before touching noise, caves or surfaces.
    let _ = reply.send(plan.finish_with_packing(true));
    true
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PlanStep {
    Terrain(ChunkPos),
    Restore(ChunkPos),
}

#[derive(Default)]
pub(crate) struct Prepared {
    starts: BTreeMap<ChunkPos, Vec<StructureStart>>,
    // A worker consumes one immutable queue front-to-back. Once the
    // whole queue is covered there is no need to re-walk its halos.
    through: Option<ChunkPos>,
    jobs: BTreeMap<ChunkPos, (Arc<Work>, mpsc::Receiver<Finished>)>,
}

impl Prepared {
    // Structure planning has a history-dependent biome tie break. Replay
    // in exactly the same order as composition, including the nine inputs
    // before every evicted source. Share the 36-plan bound. Only one
    // nonempty replay is allowed to hold pieces at any time.
    fn room(&self) -> usize {
        MAX_PLANS - self.jobs.len() - self.starts.len()
    }

    fn submit(&mut self, plan: ProtoPlan, helper: &CarveWorker) {
        let chunk = plan.chunk;
        let (reply, result) = mpsc::sync_channel(1);
        let work = Arc::new(Mutex::new(Some((plan, reply))));
        // A full or stopped helper simply leaves the plan to the owner.
        if let Some(queue) = &helper.jobs {
            let _ = queue.try_send(Arc::downgrade(&work));
        }
        self.jobs.insert(chunk, (work, result));
    }

    pub(super) fn take(&mut self, chunk: ChunkPos) -> Option<Finished> {
        let (work, result) = self.jobs.remove(&chunk)?;
        loop {
            match result.try_recv() {
                Ok(done) => return Some(done),
                Err(mpsc::TryRecvError::Disconnected) => {
                    return Some(Err(GeneratorError::TerrainHelperStopped));
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
            // Claim this plan if still available. If the helper has it,
            // finish another independent column while waiting for it.
            if run_one(&work) || !self.jobs.values().any(|(other, _)| run_one(other)) {
                break;
            }
        }
        let done = result
            .recv()
            .unwrap_or(Err(GeneratorError::TerrainHelperStopped));
        Some(done)
    }
}

pub(crate) struct CarveWorker {
    jobs: Option<mpsc::SyncSender<Weak<Work>>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl CarveWorker {
    pub(crate) fn new() -> Option<Self> {
        let (jobs, input) = mpsc::sync_channel::<Weak<Work>>(MAX_PLANS);
        let thread = std::thread::Builder::new()
            .name("ironleaf-carve".into())
            .spawn(move || {
                while let Ok(job) = input.recv() {
                    if let Some(work) = job.upgrade() {
                        run_one(&work);
                    }
                }
            })
            .ok()?;
        Some(Self {
            jobs: Some(jobs),
            thread: Some(thread),
        })
    }
}

impl Drop for CarveWorker {
    fn drop(&mut self) {
        self.jobs.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl VanillaChunkGenerator {
    // Visit the same centers and source halos as composition. Structure
    // and climate queries stay serial and ordered, including replays.
    pub(super) fn prepare_sources(
        &mut self,
        chunk: ChunkPos,
        tail: &VecDeque<ChunkPos>,
        helper: &CarveWorker,
        prepared: &mut Prepared,
    ) -> Result<(), GeneratorError> {
        let last = tail.back().copied().unwrap_or(chunk);
        if prepared.through == Some(last) || prepared.room() == 0 {
            return Ok(());
        }
        let mut seen = BTreeSet::new();
        let centers = std::iter::once(chunk).chain(tail.iter().copied());
        for center in centers.take(MAX_STREAM_BATCH) {
            if Self::validate_chunk(center).is_err() {
                break;
            }
            let mut missing = Vec::new();
            let visit = |steps: &mut Vec<PlanStep>, pos| {
                if !self.proto_cache.contains_key(&pos)
                    && !self.packed.chunks.contains_key(&pos)
                    && !prepared.jobs.contains_key(&pos)
                    && !steps.contains(&PlanStep::Terrain(pos))
                {
                    steps.push(PlanStep::Terrain(pos));
                }
            };
            visit(&mut missing, center);
            for (_, target) in sources(center) {
                if self.decorations.sources.contains_key(&target) {
                    continue;
                }
                for source in source_group(target) {
                    if seen.insert(source) && !self.decorations.sources.contains_key(&source) {
                        for dz in -1..=1 {
                            for dx in -1..=1 {
                                let pos = ChunkPos {
                                    x: source.x + dx,
                                    z: source.z + dz,
                                };
                                visit(&mut missing, pos);
                            }
                        }
                        let restore = self.packed.chunks.contains_key(&source)
                            || self
                                .proto_cache
                                .get(&source)
                                .is_some_and(|p| p.structure_starts.is_none());
                        if restore && !prepared.starts.contains_key(&source) {
                            missing.push(PlanStep::Restore(source));
                        }
                    }
                    if source == target {
                        break;
                    }
                }
            }
            for step in missing {
                if prepared.room() == 0 {
                    return Ok(());
                }
                match step {
                    PlanStep::Restore(pos) => {
                        if prepared.starts.values().any(|starts| !starts.is_empty()) {
                            return Ok(());
                        }
                        prepared.starts.insert(pos, self.structure_starts(pos));
                    }
                    PlanStep::Terrain(pos) => match self.plan_proto(pos) {
                        Ok(plan) => prepared.submit(plan, helper),
                        Err(e) if center == chunk => return Err(e),
                        Err(_) => return Ok(()),
                    },
                }
            }
            if center == last {
                prepared.through = Some(last);
            }
        }
        Ok(())
    }

    pub(super) fn compose(
        &mut self,
        chunk: ChunkPos,
        prepared: &mut Prepared,
    ) -> Result<Composed, GeneratorError> {
        self.ensure_proto_carved_with_pin(chunk, None, prepared)?;
        let base = self
            .proto_cache
            .get(&chunk)
            .ok_or(FeatureError::EmptyChunkStorage)?;
        let mut out = Composed {
            blocks_y_fast: base.blocks_y_fast.clone(),
            biome_sections: base.biome_sections.clone(),
            extra: Extras {
                fluid_updates: base.fluid_updates.clone(),
                ..Extras::default()
            },
        };
        let mut owners = vec![0; out.blocks_y_fast.len()];
        for (group, source) in sources(chunk) {
            let writes = self.decoration(source, prepared)?;
            let slot = writes.slot(chunk).ok_or(FeatureError::EmptyChunkStorage)?;
            out.apply(&writes.fragments[slot], &mut owners, group);
        }
        if self.dimension == DimensionId::Overworld {
            crate::vanilla_features::check_surface_flora(&mut out.blocks_y_fast, self.gen_height);
        }
        out.deduplicate();
        Ok(out)
    }

    fn decoration(
        &mut self,
        target: ChunkPos,
        prepared: &mut Prepared,
    ) -> Result<Arc<Decoration>, GeneratorError> {
        if let Some(writes) = self.decorations.sources.get(&target) {
            return Ok(Arc::clone(writes));
        }
        let mut earlier = Vec::with_capacity(3);
        for source in source_group(target) {
            if source == target {
                return self.evaluate_source(source, &earlier, prepared);
            }
            earlier.push(match self.decorations.sources.get(&source) {
                Some(writes) => Arc::clone(writes),
                None => self.evaluate_source(source, &earlier, prepared)?,
            });
        }
        Err(FeatureError::EmptyChunkStorage.into())
    }

    fn evaluate_source(
        &mut self,
        target: ChunkPos,
        earlier: &[Arc<Decoration>],
        prepared: &mut Prepared,
    ) -> Result<Arc<Decoration>, GeneratorError> {
        let mut window = std::mem::take(&mut self.window);
        window.align(target, earlier);
        let mut versions = [const { Weak::new() }; 9];
        let mut positions = [target; 9];
        let mut same_center = false;
        // Pin the entire 3×3 neighborhood in the original visitation
        // order. Delay copying its blocks and biome grids until we know
        // another worker has not already evaluated this exact source.
        for (slot, pos) in positions.iter_mut().enumerate() {
            pos.x += (slot % 3) as i32 - 1;
            pos.z += (slot / 3) as i32 - 1;
            self.ensure_proto_carved_with_pin(*pos, Some(target), prepared)?;
            let proto = self
                .proto_cache
                .get(pos)
                .ok_or(FeatureError::EmptyChunkStorage)?;
            versions[slot] = proto.shared.clone();
            if slot == 4 {
                same_center = window.inputs[4].ptr_eq(&Arc::downgrade(proto));
                window.inputs[4] = Weak::new();
            }
        }
        let center_starts = self
            .proto_cache
            .get_mut(&target)
            .and_then(|p| match Arc::get_mut(p) {
                Some(owned) => owned.structure_starts.take(),
                None => p.structure_starts.clone(),
            })
            .or_else(|| prepared.starts.remove(&target))
            .unwrap_or_else(|| self.structure_starts(target));

        // Always replay planning and restore starts before checking the
        // cache. Both operations may change the previous climate leaf.
        let shared = versions[4]
            .upgrade()
            .filter(|_| center_starts.is_empty() && versions.iter().all(|v| v.strong_count() > 0));
        if let Some(column) = &shared
            && let Some(entry) = column.decoration.get()
            && let Some(hit) = entry.matching(&versions, earlier)
        {
            // align cleared the write history. Keep the old occupied
            // bound so a later miss can erase every stale upper block.
            self.window = window;
            return Ok(self.decorations.insert(hit));
        }

        let mut window_biomes = [BIOME_PLAINS; 9];
        let mut occupied = 0;
        let mut window_biomes_quart: [Vec<BiomeId>; 9] = std::array::from_fn(|_| Vec::new());
        for (slot, pos) in positions.into_iter().enumerate() {
            let proto = self
                .proto_cache
                .get(&pos)
                .ok_or(FeatureError::EmptyChunkStorage)?;
            let base = Arc::downgrade(proto);
            if (slot == 4 && same_center) || window.inputs[slot].ptr_eq(&base) {
                occupied = occupied.max(window.occupied);
            } else {
                window.load(slot, proto, self.gen_height);
                occupied = occupied.max(proto.occupied);
                for source in earlier {
                    if let Some(i) = source.slot(pos) {
                        for &(index, state) in &source.fragments[i].blocks {
                            window.chunks[slot][index as usize] = state;
                            let top = index as usize % self.gen_height + 1;
                            occupied = occupied.max(top);
                        }
                    }
                }
            }
            window.inputs[slot] = base;
            window_biomes[slot] = proto.surface_biome;
            window_biomes_quart[slot] = proto.biomes_quart.clone();
        }

        let mut region = StagedChunkRegion::from_chunks(
            self.seed,
            target,
            self.gen_min_y,
            self.gen_height,
            self.sea_level,
            window.chunks,
            window_biomes,
        )?;
        region.bound_occupied_height(occupied);
        for (slot, bq) in window_biomes_quart.into_iter().enumerate() {
            region.set_chunk_biomes_quart(slot, bq);
        }

        region.record_writes();

        // Clip structure writes to the source. Features may reach any
        // cell in the staged region.
        let writable_area = BoundingBox::from_chunk(
            target,
            self.gen_min_y + 1,
            self.gen_min_y + (self.gen_height as i32) - 1,
        );
        let structure_meta = apply_biome_decoration_with_structures(
            self.seed,
            &mut region,
            target,
            &center_starts,
            writable_area,
            &mut self.feature_eval,
        );

        let mut writes = Decoration {
            source: target,
            fragments: std::array::from_fn(|slot| Fragment {
                blocks: region.recorded_blocks(slot),
                extra: Extras::default(),
            }),
        };
        let min_y = self.geometry.min_y;
        let max_y = min_y + i32::from(self.geometry.height);
        for lc in structure_meta.loot_chests {
            let cp = ChunkPos {
                x: lc.pos[0] >> 4,
                z: lc.pos[2] >> 4,
            };
            if let Some(extra) = writes.get_mut(cp) {
                extra.loot_chests.push(lc);
            }
        }
        for lc in region.loot_chests() {
            let cp = ChunkPos {
                x: lc.pos[0] >> 4,
                z: lc.pos[2] >> 4,
            };
            if let Some(extra) = writes.get_mut(cp) {
                extra.loot_chests.push(PlacedLootChestMeta {
                    pos: lc.pos,
                    loot_table: match lc.loot_table {
                        crate::vanilla_features::LootTableId::SimpleDungeon => {
                            "minecraft:chests/simple_dungeon"
                        }
                        crate::vanilla_features::LootTableId::SpawnBonusChest => {
                            "minecraft:chests/spawn_bonus_chest"
                        }
                    },
                    seed: lc.seed,
                });
            }
        }
        for sp in structure_meta.spawners {
            let cp = ChunkPos {
                x: sp.pos[0] >> 4,
                z: sp.pos[2] >> 4,
            };
            if let Some(extra) = writes.get_mut(cp) {
                extra.spawners.push(sp);
            }
        }
        for sp in region.spawners() {
            let cp = ChunkPos {
                x: sp.pos[0] >> 4,
                z: sp.pos[2] >> 4,
            };
            if let Some(extra) = writes.get_mut(cp) {
                extra.spawners.push(PlacedSpawnerMeta {
                    pos: sp.pos,
                    entity_id: match sp.entity {
                        crate::vanilla_features::SpawnerEntity::Skeleton => "minecraft:skeleton",
                        crate::vanilla_features::SpawnerEntity::Zombie => "minecraft:zombie",
                        crate::vanilla_features::SpawnerEntity::Spider => "minecraft:spider",
                        crate::vanilla_features::SpawnerEntity::CaveSpider => {
                            "minecraft:cave_spider"
                        }
                        crate::vanilla_features::SpawnerEntity::Silverfish => {
                            "minecraft:silverfish"
                        }
                        crate::vanilla_features::SpawnerEntity::Blaze => "minecraft:blaze",
                        crate::vanilla_features::SpawnerEntity::MagmaCube => "minecraft:magma_cube",
                    },
                });
            }
        }
        for be_meta in structure_meta.block_entities {
            let cp = ChunkPos {
                x: be_meta.pos[0] >> 4,
                z: be_meta.pos[2] >> 4,
            };
            if let Some(extra) = writes.get_mut(cp) {
                extra.structure_bes.push(be_meta);
            }
        }
        for rec in region.block_entities() {
            if (min_y..max_y).contains(&rec.pos.y) {
                let cp = ChunkPos {
                    x: rec.pos.x >> 4,
                    z: rec.pos.z >> 4,
                };
                if let Some(extra) = writes.get_mut(cp) {
                    extra.feature_block_entities.push(rec.clone());
                }
            }
        }
        for e in structure_meta
            .entities
            .into_iter()
            .chain(region.entities().iter().copied())
        {
            let ex = e.pos[0].floor() as i32;
            let ey = e.pos[1].floor() as i32;
            let ez = e.pos[2].floor() as i32;
            if (min_y..max_y).contains(&ey) {
                let cp = ChunkPos {
                    x: ex >> 4,
                    z: ez >> 4,
                };
                if let Some(extra) = writes.get_mut(cp) {
                    extra.entities.push(e);
                }
            }
        }
        for tick in region.scheduled_ticks() {
            if blocks::has_fluid_flag(tick.state) {
                let cp = ChunkPos {
                    x: tick.pos[0] >> 4,
                    z: tick.pos[2] >> 4,
                };
                if let Some(extra) = writes.get_mut(cp) {
                    extra.fluid_updates.push(tick.pos);
                }
            }
        }

        (window.chunks, window.occupied) = region.into_blocks();
        let output = self.decorations.remember(writes);
        if let Some(column) = shared {
            let _ = column.decoration.set(Shared {
                versions,
                previous: earlier.iter().map(Arc::downgrade).collect(),
                result: Arc::downgrade(&output),
            });
        }
        window.applied.extend(earlier.iter().map(Arc::downgrade));
        window.applied.push(Arc::downgrade(&output));
        self.window = window;
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vanilla_features::WorldGenRegion;

    #[test]
    fn reused_window_and_packed_columns_clear_the_entire_sky() -> Result<(), GeneratorError> {
        let pos = ChunkPos { x: 7, z: -11 };
        let mut packed = PackedProtos::default();
        let mut window = Window::default();
        let mut generator = VanillaChunkGenerator::new(DimensionId::Overworld, 37)?;
        let mut proto = generator.plan_proto(pos)?.finish()?;
        let height = generator.gen_height;
        for filled in [height, 128, 0, 144, 16, height] {
            proto.occupied = filled;
            for (i, col) in proto.blocks_y_fast.chunks_exact_mut(height).enumerate() {
                col[..filled].fill(if i % 2 == 0 { BLOCK_STONE } else { BLOCK_AIR });
                col[filled..].fill(BLOCK_AIR);
            }
            packed.insert(pos, Arc::new(proto.clone()));
            let unpacked = packed
                .take(pos, height)
                .ok_or(FeatureError::EmptyChunkStorage)?;
            assert!(unpacked.blocks_y_fast == proto.blocks_y_fast);
            window.load(0, &unpacked, height);
            assert!(window.chunks[0] == proto.blocks_y_fast);
            window.chunks[0][height - 1] = BLOCK_STONE;
            window.occupied = height;
            // A fork may retain a copy across eviction, then become the
            // sole owner before a second trip through the packed cache.
            assert!(unpacked.packed.is_some());
            let retained = Arc::new(unpacked);
            packed.insert(pos, Arc::clone(&retained));
            let shared = packed
                .take(pos, height)
                .ok_or(FeatureError::EmptyChunkStorage)?;
            assert_eq!(shared.blocks_y_fast, proto.blocks_y_fast);
            packed.insert(pos, retained);
            let unique = packed
                .take(pos, height)
                .ok_or(FeatureError::EmptyChunkStorage)?;
            assert_eq!(unique.blocks_y_fast, proto.blocks_y_fast);
            assert_eq!(packed.runs, 0);
        }
        for (i, state) in proto.blocks_y_fast.iter_mut().enumerate() {
            *state = if i % 2 == 0 { BLOCK_AIR } else { BLOCK_STONE };
        }
        packed.insert(pos, Arc::new(proto.clone()));
        let mixed = packed
            .take(pos, height)
            .ok_or(FeatureError::EmptyChunkStorage)?;
        assert!(mixed.packed.is_none());
        assert_eq!(mixed.blocks_y_fast, proto.blocks_y_fast);
        Ok(())
    }

    #[test]
    fn prepared_structure_replays_follow_the_serial_source_order() -> Result<(), GeneratorError> {
        let helper = CarveWorker::new().ok_or(GeneratorError::TerrainHelperStopped)?;
        let mut serial = VanillaChunkGenerator::new(DimensionId::Overworld, 11)?;
        let mut parallel = VanillaChunkGenerator::new(DimensionId::Overworld, 11)?;
        let pos = ChunkPos { x: -7, z: 9 };
        for generator in [&mut serial, &mut parallel] {
            for (_, source) in sources(pos) {
                let proto = generator.plan_proto(source)?.finish()?;
                generator.packed.insert(source, Arc::new(proto));
            }
        }
        let mut jobs = Prepared::default();
        let mut queue = VecDeque::from([pos, ChunkPos { x: -8, z: 9 }]);
        while let Some(center) = queue.pop_front() {
            parallel.prepare_sources(center, &queue, &helper, &mut jobs)?;
            assert!(jobs.starts.len() + jobs.jobs.len() <= MAX_PLANS);
            assert!(jobs.starts.values().filter(|v| !v.is_empty()).count() <= 1);
            if center == pos {
                assert!(!jobs.starts.is_empty());
            }
            let a = parallel.stream_with_lookahead(center, Some(&helper), &queue, &mut jobs)?;
            let b = serial.generate_streamed_chunk(center, None)?;
            assert!(a.blocks_y_fast == b.blocks_y_fast);
            assert_eq!(a.biome_sections, b.biome_sections);
            assert_eq!(a.fluid_updates, b.fluid_updates);
            assert_eq!(a.block_entities, b.block_entities);
        }
        assert!(jobs.starts.is_empty());
        Ok(())
    }

    #[test]
    fn prepared_terrain_is_bounded_and_replies_cannot_leak() -> Result<(), GeneratorError> {
        let mut generator = VanillaChunkGenerator::new(DimensionId::Overworld, 17)?;
        let helper = CarveWorker::new().ok_or(GeneratorError::TerrainHelperStopped)?;
        let first = ChunkPos { x: 0, z: -1 };
        let tail = VecDeque::from([
            ChunkPos { x: 1, z: 0 },
            ChunkPos { x: 2, z: 0 },
            ChunkPos { x: 3, z: 0 },
        ]);
        let mut jobs = Prepared::default();
        generator.prepare_sources(first, &tail, &helper, &mut jobs)?;
        assert!(jobs.jobs.contains_key(&first));
        assert!(jobs.jobs.len() <= MAX_PLANS);
        drop(jobs);

        let mut reference = VanillaChunkGenerator::new(DimensionId::Overworld, 17)?;
        let mut batch = Prepared::default();
        let mut queue = VecDeque::from([
            ChunkPos { x: 41, z: -103 },
            ChunkPos { x: 42, z: -103 },
            ChunkPos { x: 43, z: -103 },
            ChunkPos { x: 44, z: -103 },
        ]);
        while let Some(pos) = queue.pop_front() {
            let a = generator.stream_with_lookahead(pos, Some(&helper), &queue, &mut batch)?;
            let b = reference.generate_streamed_chunk(pos, None)?;
            assert!(a.blocks_y_fast == b.blocks_y_fast);
            assert_eq!(a.biome_sections, b.biome_sections);
            assert_eq!(a.fluid_updates, b.fluid_updates);
            assert_eq!(a.block_entities, b.block_entities);
        }
        // A stopped helper leaves an unclaimed plan for the caller.
        let stopped = CarveWorker {
            jobs: None,
            thread: None,
        };
        let mut jobs = Prepared::default();
        jobs.submit(generator.plan_proto(first)?, &stopped);
        let data = jobs.take(first).ok_or(FeatureError::EmptyChunkStorage)??;
        assert_eq!(data.blocks_y_fast.len(), 16 * 16 * generator.gen_height);
        assert!(jobs.take(first).is_none());
        Ok(())
    }

    #[test]
    fn groups_cover_each_source_exactly_once_across_the_origin() {
        for x in -3..=3 {
            for z in -3..=3 {
                let at = ChunkPos { x, z };
                let group = source_group(at);
                assert!(group.contains(&at));
                for p in group {
                    assert_eq!(source_group(p), group);
                }
                let mut seen = BTreeSet::new();
                for (dx, dz) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
                    for p in source_group(ChunkPos {
                        x: x + dx,
                        z: z + dz,
                    }) {
                        if p.x.abs_diff(x) <= 1 && p.z.abs_diff(z) <= 1 {
                            assert!(seen.insert(p));
                        }
                    }
                }
                assert_eq!(seen.len(), 9);
                assert_eq!(seen, sources(at).map(|(_, p)| p).collect());
            }
        }
    }

    #[test]
    fn aligned_window_reuses_only_the_same_carved_sources() -> Result<(), GeneratorError> {
        let mut a = VanillaChunkGenerator::new(DimensionId::Overworld, 0)?;
        a.share_view_grid();
        let mut b = a.without_cache();
        let first = ChunkPos { x: 412, z: -301 };
        // Use a flat fixture. Actual cave columns can exceed the packed
        // run or fluid budget and must then bypass this optional cache.
        let mut blocks = vec![BLOCK_AIR; 256 * a.gen_height];
        for column in blocks.chunks_exact_mut(a.gen_height) {
            column[..128].fill(BLOCK_STONE);
        }
        let runs = PackedProtos::encode(&blocks);
        for z in first.z - 1..=first.z + 2 {
            for x in first.x - 1..=first.x + 2 {
                let p = ChunkPos { x, z };
                let slot = a.overlap.slot(p).ok_or(FeatureError::EmptyChunkStorage)?;
                let version = a.overlap.store(
                    slot,
                    (p, BIOME_PLAINS),
                    vec![BIOME_PLAINS; 36 * 96],
                    None,
                    &runs,
                    &[],
                );
                assert!(version.strong_count() > 0);
                for generator in [&mut a, &mut b] {
                    let mut plan = generator.plan_proto(p)?;
                    plan.structure_starts.clear();
                    plan.mask = None;
                    plan.surface_biome = BIOME_PLAINS;
                    plan.padded_biomes.fill(BIOME_PLAINS);
                    plan.biomes_quart.fill(BIOME_PLAINS);
                    plan.biome_sections.fill([i32::from(BIOME_PLAINS.0); 64]);
                    let data = plan.finish()?;
                    assert!(data.shared.ptr_eq(&version));
                    assert!(data.blocks_y_fast == blocks);
                    generator.insert_proto_cache(p, data, None);
                }
            }
        }
        let mut altered = b.fork_view();
        let mut different = b.fork_view();
        let corner = ChunkPos {
            x: first.x - 1,
            z: first.z - 1,
        };
        let proto = altered
            .proto_cache
            .get_mut(&corner)
            .ok_or(FeatureError::EmptyChunkStorage)?;
        Arc::make_mut(proto).shared = Weak::new();
        let mut history = Vec::new();
        let mut seen = Vec::new();
        for p in source_group(first) {
            let left = a.evaluate_source(p, &history, &mut Prepared::default())?;
            let right = b.evaluate_source(p, &seen, &mut Prepared::default())?;
            assert!(Arc::ptr_eq(&left, &right));
            assert!(b.window.chunks.iter().all(Vec::is_empty));
            history.push(left);
            seen.push(right);
        }
        let other = altered.evaluate_source(first, &[], &mut Prepared::default())?;
        assert!(!Arc::ptr_eq(&other, &history[0]));
        let second = source_group(first)[1];
        let result = different.evaluate_source(second, &[other], &mut Prepared::default())?;
        assert!(!Arc::ptr_eq(&result, &history[1]));
        for (one, two) in result.fragments.iter().zip(&history[1].fragments) {
            assert!(one.blocks == two.blocks);
            assert_eq!(one.extra.fluid_updates, two.extra.fluid_updates);
        }
        Ok(())
    }

    #[test]
    fn aligned_window_matches_fresh_inputs_and_history_changes() -> Result<(), GeneratorError> {
        let mut reused = VanillaChunkGenerator::new(DimensionId::Overworld, 97)?;
        let mut fresh = VanillaChunkGenerator::new(DimensionId::Overworld, 97)?;
        for center in [
            ChunkPos { x: -2, z: 3 },
            ChunkPos { x: 0, z: 3 },
            ChunkPos { x: -2, z: 3 },
        ] {
            let mut a = Vec::new();
            let mut b = Vec::new();
            for pos in source_group(center) {
                fresh.window = Window::default();
                let left = reused.evaluate_source(pos, &a, &mut Prepared::default())?;
                let right = fresh.evaluate_source(pos, &b, &mut Prepared::default())?;
                assert!(reused.window.chunks == fresh.window.chunks, "{pos:?}");
                for (one, two) in left.fragments.iter().zip(&right.fragments) {
                    assert!(one.blocks == two.blocks, "{pos:?}");
                    assert_eq!(one.extra.fluid_updates, two.extra.fluid_updates);
                }
                a.push(left);
                b.push(right);
            }
        }
        Ok(())
    }

    #[test]
    fn recorded_writes_include_explicit_air_and_only_the_final_state() -> Result<(), GeneratorError>
    {
        let mut region = StagedChunkRegion::new_filled(
            0,
            ChunkPos { x: 0, z: 0 },
            -64,
            384,
            63,
            BLOCK_AIR,
            BIOME_PLAINS,
        )?;
        region.record_writes();
        assert!(region.set_block(-1, 319, -1, BLOCK_AIR));
        assert!(region.set_block(16, -64, 16, BLOCK_STONE));
        assert!(region.set_block(16, -64, 16, BLOCK_END_STONE));
        assert!(!region.set_block(32, -64, 16, BLOCK_STONE));
        assert_eq!(&*region.recorded_blocks(0), &[(256 * 384 - 1, BLOCK_AIR)]);
        assert!(region.recorded_blocks(4).is_empty());
        assert_eq!(&*region.recorded_blocks(8), &[(0, BLOCK_END_STONE)]);
        region.record_writes();
        assert!(region.recorded_blocks(8).is_empty());
        let cells = region
            .chunk_blocks_mut(0, 0)
            .ok_or(FeatureError::EmptyChunkStorage)?;
        cells[17] = BLOCK_STONE;
        let writes = region.recorded_blocks(4);
        assert_eq!(writes.len(), 256 * 384);
        assert_eq!(writes[17], (17, BLOCK_STONE));
        Ok(())
    }

    #[test]
    fn source_cache_enforces_both_budgets_and_counts_nested_payloads() {
        let mut cache = DecorationCache::default();
        let source = |x, n| {
            let mut d = Decoration {
                source: ChunkPos { x, z: 0 },
                fragments: std::array::from_fn(|_| Fragment {
                    blocks: Box::default(),
                    extra: Extras::default(),
                }),
            };
            if n > 0 {
                d.fragments[4]
                    .extra
                    .feature_block_entities
                    .push(BlockEntityRecord {
                        pos: BlockPos {
                            x: x * 16,
                            y: 0,
                            z: 0,
                        },
                        be_type: BlockEntityTypeId(1),
                        nbt_payload: Vec::with_capacity(n),
                    });
            }
            d
        };
        for x in 0..=MAX_SOURCES {
            cache.remember(source(x as i32, 0));
        }
        assert_eq!(cache.sources.len(), MAX_SOURCES);
        assert!(!cache.sources.contains_key(&ChunkPos { x: 0, z: 0 }));
        cache.remember(source(-1, MAX_BYTES / 2));
        cache.remember(source(-2, MAX_BYTES / 2));
        assert_eq!(cache.sources.len(), 1);
        let uncached = cache.remember(source(-3, MAX_BYTES));
        assert!(uncached.bytes() > MAX_BYTES);
        assert_eq!(cache.sources.len(), 1);
        assert!(!cache.sources.contains_key(&uncached.source));
        assert_eq!(
            cache.bytes,
            cache.sources.values().map(|s| s.bytes()).sum::<usize>()
        );
        assert!(cache.bytes <= MAX_BYTES);
    }
}
