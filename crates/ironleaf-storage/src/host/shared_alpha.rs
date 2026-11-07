//! Inactive typed shared checkpoint owner. No listener, authentication or migration.
//! Boxed error allocation may abort on OOM; no in-memory custody is claimed then.
#[path = "shared_alpha_v2.rs"]
pub mod shared_alpha_v2;
use super::checkpoint_io::{self, CheckpointError, Fault, HEADER, Namespace};
use super::{CommitReport, Durability, HostError, HostStore, LOCK_NAME, directory_durability};
use crate::RecordLimits;
use crate::fresh_root::{validate_fresh_root, validate_root_path};
use crate::shared_alpha_record::{
    MaterialUnits, SharedAlphaRecord, SurvivalError, SurvivalLimits, SurvivalProfile,
    decode_shared_alpha_record, encode_shared_alpha_record, validate_shared_alpha_record,
};
use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_world::LocalBlockPos;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

const TARGET: &str = "shared-alpha.ilxf";
#[derive(Debug, Clone)]
pub struct SharedBinding {
    pub world_id: [u8; 16],
    pub identities: Vec<[u8; 16]>,
    pub chunk: ChunkPos,
    pub profile: SurvivalProfile,
    pub source: MaterialUnits,
    pub protected_positions: Vec<(LocalBlockPos, BlockState)>,
}
#[derive(Debug, Clone)]
pub struct SharedOpenInputs {
    pub root: PathBuf,
    pub protected_roots: Vec<PathBuf>,
    pub binding: SharedBinding,
    pub host_limits: RecordLimits,
    pub record_limits: SurvivalLimits,
}
#[derive(Debug)]
pub enum SharedError {
    Root,
    Io(io::Error),
    Host(HostError),
    Codec(SurvivalError),
    CheckpointRefused,
    PublicationUncertain,
    InvalidBinding,
    BindingMismatch,
    Missing,
    InvalidGeneration,
    GenerationMismatch,
    DirectoryUnconfirmed,
    UnexpectedArtifact,
    TargetChanged,
    IdentityUnavailable,
    Frozen,
}
impl From<io::Error> for SharedError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}
impl From<HostError> for SharedError {
    fn from(e: HostError) -> Self {
        Self::Host(e)
    }
}
impl From<SurvivalError> for SharedError {
    fn from(e: SurvivalError) -> Self {
        Self::Codec(e)
    }
}
impl From<CheckpointError> for SharedError {
    fn from(e: CheckpointError) -> Self {
        match e {
            CheckpointError::Host(e) => Self::Host(e),
            CheckpointError::OutcomeUncertain(_) => Self::PublicationUncertain,
            _ => Self::CheckpointRefused,
        }
    }
}
#[derive(Debug)]
pub struct SharedOpenFailure {
    pub inputs: SharedOpenInputs,
    pub store: Option<HostStore>,
    pub error: SharedError,
}
/// Diagnostic publication outcome; possession is not authentication or admission.
#[derive(Debug)]
pub struct SharedReceipt {
    world_id: [u8; 16],
    report: CommitReport,
}
impl SharedReceipt {
    pub fn world_id(&self) -> [u8; 16] {
        self.world_id
    }
    pub fn generation(&self) -> u64 {
        self.report.generation
    }
    pub fn durability(&self) -> Durability {
        self.report.durability
    }
}
#[derive(Debug)]
struct LoadedShared {
    record: SharedAlphaRecord,
    receipt: SharedReceipt,
}
/// Creation-only lower-level storage owner. The initial record is a trusted
/// caller's input, not authenticated identity or proof of gameplay semantics.
/// Dropping without initialization conservatively retains the writer marker.
///
/// ```compile_fail
/// use ironleaf_storage::host::shared_alpha::FreshShared;
/// fn again(fresh: FreshShared, record: ironleaf_storage::shared_alpha_record::SharedAlphaRecord) {
///     let _ = fresh.initialize(record.clone());
///     let _ = fresh.initialize(record);
/// }
/// ```
#[derive(Debug)]
pub struct FreshShared {
    store: SharedStore,
}
/// Terminal creation failure. Exact store and proposed record remain owned;
/// no extraction, retry or fallback API is exposed.
///
/// ```compile_fail
/// use ironleaf_storage::host::shared_alpha::FailedFresh;
/// fn retry(failed: FailedFresh) { let _ = failed.into_parts(); }
/// ```
#[must_use]
#[derive(Debug)]
pub struct FailedFresh {
    store: SharedStore,
    initial: SharedAlphaRecord,
    error: SharedError,
}
impl FailedFresh {
    pub fn error(&self) -> &SharedError {
        &self.error
    }
    pub fn initial(&self) -> &SharedAlphaRecord {
        &self.initial
    }
}
impl Drop for FailedFresh {
    fn drop(&mut self) {
        self.store.store.retain_reconciliation_marker();
    }
}
impl FreshShared {
    pub fn initialize(self, initial: SharedAlphaRecord) -> Result<ResumeBundle, Box<FailedFresh>> {
        let mut store = self.store;
        match store.commit_shared(&initial, None, None) {
            Ok(receipt) => Ok(ResumeBundle {
                store,
                loaded: LoadedShared {
                    record: initial,
                    receipt,
                },
            }),
            Err(error) => Err(Box::new(FailedFresh {
                store,
                initial,
                error,
            })),
        }
    }
}

