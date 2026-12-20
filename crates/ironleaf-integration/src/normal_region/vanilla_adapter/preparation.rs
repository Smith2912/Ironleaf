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
    column: ironleaf_world::ChunkVersion,
    biomes: Weak<VanillaBiomeGrid>,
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
    state.chunk_block_entities(pos).is_empty()
        && !records.range(first..=last).any(|(p, _)| p.z >> 4 == pos.z)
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
    worker: Option<Worker>,
    disabled: bool,
    pub(super) hits: u64,
}

impl Frames {
    fn submit(&mut self, request: Request) {
        if self.disabled {
            return;
        }
        if self.worker.is_none() {
            self.worker = Worker::start();
        }
        let Some(worker) = &mut self.worker else {
            self.disabled = true;
            return;
        };
        let pending = Pending {
            pos: request.pos,
            threshold: request.threshold,
            submitted: Instant::now(),
        };
        if worker.pending.len() < JOBS
            && let Some(tx) = &worker.input
            && tx.try_send(request).is_ok()
        {
            worker.pending.push_back(pending);
        }
    }

    fn take(&mut self) -> Option<ResultFrame> {
        let worker = self.worker.as_mut()?;
        if worker.pending.is_empty() {
            return None;
        }
        match worker.output.try_recv() {
            Ok(reply) => {
                // One FIFO worker produces one reply per request, including
                // unsuccessful and oversized encodings.
                worker.pending.pop_front();
                Some(reply)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.disabled = true;
                self.worker = None;
                None
            }
        }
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
        let Some(worker) = &self.preparation.worker else {
            return false;
        };
        let now = Instant::now();
        worker.pending.iter().any(|p| p.fresh(pos, threshold, now))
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
        if self.preparation.disabled || state.pending_stream_light().is_some() {
            return;
        }
        for pos in state.ready_stream_centers(finished) {
            if self
                .preparation
                .worker
                .as_ref()
                .is_some_and(|w| w.pending.len() >= JOBS)
            {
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
        if !self.outer_frame_cache.contains_key(&key)
            && no_records(state, records, pos)
            && let Some(job) = Request::capture(state, pos, threshold)
        {
            self.preparation.submit(job);
        }
    }

    pub(super) fn collect_prepared(&mut self) {
        while let Some((job, frame)) = self.preparation.take() {
            if let Some(bytes) = frame
                && self.outer_frame_cache.len() < MAX_CACHED_FRAMES
                && let Some(column) = job.store.chunk_version(job.pos)
            {
                self.outer_frame_cache
                    .entry((job.pos, job.threshold, MAXIMUM_VANILLA_CHUNK_BYTES))
                    .or_insert_with(|| CachedFrame {
                        bytes,
                        light: Arc::downgrade(&job.light),
                        limits: default_vanilla_frame_limits(),
                        prepared: Some(Source {
                            column,
                            biomes: Arc::downgrade(&job.biomes),
                        }),
                    });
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
        while adapter
            .preparation
            .worker
            .as_ref()
            .is_some_and(|w| !w.pending.is_empty())
        {
            assert!(Instant::now() < deadline);
            adapter.collect_prepared();
            thread::yield_now();
        }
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
        adapter.prepare_visible_frames(state, &records, center, 256);
        collect(&mut adapter);
        let cached = &adapter.outer_frame_cache[&key];
        assert!(cached.prepared.is_some());
        assert!(cached.bytes == expected);
        let original = Arc::clone(&cached.bytes);
        assert!(Arc::ptr_eq(&original, &direct(&mut adapter, state)?));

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
        let source = adapter.outer_frame_cache[&key]
            .prepared
            .as_ref()
            .ok_or(WorldError::Unavailable)?;
        assert!(!source.matches(state, &records, pos));
        records.clear();

        // Change a block after submission, before collecting the result.
        // The current light snapshot alone cannot detect this mutation.
        adapter.invalidate_outer_chunk_cache(pos);
        adapter.submit_frame(state, &records, pos, 256);
        let stone = blocks::default_state_by_name("stone").ok_or(WorldError::Unavailable)?;
        state.set_block_raw(p, stone)?;
        collect(&mut adapter);
        let changed = direct(&mut adapter, state)?;
        assert!(changed != expected);
        assert!(adapter.outer_frame_cache[&key].prepared.is_none());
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

        // In-flight work must not keep shutdown waiting on a full channel.
        for _ in 0..JOBS + 4 {
            let job = Request::capture(state, pos, 256).ok_or(WorldError::Unavailable)?;
            adapter.preparation.submit(job);
        }
        assert_eq!(
            adapter.preparation.worker.as_ref().map(|w| w.pending.len()),
            Some(JOBS)
        );
        Ok(())
    }
}
