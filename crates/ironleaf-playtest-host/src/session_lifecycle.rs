//! Pure opt-in lifecycle configuration. No environment, filesystem, listener,
//! process, authentication or durability effects occur in this module.
use std::{
    ffi::OsString,
    fmt,
    num::NonZeroU64,
    path::{Component, Path, PathBuf},
};

pub const ROOT_ENV: &str = "IRONLEAF_SESSION_ROOT";
pub const EPOCH_ENV: &str = "IRONLEAF_SESSION_EPOCH";
pub const REGION_SAVE_DIR_ENV: &str = "IRONLEAF_REGION_SAVE_DIR";
pub const MAXIMUM_ROOT_BYTES: usize = 4096;
pub const MAXIMUM_EPOCH_BYTES: usize = 20;

/// Fixed, redacted categories: errors never retain configuration values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleConfigError {
    IncompletePair,
    RootLength,
    RootAbsolute,
    RootTraversal,
    RootProtected,
    RootComponent,
    EpochEncoding,
    EpochLength,
    EpochSyntax,
    EpochOverflow,
    SaveWhileDisabled,
    SavedGenerationMismatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionEpoch {
    Fresh,
    Exact(NonZeroU64),
}

impl SessionEpoch {
    /// Only `fresh` or canonical nonzero ASCII decimal is accepted.
    pub fn parse(value: &str) -> Result<Self, LifecycleConfigError> {
        if value.len() > MAXIMUM_EPOCH_BYTES {
            return Err(LifecycleConfigError::EpochLength);
        }
        if value == "fresh" {
            return Ok(Self::Fresh);
        }
        if value.is_empty()
            || value.starts_with('0')
            || !value.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err(LifecycleConfigError::EpochSyntax);
        }
        let number = value
            .parse::<u64>()
            .map_err(|_| LifecycleConfigError::EpochOverflow)?;
        Self::exact(number)
    }

    pub fn exact(value: u64) -> Result<Self, LifecycleConfigError> {
        NonZeroU64::new(value)
            .map(Self::Exact)
            .ok_or(LifecycleConfigError::EpochSyntax)
    }

    /// Expected current file generation; `None` means explicitly fresh.
    pub fn expected_generation(self) -> Option<u64> {
        match self {
            Self::Fresh => None,
            Self::Exact(epoch) => Some(epoch.get()),
        }
    }

    /// Candidate next generation only. Calling this is not a save receipt.
    pub fn next(self) -> Result<Self, LifecycleConfigError> {
        match self {
            Self::Fresh => Ok(Self::Exact(NonZeroU64::MIN)),
            Self::Exact(epoch) => epoch
                .get()
                .checked_add(1)
                .ok_or(LifecycleConfigError::EpochOverflow)
                .and_then(Self::exact),
        }
    }
}

impl fmt::Display for SessionEpoch {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fresh => formatter.write_str("fresh"),
            Self::Exact(epoch) => write!(formatter, "{epoch}"),
        }
    }
}

impl std::str::FromStr for SessionEpoch {
    type Err = LifecycleConfigError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

#[derive(Clone, PartialEq, Eq)]
pub enum SessionPersistence {
    Disabled,
    Enabled { root: PathBuf, epoch: SessionEpoch },
}

impl fmt::Debug for SessionPersistence {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Disabled => formatter.write_str("SessionPersistence::Disabled"),
            Self::Enabled { .. } => formatter
                .write_str("SessionPersistence::Enabled { root: [redacted], epoch: [redacted] }"),
        }
    }
}

impl SessionPersistence {
    /// Values are explicit inputs. Both absent is the only disabled form.
    /// Lexical checks establish no ownership, canonical path or filesystem grant;
    /// SessionStore::open remains responsible for actual root validation.
    pub fn from_pair(
        root: Option<OsString>,
        epoch: Option<OsString>,
    ) -> Result<Self, LifecycleConfigError> {
        let (root, epoch) = match (root, epoch) {
            (None, None) => return Ok(Self::Disabled),
            (Some(root), Some(epoch)) => (root, epoch),
            _ => return Err(LifecycleConfigError::IncompletePair),
        };
        let root = PathBuf::from(root);
        validate_root(&root)?;
        if epoch.len() > MAXIMUM_EPOCH_BYTES {
            return Err(LifecycleConfigError::EpochLength);
        }
        let epoch = epoch.to_str().ok_or(LifecycleConfigError::EpochEncoding)?;
        Ok(Self::Enabled {
            root,
            epoch: SessionEpoch::parse(epoch)?,
        })
    }

