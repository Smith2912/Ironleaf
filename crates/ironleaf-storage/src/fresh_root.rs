//! Read-only preflight for a separately provisioned, empty original world root.
//!
//! This is an observation, not a reservation, writer lock, mount qualification or
//! permission to initialize. Trusted ancestors and directory contents must remain
//! stable; callers must repeat preflight immediately before their separate write
//! boundary. No directories, locks or checkpoint files are created here.

use std::{
    fs, io,
    path::{Component, Path, PathBuf},
};

const MAXIMUM_PATH_BYTES: usize = 4096;
const MAXIMUM_COMPONENTS: usize = 128;
const MAXIMUM_PROTECTED_ROOTS: usize = 32;

#[derive(Debug)]
pub enum FreshRootError {
    InvalidPath,
    PathLimit,
    ProtectedRootLimit,
    PumpkinPath,
    ProtectedOverlap,
    Symlink,
    NotDirectory,
    LegacyWorld,
    NotEmpty,
    Io(io::Error),
}

impl From<io::Error> for FreshRootError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

// Validate without filesystem access. Component normalization intentionally treats
// redundant separators and '.' as aliases; '..' is refused rather than resolved.
fn checked_path(path: &Path) -> Result<PathBuf, FreshRootError> {
    if !path.is_absolute() {
        return Err(FreshRootError::InvalidPath);
    }
    if path.as_os_str().len() > MAXIMUM_PATH_BYTES {
        return Err(FreshRootError::PathLimit);
    }
    let mut result = PathBuf::new();
    for (index, component) in path.components().enumerate() {
        if index >= MAXIMUM_COMPONENTS {
            return Err(FreshRootError::PathLimit);
        }
        match component {
            Component::ParentDir => return Err(FreshRootError::InvalidPath),
            Component::CurDir => {}
            _ => result.push(component.as_os_str()),
        }
    }
    Ok(result)
}

/// Check an existing empty directory without reading file contents or changing it.
///
/// `protected_roots` are trusted absolute physical paths to old worlds, backup
/// roots and other storage that must not overlap in either direction. They are
/// checked lexically and never opened; callers must supply their actual physical
/// locations, including any mount aliases. Path checks cannot detect bind-mount
/// aliases or hostile concurrent replacement. Pumpkin-named components are
/// refused independently, including `/pumpkin`, before filesystem inspection.
/// Ancestor symlinks and recognizable Anvil world markers also fail closed.
pub fn validate_fresh_root(
    root: &Path,
    protected_roots: &[&Path],
) -> Result<PathBuf, FreshRootError> {
    let root = validate_root_path(root, protected_roots)?;
    if let Some(entry) = fs::read_dir(&root)?.next() {
        entry?;
        return Err(FreshRootError::NotEmpty);
    }
    Ok(root)
}