/// One inseparable, move-only saved snapshot and its exact writer-store owner.
/// No accessor yields a mutable record, a store, or a detached authority token.
/// Dropping an unretired bundle conservatively retains its reconciliation marker.
///
/// ```compile_fail
/// use ironleaf_storage::host::shared_alpha::ResumeBundle;
/// fn forge() -> ResumeBundle { ResumeBundle {} }
/// ```
/// ```compile_fail
/// use ironleaf_storage::host::shared_alpha::ResumeBundle;
/// fn copy(value: &ResumeBundle) { let _: ResumeBundle = value.clone(); }
/// ```
/// ```compile_fail
/// use ironleaf_storage::host::shared_alpha::ResumeBundle;
/// fn split(value: ResumeBundle) { let _ = value.into_parts(); }
/// ```
#[derive(Debug)]
pub struct ResumeBundle {
    store: SharedStore,
    loaded: LoadedShared,
}
/// An exclusive, one-shot borrow of the exact bundle and its current snapshot.
/// It accepts no caller record, store, token or generation. This intentionally
/// cannot checkpoint changed gameplay state; that requires a reviewed staging API.
///
/// ```compile_fail
/// use ironleaf_storage::host::shared_alpha::ResumeBundle;
/// fn reuse(value: &mut ResumeBundle) {
///     let Ok(prepared) = value.prepare_checkpoint() else { return; };
///     let _ = prepared.commit();
///     let _ = prepared.commit();
/// }
/// ```
/// ```compile_fail
/// use ironleaf_storage::host::shared_alpha::ResumeBundle;
/// fn cross_store(one: &mut ResumeBundle, other: &mut ResumeBundle) {
///     let Ok(prepared) = one.prepare_checkpoint() else { return; };
///     other.checkpoint(prepared);
/// }
/// ```
/// ```compile_fail
/// use ironleaf_storage::{host::shared_alpha::ResumeBundle, shared_alpha_record::SharedAlphaRecord};
/// fn stale(value: &mut ResumeBundle, old: SharedAlphaRecord) { value.checkpoint(old); }
/// ```
#[must_use]
#[derive(Debug)]
pub struct PreparedSharedCheckpoint<'a> {
    bundle: &'a mut ResumeBundle,
}
impl PreparedSharedCheckpoint<'_> {
    pub fn commit(self) -> Result<SharedReceipt, SharedError> {
        let bundle = self.bundle;
        let expected = Some(bundle.loaded.receipt.generation());
        let receipt = bundle.store.commit_shared(
            &bundle.loaded.record,
            expected,
            Some(&bundle.loaded.record),
        )?;
        // Advance only after the exact owning store confirms durable publication.
        bundle.loaded.receipt = SharedReceipt {
            world_id: receipt.world_id,
            report: receipt.report,
        };
        Ok(receipt)
    }
}
/// Failure from low-level persistence returns the exact proposed record while
/// the bundle retains its prior snapshot and frozen store/marker.
#[must_use]
#[derive(Debug)]
pub struct SharedPersistFailure {
    pub proposed: SharedAlphaRecord,
    pub error: SharedError,
}
impl ResumeBundle {
    /// Low-level storage only: validates binding, record conservation and epoch.
    /// It does not authenticate callers, prove gameplay provenance, authorize
    /// actions or establish output delivery. A live host must keep this bundle
    /// private and derive proposals under its own exclusive authority.
    pub fn persist(
        &mut self,
        proposed: SharedAlphaRecord,
        expected_generation: u64,
    ) -> Result<SharedReceipt, Box<SharedPersistFailure>> {
        match self.store.commit_shared(
            &proposed,
            Some(expected_generation),
            Some(&self.loaded.record),
        ) {
            Ok(receipt) => {
                self.loaded.record = proposed;
                self.loaded.receipt = SharedReceipt {
                    world_id: receipt.world_id,
                    report: receipt.report,
                };
                Ok(receipt)
            }
            Err(error) => Err(Box::new(SharedPersistFailure { proposed, error })),
        }
    }
    pub fn record(&self) -> &SharedAlphaRecord {
        &self.loaded.record
    }
    pub fn generation(&self) -> u64 {
        self.loaded.receipt.generation()
    }
    pub fn prepare_checkpoint(&mut self) -> Result<PreparedSharedCheckpoint<'_>, SharedError> {
        if self.store.frozen {
            return Err(SharedError::Frozen);
        }
        Ok(PreparedSharedCheckpoint { bundle: self })
    }
}

