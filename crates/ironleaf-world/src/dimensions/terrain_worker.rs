//! One bounded request per worker. Each generator has an independent
//! bounded cache and shares immutable input data with its peers.
use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread;

type Generator = Box<VanillaChunkGenerator>;
type Job = (Generator, ChunkPos, VecDeque<ChunkPos>);
type Completed = (Option<Generator>, Result<PendingTerrain, DimensionError>);

// Only the ordered view scheduler supplies lookahead. Even on shutdown
// every result of the one in-flight request fits without an owner receiving.
pub(super) const MAX_BATCH: usize = crate::vanilla_generator::MAX_STREAM_BATCH;

// Only the owner can offer a refill. Only the worker can close a batch.
// Closing and draining share a lock so no positions can be accepted after
// the worker commits to returning the generator with its final result.
#[derive(Default)]
struct Refill(Mutex<Option<VecDeque<ChunkPos>>>);

impl Refill {
    fn start(&self, enabled: bool) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = enabled.then(VecDeque::new);
    }

    fn offer(&self, positions: &VecDeque<ChunkPos>) -> bool {
        if let Ok(mut slot) = self.0.try_lock()
            && let Some(extra) = slot.as_mut()
            && extra.len() + positions.len() < MAX_BATCH
        {
            extra.extend(positions.iter().copied());
            return true;
        }
        false
    }

    fn next(&self, tail: &mut VecDeque<ChunkPos>) -> Option<ChunkPos> {
        if tail.len() <= MAX_BATCH / 3 {
            let mut slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(extra) = slot.as_mut() {
                tail.append(extra);
            }
            if tail.is_empty() {
                *slot = None;
            }
        }
        tail.pop_front()
    }
}

pub(super) struct TerrainWorker {
    refill: Arc<Refill>,
    jobs: Option<SyncSender<Job>>,
    results: Receiver<Completed>,
    thread: Option<thread::JoinHandle<()>>,
    published: Arc<AtomicUsize>,
    received: usize,
    pub(super) pending: Option<ChunkPos>,
    tail: VecDeque<ChunkPos>,
    pub(super) lookahead: bool,
    // While the generator is busy, the main thread can still use its
    // dimension's immutable seed, biome and structure queries.
    spare: Option<Generator>,
}

impl TerrainWorker {
    pub fn new(generator: &VanillaChunkGenerator, workers: usize) -> Result<Self, DimensionError> {
        let spare = Box::new(generator.without_cache());
        let overworld = generator.dimension() == DimensionId::Overworld;
        // This template always stays empty. Its clones share only empty
        // sections, never live blocks, edits, entities or lighting.
        let template = terrain_store(generator.geometry(), 1);
        let (jobs, input) = mpsc::sync_channel::<Job>(1);
        let (output, results) = mpsc::sync_channel(MAX_BATCH);
        let published = Arc::new(AtomicUsize::new(0));
        let finished = Arc::clone(&published);
        let refill = Arc::new(Refill::default());
        let more = Arc::clone(&refill);
        let thread = thread::Builder::new()
            .name("ironleaf-terrain".into())
            .spawn(move || {
                // Each Overworld terrain worker has at most one
                // reusable helper. Small hosts keep the original path.
                let cores = thread::available_parallelism().map_or(1, |n| n.get());
                let helper = if overworld && cores >= 4 {
                    crate::vanilla_generator::CarveWorker::new()
                } else {
                    None
                };
                let mut sequence = 0usize;
                let mut publish = |message| {
                    if output.send(message).is_err() {
                        return false;
                    }
                    sequence = sequence.wrapping_add(1);
                    finished.store(sequence, Ordering::Release);
                    true
                };
                while let Ok((mut generator, mut pos, mut tail)) = input.recv() {
                    let mut prepared = crate::vanilla_generator::Prepared::default();
                    let last = loop {
                        // Lighting uses the live neighbors after installation.
                        let result = generator
                            .stream_with_lookahead(pos, helper.as_ref(), &tail, &mut prepared)
                            .map_err(DimensionError::from)
                            .and_then(|generated| {
                                let mut terrain =
                                    PendingTerrain::stage(generated, template.clone())?;
                                if overworld
                                    && (workers > 2 || cores >= 4)
                                    && let TerrainSource::Staged(store) = &terrain.source
                                {
                                    #[cfg(test)]
                                    let _light = crate::vanilla_generator::profile::Stage::start(9);
                                    terrain.light = PreparedLight::compute(store, pos);
                                }
                                Ok(terrain)
                            });
                        let Some(next) = more.next(&mut tail) else {
                            break result;
                        };
                        if !publish((None, result)) {
                            return;
                        }
                        pos = next;
                    };
                    if !publish((Some(generator), last)) {
                        break;
                    }
                }
            })
            .map_err(|_| DimensionError::TerrainWorker)?;
        Ok(Self {
            refill,
            jobs: Some(jobs),
            results,
            thread: Some(thread),
            published,
            received: 0,
            pending: None,
            tail: VecDeque::new(),
            lookahead: false,
            spare: Some(spare),
        })
    }

