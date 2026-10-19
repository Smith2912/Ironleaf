//! Trusted finite operator choice for the dedicated controlled-test worker.
//! This selects no identity, session limit, world data, registry or source budget.
use crate::gameplay_mode::GameplayMode;
use ironleaf_sim::player_motion::MotionProfile;
use std::ffi::OsStr;

pub const YARD_POLICY_ENV: &str = "IRONLEAF_YARD_PROFILE";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum YardPolicy {
    /// Preserve the existing eight-capacity source; no upgrade or migration.
    #[default]
    Legacy8,
    /// Qualified cobblestone default; requires an explicit operator choice.
    Material64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct YardPolicyError;

impl YardPolicy {
    pub const ALL: [Self; 2] = [Self::Legacy8, Self::Material64];

    /// Pure parsing only. Missing configuration preserves the existing8 profile.
    /// Save contents and client packets never choose or replace this policy.
    pub fn from_option(value: Option<&OsStr>) -> Result<Self, YardPolicyError> {
        match value {
            None => Ok(Self::Legacy8),
            Some(value) if value == "legacy8" => Ok(Self::Legacy8),
            Some(value) if value == "material64" => Ok(Self::Material64),
            Some(_) => Err(YardPolicyError),
        }
    }
    pub const fn capacity(self) -> u32 {
        match self {
            Self::Legacy8 => 8,
            Self::Material64 => 64,
        }
    }
    pub const fn label(self) -> &'static str {
        match self {
            Self::Legacy8 => "legacy8",
            Self::Material64 => "material64",
        }
    }
    pub fn gameplay(self, profile: MotionProfile) -> GameplayMode {
        match self {
            Self::Legacy8 => GameplayMode::ResourceYardLegacy8 { profile },
            Self::Material64 => GameplayMode::ResourceYard { profile },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_finite_operator_choice_defaults_to_preserved_legacy_capacity() {
        assert_eq!(YardPolicy::default(), YardPolicy::Legacy8);
        assert_eq!(YardPolicy::from_option(None), Ok(YardPolicy::Legacy8));
        for policy in YardPolicy::ALL {
            assert_eq!(
                YardPolicy::from_option(Some(OsStr::new(policy.label()))),
                Ok(policy)
            );
        }
        assert_eq!(YardPolicy::Legacy8.capacity(), 8);
        assert_eq!(YardPolicy::Material64.capacity(), 64);
        assert_eq!(GameplayMode::default(), GameplayMode::GroundOnly);
    }

    #[test]
    fn unknown_empty_numeric_case_and_whitespace_choices_are_refused() {
        for value in [
            "",
            "8",
            "64",
            "legacy64",
            "material8",
            "LEGACY8",
            "Material64",
            " legacy8",
            "material64 ",
            "auto",
            "fresh",
            "resume",
            "../legacy8",
            "\u{fffd}",
        ] {
            assert_eq!(
                YardPolicy::from_option(Some(OsStr::new(value))),
                Err(YardPolicyError)
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_unix_choice_is_refused_without_any_storage_or_runtime() {
        use std::os::unix::ffi::OsStrExt;
        assert_eq!(
            YardPolicy::from_option(Some(OsStr::from_bytes(b"legacy8\xff"))),
            Err(YardPolicyError)
        );
    }

    #[cfg(windows)]
    #[test]
    fn non_unicode_windows_choice_is_refused_without_any_storage_or_runtime() {
        use std::os::windows::ffi::OsStringExt;
        let value = std::ffi::OsString::from_wide(&[0xd800]);
        assert_eq!(YardPolicy::from_option(Some(&value)), Err(YardPolicyError));
    }
}