impl Drop for ResumeBundle {
    fn drop(&mut self) {
        self.store.store.retain_reconciliation_marker();
    }
}
#[derive(Debug)]
pub struct SharedStore {
    store: HostStore,
    inputs: SharedOpenInputs,
    frozen: bool,
    generation: Option<u64>,
}

fn bound(limits: SurvivalLimits) -> Result<usize, SharedError> {
    if limits.maximum_bytes > 1_048_576
        || limits.playable.maximum_bytes > limits.maximum_bytes
        || limits.playable.world.maximum_entries > 4096
        || limits.maximum_ground_items > 256
        || limits.maximum_tool_durability == 0
    {
        return Err(SharedError::InvalidBinding);
    }
    limits
        .maximum_bytes
        .checked_add(HEADER)
        .and_then(|n| n.checked_add(1))
        .ok_or(SharedError::InvalidBinding)
}
impl SharedBinding {
    fn validate(&self, limits: SurvivalLimits) -> Result<(), SharedError> {
        bound(limits)?;
        let p = &self.profile;
        if self.world_id == [0; 16]
            || self.identities.is_empty()
            || self.identities.len() > 2
            || self
                .identities
                .iter()
                .enumerate()
                .any(|(i, k)| *k == [0; 16] || (i > 0 && self.identities[i - 1] >= *k))
            || p.binding == [0; 16]
            || !(4..=64).contains(&p.stack_limit)
            || p.items
                .iter()
                .enumerate()
                .any(|(i, x)| p.items[..i].contains(x))
            || p.states
                .iter()
                .enumerate()
                .any(|(i, x)| p.states[..i].contains(x))
            || p.tool_durability
                .iter()
                .any(|&n| n == 0 || n > limits.maximum_tool_durability)
            || p.protected.len() > 8
            || p.protected
                .iter()
                .enumerate()
                .any(|(i, x)| p.states.contains(x) || p.protected[..i].contains(x))
            || self.protected_positions.len() > limits.playable.world.maximum_entries
        {
            return Err(SharedError::InvalidBinding);
        }
        let mut prior = None;
        for &(pos, state) in &self.protected_positions {
            if pos.x >= 16
                || pos.z >= 16
                || prior.is_some_and(|v| v >= pos)
                || !p.protected.contains(&state)
            {
                return Err(SharedError::InvalidBinding);
            }
            prior = Some(pos);
        }
        Ok(())
    }
    fn check(&self, record: &SharedAlphaRecord, limits: SurvivalLimits) -> Result<(), SharedError> {
        self.validate(limits)?;
        validate_shared_alpha_record(record, limits)?;
        if record.playable.world_id != self.world_id
            || record.playable.world.position != self.chunk
            || record.profile != self.profile
            || record.ledger.source != self.source
            || record.playable.identities.len() != self.identities.len()
            || !record
                .playable
                .identities
                .iter()
                .zip(&self.identities)
                .all(|(a, b)| a.key == *b)
        {
            return Err(SharedError::BindingMismatch);
        }
        let mut expected = self.protected_positions.iter();
        for entry in record
            .playable
            .world
            .entries
            .iter()
            .filter(|(_, s)| self.profile.protected.contains(s))
        {
            if expected.next() != Some(entry) {
                return Err(SharedError::BindingMismatch);
            }
        }
        if expected.next().is_some() {
            return Err(SharedError::BindingMismatch);
        }
        Ok(())
    }
}

