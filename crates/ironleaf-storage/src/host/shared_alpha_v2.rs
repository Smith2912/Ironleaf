//! Isolated v2 owner under the existing SharedAlpha root/marker namespace.
//! This is a new capability; it never upgrades or rewrites v1 records.
use super::*;
use crate::shared_alpha_v2::{
    AlphaV2Error, AlphaWorldPolicyV2, SharedAlphaRecordV2, decode_v2, encode_v2, validate_v2,
};

#[derive(Debug)]
pub enum SharedV2Error {
    Shared(SharedError),
    Codec(AlphaV2Error),
    PolicyMismatch,
}
impl From<SharedError> for SharedV2Error {
    fn from(value: SharedError) -> Self {
        Self::Shared(value)
    }
}
impl From<AlphaV2Error> for SharedV2Error {
    fn from(value: AlphaV2Error) -> Self {
        Self::Codec(value)
    }
}
#[derive(Debug)]
pub struct SharedV2Inputs {
    pub shared: SharedOpenInputs,
    pub policy: AlphaWorldPolicyV2,
}
#[derive(Debug)]
pub struct SharedV2OpenFailure {
    pub inputs: SharedV2Inputs,
    pub store: Option<HostStore>,
    pub error: SharedV2Error,
}
#[derive(Debug)]
pub struct SharedV2WriteFailure {
    pub proposed: SharedAlphaRecordV2,
    pub error: SharedV2Error,
}
#[derive(Debug)]
#[must_use]
pub struct SharedV2FreshFailure {
    owner: V2Store,
    proposed: SharedAlphaRecordV2,
    error: SharedV2Error,
}
impl SharedV2FreshFailure {
    pub fn error(&self) -> &SharedV2Error {
        &self.error
    }
    pub fn proposed(&self) -> &SharedAlphaRecordV2 {
        &self.proposed
    }
}
impl Drop for SharedV2FreshFailure {
    fn drop(&mut self) {
        self.owner.store.retain_reconciliation_marker();
    }
}
#[derive(Debug)]
struct V2Store {
    store: HostStore,
    inputs: SharedV2Inputs,
    generation: Option<u64>,
    frozen: bool,
}
impl Drop for V2Store {
    fn drop(&mut self) {
        self.store.retain_reconciliation_marker();
    }
}
#[derive(Debug)]
#[must_use]
pub struct FreshSharedV2 {
    owner: V2Store,
}
#[derive(Debug)]
#[must_use]
pub struct ResumeBundleV2 {
    owner: V2Store,
    record: SharedAlphaRecordV2,
    receipt: SharedReceipt,
}

