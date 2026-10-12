//! Pure finite launcher configuration. Parsing performs no filesystem, DNS,
//! socket, native-provider or authentication operations.
use std::{net::SocketAddr, path::PathBuf, time::Duration};

pub const WORLD_ROOT: &str = "/var/lib/ironleaf-playtest/";
pub const MAXIMUM_ARGUMENT_BYTES: usize = 128;
pub const MAXIMUM_RUN_ID_BYTES: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Auth,
    Bootstrap,
    Play,
    Shutdown,
}
/// Descriptive limits only: this value grants no native, identity or admission
/// authority. The owning session installs its actual reservations before auth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FinitePolicy {
    pub auth_limit: Duration,
    pub whole_limit: Duration,
    pub maximum_play_envelopes: usize,
    pub maximum_updates_per_direction: usize,
    pub maximum_bytes_per_direction: usize,
    pub maximum_update_bytes: usize,
    pub shutdown_outgoing_updates: usize,
    pub shutdown_outgoing_bytes: usize,
    pub stages: [Stage; 4],
}
impl FinitePolicy {
    pub const FIXED: Self = Self {
        auth_limit: Duration::from_secs(10),
        whole_limit: Duration::from_secs(30),
        maximum_play_envelopes: 16,
        maximum_updates_per_direction: 64,
        maximum_bytes_per_direction: 256 * 1024,
        maximum_update_bytes: 4096,
        shutdown_outgoing_updates: 1,
        shutdown_outgoing_bytes: 512,
        stages: [Stage::Auth, Stage::Bootstrap, Stage::Play, Stage::Shutdown],
    };
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    bind: SocketAddr,
    fresh_world: PathBuf,
}
impl Config {
    pub fn bind(&self) -> SocketAddr {
        self.bind
    }
    /// Literal fresh-root intention, never an assertion that the path is absent,
    /// nonsymlinked, created or safely owned. Those checks belong after the gate.
    pub fn fresh_world(&self) -> &std::path::Path {
        &self.fresh_world
    }
    pub fn policy(&self) -> FinitePolicy {
        FinitePolicy::FIXED
    }
    pub fn compression_enabled(&self) -> bool {
        false
    }
    pub(crate) fn checked(bind: &str, fresh_world: &str) -> Result<Self, ConfigError> {
        if bind.len() > MAXIMUM_ARGUMENT_BYTES || fresh_world.len() > MAXIMUM_ARGUMENT_BYTES {
            return Err(ConfigError::ArgumentLength);
        }
        let bind: SocketAddr = bind.parse().map_err(|_| ConfigError::Bind)?;
        if bind.port() == 0 {
            return Err(ConfigError::Bind);
        }
        let run_id = fresh_world
            .strip_prefix(WORLD_ROOT)
            .ok_or(ConfigError::WorldPath)?;
        if run_id.is_empty()
            || run_id.len() > MAXIMUM_RUN_ID_BYTES
            || !run_id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
            || !run_id.as_bytes()[0].is_ascii_alphanumeric()
        {
            return Err(ConfigError::WorldPath);
        }
        Ok(Self {
            bind,
            fresh_world: PathBuf::from(fresh_world),
        })
    }
    pub(crate) fn check_default() -> Result<Self, ConfigError> {
        Self::checked("127.0.0.1:25565", "/var/lib/ironleaf-playtest/check-only")
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigError {
    Arguments,
    ArgumentLength,
    Bind,
    WorldPath,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn literal_config_has_fixed_nonrenewing_limits() -> Result<(), ConfigError> {
        let config = Config::checked("0.0.0.0:25565", "/var/lib/ironleaf-playtest/run_20261012-a")?;
        assert_eq!(config.bind().port(), 25565);
        assert_eq!(config.policy().auth_limit, Duration::from_secs(10));
        assert_eq!(config.policy().whole_limit, Duration::from_secs(30));
        assert_eq!(config.policy().maximum_play_envelopes, 16);
        assert_eq!(config.policy().stages[3], Stage::Shutdown);
        assert_eq!(config.policy().shutdown_outgoing_updates, 1);
        assert_eq!(config.policy().shutdown_outgoing_bytes, 512);
        assert!(!config.compression_enabled());
        Ok(())
    }
    #[test]
    fn rejects_legacy_traversal_nested_and_ambiguous_roots() {
        for path in [
            "/pumpkin",
            "/pumpkin/world",
            "/var/lib/ironleaf-playtest/../pumpkin",
            "/var/lib/ironleaf-playtest/a/child",
            "/var/lib/ironleaf-playtest/",
            "/var/lib/ironleaf-playtest/.",
            "/var/lib/ironleaf-playtest/a/",
            "/var/lib/ironleaf-playtest/a\\b",
            "/var/lib/ironleaf-playtest/-a",
            "/var/lib/ironleaf-playtest/é",
            "/var/lib/ironleaf-playtest//a",
        ] {
            assert!(matches!(
                Config::checked("127.0.0.1:25565", path),
                Err(ConfigError::WorldPath)
            ));
        }
        let long = format!("{WORLD_ROOT}{}", "a".repeat(MAXIMUM_RUN_ID_BYTES + 1));
        assert!(Config::checked("127.0.0.1:25565", &long).is_err());
    }
    #[test]
    fn bind_never_resolves_hostnames_or_accepts_ephemeral_port() {
        for bind in [
            "localhost:25565",
            "example.com:25565",
            "127.0.0.1:0",
            "127.0.0.1",
            "0.0.0.0:65536",
        ] {
            assert!(matches!(
                Config::checked(bind, "/var/lib/ironleaf-playtest/a"),
                Err(ConfigError::Bind)
            ));
        }
    }
}