    pub fn root(&self) -> Option<&Path> {
        match self {
            Self::Disabled => None,
            Self::Enabled { root, .. } => Some(root),
        }
    }

    pub fn epoch(&self) -> Option<SessionEpoch> {
        match self {
            Self::Disabled => None,
            Self::Enabled { epoch, .. } => Some(*epoch),
        }
    }

    /// Read-only configuration may name the final representable epoch, but an
    /// attempt that can mutate state requires a generation for its next save.
    /// This check performs no storage access or durability/identity assertion.
    pub fn require_writable_epoch(&self) -> Result<(), LifecycleConfigError> {
        match self {
            Self::Disabled => Ok(()),
            Self::Enabled { epoch, .. } => epoch.next().map(|_| ()),
        }
    }

    /// Explicit child-process values only; this never changes global variables.
    /// Callers intentionally receive the private root value for child setup.
    pub fn environment(&self) -> Option<(OsString, OsString)> {
        match self {
            Self::Disabled => None,
            Self::Enabled { root, epoch } => Some((
                root.as_os_str().to_owned(),
                OsString::from(epoch.to_string()),
            )),
        }
    }

    /// `None` leaves the epoch unchanged. A supplied generation must be the
    /// exact checked successor. The caller must supply an actual confirmed save
    /// receipt; this pure method does not establish that any save occurred.
    pub fn after_attempt(
        &self,
        confirmed_generation: Option<u64>,
    ) -> Result<Self, LifecycleConfigError> {
        let Some(generation) = confirmed_generation else {
            return Ok(self.clone());
        };
        match self {
            Self::Disabled => Err(LifecycleConfigError::SaveWhileDisabled),
            Self::Enabled { root, epoch } => {
                let next = epoch.next()?;
                if next.expected_generation() != Some(generation) {
                    return Err(LifecycleConfigError::SavedGenerationMismatch);
                }
                Ok(Self::Enabled {
                    root: root.clone(),
                    epoch: next,
                })
            }
        }
    }

    pub fn after_confirmed_save(&self, generation: u64) -> Result<Self, LifecycleConfigError> {
        self.after_attempt(Some(generation))
    }
}

pub fn parse_region_save_dir(
    value: Option<OsString>,
) -> Result<Option<PathBuf>, LifecycleConfigError> {
    let Some(raw) = value else {
        return Ok(None);
    };
    let path = PathBuf::from(raw);
    validate_root(&path)?;
    Ok(Some(path))
}

