//! One in-flight terrain job per streaming dimension. The generator travels
//! with the job so synchronous loads and streaming share decoration history.
use super::*;
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};
use std::thread;

type Generator = Box<VanillaChunkGenerator>;
type Job = (Generator, ChunkPos);
type Completed = (Generator, Result<PendingTerrain, DimensionError>);

pub(super) struct TerrainWorker {
    jobs: Option<SyncSender<Job>>,
    results: Receiver<Completed>,
    thread: Option<thread::JoinHandle<()>>,
    // While the generator is busy, the main thread can still use its
    // dimension's immutable seed, biome and structure queries.
    spare: Option<Generator>,
}

impl TerrainWorker {
    pub fn new(generator: &VanillaChunkGenerator) -> Result<Self, DimensionError> {
        let spare = Box::new(generator.without_cache());
        // This template always stays empty. Its clones share only empty
        // sections, never live blocks, edits, entities or lighting.
        let template = terrain_store(generator.geometry(), 1);
        let (jobs, input) = mpsc::sync_channel::<Job>(1);
        let (output, results) = mpsc::sync_channel(1);
        let thread = thread::Builder::new()
            .name("ironleaf-terrain".into())
            .spawn(move || {
                while let Ok((mut generator, pos)) = input.recv() {
                    // Lighting uses the live neighbors after installation.
                    let result = generator
                        .generate_chunk_to_status(pos, ChunkStatus::Features)
                        .map_err(DimensionError::from)
                        .and_then(|generated| {
                            let mut staged = template.clone();
                            staged.restore_chunk(&generated.snapshot)?;
                            Ok(PendingTerrain {
                                generated,
                                staged: Some(staged),
                            })
                        });
                    if output.send((generator, result)).is_err() {
                        break;
                    }
                }
            })
            .map_err(|_| DimensionError::TerrainWorker)?;
        Ok(Self {
            jobs: Some(jobs),
            results,
            thread: Some(thread),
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
