use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use futures::future::join_all;
use pumpkin_util::math::vector2::Vector2;
use tokio::{
    join,
    sync::{OnceCell, RwLock, mpsc},
};
use tracing::{debug, error, trace};

use crate::{
    chunk::{ChunkReadingError, ChunkWritingError, io::Dirtiable},
    level::LevelFolder,
};

use super::{ChunkSerializer, FileIO, LoadedData, run_blocking};

/// A simple implementation of the `ChunkSerializer` trait that loads and saves data
/// to disk using parallelism and a lazy-loading cache keyed by file path.
///
/// ### Concurrency model
///
/// * `file_locks` — one cached serializer with an `RwLock<S>` per on-disk file,
///   created lazily. Pending disk writes keep its cached bytes alive.
///   All readers/writers for the same region file share this lock, so there
///   are never two concurrent writers for the same file.
/// * `watchers` — a ref-count per path.  While a path has active watchers the
///   serializer is **not** evicted from the cache and the file is **not**
///   flushed to disk (the caller owns the flush lifecycle).
///
/// ### Lock ordering (must never be violated to avoid deadlocks)
///
/// 1. `file_locks`  (outer)
/// 2. individual `RwLock<S>` inside each loader  (inner)
/// 3. `watchers`  (independent — never held at the same time as either above)
///
/// `watchers` is always acquired in its own critical section, after all
/// serializer locks are released, which keeps it strictly independent.
pub struct ChunkFileManager<S: ChunkSerializer<WriteBackend = PathBuf>> {
    file_locks: RwLock<BTreeMap<PathBuf, Arc<ChunkSerializerLazyLoader<S>>>>,
    watchers: RwLock<BTreeMap<PathBuf, usize>>,
    chunk_config: S::ChunkConfig,
}

pub(crate) trait PathFromLevelFolder {
    fn file_path(folder: &LevelFolder, file_name: &str) -> PathBuf;
}

struct ChunkSerializerLazyLoader<S: ChunkSerializer<WriteBackend = PathBuf>> {
    path: PathBuf,
    /// Initialised at most once; subsequent calls reuse the same Arc.
    internal: OnceCell<Arc<CachedSerializer<S>>>,
}

struct CachedSerializer<S: ChunkSerializer<WriteBackend = PathBuf>> {
    serializer: RwLock<S>,
    // Set before updating under the write-lock; clear only after a successful
    // disk write while the serializer guard still excludes later updates.
    pending_flush: AtomicBool,
}

impl<S: ChunkSerializer<WriteBackend = PathBuf> + 'static> ChunkSerializerLazyLoader<S> {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            internal: OnceCell::new(),
        }
    }

    /// Returns `true` only when no outside caller still holds a clone of this
    /// loader *or* the inner serializer, and no disk write is pending.
    ///
    /// # Safety requirement
    /// **Must be called while the write-lock on the parent `file_locks` map is
    /// held.**  That guarantees no new `Arc` clones can be issued while we
    /// inspect the strong counts.
    fn can_remove(loader: &Arc<Self>) -> bool {
        // The map itself holds 1 strong count; anything above that means an
        // active caller still has a handle.
        if Arc::strong_count(loader) > 1 {
            return false;
        }
        loader.internal.get().is_none_or(|arc| {
            Arc::strong_count(arc) == 1 && !arc.pending_flush.load(Ordering::Acquire)
        })
    }

    /// Returns the serializer, initialising it from disk on the first call.
    async fn get(&self) -> Result<Arc<CachedSerializer<S>>, ChunkReadingError> {
        self.internal
            .get_or_try_init(|| async {
                let serializer = self.read_from_disk().await?;
                Ok(Arc::new(CachedSerializer {
                    serializer: RwLock::new(serializer),
                    pending_flush: AtomicBool::new(false),
                }))
            })
            .await
            .cloned()
    }

    async fn read_from_disk(&self) -> Result<S, ChunkReadingError> {
        trace!("Opening file from disk: {}", self.path.display());

        match tokio::fs::read(&self.path).await {
            Ok(bytes) => {
                if bytes.is_empty() {
                    trace!(
                        "File is empty (0 bytes), using default for: {}",
                        self.path.display()
                    );
                    return Ok(S::default());
                }
                let value = run_blocking(move || S::read(bytes.into()))
                    .await
                    .map_err(|_| {
                        ChunkReadingError::IoError(std::io::Error::other(
                            "chunk deserialization task failed",
                        ))
                    })??;
                trace!("Successfully read file from disk: {}", self.path.display());
                Ok(value)
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                trace!("File not found, using default for: {}", self.path.display());
                Ok(S::default())
            }
            Err(err) => Err(ChunkReadingError::IoError(err)),
        }
    }
}

impl<S: ChunkSerializer<WriteBackend = PathBuf>> ChunkFileManager<S> {
    pub fn new(chunk_config: S::ChunkConfig) -> Self {
        Self {
            file_locks: RwLock::new(BTreeMap::new()),
            watchers: RwLock::new(BTreeMap::new()),
            chunk_config,
        }
    }
}