fn validate_root(root: &Path) -> Result<(), LifecycleConfigError> {
    if root.as_os_str().is_empty() || root.as_os_str().len() > MAXIMUM_ROOT_BYTES {
        return Err(LifecycleConfigError::RootLength);
    }
    // Path::components normalizes away many explicit '.' segments. Check the
    // native encoded separators first so those input aliases are still refused.
    for segment in root
        .as_os_str()
        .as_encoded_bytes()
        .split(|byte| *byte == b'/' || (cfg!(windows) && *byte == b'\\'))
    {
        if segment == b"." || segment == b".." {
            return Err(LifecycleConfigError::RootTraversal);
        }
    }
    if !root.is_absolute() {
        return Err(LifecycleConfigError::RootAbsolute);
    }
    let mut first_normal = None;
    for component in root.components() {
        match component {
            Component::CurDir | Component::ParentDir => {
                return Err(LifecycleConfigError::RootTraversal);
            }
            Component::Normal(value) if first_normal.is_none() => first_normal = Some(value),
            _ => {}
        }
    }
    let first = first_normal.ok_or(LifecycleConfigError::RootComponent)?;
    let protected = first.to_str().is_some_and(|value| {
        if cfg!(windows) {
            value.eq_ignore_ascii_case("pumpkin")
        } else {
            value == "pumpkin"
        }
    });
    if protected {
        return Err(LifecycleConfigError::RootProtected);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> PathBuf {
        if cfg!(windows) {
            PathBuf::from(r"C:\owned\ironleaf-session")
        } else {
            PathBuf::from("/owned/ironleaf-session")
        }
    }
    fn enabled(epoch: &str) -> Result<SessionPersistence, LifecycleConfigError> {
        SessionPersistence::from_pair(Some(root().into_os_string()), Some(OsString::from(epoch)))
    }

    #[test]
    fn canonical_epoch_roundtrip_and_checked_successors() -> Result<(), LifecycleConfigError> {
        for value in ["fresh", "1", "9", "10", "18446744073709551615"] {
            assert_eq!(SessionEpoch::parse(value)?.to_string(), value);
        }
        assert_eq!(SessionEpoch::Fresh.next()?, SessionEpoch::exact(1)?);
        assert_eq!(SessionEpoch::exact(41)?.next()?, SessionEpoch::exact(42)?);
        assert_eq!(
            SessionEpoch::exact(u64::MAX)?.next(),
            Err(LifecycleConfigError::EpochOverflow)
        );
        assert_eq!(SessionEpoch::Fresh.expected_generation(), None);
        assert_eq!(SessionEpoch::exact(1)?.expected_generation(), Some(1));
        Ok(())
    }

    #[test]
    fn malformed_noncanonical_unicode_and_overflow_epochs_are_refused() {
        for value in [
            "",
            "0",
            "00",
            "01",
            "+1",
            "-1",
            " 1",
            "1 ",
            "1\n",
            "FRESH",
            "fresh ",
            "１",
            "١",
            "1.0",
            "1e2",
            "1\0",
            "18446744073709551616",
            "123456789012345678901",
        ] {
            assert!(SessionEpoch::parse(value).is_err());
            assert!(enabled(value).is_err());
        }
        assert_eq!(
            SessionEpoch::exact(0),
            Err(LifecycleConfigError::EpochSyntax)
        );
        assert_eq!(
            SessionEpoch::parse("18446744073709551616"),
            Err(LifecycleConfigError::EpochOverflow)
        );
    }

    #[test]
    fn paired_inputs_projection_and_debug_do_not_read_or_change_environment()
    -> Result<(), LifecycleConfigError> {
        let disabled = SessionPersistence::from_pair(None, None)?;
        assert_eq!(disabled, SessionPersistence::Disabled);
        assert_eq!(disabled.environment(), None);
        assert_eq!(disabled.root(), None);
        assert_eq!(disabled.epoch(), None);
        assert_eq!(
            SessionPersistence::from_pair(Some(root().into_os_string()), None),
            Err(LifecycleConfigError::IncompletePair)
        );
        assert_eq!(
            SessionPersistence::from_pair(None, Some(OsString::from("fresh"))),
            Err(LifecycleConfigError::IncompletePair)
        );
        let configuration = enabled("fresh")?;
        assert_eq!(configuration.root(), Some(root().as_path()));
        assert_eq!(configuration.epoch(), Some(SessionEpoch::Fresh));
        assert_eq!(
            configuration.environment(),
            Some((root().into_os_string(), OsString::from("fresh")))
        );
        assert_eq!(
            format!("{configuration:?}"),
            "SessionPersistence::Enabled { root: [redacted], epoch: [redacted] }"
        );
        assert_eq!(
            format!("{:?}", LifecycleConfigError::RootAbsolute),
            "RootAbsolute"
        );
        Ok(())
    }

    #[test]
    fn lexical_root_checks_refuse_relative_traversal_and_protected_roots() {
        let protected = if cfg!(windows) {
            r"C:\pumpkin"
        } else {
            "/pumpkin"
        };
        let descendant = if cfg!(windows) {
            r"C:\pumpkin\private"
        } else {
            "/pumpkin/private"
        };
        for value in ["", "relative", ".", "..", protected, descendant] {
            assert!(
                SessionPersistence::from_pair(
                    Some(OsString::from(value)),
                    Some(OsString::from("fresh"))
                )
                .is_err()
            );
        }
        for suffix in [
            "../private",
            "./private",
            "private/../safe",
            "private/./safe",
            ".",
            "..",
        ] {
            let path = format!("{}/{suffix}", root().display());
            assert_eq!(
                SessionPersistence::from_pair(
                    Some(OsString::from(path)),
                    Some(OsString::from("fresh"))
                ),
                Err(LifecycleConfigError::RootTraversal)
            );
        }
        let oversized = format!("{}{}", root().display(), "x".repeat(MAXIMUM_ROOT_BYTES));
        assert_eq!(
            SessionPersistence::from_pair(
                Some(OsString::from(oversized)),
                Some(OsString::from("fresh"))
            ),
            Err(LifecycleConfigError::RootLength)
        );
        assert_eq!(
            SessionPersistence::from_pair(
                Some(OsString::from(protected)),
                Some(OsString::from("1"))
            ),
            Err(LifecycleConfigError::RootProtected)
        );
    }

    #[test]
    fn only_confirmed_successors_advance_across_repeated_attempts()
    -> Result<(), LifecycleConfigError> {
        let mut configuration = enabled("fresh")?;
        for expected in 1..=4 {
            let before = configuration.clone();
            for _no_save in 0..3 {
                configuration = configuration.after_attempt(None)?;
                assert_eq!(configuration, before);
            }
            assert_eq!(
                configuration.after_confirmed_save(expected + 1),
                Err(LifecycleConfigError::SavedGenerationMismatch)
            );
            assert_eq!(
                configuration.after_confirmed_save(0),
                Err(LifecycleConfigError::SavedGenerationMismatch)
            );
            configuration = configuration.after_confirmed_save(expected)?;
            assert_eq!(
                configuration
                    .epoch()
                    .and_then(SessionEpoch::expected_generation),
                Some(expected)
            );
            assert_eq!(configuration.root(), before.root());
        }
        let maximum = enabled("18446744073709551615")?;
        assert_eq!(
            enabled("18446744073709551614")?.after_confirmed_save(u64::MAX)?,
            maximum
        );
        assert_eq!(maximum.after_attempt(None)?, maximum);
        assert_eq!(
            maximum.after_confirmed_save(u64::MAX),
            Err(LifecycleConfigError::EpochOverflow)
        );
        assert_eq!(
            SessionPersistence::Disabled.after_attempt(None)?,
            SessionPersistence::Disabled
        );
        assert_eq!(
            SessionPersistence::Disabled.after_confirmed_save(1),
            Err(LifecycleConfigError::SaveWhileDisabled)
        );
        Ok(())
    }

    #[test]
    #[cfg(unix)]
    fn non_utf8_epoch_is_refused_without_inspecting_root_files() {
        use std::os::unix::ffi::OsStringExt;
        let invalid = OsString::from_vec(vec![0xff]);
        assert_eq!(
            SessionPersistence::from_pair(Some(root().into_os_string()), Some(invalid)),
            Err(LifecycleConfigError::EpochEncoding)
        );
    }

    #[test]
    fn terminal_epoch_is_readable_but_refuses_mutation_capable_attempts()
    -> Result<(), LifecycleConfigError> {
        assert_eq!(
            SessionPersistence::Disabled.require_writable_epoch(),
            Ok(())
        );
        assert_eq!(enabled("fresh")?.require_writable_epoch(), Ok(()));
        let prior = enabled("18446744073709551614")?;
        assert_eq!(prior.require_writable_epoch(), Ok(()));
        let final_epoch = prior.after_confirmed_save(u64::MAX)?;
        assert_eq!(final_epoch, enabled("18446744073709551615")?);
        assert_eq!(
            final_epoch
                .epoch()
                .and_then(SessionEpoch::expected_generation),
            Some(u64::MAX)
        );
        assert_eq!(
            final_epoch.require_writable_epoch(),
            Err(LifecycleConfigError::EpochOverflow)
        );
        assert_eq!(final_epoch.after_attempt(None)?, final_epoch);
        Ok(())
    }

    #[test]
    fn region_save_dir_validates_root_and_refuses_protected_or_traversal_paths()
    -> Result<(), LifecycleConfigError> {
        assert_eq!(parse_region_save_dir(None)?, None);
        assert_eq!(
            parse_region_save_dir(Some(root().into_os_string()))?,
            Some(root())
        );
        let protected = if cfg!(windows) {
            r"C:\pumpkin\region"
        } else {
            "/pumpkin/region"
        };
        assert_eq!(
            parse_region_save_dir(Some(OsString::from(protected))),
            Err(LifecycleConfigError::RootProtected)
        );
        assert_eq!(
            parse_region_save_dir(Some(OsString::from("relative/region"))),
            Err(LifecycleConfigError::RootAbsolute)
        );
        Ok(())
    }

    #[test]
    #[cfg(windows)]
    fn non_utf8_epoch_and_native_traversal_are_refused() {
        use std::os::windows::ffi::OsStringExt;
        assert_eq!(
            SessionPersistence::from_pair(
                Some(root().into_os_string()),
                Some(OsString::from_wide(&[0xd800]))
            ),
            Err(LifecycleConfigError::EpochEncoding)
        );
        for path in [
            r"C:\owned\.\private",
            r"C:\owned\..\private",
            r"C:relative",
            r"\rooted",
        ] {
            assert!(
                SessionPersistence::from_pair(
                    Some(OsString::from(path)),
                    Some(OsString::from("fresh"))
                )
                .is_err()
            );
        }
    }
}