    pub fn contains(&self, pos: ChunkPos) -> bool {
        self.pending == Some(pos) || self.tail.contains(&pos)
    }

    pub fn request(
        &mut self,
        generator: &mut VanillaChunkGenerator,
        pos: ChunkPos,
        mut tail: VecDeque<ChunkPos>,
    ) -> Result<(), DimensionError> {
        let Some(mut job) = self.spare.take() else {
            return Ok(());
        };
        tail.truncate(MAX_BATCH - 1);
        self.refill.start(!tail.is_empty());
        std::mem::swap(generator, &mut job);
        if let Err(
            mpsc::TrySendError::Full((mut returned, _, _))
            | mpsc::TrySendError::Disconnected((mut returned, _, _)),
        ) = self
            .jobs
            .as_ref()
            .ok_or(DimensionError::TerrainWorker)?
            .try_send((job, pos, tail.clone()))
        {
            std::mem::swap(generator, &mut returned);
            self.spare = Some(returned);
            return Err(DimensionError::TerrainWorker);
        }
        self.pending = Some(pos);
        self.tail = tail;
        self.lookahead = false;
        Ok(())
    }

    // Only a request for a specific queued column can block here. Earlier
    // disposable columns are still absent from the store and will be
    // rescheduled from the active view if needed.
    // Refill only a continuing prefix of a split view. The count includes
    // queued results, the in-progress position and all reserved lookahead.
    pub(super) fn refill_after(&self, queue: &VecDeque<ChunkPos>) -> Option<usize> {
        let count = self.tail.len() + 1;
        (self.lookahead
            && count <= MAX_BATCH / 2
            && queue.len() > count
            && self.pending == queue.front().copied()
            && self.tail.iter().eq(queue.iter().skip(1).take(count - 1)))
        .then_some(count)
    }

    pub(super) fn extend_view(&mut self, positions: VecDeque<ChunkPos>) {
        if self.lookahead
            && !positions.is_empty()
            && self.tail.len() + positions.len() < MAX_BATCH
            && self.refill.offer(&positions)
        {
            self.tail.extend(positions);
        }
    }

    pub fn claim(
        &mut self,
        generator: &mut VanillaChunkGenerator,
        pos: ChunkPos,
    ) -> Result<Option<PendingTerrain>, DimensionError> {
        while self.contains(pos) {
            let Some(ready) = self.receive(generator, true)? else {
                return Err(DimensionError::TerrainWorker);
            };
            if ready.generated.position == pos {
                return Ok(Some(ready));
            }
        }
        Ok(None)
    }