impl<S: ChunkSerializer<WriteBackend = PathBuf>> ChunkFileManager<S> {
    /// Returns the serializer for `path`, inserting a lazy-loader if absent.
    ///
    /// Uses an optimistic read-first pattern: in the common case (cache hit)
    /// we never need a write-lock on the map.
    async fn get_serializer(
        &self,
        path: &Path,
    ) -> Result<Arc<CachedSerializer<S>>, ChunkReadingError> {
        {
            let locks = self.file_locks.read().await;
            if let Some(loader) = locks.get(path) {
                // Clone the Arc *before* releasing the lock so it stays alive.
                let loader = loader.clone();
                drop(locks);
                return loader.get().await;
            }
        }

        let loader = {
            let mut locks = self.file_locks.write().await;
            locks
                .entry(path.into())
                .or_insert_with(|| Arc::new(ChunkSerializerLazyLoader::new(path.into())))
                .clone()
            // Write-lock dropped here — `loader.get()` may block on I/O and
            // must not hold the map lock.
        };

        loader.get().await
    }

    /// Attempt to evict the cached serializer for `path`.
    ///
    /// The entry is only removed when *both* conditions hold:
    /// 1. No watcher still references the path.
    /// 2. No other `Arc` clone is live and no disk write is pending
    ///    (ensured via `can_remove`).
    async fn maybe_evict(&self, path: &PathBuf) {
        // Check watchers independently of file_locks to honour lock ordering.
        let still_watched = {
            let watchers = self.watchers.read().await;
            watchers.get(path).is_some_and(|&c| c > 0)
        };

        if still_watched {
            return;
        }

        let mut locks = self.file_locks.write().await;
        let removable = locks
            .get(path)
            .is_some_and(ChunkSerializerLazyLoader::can_remove);

        if removable {
            locks.remove(path);
            trace!("Evicted serializer cache for {}", path.display());
        } else {
            trace!(
                "Skipping eviction for {} — references still live",
                path.display()
            );
        }
    }
}