// Unix device/inode identity is checked on both the named entry and held file.
// It still does not prove stable ancestors or atomic path resolution against a
// hostile concurrent actor. Windows/non-Unix refuse until a reviewed by-handle
// identity and reparse-safe root implementation exists; timestamps are not IDs.
#[derive(PartialEq, Eq)]
struct Fingerprint {
    device: u64,
    inode: u64,
}
fn fingerprint(meta: &fs::Metadata) -> Result<Fingerprint, SharedError> {
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(SharedError::UnexpectedArtifact);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() != 1 || meta.ino() == 0 {
            return Err(SharedError::UnexpectedArtifact);
        }
        Ok(Fingerprint {
            device: meta.dev(),
            inode: meta.ino(),
        })
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        Err(SharedError::IdentityUnavailable)
    }
}
fn supported_host() -> Result<(), SharedError> {
    #[cfg(unix)]
    {
        Ok(())
    }
    #[cfg(not(unix))]
    {
        Err(SharedError::IdentityUnavailable)
    }
}
fn inspect(root: &Path, marker: bool, resume: bool) -> Result<Option<Fingerprint>, SharedError> {
    let mut seen_lock = false;
    let mut target = None;
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let name = entry.file_name();
        if marker && name == LOCK_NAME {
            if seen_lock {
                return Err(SharedError::UnexpectedArtifact);
            }
            seen_lock = true;
            continue;
        }
        if resume && name == TARGET && target.is_none() {
            target = Some(fingerprint(&fs::symlink_metadata(entry.path())?)?);
            continue;
        }
        return Err(SharedError::UnexpectedArtifact);
    }
    if marker != seen_lock || resume != target.is_some() {
        return Err(SharedError::Missing);
    }
    Ok(target)
}
impl SharedStore {
    pub fn open_fresh(inputs: SharedOpenInputs) -> Result<FreshShared, Box<SharedOpenFailure>> {
        Self::open(inputs, None).map(|(mut store, _)| {
            // Fresh owner never silently releases its marker, including on Drop.
            store.store.retain_reconciliation_marker();
            FreshShared { store }
        })
    }
    pub fn open_resume(
        inputs: SharedOpenInputs,
        expected_epoch: u64,
    ) -> Result<ResumeBundle, Box<SharedOpenFailure>> {
        let (mut store, loaded) = Self::open(inputs, Some(expected_epoch))?;
        match loaded {
            Some(value) => Ok(ResumeBundle {
                store,
                loaded: value,
            }),
            None => {
                store.store.retain_reconciliation_marker();
                Err(Box::new(SharedOpenFailure {
                    inputs: store.inputs,
                    store: Some(store.store),
                    error: SharedError::Missing,
                }))
            }
        }
    }
    fn open(
        inputs: SharedOpenInputs,
        resume: Option<u64>,
    ) -> Result<(Self, Option<LoadedShared>), Box<SharedOpenFailure>> {
        let pre = (|| {
            supported_host()?;
            inputs.binding.validate(inputs.record_limits)?;
            if inputs.protected_roots.len() > 32 {
                return Err(SharedError::InvalidBinding);
            }
            if resume == Some(0) {
                return Err(SharedError::InvalidGeneration);
            }
            let roots: Vec<&Path> = inputs
                .protected_roots
                .iter()
                .map(PathBuf::as_path)
                .collect();
            let root = if resume.is_some() {
                validate_root_path(&inputs.root, &roots)
            } else {
                validate_fresh_root(&inputs.root, &roots)
            }
            .map_err(|_| SharedError::Root)?;
            let fp = inspect(&root, false, resume.is_some())?;
            Ok((root, fp))
        })();
        let (root, before) = match pre {
            Ok(v) => v,
            Err(error) => {
                return Err(Box::new(SharedOpenFailure {
                    inputs,
                    store: None,
                    error,
                }));
            }
        };
        let mut store = match HostStore::open(&root, inputs.host_limits) {
            Ok(v) => v,
            Err(error) => {
                return Err(Box::new(SharedOpenFailure {
                    inputs,
                    store: None,
                    error: error.into(),
                }));
            }
        };
        let checked = (|| {
            #[cfg(test)]
            test_after_open(&root)?;
            let after = inspect(&root, true, resume.is_some())?;
            verify_marker(&store)?;
            if before != after {
                return Err(SharedError::TargetChanged);
            }
            if let Some(epoch) = resume {
                let loaded = load(&store, &inputs.binding, epoch, inputs.record_limits)?;
                if inspect(&root, true, true)? != before {
                    return Err(SharedError::TargetChanged);
                }
                verify_marker(&store)?;
                Ok(Some(loaded))
            } else {
                Ok(None)
            }
        })();
        match checked {
            Ok(loaded) => Ok((
                Self {
                    store,
                    inputs,
                    frozen: false,
                    generation: resume,
                },
                loaded,
            )),
            Err(error) => {
                store.retain_reconciliation_marker();
                Err(Box::new(SharedOpenFailure {
                    inputs,
                    store: Some(store),
                    error,
                }))
            }
        }
    }
    pub fn probe_shared(&mut self) -> Result<Option<u64>, SharedError> {
        if self.frozen {
            return Err(SharedError::Frozen);
        }
        let result = (|| {
            verify_marker(&self.store)?;
            let visible = open_record(
                &self.store,
                &self.inputs.binding,
                self.inputs.record_limits,
                false,
            )?;
            let opened = visible
                .as_ref()
                .map(|(file, _, _, _)| {
                    file.metadata()
                        .map_err(SharedError::Io)
                        .and_then(|m| fingerprint(&m))
                })
                .transpose()?;
            let named = inspect(&self.store.root, true, visible.is_some())?;
            if opened != named {
                return Err(SharedError::TargetChanged);
            }
            verify_marker(&self.store)?;
            let actual = visible.map(|(_, generation, _, _)| generation);
            if actual != self.generation {
                return Err(SharedError::GenerationMismatch);
            }
            Ok(actual)
        })();
        if result.is_err() {
            self.frozen = true;
            self.store.retain_reconciliation_marker();
        }
        result
    }
    fn commit_shared(
        &mut self,
        record: &SharedAlphaRecord,
        expected: Option<u64>,
        retained: Option<&SharedAlphaRecord>,
    ) -> Result<SharedReceipt, SharedError> {
        self.commit_inner(record, expected, retained, Fault::None)
    }
    fn commit_inner(
        &mut self,
        record: &SharedAlphaRecord,
        expected: Option<u64>,
        retained: Option<&SharedAlphaRecord>,
        fault: Fault,
    ) -> Result<SharedReceipt, SharedError> {
        if self.frozen {
            return Err(SharedError::Frozen);
        }
        let result = (|| {
            self.inputs
                .binding
                .check(record, self.inputs.record_limits)?;
            if expected != self.generation {
                return Err(SharedError::GenerationMismatch);
            }
            verify_marker(&self.store)?;
            inspect(&self.store.root, true, expected.is_some())?;
            let mut current = open_record(
                &self.store,
                &self.inputs.binding,
                self.inputs.record_limits,
                false,
            )?;
            let actual = current.as_ref().map(|(_, g, _, _)| *g);
            if expected != actual {
                return Err(SharedError::GenerationMismatch);
            }
            // A matching generation alone does not identify the retained record.
            if current.as_ref().map(|(_, _, record, _)| record) != retained {
                return Err(SharedError::TargetChanged);
            }
            let identity = current
                .as_ref()
                .map(|(file, _, _, _)| {
                    file.metadata()
                        .map_err(SharedError::Io)
                        .and_then(|m| fingerprint(&m))
                })
                .transpose()?;
            let generation = actual
                .unwrap_or(0)
                .checked_add(1)
                .ok_or(SharedError::InvalidGeneration)?;
            let body = encode_shared_alpha_record(record, self.inputs.record_limits)?;
            // Recheck the exact opened target and owned marker immediately before
            // publish; a cooperating-writer lock is not a hostile-race guarantee.
            verify_marker(&self.store)?;
            let at_boundary = inspect(&self.store.root, true, expected.is_some())?;
            if at_boundary != identity {
                return Err(SharedError::TargetChanged);
            }
            if let Some((file, _, _, original)) = current.as_mut() {
                #[cfg(test)]
                test_before_reread(&self.store.root)?;
                let observed = checkpoint_io::reread(
                    file,
                    bound(self.inputs.record_limits)?,
                    Namespace::SharedAlpha,
                )?;
                if observed.as_slice() != original.as_slice() {
                    return Err(SharedError::TargetChanged);
                }
                verify_marker(&self.store)?;
                if inspect(&self.store.root, true, true)? != identity {
                    return Err(SharedError::TargetChanged);
                }
            }
            // Any attempted publication keeps the owner reconciliation marker,
            // including success; only a separately reviewed retirement may clear it.
            self.store.retain_reconciliation_marker();
            let report = checkpoint_io::publish(
                &self.store.root,
                Namespace::SharedAlpha,
                generation,
                &body,
                fault,
            )?;
            if report.durability != Durability::FileAndDirectorySynced {
                return Err(SharedError::DirectoryUnconfirmed);
            }
            inspect(&self.store.root, true, true)?;
            verify_marker(&self.store)?;
            let (_, published_generation, published, _) = open_record(
                &self.store,
                &self.inputs.binding,
                self.inputs.record_limits,
                false,
            )?
            .ok_or(SharedError::Missing)?;
            if published_generation != generation || &published != record {
                return Err(SharedError::TargetChanged);
            }
            Ok(SharedReceipt {
                world_id: self.inputs.binding.world_id,
                report,
            })
        })();
        match result {
            Ok(receipt) => {
                self.generation = Some(receipt.report.generation);
                Ok(receipt)
            }
            Err(error) => {
                self.frozen = true;
                self.store.retain_reconciliation_marker();
                Err(error)
            }
        }
    }
}
fn verify_marker(store: &HostStore) -> Result<(), SharedError> {
    let held = store
        .lock
        .as_ref()
        .ok_or(SharedError::UnexpectedArtifact)?
        .metadata()?;
    let named = fs::symlink_metadata(store.root.join(LOCK_NAME))?;
    if fingerprint(&held)? != fingerprint(&named)? {
        return Err(SharedError::TargetChanged);
    }
    Ok(())
}
type OpenedRecord = (fs::File, u64, SharedAlphaRecord, Vec<u8>);

