//! Read-only preflight of the single combined-checkpoint root before writer open.
//! No lock acquisition, decode, sync, repair, cleanup or durable receipt occurs.

use crate::fresh_root::{FreshRootError, validate_root_path};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub enum ResumeRootError {
    Root(FreshRootError),
    MissingCheckpoint,
    WriterMarker,
    TemporaryArtifact,
    UnexpectedArtifact,
    UnsafeCheckpoint,
    Io(io::Error),
}
impl From<io::Error> for ResumeRootError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Observe an existing root containing exactly one regular `playable.ilpf`.
///
/// Run before `HostStore::open`, which creates its own writer marker. Existing
/// markers, temporary files, unknown files/directories and legacy Ironleaf saves
/// are preserved and refused. The caller must subsequently acquire the writer
/// lock, probe and strictly load the checkpoint with expected namespace/epoch.
/// File contents are not read here; malformed bytes require later strict refusal.
/// Trust, protected physical paths and mount-alias limits match fresh-root checks.
/// This observation reserves nothing; ancestors and contents must remain stable.
pub fn validate_resume_root(
    root: &Path,
    protected_roots: &[&Path],
) -> Result<PathBuf, ResumeRootError> {
    let root = validate_root_path(root, protected_roots).map_err(ResumeRootError::Root)?;
    let mut checkpoint = false;
    // Only one name is allowed. A second entry necessarily fails, bounding work
    // without recursively walking or reading any artifact.
    for entry in fs::read_dir(&root)? {
        let entry = entry?;
        let name = entry.file_name();
        if name == ".ironleaf-writer.lock" {
            return Err(ResumeRootError::WriterMarker);
        }
        if name == "playable.ilpf.tmp" {
            return Err(ResumeRootError::TemporaryArtifact);
        }
        if name != "playable.ilpf" {
            return Err(ResumeRootError::UnexpectedArtifact);
        }
        let metadata = fs::symlink_metadata(entry.path())?;
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(ResumeRootError::UnsafeCheckpoint);
        }
        checkpoint = true;
    }
    if !checkpoint {
        return Err(ResumeRootError::MissingCheckpoint);
    }
    Ok(root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Root(PathBuf);
    impl Root {
        fn new() -> io::Result<Self> {
            let parent = fs::canonicalize(std::env::temp_dir())?;
            for _ in 0..32 {
                let path = parent.join(format!(
                    "ironleaf-resume-root-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                match fs::create_dir(&path) {
                    Ok(()) => return Ok(Self(path)),
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                    Err(error) => return Err(error),
                }
            }
            Err(io::Error::other("synthetic root acquisition exhausted"))
        }
    }
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn resume_is_content_blind_and_does_not_create_a_lock() -> io::Result<()> {
        let root = Root::new()?;
        assert!(matches!(
            validate_resume_root(&root.0, &[]),
            Err(ResumeRootError::MissingCheckpoint)
        ));
        fs::write(root.0.join("playable.ilpf"), b"synthetic malformed bytes")?;
        assert_eq!(
            validate_resume_root(&root.0, &[]).ok(),
            Some(root.0.clone())
        );
        assert_eq!(fs::read_dir(&root.0)?.count(), 1);
        assert_eq!(
            fs::read(root.0.join("playable.ilpf"))?,
            b"synthetic malformed bytes"
        );
        assert!(matches!(
            crate::fresh_root::validate_fresh_root(&root.0, &[]),
            Err(FreshRootError::NotEmpty)
        ));
        Ok(())
    }

    #[test]
    fn leftovers_and_unknown_artifacts_are_preserved() -> io::Result<()> {
        for name in [
            ".ironleaf-writer.lock",
            "playable.ilpf.tmp",
            "unknown",
            "actors.ilaf",
            "chunk_0_0.ilcf",
        ] {
            let root = Root::new()?;
            fs::write(root.0.join("playable.ilpf"), b"target sentinel")?;
            fs::write(root.0.join(name), b"retained sentinel")?;
            let refused = validate_resume_root(&root.0, &[]);
            match name {
                ".ironleaf-writer.lock" => {
                    assert!(matches!(refused, Err(ResumeRootError::WriterMarker)))
                }
                "playable.ilpf.tmp" => {
                    assert!(matches!(refused, Err(ResumeRootError::TemporaryArtifact)))
                }
                _ => assert!(matches!(refused, Err(ResumeRootError::UnexpectedArtifact))),
            }
            assert_eq!(fs::read(root.0.join(name))?, b"retained sentinel");
            assert_eq!(fs::read(root.0.join("playable.ilpf"))?, b"target sentinel");
            assert_eq!(fs::read_dir(&root.0)?.count(), 2);
        }
        Ok(())
    }

    #[test]
    fn legacy_and_overlapping_roots_are_refused() -> io::Result<()> {
        let root = Root::new()?;
        fs::write(root.0.join("level.dat"), b"synthetic legacy")?;
        assert!(matches!(
            validate_resume_root(&root.0, &[]),
            Err(ResumeRootError::Root(FreshRootError::LegacyWorld))
        ));
        assert_eq!(fs::read(root.0.join("level.dat"))?, b"synthetic legacy");
        assert!(matches!(
            validate_resume_root(&root.0, &[&root.0]),
            Err(ResumeRootError::Root(FreshRootError::ProtectedOverlap))
        ));
        let child = root.0.join("not-created");
        assert!(matches!(
            validate_resume_root(&child, &[&root.0]),
            Err(ResumeRootError::Root(FreshRootError::ProtectedOverlap))
        ));
        assert!(matches!(
            validate_resume_root(&root.0, &[&child]),
            Err(ResumeRootError::Root(FreshRootError::ProtectedOverlap))
        ));
        assert!(!child.exists());
        let pumpkin = root.0.join("Pumpkin").join("not-created");
        assert!(matches!(
            validate_resume_root(&pumpkin, &[]),
            Err(ResumeRootError::Root(FreshRootError::PumpkinPath))
        ));
        assert!(!root.0.join("Pumpkin").exists());
        #[cfg(unix)]
        assert!(matches!(
            validate_resume_root(Path::new("/pumpkin"), &[]),
            Err(ResumeRootError::Root(FreshRootError::PumpkinPath))
        ));
        #[cfg(windows)]
        for path in [r"\pumpkin", "/pumpkin", r"C:pumpkin"] {
            assert!(matches!(
                validate_resume_root(Path::new(path), &[]),
                Err(ResumeRootError::Root(FreshRootError::InvalidPath))
            ));
        }
        Ok(())
    }

    #[test]
    fn unknown_directories_and_nonregular_targets_are_refused() -> io::Result<()> {
        let unknown = Root::new()?;
        fs::create_dir(unknown.0.join("unknown"))?;
        assert!(matches!(
            validate_resume_root(&unknown.0, &[]),
            Err(ResumeRootError::UnexpectedArtifact)
        ));
        assert!(unknown.0.join("unknown").is_dir());
        let root = Root::new()?;
        fs::create_dir(root.0.join("playable.ilpf"))?;
        assert!(matches!(
            validate_resume_root(&root.0, &[]),
            Err(ResumeRootError::UnsafeCheckpoint)
        ));
        assert!(root.0.join("playable.ilpf").is_dir());
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn root_ancestor_and_target_symlinks_are_refused() -> io::Result<()> {
        let root = Root::new()?;
        let real = root.0.join("real");
        fs::create_dir(&real)?;
        let child = real.join("child");
        fs::create_dir(&child)?;
        let alias = root.0.join("alias");
        std::os::unix::fs::symlink(&real, &alias)?;
        for path in [&alias, &alias.join("child")] {
            assert!(matches!(
                validate_resume_root(path, &[]),
                Err(ResumeRootError::Root(FreshRootError::Symlink))
            ));
        }
        let external = root.0.join("sentinel");
        fs::write(&external, b"unchanged")?;
        std::os::unix::fs::symlink(&external, child.join("playable.ilpf"))?;
        assert!(matches!(
            validate_resume_root(&child, &[]),
            Err(ResumeRootError::UnsafeCheckpoint)
        ));
        assert_eq!(fs::read(external)?, b"unchanged");
        Ok(())
    }
}