impl<P, S> FileIO for ChunkFileManager<S>
where
    P: PathFromLevelFolder + Send + Sync + Sized + Dirtiable + 'static,
    S: ChunkSerializer<Data = P, WriteBackend = PathBuf>,
    S::ChunkConfig: Send + Sync,
{
    type Data = Arc<S::Data>;

    async fn watch_chunks<'a>(&'a self, folder: &'a LevelFolder, chunks: &'a [Vector2<i32>]) {
        let paths: Vec<_> = chunks
            .iter()
            .map(|c| P::file_path(folder, &S::get_chunk_key(c)))
            .collect();

        let mut watchers = self.watchers.write().await;
        for path in paths {
            *watchers.entry(path).or_insert(0) += 1;
        }
    }

    async fn unwatch_chunks<'a>(&'a self, folder: &'a LevelFolder, chunks: &'a [Vector2<i32>]) {
        let paths: Vec<_> = chunks
            .iter()
            .map(|c| P::file_path(folder, &S::get_chunk_key(c)))
            .collect();

        let mut paths_to_evict = Vec::new();
        {
            let mut watchers = self.watchers.write().await;
            for path in paths {
                if let std::collections::btree_map::Entry::Occupied(mut e) = watchers.entry(path) {
                    let count = e.get_mut();
                    *count = count.saturating_sub(1);
                    if *count == 0 {
                        let (path, _) = e.remove_entry();
                        paths_to_evict.push(path);
                    }
                }
            }
        }

        for path in paths_to_evict {
            self.maybe_evict(&path).await;
        }
    }

    async fn clear_watched_chunks(&self) {
        let paths: Vec<PathBuf> = {
            let mut watchers = self.watchers.write().await;
            let keys: Vec<_> = watchers.keys().cloned().collect();
            watchers.clear();
            keys
        };
        for path in paths {
            self.maybe_evict(&path).await;
        }
    }

    async fn fetch_chunks<'a>(
        &'a self,
        folder: &'a LevelFolder,
        chunk_coords: &'a [Vector2<i32>],
        stream: mpsc::Sender<LoadedData<Self::Data, ChunkReadingError>>,
    ) {
        // Group requested chunk coords by their region file.
        let mut regions_chunks: BTreeMap<String, Vec<Vector2<i32>>> = BTreeMap::new();
        for at in chunk_coords {
            regions_chunks
                .entry(S::get_chunk_key(at))
                .or_default()
                .push(*at);
        }

        let region_tasks = regions_chunks.into_iter().map(|(file_name, chunks)| {
            let task_stream = stream.clone();
            async move {
                let path = P::file_path(folder, &file_name);

                let chunk_serializer = match self.get_serializer(&path).await {
                    Ok(s) => s,
                    Err(ChunkReadingError::ChunkNotExist) => {
                        return;
                    }
                    Err(err) => {
                        // Best-effort: report the error for the first coord in the batch.
                        let _ = task_stream.send(LoadedData::Error((chunks[0], err))).await;
                        return;
                    }
                };

                // A bounded channel of 1 keeps backpressure between the
                // serializer and the caller without unbounded buffering.
                let (send, mut recv) = mpsc::channel::<LoadedData<S::Data, ChunkReadingError>>(1);

                // Forward received chunks, wrapping them in `Arc`.
                // Captured move is intentional — `task_stream` is consumed here.
                let forward = async move {
                    while let Some(data) = recv.recv().await {
                        let wrapped = data.map_loaded(Arc::new);
                        if task_stream.send(wrapped).await.is_err() {
                            // Receiver dropped; abort early to avoid wasted work.
                            return;
                        }
                    }
                };

                // Hold the read lock only for the duration of `get_chunks`.
                let read = async move {
                    let serializer = chunk_serializer.serializer.read().await;
                    serializer.get_chunks(chunks, send).await;
                };

                join!(forward, read);

                // Evict if not watched and references are dropped
                self.maybe_evict(&path).await;
            }
        });

        join_all(region_tasks).await;
    }

    async fn save_chunks<'a>(
        &'a self,
        folder: &'a LevelFolder,
        chunks_data: Vec<(Vector2<i32>, Self::Data)>,
    ) -> Result<(), ChunkWritingError> {
        // Group chunks by region file.
        let mut regions_chunks: BTreeMap<String, Vec<Self::Data>> = BTreeMap::new();
        for (at, chunk) in chunks_data {
            regions_chunks
                .entry(S::get_chunk_key(&at))
                .or_default()
                .push(chunk);
        }

        let tasks = regions_chunks
            .into_iter()
            .map(|(file_name, chunk_locks)| async move {
                let path = P::file_path(folder, &file_name);
                trace!("Saving chunks into {}", path.display());

                let chunk_serializer = match self.get_serializer(&path).await {
                    Ok(s) => s,
                    Err(ChunkReadingError::ChunkNotExist) => {
                        return Err(ChunkWritingError::IoError(std::io::Error::other(
                            "get_serializer returned ChunkNotExist",
                        )));
                    }
                    Err(ChunkReadingError::IoError(err)) => {
                        error!("I/O error reading region before write: {err}");
                        return Err(ChunkWritingError::IoError(err));
                    }
                    Err(err) => {
                        return Err(ChunkWritingError::IoError(std::io::Error::other(
                            err.to_string(),
                        )));
                    }
                };

                {
                    let mut writer = chunk_serializer.serializer.write().await;
                    for chunk in &chunk_locks {
                        // Clear before serialization so mutations during the update
                        // can mark the chunk dirty again. This load/store pair is
                        // not an atomic snapshot of the dirty flag.
                        let was_dirty = chunk.is_dirty();
                        chunk.mark_dirty(false);

                        if was_dirty {
                            // Retain even if an update fails or is cancelled after
                            // publishing only part of its serialized data.
                            chunk_serializer
                                .pending_flush
                                .store(true, Ordering::Release);
                            if let Err(err) =
                                writer.update_chunk(chunk.clone(), &self.chunk_config).await
                            {
                                chunk.mark_dirty(true);
                                return Err(err);
                            }
                        }
                    }
                    // Write-lock released here — flush can proceed under a read-lock.
                }

                trace!("Chunk data updated for {}", path.display());

                // We check watchers *after* releasing the write-lock to honour
                // lock ordering (serializer lock → watchers, never the reverse).
                let is_watched = {
                    let watchers = self.watchers.read().await;
                    watchers.get(&path).is_some_and(|&c| c > 0)
                };

                if !is_watched {
                    // A read-lock suffices for `write()` since we have already
                    // applied all mutations above.
                    {
                        let serializer = chunk_serializer.serializer.read().await;
                        debug!("Flushing {} to disk", path.display());
                        serializer
                            .write(&path)
                            .await
                            .map_err(ChunkWritingError::IoError)?;
                        chunk_serializer
                            .pending_flush
                            .store(false, Ordering::Release);
                        // Read-lock released here.
                    };

                    // Drop our handle so `can_remove` may succeed.
                    drop(chunk_serializer);

                    // Evict the cache entry when no longer needed.
                    self.maybe_evict(&path).await;
                }

                Ok(())
            });

        // Collect all region results; surface the first error encountered.
        let results: Vec<Result<(), ChunkWritingError>> = join_all(tasks).await;
        results.into_iter().find(Result::is_err).unwrap_or(Ok(()))
    }

    /// Blocks until all in-flight serialiser operations have completed by
    /// acquiring (and immediately releasing) a write-lock on every cached
    /// serialiser.
    ///
    /// This is a linearisation point: after this future resolves no mutation
    /// started before the call is still running.
    async fn block_and_await_ongoing_tasks(&self) {
        // Snapshot the current set of loaders under a read-lock so we do
        // not block new insertions longer than necessary.
        let loaders: Vec<Arc<ChunkSerializerLazyLoader<S>>> =
            { self.file_locks.read().await.values().cloned().collect() };

        // For each loader that has been initialised, acquire a write-lock
        // and release it immediately.  This guarantees that any concurrent
        // read or write operation that was in progress has finished.
        let drain_tasks = loaders.into_iter().map(|loader| async move {
            if let Some(serializer_arc) = loader.internal.get() {
                // Acquiring + immediately dropping the write-lock acts as a
                // barrier: it can only succeed once all current lock holders
                // have released their guards.
                let _guard = serializer_arc.serializer.write().await;
            }
        });

        join_all(drain_tasks).await;
    }
}

