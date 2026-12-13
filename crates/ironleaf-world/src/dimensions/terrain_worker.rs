//! One in-flight terrain job per streaming dimension. The generator travels
//! with the job so synchronous loads and streaming share decoration history.
use super::*;
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};
use std::thread;

type Generator = Box<VanillaChunkGenerator>;
type Job = (Generator, ChunkPos);
type Completed = (Generator, Result<GeneratedChunk, GeneratorError>);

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
        let (jobs, input) = mpsc::sync_channel::<Job>(1);
        let (output, results) = mpsc::sync_channel(1);
        let thread = thread::Builder::new()
            .name("ironleaf-terrain".into())
            .spawn(move || {
                while let Ok((mut generator, pos)) = input.recv() {
                    // Lighting uses the live neighbors after installation.
                    let result = generator.generate_chunk_to_status(pos, ChunkStatus::Features);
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
    ) -> Result<Option<GeneratedChunk>, DimensionError> {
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