/// Shared read-only structural guard; this alone does not validate contents.
pub(crate) fn validate_root_path(
    root: &Path,
    protected_roots: &[&Path],
) -> Result<PathBuf, FreshRootError> {
    if protected_roots.len() > MAXIMUM_PROTECTED_ROOTS {
        return Err(FreshRootError::ProtectedRootLimit);
    }
    let root = checked_path(root)?;
    if root.components().any(|component| {
        component
            .as_os_str()
            .to_str()
            .is_some_and(|name| name.eq_ignore_ascii_case("pumpkin"))
    }) {
        return Err(FreshRootError::PumpkinPath);
    }
    for protected in protected_roots {
        let protected = checked_path(protected)?;
        if root.starts_with(&protected) || protected.starts_with(&root) {
            return Err(FreshRootError::ProtectedOverlap);
        }
    }
    // Inspect from the filesystem root down, so no child metadata lookup can
    // traverse an ancestor symlink before that ancestor has been rejected.
    let ancestors: Vec<_> = root.ancestors().collect();
    for ancestor in ancestors.iter().rev() {
        let metadata = fs::symlink_metadata(ancestor)?;
        if metadata.file_type().is_symlink() {
            return Err(FreshRootError::Symlink);
        }
        if !metadata.is_dir() {
            return Err(FreshRootError::NotDirectory);
        }
    }
    // Check markers only after every ancestor has passed the symlink guard.
    // Any marker type (including a symlink) signals a protected legacy layout.
    for ancestor in root.ancestors() {
        for name in ["level.dat", "level.dat_old", "region"] {
            match fs::symlink_metadata(ancestor.join(name)) {
                Ok(_) => return Err(FreshRootError::LegacyWorld),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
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
                    "ironleaf-fresh-root-{}-{}",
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
        fn child(&self, name: &str) -> io::Result<PathBuf> {
            let path = self.0.join(name);
            fs::create_dir(&path)?;
            Ok(path)
        }
    }
    impl Drop for Root {
        fn drop(&mut self) {
            // Only this fixture's exclusively acquired temporary child is removed.
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn empty_root_is_observed_without_creating_files() -> Result<(), Box<dyn std::error::Error>> {
        let fixture = Root::new()?;
        let fresh = fixture.child("fresh")?;
        let old = fixture.0.join("old-not-opened");
        assert_eq!(
            validate_fresh_root(&fresh, &[&old]).ok(),
            Some(fresh.clone())
        );
        assert_eq!(fs::read_dir(fresh)?.count(), 0);
        assert!(!old.exists());
        Ok(())
    }

    #[test]
    fn nonempty_roots_preserve_unknown_checkpoint_and_leftover_bytes()
    -> Result<(), Box<dyn std::error::Error>> {
        let fixture = Root::new()?;
        for name in [
            "unknown",
            "playable.ilpf",
            "playable.ilpf.tmp",
            ".ironleaf-writer.lock",
        ] {
            let fresh = fixture.child(name)?;
            let file = fresh.join(name);
            fs::write(&file, b"synthetic sentinel")?;
            assert!(matches!(
                validate_fresh_root(&fresh, &[]),
                Err(FreshRootError::NotEmpty)
            ));
            assert_eq!(fs::read(file)?, b"synthetic sentinel");
            assert_eq!(fs::read_dir(fresh)?.count(), 1);
        }
        Ok(())
    }

    #[test]
    fn legacy_markers_and_empty_children_are_refused() -> Result<(), Box<dyn std::error::Error>> {
        let fixture = Root::new()?;
        for name in ["level.dat", "level.dat_old", "region"] {
            let legacy = fixture.child(name)?;
            let child = legacy.join("empty-child");
            fs::create_dir(&child)?;
            let marker = legacy.join(name);
            fs::write(&marker, b"synthetic legacy")?;
            for candidate in [&legacy, &child] {
                assert!(matches!(
                    validate_fresh_root(candidate, &[]),
                    Err(FreshRootError::LegacyWorld)
                ));
            }
            assert_eq!(fs::read(marker)?, b"synthetic legacy");
            assert_eq!(fs::read_dir(child)?.count(), 0);
        }
        Ok(())
    }

    #[test]
    fn overlap_checks_use_components_and_run_before_filesystem_access()
    -> Result<(), Box<dyn std::error::Error>> {
        let fixture = Root::new()?;
        let fresh = fixture.child("world")?;
        let child = fresh.join("not-created");
        for (candidate, protected) in [(&fresh, &fresh), (&child, &fresh), (&fresh, &child)] {
            assert!(matches!(
                validate_fresh_root(candidate, &[protected]),
                Err(FreshRootError::ProtectedOverlap)
            ));
        }
        let sibling = fixture.0.join("world-backup");
        assert!(validate_fresh_root(&fresh, &[&sibling]).is_ok());
        assert_eq!(fs::read_dir(fresh)?.count(), 0);
        Ok(())
    }

    #[test]
    fn pumpkin_and_invalid_paths_are_refused_without_access() {
        // All expected lexical refusals must begin with a genuinely absolute
        // path; a root-relative Windows path is rejected even earlier.
        let absolute_root = Path::new(if cfg!(windows) { r"C:\" } else { "/" });
        assert!(absolute_root.is_absolute());
        for path in ["pumpkin", "pumpkin/new", "nonexistent/Pumpkin/new"] {
            let path = absolute_root.join(path);
            assert!(matches!(
                validate_fresh_root(&path, &[]),
                Err(FreshRootError::PumpkinPath)
            ));
        }
        for path in [
            PathBuf::from("relative"),
            absolute_root.join("safe/../pumpkin"),
        ] {
            assert!(matches!(
                validate_fresh_root(&path, &[]),
                Err(FreshRootError::InvalidPath)
            ));
        }
        #[cfg(windows)]
        for path in [r"\pumpkin", "/pumpkin", r"C:pumpkin"] {
            assert!(matches!(
                validate_fresh_root(Path::new(path), &[]),
                Err(FreshRootError::InvalidPath)
            ));
        }
        let too_long = absolute_root.join("x".repeat(MAXIMUM_PATH_BYTES));
        assert!(matches!(
            validate_fresh_root(&too_long, &[]),
            Err(FreshRootError::PathLimit)
        ));
        let too_deep = absolute_root.join("x/".repeat(MAXIMUM_COMPONENTS));
        assert!(matches!(
            validate_fresh_root(&too_deep, &[]),
            Err(FreshRootError::PathLimit)
        ));
        let protected = absolute_root.join("synthetic");
        let roots = [protected.as_path(); MAXIMUM_PROTECTED_ROOTS + 1];
        assert!(matches!(
            validate_fresh_root(&absolute_root.join("unused"), &roots),
            Err(FreshRootError::ProtectedRootLimit)
        ));
    }

    #[test]
    fn missing_and_regular_file_roots_are_refused() -> Result<(), Box<dyn std::error::Error>> {
        let fixture = Root::new()?;
        assert!(matches!(
            validate_fresh_root(&fixture.0.join("missing"), &[]),
            Err(FreshRootError::Io(_))
        ));
        let file = fixture.0.join("file");
        fs::write(&file, b"unchanged")?;
        assert!(matches!(
            validate_fresh_root(&file, &[]),
            Err(FreshRootError::NotDirectory)
        ));
        assert_eq!(fs::read(file)?, b"unchanged");
        Ok(())
    }

    #[test]
    fn directories_and_invalid_protection_do_not_permit_initialization()
    -> Result<(), Box<dyn std::error::Error>> {
        let fixture = Root::new()?;
        let fresh = fixture.child("fresh")?;
        assert!(matches!(
            validate_fresh_root(&fresh, &[Path::new("relative-protection")]),
            Err(FreshRootError::InvalidPath)
        ));
        fs::create_dir(fresh.join("unknown-directory"))?;
        assert!(matches!(
            validate_fresh_root(&fresh, &[]),
            Err(FreshRootError::NotEmpty)
        ));
        let legacy = fixture.child("legacy")?;
        fs::create_dir(legacy.join("region"))?;
        let empty = legacy.join("empty");
        fs::create_dir(&empty)?;
        assert!(matches!(
            validate_fresh_root(&empty, &[]),
            Err(FreshRootError::LegacyWorld)
        ));
        assert_eq!(fs::read_dir(empty)?.count(), 0);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn direct_and_ancestor_symlinks_cannot_hide_a_world() -> Result<(), Box<dyn std::error::Error>>
    {
        let fixture = Root::new()?;
        let real = fixture.child("real")?;
        let child = real.join("child");
        fs::create_dir(&child)?;
        let link = fixture.0.join("alias");
        std::os::unix::fs::symlink(&real, &link)?;
        assert!(matches!(
            validate_fresh_root(&link, &[]),
            Err(FreshRootError::Symlink)
        ));
        assert!(matches!(
            validate_fresh_root(&link.join("child"), &[]),
            Err(FreshRootError::Symlink)
        ));
        assert!(matches!(
            validate_fresh_root(&link.join("missing"), &[]),
            Err(FreshRootError::Symlink)
        ));
        assert_eq!(fs::read_dir(child)?.count(), 0);
        Ok(())
    }
}