pub enum LevelFileIO<Linear, Anvil, Pump>
where
    Linear: ChunkSerializer<WriteBackend = PathBuf>,
    Anvil: ChunkSerializer<WriteBackend = PathBuf>,
    Pump: ChunkSerializer<WriteBackend = PathBuf>,
{
    Linear(ChunkFileManager<Linear>),
    Anvil(ChunkFileManager<Anvil>),
    Pump(ChunkFileManager<Pump>),
}

impl<P, Linear, Anvil, Pump> FileIO for LevelFileIO<Linear, Anvil, Pump>
where
    P: PathFromLevelFolder + Send + Sync + Sized + Dirtiable + 'static,
    Linear: ChunkSerializer<Data = P, WriteBackend = PathBuf>,
    Anvil: ChunkSerializer<Data = P, WriteBackend = PathBuf>,
    Pump: ChunkSerializer<Data = P, WriteBackend = PathBuf>,
    Linear::ChunkConfig: Send + Sync,
    Anvil::ChunkConfig: Send + Sync,
    Pump::ChunkConfig: Send + Sync,
{
    type Data = Arc<P>;

    async fn fetch_chunks<'a>(
        &'a self,
        folder: &'a LevelFolder,
        chunk_coords: &'a [Vector2<i32>],
        stream: tokio::sync::mpsc::Sender<LoadedData<Self::Data, ChunkReadingError>>,
    ) {
        match self {
            Self::Linear(io) => io.fetch_chunks(folder, chunk_coords, stream).await,
            Self::Anvil(io) => io.fetch_chunks(folder, chunk_coords, stream).await,
            Self::Pump(io) => io.fetch_chunks(folder, chunk_coords, stream).await,
        }
    }

    async fn save_chunks<'a>(
        &'a self,
        folder: &'a LevelFolder,
        chunks_data: Vec<(Vector2<i32>, Self::Data)>,
    ) -> Result<(), ChunkWritingError> {
        match self {
            Self::Linear(io) => io.save_chunks(folder, chunks_data).await,
            Self::Anvil(io) => io.save_chunks(folder, chunks_data).await,
            Self::Pump(io) => io.save_chunks(folder, chunks_data).await,
        }
    }

    async fn watch_chunks<'a>(&'a self, folder: &'a LevelFolder, chunks: &'a [Vector2<i32>]) {
        match self {
            Self::Linear(io) => io.watch_chunks(folder, chunks).await,
            Self::Anvil(io) => io.watch_chunks(folder, chunks).await,
            Self::Pump(io) => io.watch_chunks(folder, chunks).await,
        }
    }

    async fn unwatch_chunks<'a>(&'a self, folder: &'a LevelFolder, chunks: &'a [Vector2<i32>]) {
        match self {
            Self::Linear(io) => io.unwatch_chunks(folder, chunks).await,
            Self::Anvil(io) => io.unwatch_chunks(folder, chunks).await,
            Self::Pump(io) => io.unwatch_chunks(folder, chunks).await,
        }
    }

    async fn clear_watched_chunks(&self) {
        match self {
            Self::Linear(io) => io.clear_watched_chunks().await,
            Self::Anvil(io) => io.clear_watched_chunks().await,
            Self::Pump(io) => io.clear_watched_chunks().await,
        }
    }

    async fn block_and_await_ongoing_tasks(&self) {
        match self {
            Self::Linear(io) => io.block_and_await_ongoing_tasks().await,
            Self::Anvil(io) => io.block_and_await_ongoing_tasks().await,
            Self::Pump(io) => io.block_and_await_ongoing_tasks().await,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        path::PathBuf,
        sync::{
            Arc,
            atomic::{AtomicBool, AtomicUsize, Ordering},
        },
        thread,
    };

    use bytes::Bytes;
    use pumpkin_util::math::vector2::Vector2;

    use super::{ChunkFileManager, ChunkSerializerLazyLoader, PathFromLevelFolder};
    use crate::chunk::{
        ChunkEntityData, ChunkReadingError, ChunkWritingError,
        format::anvil::AnvilChunkFile,
        io::{ChunkSerializer, Dirtiable, FileIO, LoadedData},
    };
    use crate::level::LevelFolder;

    struct RetryChunk {
        dirty: AtomicBool,
        update_attempts: AtomicUsize,
        payload: Vec<u8>,
    }

    impl Dirtiable for RetryChunk {
        fn is_dirty(&self) -> bool {
            self.dirty.load(Ordering::Relaxed)
        }

        fn mark_dirty(&self, flag: bool) {
            self.dirty.store(flag, Ordering::Relaxed);
        }
    }

    impl PathFromLevelFolder for RetryChunk {
        fn file_path(folder: &LevelFolder, file_name: &str) -> PathBuf {
            folder.region_folder.join(file_name)
        }
    }

    #[derive(Default)]
    struct RetrySerializer {
        payload: Vec<u8>,
    }

    impl ChunkSerializer for RetrySerializer {
        type Data = RetryChunk;
        type WriteBackend = PathBuf;
        type ChunkConfig = AtomicBool;

        fn get_chunk_key(_chunk: &Vector2<i32>) -> String {
            "retry.region".into()
        }

        fn should_write(&self, is_watched: bool) -> bool {
            !is_watched
        }

        async fn write(&self, path: &PathBuf) -> Result<(), std::io::Error> {
            tokio::fs::write(path, &self.payload).await
        }

        fn read(bytes: Bytes) -> Result<Self, ChunkReadingError> {
            Ok(Self {
                payload: bytes.to_vec(),
            })
        }

        async fn update_chunk(
            &mut self,
            chunk: Arc<Self::Data>,
            fail_next: &AtomicBool,
        ) -> Result<(), ChunkWritingError> {
            chunk.update_attempts.fetch_add(1, Ordering::Relaxed);
            if fail_next.swap(false, Ordering::Relaxed) {
                return Err(ChunkWritingError::ChunkSerializingError(
                    "injected update failure".into(),
                ));
            }
            self.payload.clone_from(&chunk.payload);
            Ok(())
        }

        async fn get_chunks(
            &self,
            chunks: Vec<Vector2<i32>>,
            stream: tokio::sync::mpsc::Sender<LoadedData<Self::Data, ChunkReadingError>>,
        ) {
            for position in chunks {
                let _ = stream.send(LoadedData::Missing(position)).await;
            }
        }
    }

    fn retry_folder(directory: &std::path::Path) -> LevelFolder {
        LevelFolder {
            root_folder: directory.into(),
            dim_folder: directory.into(),
            region_folder: directory.into(),
            entities_folder: directory.into(),
            poi_folder: directory.into(),
        }
    }

    fn retry_chunk() -> Arc<RetryChunk> {
        Arc::new(RetryChunk {
            dirty: AtomicBool::new(true),
            update_attempts: AtomicUsize::new(0),
            payload: vec![0x49, 0x4c, 0x01, 0xfe],
        })
    }

    fn terrain_fixture(block: &str) -> Bytes {
        terrain_fixture_with_data(block, None)
    }

    fn terrain_fixture_with_data(block: &str, data: Option<Vec<i64>>) -> Bytes {
        use pumpkin_nbt::{Nbt, compound::NbtCompound, tag::NbtTag};
        let mut entry = NbtCompound::new();
        entry.put_string("id", block.to_string());
        let mut states = NbtCompound::new();
        let mut palette = vec![NbtTag::Compound(entry)];
        if let Some(data) = data {
            let mut second = NbtCompound::new();
            second.put_string("id", "minecraft:dirt".to_string());
            palette.push(NbtTag::Compound(second));
            states.put("data", NbtTag::LongArray(data));
        }
        states.put("palette", NbtTag::List(palette));
        let mut section = NbtCompound::new();
        section.put_int("Y", 0);
        section.put_compound("block_states", states);
        let mut root = NbtCompound::new();
        root.put_int("DataVersion", 4903);
        root.put_int("xPos", 0);
        root.put_int("zPos", 0);
        root.put_int("yPos", 0);
        root.put_string("Status", "minecraft:full".to_string());
        root.put("sections", NbtTag::List(vec![NbtTag::Compound(section)]));
        Nbt::new(String::new(), root).write()
    }

    #[tokio::test]
    async fn invalid_terrain_palette_cannot_be_replaced_after_cache_eviction() {
        use crate::chunk::{ChunkData, ChunkParsingError};
        use pumpkin_config::chunk::AnvilChunkConfig;
        let mut invalid_last = vec![0; 256];
        invalid_last[255] = (2u64 << 60) as i64;
        for payload in [
            terrain_fixture("minecraft:missing_storage_fixture"),
            terrain_fixture_with_data("minecraft:stone", Some(vec![0; 255])),
            terrain_fixture_with_data("minecraft:stone", Some(invalid_last)),
        ] {
            let directory = tempfile::tempdir().expect("temporary region");
            let folder = retry_folder(directory.path());
            let position = Vector2::new(0, 0);
            let path = folder.region_folder.join("r.0.0.mca");
            let mut disk = vec![0; 12288];
            disk[..4].copy_from_slice(&0x00000201u32.to_be_bytes());
            disk[8192..8196].copy_from_slice(
                &u32::try_from(payload.len() + 1)
                    .expect("small fixture")
                    .to_be_bytes(),
            );
            disk[8196] = 3;
            disk[8197..8197 + payload.len()].copy_from_slice(&payload);
            tokio::fs::write(&path, &disk)
                .await
                .expect("original region");
            let manager =
                ChunkFileManager::<AnvilChunkFile<ChunkData>>::new(AnvilChunkConfig::default());
            let (send, mut recv) = tokio::sync::mpsc::channel(1);
            manager.fetch_chunks(&folder, &[position], send).await;
            assert!(matches!(
                recv.recv().await,
                Some(LoadedData::Error((
                    _,
                    ChunkReadingError::ParsingError(ChunkParsingError::InvalidBlockPalette(_))
                )))
            ));
            assert!(
                manager.file_locks.read().await.is_empty(),
                "fetch must exercise cache eviction"
            );
            let regenerated = Arc::new(
                ChunkData::internal_from_bytes(&terrain_fixture("minecraft:stone"), position)
                    .expect("regenerated fixture"),
            );
            regenerated.mark_dirty(true);
            for _ in 0..2 {
                assert!(
                    manager
                        .save_chunks(&folder, vec![(position, regenerated.clone())])
                        .await
                        .is_err()
                );
                assert!(
                    regenerated.is_dirty(),
                    "rejected replacement remains retryable"
                );
                assert_eq!(tokio::fs::read(&path).await.expect("original region"), disk);
                assert!(!path.with_extension("tmp").exists());
            }
        }
    }

    #[tokio::test]
    async fn region_save_retry_after_update_failure() {
        let directory = tempfile::tempdir().expect("temporary region directory");
        let folder = retry_folder(directory.path());
        let manager = ChunkFileManager::<RetrySerializer>::new(AtomicBool::new(true));
        let chunk = retry_chunk();
        let position = Vector2::new(0, 0);
        let path = folder.region_folder.join("retry.region");

        let result = manager
            .save_chunks(&folder, vec![(position, chunk.clone())])
            .await;
        assert!(matches!(
            result,
            Err(ChunkWritingError::ChunkSerializingError(message))
                if message == "injected update failure"
        ));
        assert!(chunk.is_dirty(), "failed update must remain retryable");
        assert_eq!(chunk.update_attempts.load(Ordering::Relaxed), 1);
        assert!(!path.exists(), "failed update must not flush a region");

        manager
            .save_chunks(&folder, vec![(position, chunk.clone())])
            .await
            .expect("retry saves the same chunk");
        assert!(!chunk.is_dirty());
        assert_eq!(chunk.update_attempts.load(Ordering::Relaxed), 2);
        assert_eq!(
            tokio::fs::read(path).await.expect("flushed retry payload"),
            [0x49, 0x4c, 0x01, 0xfe]
        );
    }

    #[tokio::test]
    async fn region_save_retry_success_control() {
        let directory = tempfile::tempdir().expect("temporary region directory");
        let folder = retry_folder(directory.path());
        let manager = ChunkFileManager::<RetrySerializer>::new(AtomicBool::new(false));
        let chunk = retry_chunk();
        let position = Vector2::new(0, 0);
        let path = folder.region_folder.join("retry.region");

        manager
            .save_chunks(&folder, vec![(position, chunk.clone())])
            .await
            .expect("successful update saves normally");
        assert!(!chunk.is_dirty());
        assert_eq!(chunk.update_attempts.load(Ordering::Relaxed), 1);
        assert_eq!(
            tokio::fs::read(&path)
                .await
                .expect("flushed control payload"),
            [0x49, 0x4c, 0x01, 0xfe]
        );

        manager
            .save_chunks(&folder, vec![(position, chunk.clone())])
            .await
            .expect("clean chunk preserves the saved region");
        assert_eq!(chunk.update_attempts.load(Ordering::Relaxed), 1);
        assert_eq!(
            tokio::fs::read(path)
                .await
                .expect("preserved control payload"),
            [0x49, 0x4c, 0x01, 0xfe]
        );
    }

    #[derive(Default)]
    struct CacheControl {
        fail_write: AtomicBool,
        pause_update: AtomicBool,
        update_started: tokio::sync::Notify,
        resume_update: tokio::sync::Notify,
        pause_write: AtomicBool,
        write_started: tokio::sync::Notify,
        resume_write: tokio::sync::Notify,
    }

    #[derive(Default)]
    struct CacheSerializer {
        payload: Vec<u8>,
        control: Option<Arc<CacheControl>>,
    }

    impl ChunkSerializer for CacheSerializer {
        type Data = RetryChunk;
        type WriteBackend = PathBuf;
        type ChunkConfig = Arc<CacheControl>;

        fn get_chunk_key(_chunk: &Vector2<i32>) -> String {
            "retry.region".into()
        }

        fn should_write(&self, is_watched: bool) -> bool {
            !is_watched
        }

        async fn write(&self, path: &PathBuf) -> Result<(), std::io::Error> {
            if let Some(control) = &self.control {
                if control.fail_write.swap(false, Ordering::Relaxed) {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        "injected cache write failure",
                    ));
                }
                if control.pause_write.swap(false, Ordering::Relaxed) {
                    control.write_started.notify_one();
                    control.resume_write.notified().await;
                }
            }
            tokio::fs::write(path, &self.payload).await
        }

        fn read(bytes: Bytes) -> Result<Self, ChunkReadingError> {
            Ok(Self {
                payload: bytes.to_vec(),
                control: None,
            })
        }

        async fn update_chunk(
            &mut self,
            chunk: Arc<Self::Data>,
            control: &Self::ChunkConfig,
        ) -> Result<(), ChunkWritingError> {
            chunk.update_attempts.fetch_add(1, Ordering::Relaxed);
            self.payload.clone_from(&chunk.payload);
            self.control = Some(control.clone());
            if control.pause_update.swap(false, Ordering::Relaxed) {
                control.update_started.notify_one();
                control.resume_update.notified().await;
            }
            Ok(())
        }

        async fn get_chunks(
            &self,
            chunks: Vec<Vector2<i32>>,
            stream: tokio::sync::mpsc::Sender<LoadedData<Self::Data, ChunkReadingError>>,
        ) {
            for _ in chunks {
                let _ = stream
                    .send(LoadedData::Loaded(RetryChunk {
                        dirty: AtomicBool::new(false),
                        update_attempts: AtomicUsize::new(0),
                        payload: self.payload.clone(),
                    }))
                    .await;
            }
        }
    }

    async fn cached_payload(
        manager: &ChunkFileManager<CacheSerializer>,
        folder: &LevelFolder,
    ) -> Vec<u8> {
        let (send, mut recv) = tokio::sync::mpsc::channel(1);
        manager
            .fetch_chunks(folder, &[Vector2::new(0, 0)], send)
            .await;
        let Some(LoadedData::Loaded(chunk)) = recv.recv().await else {
            panic!("synthetic cache payload must load");
        };
        assert!(!chunk.is_dirty());
        chunk.payload.clone()
    }

    #[tokio::test]
    async fn region_cache_failed_write_survives_fetch_and_retries() {
        let directory = tempfile::tempdir().expect("temporary cache directory");
        let folder = retry_folder(directory.path());
        let path = directory.path().join("retry.region");
        tokio::fs::write(&path, [0x41])
            .await
            .expect("old disk payload");
        let control = Arc::new(CacheControl::default());
        control.fail_write.store(true, Ordering::Relaxed);
        let manager = ChunkFileManager::<CacheSerializer>::new(control);
        let chunk = retry_chunk();

        let result = manager
            .save_chunks(&folder, vec![(Vector2::new(0, 0), chunk.clone())])
            .await;
        assert!(matches!(result, Err(ChunkWritingError::IoError(err))
            if err.kind() == std::io::ErrorKind::PermissionDenied
                && err.to_string() == "injected cache write failure"));
        assert!(!chunk.is_dirty());
        let initialized = Arc::downgrade(
            &manager
                .get_serializer(&path)
                .await
                .expect("cached serializer"),
        );
        assert_eq!(
            cached_payload(&manager, &folder).await,
            [0x49, 0x4c, 0x01, 0xfe]
        );
        assert!(
            initialized.upgrade().is_some(),
            "fetch must retain pending bytes"
        );
        assert_eq!(
            tokio::fs::read(&path).await.expect("old disk bytes"),
            [0x41]
        );

        manager
            .save_chunks(&folder, vec![(Vector2::new(0, 0), chunk.clone())])
            .await
            .expect("explicit retry flushes cached bytes");
        assert_eq!(chunk.update_attempts.load(Ordering::Relaxed), 1);
        assert!(
            initialized.upgrade().is_none(),
            "successful flush permits eviction"
        );
        assert_eq!(
            tokio::fs::read(&path).await.expect("new disk bytes"),
            [0x49, 0x4c, 0x01, 0xfe]
        );
        assert_eq!(
            cached_payload(&manager, &folder).await,
            [0x49, 0x4c, 0x01, 0xfe]
        );
        assert!(manager.file_locks.read().await.is_empty());
    }

    #[tokio::test]
    async fn region_cache_watched_save_survives_unwatch_and_clear() {
        for clear_all in [false, true] {
            let directory = tempfile::tempdir().expect("temporary cache directory");
            let folder = retry_folder(directory.path());
            let path = directory.path().join("retry.region");
            tokio::fs::write(&path, [0x41])
                .await
                .expect("old disk payload");
            let manager = ChunkFileManager::<CacheSerializer>::new(Arc::default());
            let position = Vector2::new(0, 0);
            manager.watch_chunks(&folder, &[position]).await;
            let chunk = retry_chunk();
            manager
                .save_chunks(&folder, vec![(position, chunk.clone())])
                .await
                .expect("cache-only save");
            let initialized = Arc::downgrade(
                &manager
                    .get_serializer(&path)
                    .await
                    .expect("cached serializer"),
            );
            if clear_all {
                manager.clear_watched_chunks().await;
            } else {
                manager.unwatch_chunks(&folder, &[position]).await;
            }
            assert!(
                initialized.upgrade().is_some(),
                "unwatch must retain pending bytes"
            );
            assert_eq!(
                tokio::fs::read(&path).await.expect("unflushed disk bytes"),
                [0x41]
            );
            assert_eq!(
                cached_payload(&manager, &folder).await,
                [0x49, 0x4c, 0x01, 0xfe]
            );
            manager
                .save_chunks(&folder, vec![(position, chunk)])
                .await
                .expect("explicit flush after unwatch");
            assert!(initialized.upgrade().is_none());
            assert_eq!(
                tokio::fs::read(&path).await.expect("flushed disk bytes"),
                [0x49, 0x4c, 0x01, 0xfe]
            );
        }
    }

    #[tokio::test]
    async fn region_cache_clean_read_and_successful_write_evict() {
        let directory = tempfile::tempdir().expect("temporary cache directory");
        let folder = retry_folder(directory.path());
        let path = directory.path().join("retry.region");
        tokio::fs::write(&path, [0x41])
            .await
            .expect("old disk payload");
        let manager = ChunkFileManager::<CacheSerializer>::new(Arc::default());
        assert_eq!(cached_payload(&manager, &folder).await, [0x41]);
        assert!(manager.file_locks.read().await.is_empty());
        manager
            .save_chunks(&folder, vec![(Vector2::new(0, 0), retry_chunk())])
            .await
            .expect("normal disk save");
        assert!(manager.file_locks.read().await.is_empty());
        assert_eq!(
            cached_payload(&manager, &folder).await,
            [0x49, 0x4c, 0x01, 0xfe]
        );
        assert!(manager.file_locks.read().await.is_empty());
    }

    #[tokio::test]
    async fn region_cache_cancelled_update_retains_published_bytes() {
        let directory = tempfile::tempdir().expect("temporary cache directory");
        let folder = Arc::new(retry_folder(directory.path()));
        let control = Arc::new(CacheControl::default());
        control.pause_update.store(true, Ordering::Relaxed);
        let manager = Arc::new(ChunkFileManager::<CacheSerializer>::new(control.clone()));
        let chunk = retry_chunk();
        let task = {
            let manager = manager.clone();
            let folder = folder.clone();
            let chunk = chunk.clone();
            tokio::spawn(async move {
                manager
                    .save_chunks(&folder, vec![(Vector2::new(0, 0), chunk)])
                    .await
            })
        };
        control.update_started.notified().await;
        task.abort();
        assert!(
            task.await
                .expect_err("save task is cancelled")
                .is_cancelled()
        );
        assert_eq!(
            cached_payload(&manager, &folder).await,
            [0x49, 0x4c, 0x01, 0xfe]
        );
        assert_eq!(manager.file_locks.read().await.len(), 1);
        manager
            .save_chunks(&folder, vec![(Vector2::new(0, 0), chunk)])
            .await
            .expect("flush after cancellation");
        assert!(manager.file_locks.read().await.is_empty());
    }

    #[tokio::test]
    async fn region_cache_completed_flush_cannot_clear_later_update() {
        let directory = tempfile::tempdir().expect("temporary cache directory");
        let folder = Arc::new(retry_folder(directory.path()));
        let path = directory.path().join("retry.region");
        let control = Arc::new(CacheControl::default());
        control.pause_write.store(true, Ordering::Relaxed);
        let manager = Arc::new(ChunkFileManager::<CacheSerializer>::new(control.clone()));
        let first = {
            let manager = manager.clone();
            let folder = folder.clone();
            tokio::spawn(async move {
                manager
                    .save_chunks(&folder, vec![(Vector2::new(0, 0), retry_chunk())])
                    .await
            })
        };
        control.write_started.notified().await;
        manager.watch_chunks(&folder, &[Vector2::new(0, 0)]).await;
        let newer = Arc::new(RetryChunk {
            dirty: AtomicBool::new(true),
            update_attempts: AtomicUsize::new(0),
            payload: vec![0x43],
        });
        let second_started = Arc::new(tokio::sync::Notify::new());
        let second = {
            let manager = manager.clone();
            let folder = folder.clone();
            let newer = newer.clone();
            let second_started = second_started.clone();
            tokio::spawn(async move {
                second_started.notify_one();
                manager
                    .save_chunks(&folder, vec![(Vector2::new(0, 0), newer)])
                    .await
            })
        };
        second_started.notified().await;
        control.resume_write.notify_one();
        first
            .await
            .expect("first save task")
            .expect("first disk flush");
        second
            .await
            .expect("second save task")
            .expect("later watched update");
        manager.clear_watched_chunks().await;
        assert_eq!(cached_payload(&manager, &folder).await, [0x43]);
        assert_eq!(manager.file_locks.read().await.len(), 1);
        assert_eq!(
            tokio::fs::read(&path).await.expect("first flush bytes"),
            [0x49, 0x4c, 0x01, 0xfe]
        );
        manager
            .save_chunks(&folder, vec![(Vector2::new(0, 0), newer)])
            .await
            .expect("flush later update");
        assert!(manager.file_locks.read().await.is_empty());
        assert_eq!(
            tokio::fs::read(path).await.expect("latest disk bytes"),
            [0x43]
        );
    }

    #[test]
    fn entity_region_loader_on_small_stack() {
        // Exercise the actual lazy loader on less stack than its former 675 KiB probe.
        thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(|| {
                let directory = tempfile::tempdir().expect("temporary region directory");
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("I/O runtime");
                runtime.block_on(async {
                    for (name, contents) in [
                        ("missing.mca", None),
                        ("empty.mca", Some(Vec::new())),
                        ("header.mca", Some(vec![0; 8192])),
                    ] {
                        let path = directory.path().join(name);
                        if let Some(bytes) = contents {
                            tokio::fs::write(&path, bytes)
                                .await
                                .expect("region fixture");
                        }
                        let loader =
                            ChunkSerializerLazyLoader::<AnvilChunkFile<ChunkEntityData>>::new(path);
                        let region = loader.get().await.expect("load empty entity region");
                        let cached = loader.get().await.expect("reuse entity region");
                        assert!(Arc::ptr_eq(&region, &cached));
                        let (send, mut receive) = tokio::sync::mpsc::channel(1);
                        region
                            .serializer
                            .read()
                            .await
                            .get_chunks(vec![Vector2::new(0, 0)], send)
                            .await;
                        assert!(matches!(
                            receive.recv().await,
                            Some(LoadedData::Missing(position)) if position == Vector2::new(0, 0)
                        ));
                    }
                });
            })
            .expect("small-stack loader thread")
            .join()
            .expect("loader completed without overflowing");
    }
}