    pub fn receive(
        &mut self,
        generator: &mut VanillaChunkGenerator,
        wait: bool,
    ) -> Result<Option<PendingTerrain>, DimensionError> {
        if self.spare.is_some() {
            return Ok(None);
        }
        // A synchronous reader can beat publication, and several results
        // can be published between polls. Reject an old counter even across
        // wraparound. Future publications are bounded by the channel size.
        let next = self.received.wrapping_add(1);
        let ready = self
            .published
            .load(Ordering::Acquire)
            .wrapping_sub(self.received);
        if !wait && !(1..=MAX_BATCH).contains(&ready) {
            if self
                .thread
                .as_ref()
                .is_none_or(thread::JoinHandle::is_finished)
            {
                return Err(DimensionError::TerrainWorker);
            }
            return Ok(None);
        }
        let (returned, result) = if wait {
            self.results
                .recv()
                .map_err(|_| DimensionError::TerrainWorker)?
        } else {
            match self.results.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return Ok(None),
                Err(TryRecvError::Disconnected) => return Err(DimensionError::TerrainWorker),
            }
        };
        self.pending = self.tail.pop_front();
        self.lookahead = self.pending.is_some();
        self.received = next;
        if let Some(mut returned) = returned {
            std::mem::swap(generator, &mut returned);
            self.spare = Some(returned);
        }
        Ok(Some(result?))
    }
}

