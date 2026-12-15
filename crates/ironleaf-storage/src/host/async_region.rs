//! Non-blocking background writer for atomic `ILRG` region checkpoints.
//! Collapses superseded older generations in a bounded 1-slot pending queue
//! so heavy disk commits never stall the gameplay tick loop, while guaranteeing
//! durable completion of the newest pending generation on `flush()` or `Drop`.

use super::region::{RegionStore, RegionStoreError};
use crate::region_checkpoint::{
    RegionCheckpointError, RegionCheckpointV1, RegionCheckpointV2, RegionCheckpointV3,
};
use ironleaf_model::BlockState;
use std::{
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex,
        mpsc::{SyncSender, sync_channel},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

#[derive(Debug, Clone)]
pub enum AsyncRegionError {
    Store(Arc<RegionStoreError>),
    Io(Arc<io::Error>),
    NonMonotonicGeneration { minimum_expected: u64, actual: u64 },
    GenerationOverflow,
    WorkerPanicked,
    Closed,
}

impl From<RegionStoreError> for AsyncRegionError {
    fn from(error: RegionStoreError) -> Self {
        Self::Store(Arc::new(error))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AsyncRegionStatus {
    pub last_enqueued_generation: u64,
    pub last_committed_generation: u64,
    pub in_flight_generation: Option<u64>,
    pub queued_generation: Option<u64>,
    pub committed_count: u64,
    pub collapsed_count: u64,
    pub has_error: bool,
    pub failed_generation: Option<u64>,
    pub validation_error: Option<RegionCheckpointError>,
    /// Entire committed file, including framing.
    pub committed_bytes: usize,
    /// Same generation as committed_bytes. None for an existing file
    /// until this writer has committed its first V3 snapshot.
    pub committed_deltas: Option<usize>,
    pub committed_surveys: Option<usize>,
    pub commit_duration: Duration,
    /// Time since the last successful commit or load in this process.
    pub durable_age: Duration,
    /// Time since a write became outstanding, excluding idle time.
    pub outstanding_age: Option<Duration>,
}

#[allow(clippy::large_enum_variant)]
enum PendingCheckpoint {
    V1(RegionCheckpointV1),
    V2(RegionCheckpointV2),
    V3(RegionCheckpointV3),
}

impl PendingCheckpoint {
    fn generation(&self) -> u64 {
        match self {
            Self::V1(cp) => cp.generation,
            Self::V2(cp) => cp.generation,
            Self::V3(cp) => cp.generation,
        }
    }
}

struct SharedState {
    pending: Option<PendingCheckpoint>,
    last_enqueued_generation: u64,
    last_committed_generation: u64,
    in_flight_generation: Option<u64>,
    committed_count: u64,
    collapsed_count: u64,
    last_error: Option<AsyncRegionError>,
    last_validation_error: Option<RegionCheckpointError>,
    failed_generation: Option<u64>,
    committed_bytes: usize,
    committed_deltas: Option<usize>,
    committed_surveys: Option<usize>,
    commit_duration: Duration,
    durable_at: Instant,
    outstanding_since: Option<Instant>,
    closing: bool,
    worker_exited: bool,
    #[cfg(test)]
    test_gate: Option<Arc<TestCommitGate>>,
}

#[cfg(test)]
pub(crate) struct TestCommitGate {
    state: Mutex<(bool, u64)>,
    cv: Condvar,
}

#[cfg(test)]
impl TestCommitGate {
    pub(crate) fn new_paused() -> Self {
        Self {
            state: Mutex::new((true, 0)),
            cv: Condvar::new(),
        }
    }

    fn before_commit(&self) {
        let Ok(mut guard) = self.state.lock() else {
            return;
        };
        guard.1 = guard.1.saturating_add(1);
        self.cv.notify_all();
        while guard.0 {
            guard = match self.cv.wait(guard) {
                Ok(next) => next,
                Err(_) => return,
            };
        }
    }

    pub(crate) fn wait_until_entered(&self, target_count: u64) -> Result<(), String> {
        let mut guard = self.state.lock().map_err(|_| "gate lock poisoned")?;
        while guard.1 < target_count {
            guard = self.cv.wait(guard).map_err(|_| "gate wait poisoned")?;
        }
        Ok(())
    }

    pub(crate) fn release(&self) -> Result<(), String> {
        let mut guard = self.state.lock().map_err(|_| "gate lock poisoned")?;
        guard.0 = false;
        self.cv.notify_all();
        Ok(())
    }
}

/// Dedicated background persistence worker wrapping [`RegionStore`].
pub struct AsyncRegionWriter {
    root: PathBuf,
    shared: Arc<Mutex<SharedState>>,
    idle_cv: Arc<Condvar>,
    notify_tx: SyncSender<()>,
    worker: Option<JoinHandle<()>>,
}

impl AsyncRegionWriter {
    /// Open or initialize `root` via [`RegionStore::open_or_init`] (preserving
    /// additive `ILRG v1` auto-load compatibility) and spawn the background writer.
    pub fn open_or_init(
        root: &Path,
    ) -> Result<(Self, Option<RegionCheckpointV1>), AsyncRegionError> {
        let (store, loaded) = RegionStore::open_or_init(root)?;
        let writer = Self::from_store(store)?;
        Ok((writer, loaded))
    }

    /// Open `root` via [`RegionStore::load_v2_or_upgrade`], auto-detecting
    /// `ILRG\x01` vs `ILRG\x02` and losslessly upgrading V1 into V2.
    pub fn open_v2(root: &Path) -> Result<(Self, Option<RegionCheckpointV2>), AsyncRegionError> {
        let (store, loaded) = RegionStore::load_v2_or_upgrade(root)?;
        let writer = Self::from_store(store)?;
        Ok((writer, loaded))
    }

    /// Open `root` via [`RegionStore::load_v3_or_upgrade`], auto-detecting
    /// `ILRG\x01` / `ILRG\x02` / `ILRG\x03` and losslessly upgrading into V3.
    pub fn open_v3(
        root: &Path,
        remap_block: impl Fn(BlockState) -> u32,
        remap_item: impl Fn(u32) -> u32,
    ) -> Result<(Self, Option<RegionCheckpointV3>), AsyncRegionError> {
        let (store, loaded) = RegionStore::load_v3_or_upgrade(root, remap_block, remap_item)?;
        let writer = Self::from_store(store)?;
        Ok((writer, loaded))
    }

    /// Wrap an already-opened [`RegionStore`] in a background writer thread.
    pub fn from_store(store: RegionStore) -> Result<Self, AsyncRegionError> {
        let root = store.root().to_path_buf();
        let initial_generation = store.current_generation();
        let shared = Arc::new(Mutex::new(SharedState {
            pending: None,
            last_enqueued_generation: initial_generation,
            last_committed_generation: initial_generation,
            in_flight_generation: None,
            committed_count: 0,
            collapsed_count: 0,
            last_error: None,
            last_validation_error: None,
            failed_generation: None,
            committed_bytes: store.committed_bytes,
            committed_deltas: None,
            committed_surveys: None,
            commit_duration: Duration::ZERO,
            durable_at: Instant::now(),
            outstanding_since: None,
            closing: false,
            worker_exited: false,
            #[cfg(test)]
            test_gate: None,
        }));
        let idle_cv = Arc::new(Condvar::new());
        // Capacity 1 acts as a backpressure-free wakeup doorbell for the 1-slot queue.
        let (notify_tx, notify_rx) = sync_channel(1);

        let worker_shared = Arc::clone(&shared);
        let worker_idle = Arc::clone(&idle_cv);
        let handle = thread::Builder::new()
            .name("ironleaf-region-writer".to_owned())
            .spawn(move || {
                worker_loop(store, &worker_shared, &worker_idle, notify_rx);
            })
            .map_err(|err| AsyncRegionError::Io(Arc::new(err)))?;

        Ok(Self {
            root,
            shared,
            idle_cv,
            notify_tx,
            worker: Some(handle),
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Return the next strictly monotonic generation after the latest enqueued checkpoint.
    pub fn next_generation(&self) -> Result<u64, AsyncRegionError> {
        let state = self
            .shared
            .lock()
            .map_err(|_| AsyncRegionError::WorkerPanicked)?;
        if state.closing {
            return Err(AsyncRegionError::Closed);
        }
        if let Some(err) = &state.last_error {
            return Err(err.clone());
        }
        state
            .last_enqueued_generation
            .checked_add(1)
            .ok_or(AsyncRegionError::GenerationOverflow)
    }

    /// Enqueue a `ILRG v1` checkpoint snapshot without blocking on disk I/O.
    ///
    /// Enforces strictly monotonic generations and collapses any un-started older
    /// queued snapshot in the 1-slot pending buffer.
    pub fn enqueue(&self, checkpoint: RegionCheckpointV1) -> Result<(), AsyncRegionError> {
        self.enqueue_pending(PendingCheckpoint::V1(checkpoint))
    }

    /// Enqueue an `ILRG v2` checkpoint snapshot without blocking on disk I/O.
    pub fn enqueue_v2(&self, checkpoint: RegionCheckpointV2) -> Result<(), AsyncRegionError> {
        self.enqueue_pending(PendingCheckpoint::V2(checkpoint))
    }

    /// Enqueue an `ILRG v3` checkpoint snapshot without blocking on disk I/O.
    pub fn enqueue_v3(&self, checkpoint: RegionCheckpointV3) -> Result<(), AsyncRegionError> {
        self.enqueue_pending(PendingCheckpoint::V3(checkpoint))
    }

    fn enqueue_pending(&self, checkpoint: PendingCheckpoint) -> Result<(), AsyncRegionError> {
        let generation = checkpoint.generation();
        let replaced = {
            let mut state = self
                .shared
                .lock()
                .map_err(|_| AsyncRegionError::WorkerPanicked)?;
            if state.closing {
                return Err(AsyncRegionError::Closed);
            }
            if let Some(err) = &state.last_error {
                return Err(err.clone());
            }
            let minimum_expected = state
                .last_enqueued_generation
                .checked_add(1)
                .ok_or(AsyncRegionError::GenerationOverflow)?;
            if generation < minimum_expected {
                return Err(AsyncRegionError::NonMonotonicGeneration {
                    minimum_expected,
                    actual: generation,
                });
            }
            state.last_enqueued_generation = generation;
            state.outstanding_since.get_or_insert_with(Instant::now);
            let previous = state.pending.replace(checkpoint);
            if previous.is_some() {
                state.collapsed_count = state.collapsed_count.saturating_add(1);
            }
            previous
        };
        drop(replaced);
        let _ = self.notify_tx.try_send(());
        Ok(())
    }

    /// Non-blocking check for any background commit error.
    pub fn poll_error(&self) -> Result<(), AsyncRegionError> {
        let state = self
            .shared
            .lock()
            .map_err(|_| AsyncRegionError::WorkerPanicked)?;
        Self::finish_result(&state).map(|_| ())
    }

    /// Only fatal errors should stop simulation and suppress retries.
    pub fn poll_fatal_error(&self) -> Result<(), AsyncRegionError> {
        let state = self
            .shared
            .lock()
            .map_err(|_| AsyncRegionError::WorkerPanicked)?;
        if let Some(err) = &state.last_error {
            return Err(err.clone());
        }
        if state.worker_exited && (state.pending.is_some() || state.in_flight_generation.is_some())
        {
            return Err(AsyncRegionError::WorkerPanicked);
        }
        Ok(())
    }

    /// Snapshot current queue, generation, and coalescing counters.
    pub fn status(&self) -> Result<AsyncRegionStatus, AsyncRegionError> {
        let state = self
            .shared
            .lock()
            .map_err(|_| AsyncRegionError::WorkerPanicked)?;
        Ok(AsyncRegionStatus {
            last_enqueued_generation: state.last_enqueued_generation,
            last_committed_generation: state.last_committed_generation,
            in_flight_generation: state.in_flight_generation,
            queued_generation: state.pending.as_ref().map(PendingCheckpoint::generation),
            committed_count: state.committed_count,
            collapsed_count: state.collapsed_count,
            has_error: state.last_error.is_some() || state.last_validation_error.is_some(),
            failed_generation: state.failed_generation,
            validation_error: state.last_validation_error,
            committed_bytes: state.committed_bytes,
            committed_deltas: state.committed_deltas,
            committed_surveys: state.committed_surveys,
            commit_duration: state.commit_duration,
            durable_age: state.durable_at.elapsed(),
            outstanding_age: state.outstanding_since.map(|at| at.elapsed()),
        })
    }

    /// Return the most recent transient validation error, if any, without halting the writer.
    pub fn last_validation_error(&self) -> Result<Option<AsyncRegionError>, AsyncRegionError> {
        let state = self
            .shared
            .lock()
            .map_err(|_| AsyncRegionError::WorkerPanicked)?;
        Ok(state
            .last_validation_error
            .map(|error| RegionStoreError::Codec(error).into()))
    }

    /// Wait until all currently queued and in-flight checkpoints are durably synced.
    pub fn flush(&self) -> Result<u64, AsyncRegionError> {
        let mut state = self
            .shared
            .lock()
            .map_err(|_| AsyncRegionError::WorkerPanicked)?;
        while (state.pending.is_some() || state.in_flight_generation.is_some())
            && !state.worker_exited
        {
            state = self
                .idle_cv
                .wait(state)
                .map_err(|_| AsyncRegionError::WorkerPanicked)?;
        }
        Self::finish_result(&state)
    }

    /// Flush the newest pending checkpoint, stop the background thread cleanly,
    /// and release the directory lock.
    pub fn shutdown(mut self) -> Result<u64, AsyncRegionError> {
        self.shutdown_inner()
    }

    pub fn shutdown_with_status(mut self) -> Result<AsyncRegionStatus, AsyncRegionError> {
        self.shutdown_inner()?;
        self.status()
    }

    fn finish_result(state: &SharedState) -> Result<u64, AsyncRegionError> {
        if let Some(err) = &state.last_error {
            return Err(err.clone());
        }
        if state.worker_exited && (state.pending.is_some() || state.in_flight_generation.is_some())
        {
            return Err(AsyncRegionError::WorkerPanicked);
        }
        if let Some(validation_err) = state.last_validation_error {
            return Err(RegionStoreError::Codec(validation_err).into());
        }
        Ok(state.last_committed_generation)
    }

    fn shutdown_inner(&mut self) -> Result<u64, AsyncRegionError> {
        {
            let mut state = self
                .shared
                .lock()
                .map_err(|_| AsyncRegionError::WorkerPanicked)?;
            state.closing = true;
        }
        let _ = self.notify_tx.try_send(());
        if let Some(handle) = self.worker.take()
            && handle.join().is_err()
        {
            return Err(AsyncRegionError::WorkerPanicked);
        }
        let state = self
            .shared
            .lock()
            .map_err(|_| AsyncRegionError::WorkerPanicked)?;
        Self::finish_result(&state)
    }

    #[cfg(test)]
    pub(crate) fn set_test_commit_gate(&self, gate: Arc<TestCommitGate>) -> Result<(), String> {
        let mut state = self
            .shared
            .lock()
            .map_err(|_| "shared lock poisoned".to_owned())?;
        state.test_gate = Some(gate);
        Ok(())
    }
}

impl Drop for AsyncRegionWriter {
    fn drop(&mut self) {
        let _ = self.shutdown_inner();
    }
}

fn worker_loop(
    mut store: RegionStore,
    shared: &Mutex<SharedState>,
    idle_cv: &Condvar,
    notify_rx: std::sync::mpsc::Receiver<()>,
) {
    loop {
        let next = {
            let mut state = match shared.lock() {
                Ok(guard) => guard,
                Err(_) => return,
            };
            if state.last_error.is_some() {
                state.pending = None;
                state.in_flight_generation = None;
                state.worker_exited = true;
                idle_cv.notify_all();
                return;
            }
            if let Some(cp) = state.pending.take() {
                state.in_flight_generation = Some(cp.generation());
                Some(cp)
            } else if state.closing {
                state.in_flight_generation = None;
                state.worker_exited = true;
                idle_cv.notify_all();
                return;
            } else {
                state.in_flight_generation = None;
                idle_cv.notify_all();
                None
            }
        };

        let Some(checkpoint) = next else {
            if notify_rx.recv().is_err() {
                let Ok(mut state) = shared.lock() else {
                    return;
                };
                if state.pending.is_none() {
                    state.worker_exited = true;
                    idle_cv.notify_all();
                    return;
                }
            }
            continue;
        };

        #[cfg(test)]
        if let Some(commit_gate) = shared.lock().ok().and_then(|s| s.test_gate.clone()) {
            commit_gate.before_commit();
        }

        let started = Instant::now();
        let commit_result = match &checkpoint {
            PendingCheckpoint::V1(cp1) => store.commit_monotonic(cp1),
            PendingCheckpoint::V2(cp2) => store.commit_v2_monotonic(cp2),
            PendingCheckpoint::V3(cp3) => store.commit_v3_monotonic(cp3),
        };

        let Ok(mut state) = shared.lock() else {
            return;
        };
        state.in_flight_generation = None;
        match commit_result {
            Ok(committed_gen) => {
                state.last_committed_generation = committed_gen;
                state.committed_count = state.committed_count.saturating_add(1);
                state.last_validation_error = None;
                state.failed_generation = None;
                state.committed_bytes = store.committed_bytes;
                state.committed_surveys = match &checkpoint {
                    PendingCheckpoint::V3(cp) => Some(cp.surveys.len()),
                    _ => None,
                };
                state.committed_deltas = match &checkpoint {
                    PendingCheckpoint::V3(cp) => {
                        Some(cp.dimensions.iter().map(|dim| dim.block_deltas.len()).sum())
                    }
                    _ => None,
                };
                state.durable_at = Instant::now();
                state.commit_duration = state.durable_at.duration_since(started);
                state.outstanding_since = state.pending.as_ref().map(|_| state.durable_at);
                idle_cv.notify_all();
            }
            Err(RegionStoreError::Codec(codec_err)) => {
                // Keep the failure visible during retries without stopping the worker.
                state.failed_generation = Some(checkpoint.generation());
                state.last_validation_error = Some(codec_err);
                idle_cv.notify_all();
            }
            Err(err) => {
                // Fail-closed for I/O, lock, corruption, or generation errors:
                // discard any pending snapshot and halt further commits.
                state.pending = None;
                state.failed_generation = Some(checkpoint.generation());
                state.last_validation_error = None;
                state.last_error = Some(AsyncRegionError::Store(Arc::new(err)));
                state.worker_exited = true;
                idle_cv.notify_all();
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actors::{StoredStack, StoredToolWear};
    use crate::region_checkpoint::{
        REGION_INVENTORY_SLOTS, RegionCheckpointError, StoredRegionGround, StoredRegionGroundItem,
        StoredRegionLedger, StoredRegionMotion,
    };
    use ironleaf_model::{BlockPos, BlockState, ChunkPos};
    use std::{
        fs,
        sync::atomic::{AtomicU64, Ordering},
        time::Instant,
    };

    static NEXT: AtomicU64 = AtomicU64::new(1);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Result<Self, String> {
            let parent = fs::canonicalize(std::env::temp_dir()).map_err(|e| e.to_string())?;
            for _ in 0..32 {
                let candidate = parent.join(format!(
                    "ironleaf-async-region-test-{label}-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                match fs::create_dir(&candidate) {
                    Ok(()) => return Ok(Self(candidate)),
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(e.to_string()),
                }
            }
            Err("exhausted unique temp directory attempts".into())
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn show<E: core::fmt::Debug>(error: E) -> String {
        format!("{error:?}")
    }

    fn sample_checkpoint(generation: u64) -> RegionCheckpointV1 {
        let mut slots = [None; REGION_INVENTORY_SLOTS];
        slots[0] = Some(StoredStack {
            item: 100,
            count: 1,
            wear: Some(StoredToolWear {
                damage: u32::try_from(generation % 31).unwrap_or(0),
                maximum: 32,
            }),
        });
        RegionCheckpointV1 {
            generation,
            seed: 42,
            center: ChunkPos { x: 0, z: 0 },
            world_revision: generation * 10,
            player_uuid: [7u8; 16],
            actor_position: BlockPos {
                x: i32::try_from(generation % 1000).unwrap_or(1),
                y: 64,
                z: 2,
            },
            selected_slot: 0,
            rotation: [90.0, -15.0],
            motion: Some(StoredRegionMotion {
                position: [1.5, 64.0, 2.5],
                vertical_velocity: 0.0,
                grounded: true,
                jump_held: false,
                jump_delay: 0,
                crouching: false,
                sprinting: false,
                jump_requested: false,
            }),
            inventory_max_count: 64,
            slots,
            cursor: None,
            ground: StoredRegionGround {
                revision: generation,
                tick: 120 + generation,
                next_id: 2,
                entries: vec![StoredRegionGroundItem {
                    id: 1,
                    position: BlockPos { x: 3, y: 64, z: 4 },
                    stack: StoredStack {
                        item: 55,
                        count: 1,
                        wear: None,
                    },
                    available_at: 130,
                }],
            },
            ledger: StoredRegionLedger {
                material_state: 5,
                resource_item: 55,
                resource_stack_limit: 64,
                tool_item: 100,
                tool_durability: 32,
                revision: generation,
                material_budget: 20,
                destroyed_material: 1,
                tool_budget: 32,
                spent_wear: 2,
                broken_tools: 0,
                issued_wear: 32,
                broken_wear: 0,
            },
            block_deltas: vec![(
                BlockPos {
                    x: 0,
                    y: 64,
                    z: i32::try_from(generation % 16).unwrap_or(0),
                },
                BlockState(1),
            )],
        }
    }

    #[test]
    fn async_open_commit_flush_and_reopen_roundtrip() -> Result<(), String> {
        let base = TempDir::new("roundtrip")?;
        let root = base.0.join("region-save");
        let (writer, loaded) = AsyncRegionWriter::open_or_init(&root).map_err(show)?;
        assert!(loaded.is_none());
        assert_eq!(writer.next_generation().map_err(show)?, 1);

        let cp1 = sample_checkpoint(1);
        let cp2 = sample_checkpoint(2);
        writer.enqueue(cp1).map_err(show)?;
        writer.enqueue(cp2.clone()).map_err(show)?;
        assert_eq!(writer.flush().map_err(show)?, 2);
        let status = writer.status().map_err(show)?;
        assert_eq!(status.last_enqueued_generation, 2);
        assert_eq!(status.last_committed_generation, 2);
        assert!(status.queued_generation.is_none());
        assert!(status.in_flight_generation.is_none());
        assert!(!status.has_error);
        assert_eq!(writer.shutdown().map_err(show)?, 2);

        let (reopened, loaded) = AsyncRegionWriter::open_or_init(&root).map_err(show)?;
        assert_eq!(loaded.as_ref(), Some(&cp2));
        assert_eq!(reopened.next_generation().map_err(show)?, 3);
        reopened.shutdown().map_err(show)?;
        Ok(())
    }

    #[test]
    fn ilrg_v1_autoload_from_sync_region_store_and_reopen_sync() -> Result<(), String> {
        let base = TempDir::new("autoload-v1")?;
        let root = base.0.join("region-save");

        // Write ILRG v1 generations 1 and 2 via synchronous RegionStore.
        let (mut sync_store, initial) = RegionStore::open_or_init(&root).map_err(show)?;
        assert!(initial.is_none());
        let cp1 = sample_checkpoint(1);
        let cp2 = sample_checkpoint(2);
        assert_eq!(sync_store.commit(&cp1).map_err(show)?, 1);
        assert_eq!(sync_store.commit(&cp2).map_err(show)?, 2);
        drop(sync_store);

        // AsyncRegionWriter auto-loads ILRG v1 gen 2 and advances to gen 3.
        let (writer, loaded) = AsyncRegionWriter::open_or_init(&root).map_err(show)?;
        assert_eq!(loaded.as_ref(), Some(&cp2));
        assert_eq!(writer.next_generation().map_err(show)?, 3);
        assert!(matches!(
            writer.enqueue(sample_checkpoint(2)),
            Err(AsyncRegionError::NonMonotonicGeneration {
                minimum_expected: 3,
                actual: 2
            })
        ));
        let cp3 = sample_checkpoint(3);
        writer.enqueue(cp3.clone()).map_err(show)?;
        drop(writer);

        // Synchronous RegionStore reopens the async-committed ILRG v1 checkpoint.
        let (reopened_sync, loaded3) = RegionStore::open_or_init(&root).map_err(show)?;
        assert_eq!(reopened_sync.current_generation(), 3);
        assert_eq!(reopened_sync.next_generation().map_err(show)?, 4);
        assert_eq!(loaded3.as_ref(), Some(&cp3));
        Ok(())
    }

    #[test]
    fn enqueue_collapses_stale_generations_while_worker_busy() -> Result<(), String> {
        let base = TempDir::new("coalesce")?;
        let (writer, _) = AsyncRegionWriter::open_or_init(&base.0).map_err(show)?;
        let gate = Arc::new(TestCommitGate::new_paused());
        writer.set_test_commit_gate(Arc::clone(&gate))?;

        let cp1 = sample_checkpoint(1);
        let cp2 = sample_checkpoint(2);
        let cp3 = sample_checkpoint(3);
        let cp4 = sample_checkpoint(4);

        writer.enqueue(cp1).map_err(show)?;
        gate.wait_until_entered(1)?;

        // Worker is blocked committing gen 1; gens 2 and 3 collapse into gen 4.
        writer.enqueue(cp2).map_err(show)?;
        writer.enqueue(cp3).map_err(show)?;
        writer.enqueue(cp4.clone()).map_err(show)?;

        let mid = writer.status().map_err(show)?;
        assert_eq!(mid.in_flight_generation, Some(1));
        assert_eq!(mid.queued_generation, Some(4));
        assert_eq!(mid.collapsed_count, 2);
        assert_eq!(mid.last_enqueued_generation, 4);

        gate.release()?;
        assert_eq!(writer.flush().map_err(show)?, 4);
        let done = writer.status().map_err(show)?;
        assert_eq!(done.committed_count, 2);
        assert_eq!(done.collapsed_count, 2);
        assert_eq!(done.last_committed_generation, 4);
        drop(writer);

        let (_, loaded) = RegionStore::open_or_init(&base.0).map_err(show)?;
        assert_eq!(loaded.as_ref(), Some(&cp4));
        Ok(())
    }

    #[test]
    fn drop_flushes_newest_pending_generation_durably() -> Result<(), String> {
        let base = TempDir::new("drop-flush")?;
        let gate = Arc::new(TestCommitGate::new_paused());
        let cp3 = sample_checkpoint(3);
        {
            let (writer, _) = AsyncRegionWriter::open_or_init(&base.0).map_err(show)?;
            writer.set_test_commit_gate(Arc::clone(&gate))?;
            writer.enqueue(sample_checkpoint(1)).map_err(show)?;
            gate.wait_until_entered(1)?;
            writer.enqueue(sample_checkpoint(2)).map_err(show)?;
            writer.enqueue(cp3.clone()).map_err(show)?;
            gate.release()?;
            // Intentionally drop without calling flush() or shutdown().
        }

        let (reopened, loaded) = RegionStore::open_or_init(&base.0).map_err(show)?;
        assert_eq!(reopened.current_generation(), 3);
        assert_eq!(loaded.as_ref(), Some(&cp3));
        Ok(())
    }

    #[test]
    fn strict_monotonic_generation_rejects_zero_duplicate_and_regressing() -> Result<(), String> {
        let base = TempDir::new("monotonic")?;
        let (writer, _) = AsyncRegionWriter::open_or_init(&base.0).map_err(show)?;

        assert!(matches!(
            writer.enqueue(sample_checkpoint(0)),
            Err(AsyncRegionError::NonMonotonicGeneration {
                minimum_expected: 1,
                actual: 0
            })
        ));
        writer.enqueue(sample_checkpoint(1)).map_err(show)?;
        assert!(matches!(
            writer.enqueue(sample_checkpoint(1)),
            Err(AsyncRegionError::NonMonotonicGeneration {
                minimum_expected: 2,
                actual: 1
            })
        ));
        writer.enqueue(sample_checkpoint(3)).map_err(show)?;
        assert!(matches!(
            writer.enqueue(sample_checkpoint(2)),
            Err(AsyncRegionError::NonMonotonicGeneration {
                minimum_expected: 4,
                actual: 2
            })
        ));
        // Valid strictly newer generation still succeeds after rejected inputs.
        writer.enqueue(sample_checkpoint(4)).map_err(show)?;
        assert_eq!(writer.flush().map_err(show)?, 4);
        Ok(())
    }

    #[test]
    fn corrupt_target_and_locked_root_fail_closed() -> Result<(), String> {
        let corrupt_dir = TempDir::new("corrupt")?;
        let target_path = corrupt_dir.0.join("region.ilrg");
        let garbage = b"corrupted async region checkpoint";
        fs::write(&target_path, garbage).map_err(|e| e.to_string())?;
        assert!(matches!(
            AsyncRegionWriter::open_or_init(&corrupt_dir.0),
            Err(AsyncRegionError::Store(err)) if matches!(*err, RegionStoreError::Corrupt(_))
        ));
        assert_eq!(fs::read(&target_path).map_err(|e| e.to_string())?, garbage);

        let lock_dir = TempDir::new("locked")?;
        let (writer, _) = AsyncRegionWriter::open_or_init(&lock_dir.0).map_err(show)?;
        assert!(matches!(
            AsyncRegionWriter::open_or_init(&lock_dir.0),
            Err(AsyncRegionError::Store(err)) if matches!(*err, RegionStoreError::AlreadyLocked)
        ));
        let cp1 = sample_checkpoint(1);
        writer.enqueue(cp1.clone()).map_err(show)?;
        drop(writer);

        // Orphaned temp cleanup preserves valid committed ILRG v1 file.
        let temp_path = lock_dir.0.join("region.ilrg.tmp");
        fs::write(&temp_path, b"orphaned partial temp").map_err(|e| e.to_string())?;
        let (reopened, loaded) = AsyncRegionWriter::open_or_init(&lock_dir.0).map_err(show)?;
        assert!(!temp_path.exists());
        assert_eq!(loaded.as_ref(), Some(&cp1));
        reopened.shutdown().map_err(show)?;
        Ok(())
    }

    #[test]
    fn rejection_stays_visible_until_newer_checkpoint_commits() -> Result<(), String> {
        let base = TempDir::new("transient-codec")?;
        let (writer, _) = AsyncRegionWriter::open_or_init(&base.0).map_err(show)?;
        let cp1 = sample_checkpoint(1);
        writer.enqueue(cp1.clone()).map_err(show)?;
        assert_eq!(writer.flush().map_err(show)?, 1);

        let mut invalid_cp2 = sample_checkpoint(2);
        invalid_cp2.block_deltas = vec![
            (BlockPos { x: 5, y: 64, z: 0 }, BlockState(1)),
            (BlockPos { x: 1, y: 64, z: 0 }, BlockState(1)),
        ];
        writer.enqueue(invalid_cp2).map_err(show)?;
        let start = Instant::now();
        while !writer.status().map_err(show)?.has_error {
            assert!(start.elapsed() < Duration::from_secs(5));
            thread::yield_now();
        }
        let failed = writer.status().map_err(show)?;
        assert_eq!(failed.failed_generation, Some(2));
        assert_eq!(
            failed.validation_error,
            Some(RegionCheckpointError::UnsortedBlockDeltas)
        );
        assert_eq!(failed.last_committed_generation, 1);
        assert_eq!(
            failed.committed_bytes as u64,
            fs::metadata(base.0.join("region.ilrg"))
                .map_err(show)?
                .len()
        );
        assert!(failed.outstanding_age.is_some());
        assert!(writer.poll_error().is_err());
        writer.poll_fatal_error().map_err(show)?;
        let flush_err = writer.flush();
        assert!(matches!(
            flush_err,
            Err(AsyncRegionError::Store(ref err))
                if matches!(
                    **err,
                    RegionStoreError::Codec(RegionCheckpointError::UnsortedBlockDeltas)
                )
        ));
        assert!(writer.flush().is_err());
        let gate = Arc::new(TestCommitGate::new_paused());
        writer.set_test_commit_gate(Arc::clone(&gate))?;
        let cp3 = sample_checkpoint(3);
        writer.enqueue(cp3.clone()).map_err(show)?;
        gate.wait_until_entered(1)?;
        let pending = writer.status().map_err(show)?;
        gate.release()?;
        assert_eq!(pending.failed_generation, Some(2));
        assert_eq!(pending.in_flight_generation, Some(3));
        assert!(pending.has_error);
        assert_eq!(writer.flush().map_err(show)?, 3);
        let recovered = writer.status().map_err(show)?;
        assert!(!recovered.has_error);
        assert_eq!(recovered.failed_generation, None);
        assert_eq!(recovered.outstanding_age, None);
        writer.poll_error().map_err(show)?;
        drop(writer);

        let (_, loaded) = RegionStore::open_or_init(&base.0).map_err(show)?;
        assert_eq!(loaded.as_ref(), Some(&cp3));
        Ok(())
    }

    #[test]
    fn fatal_io_error_latches_error_and_preserves_prior_committed_ilrg() -> Result<(), String> {
        let base = TempDir::new("fail-closed")?;
        let (writer, _) = AsyncRegionWriter::open_or_init(&base.0).map_err(show)?;
        let cp1 = sample_checkpoint(1);
        writer.enqueue(cp1.clone()).map_err(show)?;
        assert_eq!(writer.flush().map_err(show)?, 1);

        // Simulate an external temp file collision (non-Codec store error).
        fs::write(base.0.join("region.ilrg.tmp"), b"stale").map_err(|e| e.to_string())?;
        writer.enqueue(sample_checkpoint(2)).map_err(show)?;

        let flush_err = writer.flush();
        assert!(matches!(
            flush_err,
            Err(AsyncRegionError::Store(ref err)) if matches!(**err, RegionStoreError::TempExists)
        ));
        assert!(writer.poll_error().is_err());
        assert!(writer.enqueue(sample_checkpoint(3)).is_err());
        drop(writer);

        let (_, loaded) = RegionStore::open_or_init(&base.0).map_err(show)?;
        assert_eq!(loaded.as_ref(), Some(&cp1));
        Ok(())
    }

    #[test]
    fn measure_enqueue_vs_sync_commit_latency() -> Result<(), String> {
        let async_dir = TempDir::new("bench-async")?;
        let sync_dir = TempDir::new("bench-sync")?;

        let (writer, _) = AsyncRegionWriter::open_or_init(&async_dir.0).map_err(show)?;
        let samples = 64u64;
        let async_start = Instant::now();
        for gen_num in 1..=samples {
            writer.enqueue(sample_checkpoint(gen_num)).map_err(show)?;
        }
        let enqueue_elapsed = async_start.elapsed();
        let flushed_gen = writer.flush().map_err(show)?;
        assert_eq!(flushed_gen, samples);
        let status = writer.status().map_err(show)?;
        assert_eq!(status.committed_count + status.collapsed_count, samples);

        let (mut sync_store, _) = RegionStore::open_or_init(&sync_dir.0).map_err(show)?;
        let sync_samples = 5u64;
        let sync_start = Instant::now();
        for gen_num in 1..=sync_samples {
            sync_store
                .commit(&sample_checkpoint(gen_num))
                .map_err(show)?;
        }
        let sync_elapsed = sync_start.elapsed();

        let enqueue_per_op_us = enqueue_elapsed.as_secs_f64() * 1_000_000.0 / samples as f64;
        let sync_per_op_us = sync_elapsed.as_secs_f64() * 1_000_000.0 / sync_samples as f64;
        eprintln!(
            "async_region_latency: enqueue_us={enqueue_per_op_us:.2} (n={samples}, committed={}, collapsed={}), sync_commit_us={sync_per_op_us:.2} (n={sync_samples})",
            status.committed_count, status.collapsed_count
        );
        Ok(())
    }

    #[test]
    fn open_v2_auto_upgrades_v1_coalesces_v2_and_flushes_on_drop() -> Result<(), String> {
        let dir = TempDir::new("open-v2")?;
        let cp1 = sample_checkpoint(1);
        {
            let (mut store, _) = RegionStore::open_or_init(&dir.0).map_err(show)?;
            store.commit(&cp1).map_err(show)?;
        }

        let mut cp3_expected = RegionCheckpointV2::from_v1(&cp1);
        {
            let (writer, loaded) = AsyncRegionWriter::open_v2(&dir.0).map_err(show)?;
            let upgraded = loaded.ok_or("expected upgraded v1->v2 checkpoint")?;
            assert_eq!(upgraded, RegionCheckpointV2::from_v1(&cp1));
            assert_eq!(writer.next_generation().map_err(show)?, 2);

            let gate = Arc::new(TestCommitGate::new_paused());
            writer.set_test_commit_gate(Arc::clone(&gate))?;

            let mut cp2 = upgraded.clone();
            cp2.generation = 2;
            cp2.world_time = 20;
            writer.enqueue_v2(cp2).map_err(show)?;
            gate.wait_until_entered(1)?;

            cp3_expected.generation = 3;
            cp3_expected.world_time = 100;
            cp3_expected.day_time = 500;
            cp3_expected.players[0].health = 12.0;
            let mut cp_mid = cp3_expected.clone();
            cp_mid.generation = 3;
            cp3_expected.generation = 4;

            writer.enqueue_v2(cp_mid).map_err(show)?;
            writer.enqueue_v2(cp3_expected.clone()).map_err(show)?;
            let mid = writer.status().map_err(show)?;
            assert_eq!(mid.collapsed_count, 1);

            gate.release()?;
            // Drop without explicit flush() must persist gen 4.
        }

        let (reopened, loaded_v2) = RegionStore::load_v2_or_upgrade(&dir.0).map_err(show)?;
        assert_eq!(reopened.current_generation(), 4);
        assert_eq!(loaded_v2.as_ref(), Some(&cp3_expected));
        Ok(())
    }
}