fn check(inputs: &SharedV2Inputs, record: &SharedAlphaRecordV2) -> Result<(), SharedV2Error> {
    inputs.policy.validate()?;
    validate_v2(record, inputs.shared.record_limits)?;
    if record.policy != inputs.policy {
        return Err(SharedV2Error::PolicyMismatch);
    }
    inputs
        .shared
        .binding
        .check(&record.record, inputs.shared.record_limits)?;
    Ok(())
}
type V2Opened = (fs::File, u64, SharedAlphaRecordV2, Vec<u8>);
// The returned store and optional loaded record stay together by move.
type V2Loaded = Option<(SharedAlphaRecordV2, SharedReceipt)>;
type V2OpenResult = Result<(V2Store, V2Loaded), Box<SharedV2OpenFailure>>;
fn read_open(
    root: &Path,
    inputs: &SharedV2Inputs,
    sync: bool,
) -> Result<Option<V2Opened>, SharedV2Error> {
    let Some((file, bytes)) = checkpoint_io::open(
        root,
        Namespace::SharedAlpha,
        bound(inputs.shared.record_limits)?,
        sync,
    )
    .map_err(SharedError::from)?
    else {
        return Ok(None);
    };
    let named = fs::symlink_metadata(root.join(TARGET)).map_err(SharedError::from)?;
    if fingerprint(&file.metadata().map_err(SharedError::from)?)? != fingerprint(&named)? {
        return Err(SharedError::TargetChanged.into());
    }
    let (generation, body) =
        checkpoint_io::envelope(&bytes, Namespace::SharedAlpha).map_err(SharedError::from)?;
    let record = decode_v2(body, inputs.shared.record_limits)?;
    check(inputs, &record)?;
    Ok(Some((file, generation, record, bytes)))
}
impl V2Store {
    fn open(inputs: SharedV2Inputs, epoch: Option<u64>) -> V2OpenResult {
        let pre = (|| -> Result<_, SharedV2Error> {
            supported_host()?;
            inputs.policy.validate()?;
            inputs
                .shared
                .binding
                .validate(inputs.shared.record_limits)?;
            if inputs.policy.world_id != inputs.shared.binding.world_id
                || inputs.shared.protected_roots.len() > 32
                || epoch == Some(0)
            {
                return Err(SharedError::InvalidBinding.into());
            }
            let roots: Vec<&Path> = inputs
                .shared
                .protected_roots
                .iter()
                .map(PathBuf::as_path)
                .collect();
            let root = if epoch.is_some() {
                validate_root_path(&inputs.shared.root, &roots)
            } else {
                validate_fresh_root(&inputs.shared.root, &roots)
            }
            .map_err(|_| SharedError::Root)?;
            let before = inspect(&root, false, epoch.is_some())?;
            // Refuse absent/v1/mismatched record before HostStore creates a marker.
            let preflight_bytes = if let Some(expected) = epoch {
                let (_, actual, _, bytes) =
                    read_open(&root, &inputs, false)?.ok_or(SharedError::Missing)?;
                if actual != expected {
                    return Err(SharedError::GenerationMismatch.into());
                }
                Some(bytes)
            } else {
                None
            };
            Ok((root, before, preflight_bytes))
        })();
        let (root, before, preflight_bytes) = match pre {
            Ok(value) => value,
            Err(error) => {
                return Err(Box::new(SharedV2OpenFailure {
                    inputs,
                    store: None,
                    error,
                }));
            }
        };
        let mut store = match HostStore::open(&root, inputs.shared.host_limits) {
            Ok(value) => value,
            Err(error) => {
                return Err(Box::new(SharedV2OpenFailure {
                    inputs,
                    store: None,
                    error: SharedError::from(error).into(),
                }));
            }
        };
        let checked = (|| -> Result<_, SharedV2Error> {
            if inspect(&root, true, epoch.is_some())? != before {
                return Err(SharedError::TargetChanged.into());
            }
            verify_marker(&store)?;
            let loaded = if let Some(expected) = epoch {
                let (file, generation, record, bytes) =
                    read_open(&root, &inputs, true)?.ok_or(SharedError::Missing)?;
                if generation != expected {
                    return Err(SharedError::GenerationMismatch.into());
                }
                if preflight_bytes.as_ref() != Some(&bytes) {
                    return Err(SharedError::TargetChanged.into());
                }
                file.sync_all().map_err(SharedError::from)?;
                let durability = directory_durability(&root);
                if durability != Durability::FileAndDirectorySynced {
                    return Err(SharedError::DirectoryUnconfirmed.into());
                }
                if inspect(&root, true, true)? != before {
                    return Err(SharedError::TargetChanged.into());
                }
                verify_marker(&store)?;
                Some((
                    record,
                    SharedReceipt {
                        world_id: inputs.shared.binding.world_id,
                        report: CommitReport {
                            generation,
                            durability,
                        },
                    },
                ))
            } else {
                None
            };
            Ok(loaded)
        })();
        match checked {
            Ok(loaded) => {
                store.retain_reconciliation_marker();
                Ok((
                    Self {
                        store,
                        inputs,
                        generation: epoch,
                        frozen: false,
                    },
                    loaded,
                ))
            }
            Err(error) => {
                store.retain_reconciliation_marker();
                Err(Box::new(SharedV2OpenFailure {
                    inputs,
                    store: Some(store),
                    error,
                }))
            }
        }
    }
    fn commit(
        &mut self,
        record: &SharedAlphaRecordV2,
        expected: Option<u64>,
        retained: Option<&SharedAlphaRecordV2>,
    ) -> Result<SharedReceipt, SharedV2Error> {
        if self.frozen {
            return Err(SharedError::Frozen.into());
        }
        let outcome = (|| -> Result<_, SharedV2Error> {
            check(&self.inputs, record)?;
            if self.generation != expected {
                return Err(SharedError::GenerationMismatch.into());
            }
            verify_marker(&self.store)?;
            inspect(&self.store.root, true, expected.is_some())?;
            let mut current = read_open(&self.store.root, &self.inputs, false)?;
            let actual = current.as_ref().map(|(_, generation, _, _)| *generation);
            if actual != expected {
                return Err(SharedError::GenerationMismatch.into());
            }
            // A matching generation alone cannot prove the checkpoint is the
            // record this owner retained. Refuse a valid same-generation rewrite.
            if current.as_ref().map(|(_, _, record, _)| record) != retained {
                return Err(SharedError::TargetChanged.into());
            }
            let identity = current
                .as_ref()
                .map(|(file, _, _, _)| {
                    file.metadata()
                        .map_err(SharedError::from)
                        .and_then(|m| fingerprint(&m))
                })
                .transpose()?;
            let generation = actual
                .unwrap_or(0)
                .checked_add(1)
                .ok_or(SharedError::InvalidGeneration)?;
            let body = encode_v2(record, self.inputs.shared.record_limits)?;
            verify_marker(&self.store)?;
            if inspect(&self.store.root, true, expected.is_some())? != identity {
                return Err(SharedError::TargetChanged.into());
            }
            if let Some((file, _, _, original)) = current.as_mut() {
                let observed = checkpoint_io::reread(
                    file,
                    bound(self.inputs.shared.record_limits)?,
                    Namespace::SharedAlpha,
                )
                .map_err(SharedError::from)?;
                if observed.as_slice() != original.as_slice() {
                    return Err(SharedError::TargetChanged.into());
                }
                verify_marker(&self.store)?;
                if inspect(&self.store.root, true, true)? != identity {
                    return Err(SharedError::TargetChanged.into());
                }
            }
            self.store.retain_reconciliation_marker();
            let report = checkpoint_io::publish(
                &self.store.root,
                Namespace::SharedAlpha,
                generation,
                &body,
                Fault::None,
            )
            .map_err(SharedError::from)?;
            if report.durability != Durability::FileAndDirectorySynced {
                return Err(SharedError::DirectoryUnconfirmed.into());
            }
            inspect(&self.store.root, true, true)?;
            verify_marker(&self.store)?;
            let (_, published_generation, published, _) =
                read_open(&self.store.root, &self.inputs, false)?.ok_or(SharedError::Missing)?;
            if published_generation != generation || &published != record {
                return Err(SharedError::TargetChanged.into());
            }
            Ok(SharedReceipt {
                world_id: self.inputs.shared.binding.world_id,
                report,
            })
        })();
        match outcome {
            Ok(receipt) => {
                self.generation = Some(receipt.generation());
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

pub fn open_fresh_v2(inputs: SharedV2Inputs) -> Result<FreshSharedV2, Box<SharedV2OpenFailure>> {
    V2Store::open(inputs, None).map(|(owner, _)| FreshSharedV2 { owner })
}
#[derive(Debug)]
#[must_use]
pub struct SharedV2ResumeFailure {
    open: Option<Box<SharedV2OpenFailure>>,
    missing_owner: Option<V2Store>,
}
impl SharedV2ResumeFailure {
    pub fn open_error(&self) -> Option<&SharedV2OpenFailure> {
        self.open.as_deref()
    }
    pub fn missing_record(&self) -> bool {
        self.missing_owner.is_some()
    }
}
pub fn open_resume_v2(
    inputs: SharedV2Inputs,
    epoch: u64,
) -> Result<ResumeBundleV2, Box<SharedV2ResumeFailure>> {
    let (owner, loaded) = V2Store::open(inputs, Some(epoch)).map_err(|error| {
        Box::new(SharedV2ResumeFailure {
            open: Some(error),
            missing_owner: None,
        })
    })?;
    match loaded {
        Some((record, receipt)) => Ok(ResumeBundleV2 {
            owner,
            record,
            receipt,
        }),
        None => Err(Box::new(SharedV2ResumeFailure {
            open: None,
            missing_owner: Some(owner),
        })),
    }
}
impl FreshSharedV2 {
    pub fn initialize(
        mut self,
        proposed: SharedAlphaRecordV2,
    ) -> Result<ResumeBundleV2, Box<SharedV2FreshFailure>> {
        match self.owner.commit(&proposed, None, None) {
            Ok(receipt) => Ok(ResumeBundleV2 {
                owner: self.owner,
                record: proposed,
                receipt,
            }),
            Err(error) => Err(Box::new(SharedV2FreshFailure {
                owner: self.owner,
                proposed,
                error,
            })),
        }
    }
}
impl ResumeBundleV2 {
    pub fn record(&self) -> &SharedAlphaRecordV2 {
        &self.record
    }
    pub fn generation(&self) -> u64 {
        self.receipt.generation()
    }
    /// Sample this retained owner's current state and named checkpoint.
    /// Success means the owner was not frozen, its in-memory generation and
    /// receipt agreed, the exact writer marker was observed, and the bounded
    /// named V2 record matched this bundle during this check. This is not a
    /// durability, future availability, exclusive-access, native or readiness
    /// guarantee; filesystem state can change immediately after observation.
    /// Failure returns the actual error without altering this bundle or its marker.
    pub fn observe_current(&self) -> Result<(), SharedV2Error> {
        if self.owner.frozen {
            return Err(SharedError::Frozen.into());
        }
        let expected = self.receipt.generation();
        if self.owner.generation != Some(expected) {
            return Err(SharedError::GenerationMismatch.into());
        }
        verify_marker(&self.owner.store)?;
        let before = inspect(&self.owner.store.root, true, true)?;
        let (mut file, generation, record, original) =
            read_open(&self.owner.store.root, &self.owner.inputs, false)?
                .ok_or(SharedError::Missing)?;
        if generation != expected || record != self.record {
            return Err(SharedError::TargetChanged.into());
        }
        let observed = checkpoint_io::reread(
            &mut file,
            bound(self.owner.inputs.shared.record_limits)?,
            Namespace::SharedAlpha,
        )
        .map_err(SharedError::from)?;
        if observed != original || inspect(&self.owner.store.root, true, true)? != before {
            return Err(SharedError::TargetChanged.into());
        }
        verify_marker(&self.owner.store)?;
        Ok(())
    }
    /// Low-level bound storage only. A live owner must derive proposals under
    /// its own authority; this does not authenticate or authorize actions.
    pub fn persist(
        &mut self,
        proposed: SharedAlphaRecordV2,
        expected: u64,
    ) -> Result<SharedReceipt, Box<SharedV2WriteFailure>> {
        match self
            .owner
            .commit(&proposed, Some(expected), Some(&self.record))
        {
            Ok(receipt) => {
                self.record = proposed;
                self.receipt = SharedReceipt {
                    world_id: receipt.world_id,
                    report: receipt.report,
                };
                Ok(receipt)
            }
            Err(error) => Err(Box::new(SharedV2WriteFailure { proposed, error })),
        }
    }
}
