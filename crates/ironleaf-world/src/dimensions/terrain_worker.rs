//! One in-flight job per worker. A second Overworld worker can serve
//! disjoint viewers using the same seed and an independent bounded cache.
use super::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};
use std::thread;

type Generator = Box<VanillaChunkGenerator>;
type Job = (Generator, ChunkPos);
type Completed = (Generator, Result<PendingTerrain, DimensionError>);

pub(super) struct TerrainWorker {
    jobs: Option<SyncSender<Job>>,
    results: Receiver<Completed>,
    thread: Option<thread::JoinHandle<()>>,
    published: Arc<AtomicUsize>,
    received: usize,
    pub(super) pending: Option<ChunkPos>,
    // While the generator is busy, the main thread can still use its
    // dimension's immutable seed, biome and structure queries.
    spare: Option<Generator>,
}

impl TerrainWorker {
    pub fn new(generator: &VanillaChunkGenerator) -> Result<Self, DimensionError> {
        let spare = Box::new(generator.without_cache());
        let overworld = generator.dimension() == DimensionId::Overworld;
        // This template always stays empty. Its clones share only empty
        // sections, never live blocks, edits, entities or lighting.
        let template = terrain_store(generator.geometry(), 1);
        let (jobs, input) = mpsc::sync_channel::<Job>(1);
        let (output, results) = mpsc::sync_channel(1);
        let published = Arc::new(AtomicUsize::new(0));
        let finished = Arc::clone(&published);
        let thread = thread::Builder::new()
            .name("ironleaf-terrain".into())
            .spawn(move || {
                // Up to two Overworld workers, each with at most one
                // reusable helper. Small hosts keep the original path.
                let cores = thread::available_parallelism().map_or(1, |n| n.get());
                let helper = if overworld && cores >= 4 {
                    crate::vanilla_generator::CarveWorker::new()
                } else {
                    None
                };
                let mut sequence = 0usize;
                while let Ok((mut generator, pos)) = input.recv() {
                    // Lighting uses the live neighbors after installation.
                    #[cfg(test)]
                    let time_worker = std::time::Instant::now();
                    let result = generator
                        .generate_streamed_chunk(pos, helper.as_ref())
                        .map_err(DimensionError::from)
                        .and_then(|generated| {
                            #[cfg(test)]
                            let time_stage = std::time::Instant::now();
                            let mut staged = template.clone();
                            staged.stage_terrain(pos, &generated.blocks_y_fast)?;
                            #[cfg(test)]
                            crate::vanilla_generator::record(42, time_stage);
                            Ok(PendingTerrain {
                                generated,
                                source: TerrainSource::Staged(staged),
                            })
                        });
                    #[cfg(test)]
                    crate::vanilla_generator::record(40, time_worker);
                    if output.send((generator, result)).is_err() {
                        break;
                    }
                    sequence = sequence.wrapping_add(1);
                    finished.store(sequence, Ordering::Release);
                }
            })
            .map_err(|_| DimensionError::TerrainWorker)?;
        Ok(Self {
            jobs: Some(jobs),
            results,
            thread: Some(thread),
            published,
            received: 0,
            pending: None,
            spare: Some(spare),
        })
    }

    pub fn request(
        &mut self,
        generator: &mut VanillaChunkGenerator,
        pos: ChunkPos,
    ) -> Result<(), DimensionError> {
        let Some(mut job) = self.spare.take() else {
            return Ok(());
        };
        std::mem::swap(generator, &mut job);
        if let Err(
            mpsc::TrySendError::Full((mut returned, _))
            | mpsc::TrySendError::Disconnected((mut returned, _)),
        ) = self
            .jobs
            .as_ref()
            .ok_or(DimensionError::TerrainWorker)?
            .try_send((job, pos))
        {
            std::mem::swap(generator, &mut returned);
            self.spare = Some(returned);
            return Err(DimensionError::TerrainWorker);
        }
        self.pending = Some(pos);
        Ok(())
    }

    pub fn receive(
        &mut self,
        generator: &mut VanillaChunkGenerator,
        wait: bool,
    ) -> Result<Option<PendingTerrain>, DimensionError> {
        if self.spare.is_some() {
            return Ok(None);
        }
        // Most polls find the generator busy. Keep those polls off the result
        // channel until send has returned. A synchronous receive can take a
        // result before its publisher signals, so match the exact job instead
        // of a ready bit. Only one job can be outstanding, even across wrap.
        let next = self.received.wrapping_add(1);
        if !wait && self.published.load(Ordering::Acquire) != next {
            if self
                .thread
                .as_ref()
                .is_none_or(thread::JoinHandle::is_finished)
            {
                return Err(DimensionError::TerrainWorker);
            }
            return Ok(None);
        }
        let (mut returned, result) = if wait {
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
        self.pending = None;
        self.received = next;
        std::mem::swap(generator, &mut returned);
        self.spare = Some(returned);
        Ok(Some(result?))
    }
}

impl Drop for TerrainWorker {
    fn drop(&mut self) {
        self.jobs.take();
        if let Some(thread) = self.thread.take() {
            // One job at most, and the result channel has one free slot.
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polling_waits_for_this_publication_even_after_a_synchronous_claim()
    -> Result<(), DimensionError> {
        let mut state = DimensionState::new(DimensionId::End, 7, 1)?;
        let mut worker = TerrainWorker::new(&state.generator)?;
        // Control the gap between queuing a result and publishing its number.
        let (send, results) = mpsc::sync_channel(1);
        worker.results = results;
        worker.received = usize::MAX - 1;
        worker.published.store(worker.received, Ordering::Release);
        let queue = |worker: &mut TerrainWorker| {
            let job = worker.spare.take().ok_or(DimensionError::TerrainWorker)?;
            send.send((job, Err(DimensionError::TerrainWorker)))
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
        let mut worker = TerrainWorker::new(&state.generator)?;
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
    fn single_view_uses_both_slots_and_resets_on_overlap() -> Result<(), DimensionError> {
        let center = ChunkPos { x: -16, z: 1 };
        let west = ChunkPos { x: -17, z: 1 };
        let mut small = DimensionState::new(DimensionId::Overworld, 7, 512)?;
        assert!(!small.split_single_view(center, 12));
        let mut state = DimensionState::new(DimensionId::Overworld, 7, 1024)?;
        state.prioritize_visible_chunks(&[center], 12);
        assert!(state.split_single_view(center, 12));
        state.request_chunk(center)?;
        state.request_chunk(west)?;
        state.prioritize_visible_chunks(&[west, center], 12);
        assert!(state.split_at.is_none());
        state.request_chunk(west)?;
        assert_eq!(
            state.terrain_worker.as_ref().and_then(|w| w.pending),
            Some(center)
        );
        assert_eq!(
            state.distant.as_ref().and_then(|d| d.worker.pending),
            Some(west)
        );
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
                s.distant.as_ref().and_then(|d| d.worker.pending),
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