impl Drop for TerrainWorker {
    fn drop(&mut self) {
        self.jobs.take();
        if let Some(thread) = self.thread.take() {
            // The result channel can hold the whole outstanding request.
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_refill_closes_before_the_last_publication() -> Result<(), DimensionError> {
        let state = DimensionState::new(DimensionId::End, 7, 1)?;
        let mut worker = TerrainWorker::new(&state.generator, state.max_workers)?;
        let mut queue: VecDeque<_> = (0..(MAX_BATCH + 1) as i32)
            .map(|x| ChunkPos { x, z: 0 })
            .collect();
        worker.pending = queue.front().copied();
        worker.tail = queue.iter().copied().skip(1).take(2).collect();
        worker.refill.start(true);
        assert_eq!(worker.refill_after(&queue), None);
        worker.lookahead = true;
        assert_eq!(worker.refill_after(&queue), Some(3));
        queue.swap(1, 2);
        assert_eq!(worker.refill_after(&queue), None);
        queue.swap(1, 2);
        let mut local = worker.tail.clone();
        worker.extend_view(queue.iter().copied().skip(3).collect());
        assert_eq!(worker.tail, local); // over capacity
        queue.pop_back();
        worker.extend_view(queue.iter().copied().skip(3).collect());
        assert_eq!(worker.tail.len() + 1, MAX_BATCH);
        assert_eq!(worker.refill_after(&queue), None);
        for &expected in queue.iter().skip(1) {
            assert_eq!(worker.refill.next(&mut local), Some(expected));
        }
        assert_eq!(worker.refill.next(&mut local), None);
        worker.tail.clear();
        worker.extend_view(queue.iter().copied().skip(3).collect());
        assert!(worker.tail.is_empty());
        Ok(())
    }

    #[test]
    fn polling_waits_for_this_publication_even_after_a_synchronous_claim()
    -> Result<(), DimensionError> {
        let mut state = DimensionState::new(DimensionId::End, 7, 1)?;
        let mut worker = TerrainWorker::new(&state.generator, state.max_workers)?;
        // Control the gap between queuing a result and publishing its number.
        let (send, results) = mpsc::sync_channel(1);
        worker.results = results;
        worker.received = usize::MAX - 1;
        worker.published.store(worker.received, Ordering::Release);
        let queue = |worker: &mut TerrainWorker| {
            let job = worker.spare.take().ok_or(DimensionError::TerrainWorker)?;
            send.send((Some(job), Err(DimensionError::TerrainWorker)))
                .map_err(|_| DimensionError::TerrainWorker)
        };
        queue(&mut worker)?;
        assert!(worker.receive(&mut state.generator, false)?.is_none());
        assert!(matches!(
            worker.receive(&mut state.generator, true),
            Err(DimensionError::TerrainWorker)
        ));
        assert_eq!(worker.received, usize::MAX);
        queue(&mut worker)?;
        worker.published.store(usize::MAX, Ordering::Release);
        assert!(worker.receive(&mut state.generator, false)?.is_none());
        worker.published.store(0, Ordering::Release);
        assert!(matches!(
            worker.receive(&mut state.generator, false),
            Err(DimensionError::TerrainWorker)
        ));
        assert_eq!(worker.received, 0);
        assert!(worker.spare.is_some());
        Ok(())
    }

    #[test]
    fn a_stopped_worker_cannot_leave_an_unpublished_request_waiting() -> Result<(), DimensionError>
    {
        let mut state = DimensionState::new(DimensionId::End, 7, 1)?;
        let mut worker = TerrainWorker::new(&state.generator, state.max_workers)?;
        let _held = worker.spare.take();
        worker.jobs.take();
        let handle = worker
            .thread
            .as_ref()
            .ok_or(DimensionError::TerrainWorker)?;
        let started = std::time::Instant::now();
        while !handle.is_finished() {
            assert!(started.elapsed().as_secs() < 10);
            thread::yield_now();
        }
        assert!(matches!(
            worker.receive(&mut state.generator, false),
            Err(DimensionError::TerrainWorker)
        ));
        Ok(())
    }

    #[test]
    fn wide_views_assign_every_chunk_once() -> Result<(), DimensionError> {
        let mut state = DimensionState::new(DimensionId::Overworld, 7, 4096)?;
        let center = ChunkPos { x: -27, z: 40 };
        for count in [2, 3, 4, 6, 8, 9, 10] {
            state.max_workers = count;
            for r in 8..=12 {
                assert!(state.split_single_view(center, r));
                let mut lanes = vec![0; count];
                let halo = r as i32 + 1;
                for x in center.x - halo..=center.x + halo {
                    for z in center.z - halo..=center.z + halo {
                        let lane = state.terrain_worker_index(ChunkPos { x, z });
                        lanes[lane] += 1;
                    }
                }
                assert_eq!(lanes.iter().sum::<i32>(), (2 * halo + 1).pow(2));
                assert!(lanes.iter().all(|&n| n > 0));
            }
        }
        // Only start two generators. Exercise the last slot,
        // move the view and claim its exact pending result synchronously.
        let last = ChunkPos { x: -40, z: 53 };
        let first = ChunkPos { x: -14, z: 27 };
        assert_eq!(state.terrain_worker_index(last), 9);
        assert_eq!(state.terrain_worker_index(first), 0);
        state.request_chunk(last)?;
        state.request_chunk(first)?;
        assert_eq!(state.additional.iter().flatten().count(), 1);
        state.prioritize_visible_chunks(&[first], 12);
        let ready = state.generate_now(last, ChunkStatus::Features)?;
        assert_eq!(ready.generated.position, last);
        assert!(state.terrain_pending(first));
        assert!(!state.terrain_pending(last));
        Ok(())
    }

    #[test]
    fn split_tracks_source_pairs_on_both_sides_of_zero() -> Result<(), DimensionError> {
        let mut state = DimensionState::new(DimensionId::Overworld, 7, 1024)?;
        state.max_workers = 2;
        for x in -3..=3 {
            for radius in 8..=12 {
                let center = ChunkPos { x, z: 3 };
                assert!(state.split_single_view(center, radius));
                let halo = radius as i32 + 1;
                let mut counts = [0; 2];
                for dx in -halo..=halo {
                    let pos = ChunkPos { x: x + dx, z: 3 };
                    let west = state.terrain_worker_index(pos) == 1;
                    counts[usize::from(west)] += 1;
                    assert_eq!(west, pos.x <= (x & !1));
                    assert!(state.in_split_view(pos));
                }
                counts.sort_unstable();
                assert_eq!(counts, [halo, halo + 1]);
            }
        }
        Ok(())
    }

    #[test]
    fn simulation_radius_handles_every_memory_tier() -> Result<(), DimensionError> {
        let mut state = DimensionState::new(DimensionId::End, 7, 1024)?;
        for (budget, viewers, reduced, at_cap) in [
            (1024, 3, 8, 1),
            (2048, 5, 9, 2),
            (3072, 7, 9, 2),
            (4096, 10, 9, 3),
        ] {
            state.max_chunks = budget;
            assert_eq!(state.simulation_radius(viewers - 1, 12), 10);
            assert_eq!(state.simulation_radius(viewers, 12), reduced);
            assert_eq!(state.simulation_radius(64, 12), at_cap);
            assert_eq!(state.simulation_radius(1, 8), 8);
            assert_eq!(state.simulation_radius(1, 0), 0);
        }
        Ok(())
    }

    #[test]
    fn disjoint_batches_respect_memory_and_share_workers_evenly() -> Result<(), DimensionError> {
        let mut state = DimensionState::new(DimensionId::Overworld, 7, 4096)?;
        let all: Vec<_> = (-4..4).map(|i| ChunkPos { x: 32 * i, z: -3 }).collect();
        for workers in [2, 3, 4, 6, 8, 9, 10] {
            state.max_workers = workers;
            for count in 2..=workers.min(all.len()) {
                let centers = &all[..count];
                for radius in [8, 12] {
                    state.prioritize_visible_chunks(centers, radius);
                    if radius == 12 && count > 5 {
                        assert!(!state.split_disjoint_views(centers, radius));
                        continue;
                    }
                    assert!(state.split_disjoint_views(centers, radius));
                    let mut used = vec![false; workers];
                    let r = radius as i32 + 1;
                    for (i, center) in centers.iter().enumerate() {
                        for z in center.z - r..=center.z + r {
                            for x in center.x - r..=center.x + r {
                                let pos = ChunkPos { x, z };
                                let lane = state.terrain_worker_index(pos);
                                assert_eq!(lane % count, i);
                                assert!(state.in_split_view(pos));
                                used[lane] = true;
                            }
                        }
                    }
                    assert!(used.into_iter().all(|yes| yes));
                }
            }
        }
        let overlapping = [all[0], ChunkPos { x: -102, z: -3 }];
        state.prioritize_visible_chunks(&overlapping, 12);
        assert!(!state.split_disjoint_views(&overlapping, 12));
        assert!(!state.in_split_view(all[0]));
        state.max_chunks = 1532;
        state.prioritize_visible_chunks(&all[..2], 12);
        assert!(!state.split_disjoint_views(&all[..2], 12));
        state.max_chunks += 1;
        assert!(state.split_disjoint_views(&all[..2], 12));
        Ok(())
    }

    #[test]
    fn single_view_uses_both_slots_and_resets_on_overlap() -> Result<(), DimensionError> {
        let center = ChunkPos { x: -15, z: 1 };
        let west = ChunkPos { x: -16, z: 1 };
        let mut small = DimensionState::new(DimensionId::Overworld, 7, 512)?;
        assert!(!small.split_single_view(center, 12));
        let mut state = DimensionState::new(DimensionId::Overworld, 7, 1024)?;
        state.max_workers = 2;
        state.prioritize_visible_chunks(&[center], 12);
        assert!(state.split_single_view(center, 12));
        state.request_chunk(center)?;
        state.request_chunk(west)?;
        state.prioritize_visible_chunks(&[west, center], 12);
        assert!(state.split_halo.is_none());
        state.request_chunk(west)?;
        assert_eq!(
            state.terrain_worker.as_ref().and_then(|w| w.pending),
            Some(center)
        );
        assert_eq!(
            state.additional[0].as_ref().and_then(|d| d.worker.pending),
            Some(west)
        );
        Ok(())
    }

    #[test]
    fn view_batch_is_bounded_claimable_and_drops_stale_lookahead() -> Result<(), DimensionError> {
        let mut state = DimensionState::new(DimensionId::Overworld, 7, 1024)?;
        state.max_workers = 2;
        let queue: VecDeque<_> = (0..MAX_BATCH as i32 + 2)
            .map(|i| ChunkPos {
                x: 1 + i % 12,
                z: -3 + i / 12,
            })
            .collect();
        assert!(state.split_single_view(queue[0], 12));
        state.request_view_chunks(&queue)?;
        state.request_view_chunks(&queue)?;
        for (index, &pos) in queue.iter().enumerate() {
            assert_eq!(state.terrain_pending(pos), index < MAX_BATCH);
        }

        // Claim a later entry synchronously, even when the first is waiting.
        let ready = state.generate_now(queue[1], ChunkStatus::Features)?;
        assert_eq!(ready.generated.position, queue[1]);
        assert!(!state.terrain_pending(queue[0]));
        assert!(!state.terrain_pending(queue[1]));
        let moved = ChunkPos { x: 1000, z: -3 };
        state.prioritize_visible_chunks(&[moved], 12);
        assert!(state.split_single_view(moved, 12));
        state.request_chunk(queue[2])?;
        assert!(
            state.additional[0]
                .as_ref()
                .is_none_or(|d| d.worker.pending.is_none())
        );
        let start = std::time::Instant::now();
        while state.terrain_pending(queue[MAX_BATCH - 1]) {
            assert!(start.elapsed().as_secs() < 60);
            assert!(state.poll_chunk()?.is_none());
            thread::yield_now();
        }
        assert_eq!(state.store().loaded_chunks(), 0);
        assert!(
            state
                .terrain_worker
                .as_ref()
                .is_some_and(|w| w.spare.is_some())
        );
        Ok(())
    }

    #[test]
    fn batch_poll_accepts_multiple_publications_across_wrap() -> Result<(), DimensionError> {
        let mut state = DimensionState::new(DimensionId::End, 7, 1)?;
        let mut worker = TerrainWorker::new(&state.generator, state.max_workers)?;
        let (send, results) = mpsc::sync_channel(MAX_BATCH);
        worker.results = results;
        worker.received = usize::MAX - 1;
        let job = worker.spare.take().ok_or(DimensionError::TerrainWorker)?;
        for back in [None, Some(job)] {
            send.send((back, Err(DimensionError::TerrainWorker)))
                .map_err(|_| DimensionError::TerrainWorker)?;
        }
        worker.published.store(0, Ordering::Release);
        for count in [usize::MAX, 0] {
            assert!(matches!(
                worker.receive(&mut state.generator, false),
                Err(DimensionError::TerrainWorker)
            ));
            assert_eq!(worker.received, count);
        }
        assert!(worker.spare.is_some());
        Ok(())
    }

    #[test]
    fn split_jobs_survive_a_view_change_without_duplicates() -> Result<(), DimensionError> {
        let mut state = DimensionState::new(DimensionId::Overworld, 7, 32)?;
        let near = ChunkPos { x: -16, z: 0 };
        let far = ChunkPos { x: 16, z: 0 };
        state.prioritize_visible_chunks(&[near, far], 12);
        state.request_chunk(near)?;
        state.request_chunk(far)?;
        let pending = |s: &DimensionState| {
            (
                s.terrain_worker.as_ref().and_then(|w| w.pending),
                s.additional[0].as_ref().and_then(|d| d.worker.pending),
            )
        };
        assert_eq!(pending(&state), (Some(near), Some(far)));
        // The primary worker is now free, but the far job still belongs
        // to its original worker even after the viewer list changes.
        let ready = state.generate_now(near, ChunkStatus::Features)?;
        assert_eq!(ready.generated.position, near);
        state.prioritize_visible_chunks(&[far], 12);
        state.request_chunk(far)?;
        assert_eq!(pending(&state), (None, Some(far)));
        let start = std::time::Instant::now();
        while state.poll_chunk()? != Some(far) {
            assert!(start.elapsed().as_secs() < 60);
            thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(pending(&state), (None, None));
        assert_eq!(state.pending_stream_light(), Some(far));
        assert_eq!(state.store().loaded_chunks(), 1);
        Ok(())
    }

    #[test]
    fn late_terrain_cannot_replace_a_resident_edit() -> Result<(), DimensionError> {
        let mut state = DimensionState::new(DimensionId::End, 7, 1)?;
        let pos = ChunkPos { x: -1, z: 0 };
        let cell = BlockPos {
            x: -1,
            y: 111,
            z: 0,
        };
        state.request_chunk(pos)?;
        state.store_mut().load_chunk(pos)?;
        state.store_mut().set_block(cell, BlockState(7))?;
        let start = std::time::Instant::now();
        while state
            .terrain_worker
            .as_ref()
            .is_some_and(|w| w.spare.is_none())
        {
            assert!(start.elapsed() < std::time::Duration::from_secs(60));
            assert!(state.poll_chunk()?.is_none());
            thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(state.store().block(cell)?, BlockState(7));
        assert_eq!(state.pending_stream_light(), None);
        assert!(state.biome_grid(pos).is_none());
        Ok(())
    }
}