fn open_record(
    store: &HostStore,
    binding: &SharedBinding,
    limits: SurvivalLimits,
    sync: bool,
) -> Result<Option<OpenedRecord>, SharedError> {
    binding.validate(limits)?;
    let Some((file, bytes)) =
        checkpoint_io::open(&store.root, Namespace::SharedAlpha, bound(limits)?, sync)?
    else {
        return Ok(None);
    };
    let named = fs::symlink_metadata(store.root.join(TARGET))?;
    if fingerprint(&file.metadata()?)? != fingerprint(&named)? {
        return Err(SharedError::TargetChanged);
    }
    let (generation, body) = checkpoint_io::envelope(&bytes, Namespace::SharedAlpha)?;
    let record = decode_shared_alpha_record(body, limits)?;
    binding.check(&record, limits)?;
    Ok(Some((file, generation, record, bytes)))
}
fn load(
    store: &HostStore,
    binding: &SharedBinding,
    epoch: u64,
    limits: SurvivalLimits,
) -> Result<LoadedShared, SharedError> {
    let (file, generation, record, _) =
        open_record(store, binding, limits, true)?.ok_or(SharedError::Missing)?;
    if generation != epoch {
        return Err(SharedError::GenerationMismatch);
    }
    file.sync_all()?;
    let durability = directory_durability(&store.root);
    if durability != Durability::FileAndDirectorySynced {
        return Err(SharedError::DirectoryUnconfirmed);
    }
    Ok(LoadedShared {
        record,
        receipt: SharedReceipt {
            world_id: binding.world_id,
            report: CommitReport {
                generation,
                durability,
            },
        },
    })
}

