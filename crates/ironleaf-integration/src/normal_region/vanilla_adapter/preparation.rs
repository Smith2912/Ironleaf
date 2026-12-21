//! Speculative wire encoding for completed Overworld neighborhoods.
//! The owner may always encode synchronously, including during shutdown.
use super::*;
use ironleaf_world::ChunkStore;
use ironleaf_world::dimensions::VanillaBiomeGrid;
use std::collections::VecDeque;
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

const JOBS: usize = 16;

struct Request {
    pos: ChunkPos,
    threshold: usize,
    store: ChunkStore,
    light: Arc<ChunkLightData>,
    biomes: Arc<VanillaBiomeGrid>,
}

type ResultFrame = (Request, Option<Arc<[u8]>>);

impl Request {
    fn capture(state: &DimensionState, pos: ChunkPos, threshold: usize) -> Option<Self> {
        let mut store = ChunkStore::new_with_geometry(
            state.geometry(),
            state.store().default_state(),
            1,
            ironleaf_world::chunk_light::CHUNK_TOTAL_CELLS,
        );
        if !store.share_loaded_chunk(state.store(), pos) {
            return None;
        }
        Some(Self {
            pos,
            threshold,
            store,
            light: state.light_snapshot(pos)?,
            biomes: state.biome_snapshot(pos)?,
        })
    }

    fn encode(&self) -> Option<Arc<[u8]>> {
        let frame = stage_loaded_chunk_compressed(
            &self.store,
            self.pos,
            self.store.geometry(),
            &self.light,
            &self.biomes.sections,
            &[],
            MAXIMUM_VANILLA_CHUNK_BYTES,
            self.threshold,
            default_vanilla_frame_limits(),
        )
        .ok()?;
        (frame.len() <= MAX_CACHED_FRAME_BYTES).then(|| Arc::from(frame))
    }
}

// The owner checks these identities on the actual cache hit. A completed
// job may have waited in the result channel or cache across several ticks.
pub(super) struct Source {
    pub(super) column: ironleaf_world::ChunkVersion,
    pub(super) biomes: Weak<VanillaBiomeGrid>,
}

impl Source {
    pub(super) fn matches(
        &self,
        state: &DimensionState,
        records: &BTreeMap<BlockPos, BlockEntityRecord>,
        pos: ChunkPos,
    ) -> bool {
        self.column.matches(state.store(), pos)
            && state
                .biome_snapshot(pos)
                .is_some_and(|live| self.biomes.ptr_eq(&Arc::downgrade(&live)))
            && no_records(state, records, pos)
    }
}

// Records can change independently of both the packed blocks and light.
// Keep their merge and any additional NBT entirely on the owner.
fn no_records(
    state: &DimensionState,
    records: &BTreeMap<BlockPos, BlockEntityRecord>,
    pos: ChunkPos,
) -> bool {
    state.chunk_block_entities(pos).is_empty() && records_in_chunk(records, pos).next().is_none()
}

pub(super) fn records_in_chunk(
    records: &BTreeMap<BlockPos, BlockEntityRecord>,
    pos: ChunkPos,
) -> impl Iterator<Item = (&BlockPos, &BlockEntityRecord)> {
    let first = BlockPos {
        x: pos.x.saturating_mul(16),
        y: i32::MIN,
        z: i32::MIN,
    };
    let last = BlockPos {
        x: first.x.saturating_add(15),
        y: i32::MAX,
        z: i32::MAX,
    };
    records
        .range(first..=last)
        .filter(move |(p, _)| p.x >> 4 == pos.x && p.z >> 4 == pos.z)
}

struct Pending {
    pos: ChunkPos,
    threshold: usize,
    submitted: Instant,
}

impl Pending {
    fn fresh(&self, pos: ChunkPos, threshold: usize, now: Instant) -> bool {
        self.pos == pos
            && self.threshold == threshold
            && now.duration_since(self.submitted) < Duration::from_millis(1)
    }
}

struct Worker {
    input: Option<SyncSender<Request>>,
    output: Receiver<ResultFrame>,
    thread: Option<thread::JoinHandle<()>>,
    pending: VecDeque<Pending>,
}

