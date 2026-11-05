//! Private bounded IO shared by two closed checkpoint namespaces.
//! Codec/binding policy stays in typed wrappers; no public raw store dispatch.
#[cfg(test)]
use super::Durability;
use super::{CommitReport, HostError, IoStage, check_file_bound, directory_durability, io_error};
use std::{
    fs::{self, File, Metadata, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::Path,
};
pub(super) const HEADER: usize = 13;
const ATTEMPTS: usize = 128;
#[derive(Clone, Copy)]
pub(super) enum Namespace {
    Playable,
    Survival,
    SharedAlpha,
}
impl Namespace {
    fn magic(self) -> &'static [u8; 5] {
        match self {
            Self::Playable => b"ILPF\x01",
            Self::Survival => b"ILSF\x01",
            Self::SharedAlpha => b"ILXF\x01",
        }
    }
    fn target(self) -> &'static str {
        match self {
            Self::Playable => "playable.ilpf",
            Self::Survival => "survival.ilpf",
            Self::SharedAlpha => "shared-alpha.ilxf",
        }
    }
    fn temporary(self) -> &'static str {
        match self {
            Self::Playable => "playable.ilpf.tmp",
            Self::Survival => "survival.ilpf.tmp",
            Self::SharedAlpha => "shared-alpha.ilxf.tmp",
        }
    }
}
#[derive(Debug)]
pub(super) enum CheckpointError {
    Host(HostError),
    InvalidGeneration,
    AttemptLimit,
    OutcomeUncertain(io::Error),
}
impl From<HostError> for CheckpointError {
    fn from(e: HostError) -> Self {
        Self::Host(e)
    }
}
pub(super) enum Fault {
    None,
    #[cfg(test)]
    PartialTemp,
    #[cfg(test)]
    BeforeRename,
    #[cfg(test)]
    Unconfirmed,
    #[cfg(test)]
    RenameUncertain,
}
fn extra_metadata(namespace: Namespace, metadata: &Metadata) -> Result<(), CheckpointError> {
    if matches!(namespace, Namespace::Survival | Namespace::SharedAlpha) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if metadata.nlink() != 1 {
                return Err(HostError::UnsafePath.into());
            }
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 {
                return Err(HostError::UnsafePath.into());
            }
        }
        let _ = metadata;
    }
    Ok(())
}
fn absent_temp(path: &Path) -> Result<(), CheckpointError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
            Err(HostError::UnsafePath.into())
        }
        Ok(_) => Err(HostError::TempExists.into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(io_error(IoStage::TempMetadata, error).into()),
    }
}
fn read_opened(
    file: &mut File,
    maximum: usize,
    namespace: Namespace,
) -> Result<Vec<u8>, CheckpointError> {
    let metadata = file
        .metadata()
        .map_err(|e| io_error(IoStage::OpenedMetadata, e))?;
    check_file_bound(&metadata, maximum - 1)?;
    extra_metadata(namespace, &metadata)?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(maximum)
        .map_err(|_| HostError::AllocationCapacity)?;
    bytes.resize(maximum, 0);
    let mut used = 0;
    for _ in 0..ATTEMPTS {
        match file.read(&mut bytes[used..]) {
            Ok(0) => {
                bytes.truncate(used);
                return Ok(bytes);
            }
            Ok(count) => {
                used += count;
                if used == maximum {
                    return Err(HostError::FileLimit.into());
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(io_error(IoStage::TargetRead, e).into()),
        }
    }
    Err(CheckpointError::AttemptLimit)
}

/// Re-read the same already-open descriptor with the original byte ceiling.
/// This detects same-inode content changes observed at the recheck point; it is
/// not an atomic guarantee against writes after the recheck or hostile ancestry.
pub(super) fn reread(
    file: &mut File,
    maximum: usize,
    namespace: Namespace,
) -> Result<Vec<u8>, CheckpointError> {
    file.seek(SeekFrom::Start(0))
        .map_err(|e| io_error(IoStage::TargetRead, e))?;
    read_opened(file, maximum, namespace)
}

pub(super) fn envelope(
    bytes: &[u8],
    namespace: Namespace,
) -> Result<(u64, &[u8]), CheckpointError> {
    if bytes.len() < HEADER {
        return Err(HostError::Envelope(super::EnvelopeError::Truncated).into());
    }
    if &bytes[..5] != namespace.magic() {
        return Err(HostError::Envelope(super::EnvelopeError::InvalidMagic).into());
    }
    let mut epoch = [0; 8];
    epoch.copy_from_slice(&bytes[5..HEADER]);
    let generation = u64::from_be_bytes(epoch);
    if generation == 0 {
        return Err(CheckpointError::InvalidGeneration);
    }
    Ok((generation, &bytes[HEADER..]))
}
pub(super) fn open(
    root: &Path,
    namespace: Namespace,
    maximum: usize,
    _for_sync: bool,
) -> Result<Option<(File, Vec<u8>)>, CheckpointError> {
    absent_temp(&root.join(namespace.temporary()))?;
    let target = root.join(namespace.target());
    let metadata = match fs::symlink_metadata(&target) {
        Ok(metadata) => metadata,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io_error(IoStage::TargetMetadata, e).into()),
    };
    check_file_bound(&metadata, maximum - 1)?;
    extra_metadata(namespace, &metadata)?;
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    options.write(_for_sync);
    let mut file = options
        .open(target)
        .map_err(|e| io_error(IoStage::TargetOpen, e))?;
    let bytes = read_opened(&mut file, maximum, namespace)?;
    Ok(Some((file, bytes)))
}
pub(super) fn publish(
    root: &Path,
    namespace: Namespace,
    generation: u64,
    body: &[u8],
    fault: Fault,
) -> Result<CommitReport, CheckpointError> {
    let mut output = Vec::new();
    output
        .try_reserve_exact(body.len() + HEADER)
        .map_err(|_| HostError::AllocationCapacity)?;
    output.extend_from_slice(namespace.magic());
    output.extend_from_slice(&generation.to_be_bytes());
    output.extend_from_slice(body);
    let temporary = root.join(namespace.temporary());
    absent_temp(&temporary)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(|e| io_error(IoStage::TempCreate, e))?;
    #[cfg(test)]
    if matches!(fault, Fault::PartialTemp) {
        file.write_all(&output[..5])
            .map_err(|e| io_error(IoStage::TempWrite, e))?;
        return Err(io_error(
            IoStage::TempWrite,
            io::Error::other("injected partial write"),
        )
        .into());
    }
    let mut written = 0;
    for _ in 0..ATTEMPTS {
        match file.write(&output[written..]) {
            Ok(0) => {
                return Err(io_error(
                    IoStage::TempWrite,
                    io::Error::from(io::ErrorKind::WriteZero),
                )
                .into());
            }
            Ok(count) => {
                written += count;
                if written == output.len() {
                    break;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(io_error(IoStage::TempWrite, e).into()),
        }
    }
    if written != output.len() {
        return Err(CheckpointError::AttemptLimit);
    }
    file.flush().map_err(|e| io_error(IoStage::TempFlush, e))?;
    file.sync_all()
        .map_err(|e| io_error(IoStage::TempSync, e))?;
    drop(file);
    #[cfg(test)]
    if matches!(fault, Fault::BeforeRename) {
        return Err(io_error(
            IoStage::TempSync,
            io::Error::other("injected before rename"),
        )
        .into());
    }
    // Private simulation of an indeterminate rename result. This injected
    // path proves refusal and performs no rename or real FS ambiguity.
    #[cfg(test)]
    if matches!(fault, Fault::RenameUncertain) {
        return Err(CheckpointError::OutcomeUncertain(io::Error::other(
            "simulated uncertain rename result",
        )));
    }
    fs::rename(&temporary, root.join(namespace.target()))
        .map_err(CheckpointError::OutcomeUncertain)?;
    let durability = directory_durability(root);
    #[cfg(test)]
    let durability = if matches!(fault, Fault::Unconfirmed) {
        Durability::DirectoryUnconfirmed
    } else {
        durability
    };
    #[cfg(not(test))]
    let _ = fault;
    Ok(CommitReport {
        generation,
        durability,
    })
}

#[cfg(all(test, unix))]
mod shared_alpha_source_tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    fn root() -> io::Result<std::path::PathBuf> {
        let p = std::env::temp_dir().join(format!(
            "ironleaf-shared-io-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&p)?;
        Ok(p)
    }
    #[test]
    fn same_open_inode_reread_observes_content_change() -> io::Result<()> {
        let dir = root()?;
        let target = dir.join("shared-alpha.ilxf");
        fs::write(&target, b"old")?;
        let mut held = File::open(&target)?;
        let before = reread(&mut held, 32, Namespace::SharedAlpha)
            .map_err(|e| io::Error::other(format!("{e:?}")))?;
        fs::write(&target, b"new")?;
        let after = reread(&mut held, 32, Namespace::SharedAlpha)
            .map_err(|e| io::Error::other(format!("{e:?}")))?;
        assert_ne!(before, after);
        drop(held);
        fs::remove_file(target)?;
        fs::remove_dir(dir)
    }
    #[test]
    fn uncertain_rename_never_publishes_and_retains_temp() -> io::Result<()> {
        let dir = root()?;
        assert!(matches!(
            publish(
                &dir,
                Namespace::SharedAlpha,
                1,
                b"body",
                Fault::RenameUncertain
            ),
            Err(CheckpointError::OutcomeUncertain(_))
        ));
        assert!(!dir.join("shared-alpha.ilxf").exists());
        assert!(dir.join("shared-alpha.ilxf.tmp").is_file());
        fs::remove_file(dir.join("shared-alpha.ilxf.tmp"))?;
        fs::remove_dir(dir)
    }
    #[test]
    fn unconfirmed_directory_sync_is_not_durable_receipt() -> io::Result<()> {
        let dir = root()?;
        let report = publish(&dir, Namespace::SharedAlpha, 1, b"body", Fault::Unconfirmed)
            .map_err(|e| io::Error::other(format!("{e:?}")))?;
        assert_eq!(report.durability, Durability::DirectoryUnconfirmed);
        fs::remove_file(dir.join("shared-alpha.ilxf"))?;
        fs::remove_dir(dir)
    }
}