#[cfg(all(test, unix))]
mod identity_source_tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    #[test]
    fn opened_file_and_replacement_have_distinct_identity() -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!(
            "ironleaf-shared-id-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir)?;
        let target = dir.join(TARGET);
        let old = dir.join("old");
        fs::write(&target, b"owned")?;
        let held = fs::File::open(&target)?;
        fs::rename(&target, &old)?;
        fs::write(&target, b"owned")?;
        let original =
            fingerprint(&held.metadata()?).map_err(|e| io::Error::other(format!("{e:?}")))?;
        let replacement = fingerprint(&fs::symlink_metadata(&target)?)
            .map_err(|e| io::Error::other(format!("{e:?}")))?;
        assert!(original != replacement);
        drop(held);
        fs::remove_file(target)?;
        fs::remove_file(old)?;
        fs::remove_dir(dir)
    }
}

#[cfg(test)]
type PathHook = Box<dyn FnOnce(&Path) -> io::Result<()>>;

#[cfg(test)]
thread_local! {
    static AFTER_OPEN_HOOK: std::cell::RefCell<Option<PathHook>> = std::cell::RefCell::new(None);
    static BEFORE_REREAD_HOOK: std::cell::RefCell<Option<PathHook>> = std::cell::RefCell::new(None);
}
#[cfg(test)]
fn test_after_open(root: &Path) -> io::Result<()> {
    AFTER_OPEN_HOOK.with(|slot| match slot.borrow_mut().take() {
        Some(hook) => hook(root),
        None => Ok(()),
    })
}

#[cfg(test)]
fn test_before_reread(root: &Path) -> io::Result<()> {
    BEFORE_REREAD_HOOK.with(|slot| match slot.borrow_mut().take() {
        Some(hook) => hook(root),
        None => Ok(()),
    })
}

#[cfg(all(test, unix))]
mod full_store_source_tests {
    use crate::{
        RecordLimits,
        actors::{ActorRecord, ActorRecordLimits, StoredActor, StoredStack, StoredToolWear},
        host::shared_alpha::{SharedBinding, SharedOpenInputs, SharedStore},
        playable::{IdentityEntry, MotionEntry, PlayableLimits, PlayableRecord},
        resources::StoredGroundState,
        shared_alpha_record::*,
    };
    use ironleaf_model::{BlockPos, BlockState, ChunkPos};
    use ironleaf_world::{ChunkSnapshot, LocalBlockPos, snapshot::SnapshotLimits};