impl Worker {
    fn start() -> Option<Self> {
        let (input, requests) = mpsc::sync_channel::<Request>(JOBS);
        let (results, output) = mpsc::sync_channel(JOBS);
        let thread = thread::Builder::new()
            .name("ironleaf-wire".into())
            .spawn(move || {
                while let Ok(request) = requests.recv() {
                    let frame = request.encode();
                    // Pending counts both channels and the running job.
                    // A stalled receiver cannot block the worker's exit.
                    if results.try_send((request, frame)).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self {
            input: Some(input),
            output,
            thread: Some(thread),
            pending: VecDeque::with_capacity(JOBS),
        })
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.input.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[derive(Default)]
pub(super) struct Frames {
    workers: Vec<Worker>,
    // Stop growing on a thread or channel failure. Any surviving worker
    // can still finish jobs. The owner always has a synchronous fallback.
    capped: bool,
    pub(super) hits: u64,
}

impl Frames {
    fn pending(&self) -> usize {
        self.workers.iter().map(|w| w.pending.len()).sum()
    }

    fn submit(&mut self, request: Request) {
        let limit = ironleaf_world::dimensions::TerrainCapacity::detect().frame_workers();
        // The host disables automatic submission on smaller machines.
        // An explicit preparation request can still use one encoder.
        self.submit_with_limit(request, limit.max(1));
    }

    fn submit_with_limit(&mut self, request: Request, limit: usize) {
        if self.pending() >= JOBS {
            return;
        }
        // Start a second encoder only if the first has work. Count both
        // FIFOs, including completed replies, against the same job budget.
        if !self.capped
            && self.workers.len() < limit.min(2)
            && self.workers.iter().all(|w| !w.pending.is_empty())
        {
            match Worker::start() {
                Some(worker) => self.workers.push(worker),
                None => self.capped = true,
            }
        }
        let Some((index, worker)) = self
            .workers
            .iter_mut()
            .enumerate()
            .min_by_key(|(_, w)| w.pending.len())
        else {
            return;
        };
        let pending = Pending {
            pos: request.pos,
            threshold: request.threshold,
            submitted: Instant::now(),
        };
        if let Some(tx) = &worker.input
            && tx.try_send(request).is_ok()
        {
            worker.pending.push_back(pending);
        } else {
            // At most JOBS - 1 requests existed before this send.
            // A channel of size JOBS cannot be full here.
            self.capped = true;
            self.workers.swap_remove(index);
        }
    }

    fn take(&mut self) -> Option<ResultFrame> {
        let mut index = 0;
        while let Some(worker) = self.workers.get_mut(index) {
            if worker.pending.is_empty() {
                index += 1;
                continue;
            }
            match worker.output.try_recv() {
                Ok(reply) => {
                    // Each worker replies in FIFO order even on encode failure.
                    worker.pending.pop_front();
                    return Some(reply);
                }
                Err(TryRecvError::Empty) => index += 1,
                Err(TryRecvError::Disconnected) => {
                    self.capped = true;
                    self.workers.swap_remove(index);
                }
            }
        }
        None
    }
}

impl VanillaStreamingAdapter {
    /// Includes repeated sends for viewers of the same immutable column.
    pub fn prepared_frame_hits(&self) -> u64 {
        self.preparation.hits
    }

    /// Offer a just-submitted packet a chance to finish. Callers keep
    /// servicing other clients, lighting and terrain. A delayed job loses
    /// its priority after one millisecond, even if the worker stalls.
    pub fn preparing_frame(&mut self, pos: ChunkPos, threshold: usize) -> bool {
        self.collect_prepared();
        let now = Instant::now();
        self.preparation
            .workers
            .iter()
            .flat_map(|w| &w.pending)
            .any(|p| p.fresh(pos, threshold, now))
    }

    /// Hand a demanded cache miss to the existing encoder pool. Callers
    /// retry on a later poll and offer each position only once per viewer.
    /// A missing reply cannot stall a view indefinitely. The normal send
    /// path still validates column, lighting, biome and block entity data.
    pub fn defer_stream_frame(
        &mut self,
        state: &DimensionState,
        records: &BTreeMap<BlockPos, BlockEntityRecord>,
        pos: ChunkPos,
        threshold: usize,
        offered: bool,
    ) -> bool {
        self.collect_prepared();
        let key = (pos, threshold, MAXIMUM_VANILLA_CHUNK_BYTES);
        if self.outer_frame_cache.get(&key).is_some() {
            return false;
        }
        if let Some(job) = self
            .preparation
            .workers
            .iter()
            .flat_map(|w| &w.pending)
            .find(|p| p.pos == pos && p.threshold == threshold)
        {
            return job.submitted.elapsed() < Duration::from_millis(25);
        }
        // A failed or oversized reply needs the ordinary bounded encoder.
        if offered || self.preparation.pending() >= JOBS {
            return false;
        }
        let before = self.preparation.pending();
        self.submit_frame(state, records, pos, threshold);
        self.preparation.pending() > before
    }

    // The ready square can grow by at most nine eligible centers when
    // one more light neighborhood settles. The frame cache remains the
    // only long-lived owner of encoded bytes.
    pub fn prepare_visible_frames(
        &mut self,
        state: &DimensionState,
        records: &BTreeMap<BlockPos, BlockEntityRecord>,
        finished: ChunkPos,
        threshold: usize,
    ) {
        self.collect_prepared();
        if state.pending_stream_light().is_some()
            || (self.preparation.capped && self.preparation.workers.is_empty())
        {
            return;
        }
        for pos in state.ready_stream_centers(finished) {
            if self.preparation.pending() >= JOBS {
                break;
            }
            self.submit_frame(state, records, pos, threshold);
        }
    }

    fn submit_frame(
        &mut self,
        state: &DimensionState,
        records: &BTreeMap<BlockPos, BlockEntityRecord>,
        pos: ChunkPos,
        threshold: usize,
    ) {
        let key = (pos, threshold, MAXIMUM_VANILLA_CHUNK_BYTES);
        if self.outer_frame_cache.get(&key).is_none()
            && no_records(state, records, pos)
            && let Some(job) = Request::capture(state, pos, threshold)
        {
            self.preparation.submit(job);
        }
    }

    pub(super) fn collect_prepared(&mut self) {
        while let Some((job, frame)) = self.preparation.take() {
            let key = (job.pos, job.threshold, MAXIMUM_VANILLA_CHUNK_BYTES);
            if let Some(bytes) = frame
                && self.outer_frame_cache.get(&key).is_none()
                && let Some(column) = job.store.chunk_version(job.pos)
            {
                self.outer_frame_cache.insert(
                    key,
                    CachedFrame {
                        bytes,
                        light: Arc::downgrade(&job.light),
                        limits: default_vanilla_frame_limits(),
                        source: Source {
                            column,
                            biomes: Arc::downgrade(&job.biomes),
                        },
                        prepared: true,
                    },
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironleaf_model::{BlockEntityTypeId, blocks};

    fn collect(adapter: &mut VanillaStreamingAdapter) {
        let deadline = Instant::now() + Duration::from_secs(15);
        while adapter.preparation.pending() != 0 {
            assert!(Instant::now() < deadline);
            adapter.collect_prepared();
            thread::yield_now();
        }
    }

    #[test]
    fn prepared_wire_cache_counts_live_bytes_and_expires_old_versions() -> Result<(), WorldError> {
        let pos = ChunkPos { x: -4, z: 3 };
        let mut store = ChunkStore::new(ironleaf_model::BlockState(0), 1, 1);
        store.load_chunk(pos)?;
        let key = |x| (ChunkPos { x, ..pos }, 256, MAXIMUM_VANILLA_CHUNK_BYTES);
        let frame = |bytes| {
            let column = store.chunk_version(pos).ok_or(WorldError::Unavailable)?;
            Ok::<_, WorldError>(CachedFrame {
                bytes,
                light: Weak::new(),
                source: Source {
                    column,
                    biomes: Weak::new(),
                },
                prepared: false,
                limits: default_vanilla_frame_limits(),
            })
        };

        let small: Arc<[u8]> = vec![0; 6000].into();
        let large: Arc<[u8]> = vec![1; MAX_CACHED_FRAME_BYTES].into();
        let mut cache = FrameCache::new();
        cache.limit = 4096;
        cache.serial = u64::MAX - 2;
        for x in 0..8 * 289 {
            cache.insert(key(x), frame(Arc::clone(&small))?);
        }
        assert_eq!(cache.entries.len(), 2312);
        assert_eq!(cache.bytes, 2312 * small.len());
        assert!(cache.get(&key(0)).is_some());

        cache.invalidate(key(0).0);
        cache.insert(key(0), frame(Arc::clone(&large))?);
        for x in 2312..4096 {
            cache.insert(key(x), frame(Arc::clone(&small))?);
        }
        // Expiring the invalidated first ticket must spare its replacement.
        assert!(cache.get(&key(0)).is_some_and(|f| f.bytes == large));
        assert_eq!(cache.entries.len(), 4096);
        assert_eq!(cache.order.len(), 4096);
        assert_eq!(cache.bytes, 4095 * small.len() + large.len());
        cache.insert(key(4096), frame(Arc::clone(&small))?);
        assert!(cache.get(&key(1)).is_none());
        assert!(cache.get(&key(2)).is_some());

        cache.retain(|_| false);
        assert_eq!(cache.bytes, 0);
        for x in 0..1025 {
            cache.insert(key(x), frame(Arc::clone(&large))?);
        }
        assert_eq!(cache.entries.len(), 1024);
        assert_eq!(cache.bytes, MAX_CACHED_BYTES);
        assert!(cache.get(&key(0)).is_none());
        assert!(cache.get(&key(1)).is_some());
        cache.insert(key(1), frame(vec![0; MAX_CACHED_FRAME_BYTES + 1].into())?);
        assert!(cache.get(&key(1)).is_none());
        assert_eq!(cache.bytes, MAX_CACHED_BYTES - large.len());
        Ok(())
    }

    #[test]
    fn prepared_wire_priority_expires_even_without_a_reply() {
        let pos = ChunkPos { x: -4, z: 3 };
        let start = Instant::now();
        let job = Pending {
            pos,
            threshold: 256,
            submitted: start,
        };
        assert!(job.fresh(pos, 256, start));
        assert!(!job.fresh(pos, 128, start));
        assert!(!job.fresh(ChunkPos { x: 4, z: 3 }, 256, start));
        assert!(!job.fresh(pos, 256, start + Duration::from_millis(1)));
    }

    #[test]
    fn prepared_wire_matches_direct_and_rechecks_after_edits() -> Result<(), VanillaAdapterError> {
        let dim = DimensionId::Overworld;
        let mut mgr = DimensionManager::new(0, 1024)?;
        let center = ChunkPos { x: 412, z: -300 };
        let mut adapter =
            VanillaStreamingAdapter::from_dimension_manager(&mut mgr, dim, center, 2)?;
        let state = mgr.dimension_mut(dim);
        assert!(state.split_single_view(center, 12));
        let mut records = BTreeMap::new();
        let pos = state
            .ready_stream_centers(center)
            .find(|&p| no_records(state, &records, p))
            .ok_or(WorldError::Unavailable)?;
        let key = (pos, 256, MAXIMUM_VANILLA_CHUNK_BYTES);
        let direct = |adapter: &mut VanillaStreamingAdapter, state: &DimensionState| {
            adapter.stage_dimension_chunk_compressed(
                state,
                &BTreeMap::new(),
                pos,
                key.2,
                key.1,
                default_vanilla_frame_limits(),
            )
        };
        let expected = direct(&mut adapter, state)?;
        adapter.invalidate_outer_chunk_cache(pos);
        assert!(!adapter.defer_stream_frame(state, &records, pos, 256, true));
        assert!(adapter.defer_stream_frame(state, &records, pos, 256, false));
        // A second viewer either sees the same pending job or the cached reply.
        let _ = adapter.defer_stream_frame(state, &records, pos, 256, false);
        assert!(adapter.preparation.pending() <= 1);
        collect(&mut adapter);
        assert!(!adapter.defer_stream_frame(state, &records, pos, 256, false));
        assert_eq!(direct(&mut adapter, state)?, expected);
        adapter.invalidate_outer_chunk_cache(pos);
        adapter.prepare_visible_frames(state, &records, center, 256);
        collect(&mut adapter);
        let cached = adapter
            .outer_frame_cache
            .get(&key)
            .ok_or(WorldError::Unavailable)?;
        assert!(cached.prepared);
        assert!(cached.bytes == expected);
        let original = Arc::clone(&cached.bytes);

        let p = BlockPos {
            x: pos.x * 16 + 5,
            y: 235,
            z: pos.z * 16 + 6,
        };
        records.insert(
            p,
            BlockEntityRecord {
                pos: p,
                be_type: BlockEntityTypeId(28),
                nbt_payload: vec![10, 0],
            },
        );
        assert!(!cached.source.matches(state, &records, pos));
        assert!(Arc::ptr_eq(&original, &direct(&mut adapter, state)?));
        let with_record = adapter.stage_dimension_chunk_compressed(
            state,
            &records,
            pos,
            key.2,
            key.1,
            default_vanilla_frame_limits(),
        )?;
        assert!(with_record != original);
        assert!(adapter.outer_frame_cache.get(&key).is_none());
        records.clear();
        assert!(direct(&mut adapter, state)? == original);

        // Change a block after submission, before collecting the result.
        // The current light snapshot alone cannot detect this mutation.
        adapter.invalidate_outer_chunk_cache(pos);
        adapter.submit_frame(state, &records, pos, 256);
        let stone = blocks::default_state_by_name("stone").ok_or(WorldError::Unavailable)?;
        state.set_block_raw(p, stone)?;
        collect(&mut adapter);
        let changed = direct(&mut adapter, state)?;
        assert!(changed != expected);
        let fallback = adapter
            .outer_frame_cache
            .get(&key)
            .ok_or(WorldError::Unavailable)?;
        assert!(!fallback.prepared);

        // A direct fallback must have the same checks on its next hit.
        // Change one opaque block to another with the old light snapshot.
        let light = state.light_snapshot(pos).ok_or(WorldError::Unavailable)?;
        let dirt = blocks::default_state_by_name("dirt").ok_or(WorldError::Unavailable)?;
        state.set_block_raw(p, dirt)?;
        let current = state.light_snapshot(pos).ok_or(WorldError::Unavailable)?;
        assert!(Arc::ptr_eq(&current, &light));
        let edited = direct(&mut adapter, state)?;
        assert!(edited != changed);
        assert!(Arc::ptr_eq(&edited, &direct(&mut adapter, state)?));
        adapter.invalidate_outer_chunk_cache(pos);
        assert!(edited == direct(&mut adapter, state)?);
        state.recompute_light_with_neighbors(pos);
        adapter.invalidate_outer_chunk_cache(pos);
        let latest = direct(&mut adapter, state)?;
        adapter.invalidate_outer_chunk_cache(pos);
        adapter.submit_frame(state, &records, pos, 256);
        collect(&mut adapter);
        assert!(direct(&mut adapter, state)? == latest);

        // Lighting can change even when the packed blocks for this
        // recipient have not. An adjacent source must invalidate the frame.
        let neighbor = ChunkPos {
            x: pos.x + 1,
            z: pos.z,
        };
        let border = BlockPos {
            x: neighbor.x * 16,
            ..p
        };
        let lamp = blocks::default_state_by_name("glowstone").ok_or(WorldError::Unavailable)?;
        state.set_block_raw(border, lamp)?;
        state.recompute_light_with_neighbors(neighbor);
        assert!(direct(&mut adapter, state)? != latest);

        // Exercise the 24-CPU policy even on a smaller runner. Do not
        // consume replies until both encoders share the full job budget.
        let fill = |adapter: &mut VanillaStreamingAdapter| -> Result<(), WorldError> {
            for _ in 0..JOBS + 4 {
                let job = Request::capture(state, pos, 256).ok_or(WorldError::Unavailable)?;
                adapter.preparation.submit_with_limit(job, 2);
            }
            let workers = &adapter.preparation.workers;
            assert_eq!(workers.len(), 2);
            assert!(workers.iter().all(|w| w.pending.len() == JOBS / 2));
            Ok(())
        };
        let after_lamp = direct(&mut adapter, state)?;
        adapter.invalidate_outer_chunk_cache(pos);
        fill(&mut adapter)?;
        collect(&mut adapter);
        assert!(direct(&mut adapter, state)? == after_lamp);
        // In-flight work must not keep shutdown waiting on a full channel.
        fill(&mut adapter)?;
        Ok(())
    }
}