    fn limits() -> SurvivalLimits {
        SurvivalLimits {
            maximum_bytes: 65536,
            maximum_ground_items: 16,
            maximum_tool_durability: 100,
            playable: PlayableLimits {
                maximum_bytes: 64000,
                maximum_identities: 2,
                world: SnapshotLimits {
                    maximum_bytes: 16000,
                    maximum_entries: 1024,
                },
                actors: ActorRecordLimits {
                    maximum_bytes: 4096,
                    maximum_actors: 2,
                    maximum_slots_per_actor: 42,
                    maximum_total_slots: 84,
                },
            },
        }
    }
    fn stack(item: u32, count: u32) -> StoredStack {
        StoredStack {
            item,
            count,
            wear: None,
        }
    }
    fn tool(item: u32, damage: u32, maximum: u32) -> StoredStack {
        StoredStack {
            item,
            count: 1,
            wear: Some(StoredToolWear { damage, maximum }),
        }
    }
    fn fixture() -> SharedAlphaRecord {
        let mut a = vec![None; 42];
        a[41] = Some(stack(103, 2));
        a[0] = Some(tool(106, 1, 11));
        let mut b = vec![None; 42];
        b[0] = Some(tool(107, 2, 19));
        let actor = |slot, inventory| StoredActor {
            slot,
            revision: 7,
            position: BlockPos { x: 0, y: 1, z: 0 },
            maximum_stack_count: 64,
            inventory,
        };
        let motion = |slot| MotionEntry {
            slot,
            revision: 7,
            position_bits: [0.5f64.to_bits(), 1f64.to_bits(), 0.5f64.to_bits()],
            vertical_velocity_bits: 0f64.to_bits(),
            jump_delay: 0,
            flags: 1,
        };
        let mut table = [None; 9];
        table[0] = Some(stack(102, 2));
        SharedAlphaRecord {
            playable: PlayableRecord {
                world_id: [5; 16],
                world: ChunkSnapshot {
                    position: ChunkPos { x: 0, z: 0 },
                    default_state: BlockState(0),
                    entries: vec![
                        (LocalBlockPos { x: 0, y: 0, z: 0 }, BlockState(11)),
                        (LocalBlockPos { x: 1, y: 0, z: 0 }, BlockState(12)),
                    ],
                },
                actors: ActorRecord {
                    entries: vec![actor(0, a), actor(1, b)],
                },
                identities: vec![
                    IdentityEntry {
                        key: [1; 16],
                        slot: 0,
                        revision: 7,
                    },
                    IdentityEntry {
                        key: [2; 16],
                        slot: 1,
                        revision: 7,
                    },
                ],
                motions: vec![motion(0), motion(1)],
                resources: None,
            },
            profile: SurvivalProfile {
                binding: [1; 16],
                items: [101, 102, 103, 104, 105, 106, 107],
                states: [0, 11, 12, 13, 14, 15].map(BlockState),
                tool_durability: [11, 19],
                stack_limit: 64,
                protected: vec![],
            },
            ledger: SurvivalLedger {
                revision: 4,
                source: MaterialUnits { wood: 24, stone: 4 },
                destroyed: MaterialUnits::default(),
                tools: [
                    ToolBudget {
                        issued: 1,
                        broken: 0,
                        issued_wear: 11,
                        spent_wear: 1,
                    },
                    ToolBudget {
                        issued: 1,
                        broken: 0,
                        issued_wear: 19,
                        spent_wear: 2,
                    },
                ],
            },
            table,
            table_owner: Some([1; 16]),
            ground: StoredGroundState {
                revision: 2,
                tick: 9,
                next_id: 1,
                entries: vec![],
            },
        }
    }

    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT: AtomicU64 = AtomicU64::new(1);
    fn fresh_dir() -> Result<PathBuf, String> {
        let path = std::env::temp_dir().join(format!(
            "ironleaf-shared-host-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).map_err(|e| e.to_string())?;
        Ok(path)
    }
    fn inputs(root: PathBuf) -> SharedOpenInputs {
        let record = fixture();
        SharedOpenInputs {
            root,
            protected_roots: vec![],
            host_limits: RecordLimits {
                maximum_bytes: 16000,
                maximum_entries: 1024,
            },
            record_limits: limits(),
            binding: SharedBinding {
                world_id: record.playable.world_id,
                identities: record.playable.identities.iter().map(|x| x.key).collect(),
                chunk: record.playable.world.position,
                profile: record.profile,
                source: record.ledger.source,
                protected_positions: vec![],
            },
        }
    }

    use super::{AFTER_OPEN_HOOK, BEFORE_REREAD_HOOK, Fault, SharedError};
    #[test]
    fn full_fresh_resume_target_replacement_refuses_and_retains_marker() -> Result<(), String> {
        let dir = fresh_dir()?;
        let mut store = SharedStore::open(inputs(dir.clone()), None)
            .map(|(store, _)| store)
            .map_err(|e| format!("{e:?}"))?;
        store
            .commit_shared(&fixture(), None, None)
            .map_err(|e| format!("{e:?}"))?;
        drop(store);
        fs::remove_file(dir.join(".ironleaf-writer.lock")).map_err(|e| e.to_string())?;
        AFTER_OPEN_HOOK.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(|root| {
                let target = root.join("shared-alpha.ilxf");
                let held = fs::File::open(&target)?;
                let bytes = fs::read(&target)?;
                fs::remove_file(&target)?;
                fs::write(&target, bytes)?;
                drop(held);
                Ok(())
            }))
        });
        let failure = SharedStore::open_resume(inputs(dir.clone()), 1)
            .err()
            .ok_or("replacement must refuse")?;
        assert!(matches!(&failure.error, SharedError::TargetChanged));
        assert!(failure.store.is_some());
        drop(failure);
        assert!(dir.join(".ironleaf-writer.lock").is_file());
        for name in [".ironleaf-writer.lock", "shared-alpha.ilxf"] {
            fs::remove_file(dir.join(name)).map_err(|e| e.to_string())?;
        }
        fs::remove_dir(dir).map_err(|e| e.to_string())?;
        Ok(())
    }
    #[test]
    fn full_store_faults_freeze_and_marker_survives_drop() -> Result<(), String> {
        for (index, fault) in [
            Fault::PartialTemp,
            Fault::RenameUncertain,
            Fault::Unconfirmed,
        ]
        .into_iter()
        .enumerate()
        {
            let dir = fresh_dir()?;
            let mut store = SharedStore::open(inputs(dir.clone()), None)
                .map(|(store, _)| store)
                .map_err(|e| format!("{e:?}"))?;
            let error = store
                .commit_inner(&fixture(), None, None, fault)
                .err()
                .ok_or("fault must refuse")?;
            match index {
                0 => assert!(matches!(error, SharedError::Host(_))),
                1 => assert!(matches!(error, SharedError::PublicationUncertain)),
                2 => assert!(matches!(error, SharedError::DirectoryUnconfirmed)),
                _ => return Err("unexpected fault index".into()),
            }
            assert_eq!(dir.join("shared-alpha.ilxf.tmp").is_file(), index != 2);
            assert_eq!(dir.join("shared-alpha.ilxf").is_file(), index == 2);
            assert!(matches!(
                store.commit_shared(&fixture(), None, None),
                Err(SharedError::Frozen)
            ));
            drop(store);
            assert!(dir.join(".ironleaf-writer.lock").is_file());
            for name in [
                ".ironleaf-writer.lock",
                "shared-alpha.ilxf",
                "shared-alpha.ilxf.tmp",
            ] {
                let path = dir.join(name);
                if path.exists() {
                    fs::remove_file(path).map_err(|e| e.to_string())?;
                }
            }
            fs::remove_dir(dir).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    #[test]
    fn full_store_same_inode_mutation_before_reread_refuses() -> Result<(), String> {
        use std::io::{Seek, SeekFrom, Write};
        let dir = fresh_dir()?;
        let mut store = SharedStore::open(inputs(dir.clone()), None)
            .map(|(store, _)| store)
            .map_err(|e| format!("{e:?}"))?;
        store
            .commit_shared(&fixture(), None, None)
            .map_err(|e| format!("{e:?}"))?;
        BEFORE_REREAD_HOOK.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(|root| {
                let mut file = fs::OpenOptions::new()
                    .write(true)
                    .open(root.join("shared-alpha.ilxf"))?;
                file.seek(SeekFrom::Start(13))?;
                file.write_all(b"X")?;
                file.flush()
            }))
        });
        assert!(matches!(
            store.commit_shared(&fixture(), Some(1), Some(&fixture())),
            Err(SharedError::TargetChanged)
        ));
        drop(store);
        assert!(dir.join(".ironleaf-writer.lock").is_file());
        fs::remove_file(dir.join(".ironleaf-writer.lock")).map_err(|e| e.to_string())?;
        fs::remove_file(dir.join("shared-alpha.ilxf")).map_err(|e| e.to_string())?;
        fs::remove_dir(dir).map_err(|e| e.to_string())?;
        Ok(())
    }
}
