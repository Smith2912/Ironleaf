//! Pure configuration/timing for the original Railway playtest worker.
use crate::yard_policy::YardPolicy;
use ironleaf_host::uuid_allowlist::{MembershipError, UuidAllowlist};
use ironleaf_session_policy::SessionPolicy;
use std::{
    ffi::OsStr,
    net::{Ipv4Addr, SocketAddr, SocketAddrV4},
    time::{Duration, Instant},
};

pub const STARTUP_LIMIT: Duration = Duration::from_secs(10);
pub const IDLE_LIMIT: Duration = Duration::from_secs(120);
pub const WORKER_LIMIT: Duration = Duration::from_secs(210);
pub const ALPHA30_WORKER_LIMIT: Duration = Duration::from_secs(1970);
pub const SESSION_POLICY_ENV: &str = "IRONLEAF_SESSION_POLICY";
pub const WORLD_MODE_ENV: &str = "IRONLEAF_WORLD_MODE";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RailwayConfigError;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RailwayWorldMode {
    #[default]
    Yard,
    NormalSurfacePreview,
    NormalRegionPreview,
    OverworldStreaming,
}

impl RailwayWorldMode {
    pub const ALL: [Self; 4] = [
        Self::Yard,
        Self::NormalSurfacePreview,
        Self::NormalRegionPreview,
        Self::OverworldStreaming,
    ];

    pub fn from_option(value: Option<&OsStr>) -> Result<Self, RailwayConfigError> {
        match value {
            None => Ok(Self::Yard),
            Some(v) if v == "yard" => Ok(Self::Yard),
            Some(v) if v == "normal-surface-preview" => Ok(Self::NormalSurfacePreview),
            Some(v) if v == "normal-region-preview" => Ok(Self::NormalRegionPreview),
            Some(v) if v == "overworld-streaming" => Ok(Self::OverworldStreaming),
            Some(_) => Err(RailwayConfigError),
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Yard => "yard",
            Self::NormalSurfacePreview => "normal-surface-preview",
            Self::NormalRegionPreview => "normal-region-preview",
            Self::OverworldStreaming => "overworld-streaming",
        }
    }

    pub const fn is_preview(self) -> bool {
        !matches!(self, Self::Yard)
    }
}

/// Finite operator session policy choice; missing defaults to `Railway60`.
pub fn session_policy_from_option(
    value: Option<&OsStr>,
) -> Result<SessionPolicy, RailwayConfigError> {
    match value {
        None => Ok(SessionPolicy::Railway60),
        Some(v) if v == "railway60" => Ok(SessionPolicy::Railway60),
        Some(v) if v == "alpha30" => Ok(SessionPolicy::Alpha30),
        Some(_) => Err(RailwayConfigError),
    }
}

pub struct RailwayConfig {
    membership: UuidAllowlist,
    gameplay: crate::gameplay_mode::GameplayMode,
    yard_policy: YardPolicy,
    session_policy: SessionPolicy,
    preview: NormalPreview,
    region_save_dir: Option<std::path::PathBuf>,
}
impl std::fmt::Debug for RailwayConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RailwayConfig")
            .field("membership", &self.membership)
            .field("gameplay", &self.gameplay)
            .field("yard_policy", &self.yard_policy)
            .field("session_policy", &self.session_policy)
            .field("preview", &self.preview)
            .field(
                "region_save_dir",
                &self.region_save_dir.as_ref().map(|_| "[redacted]"),
            )
            .finish()
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NormalPreview {
    Off,
    Surface,
    Region,
    OverworldStreaming,
}
impl RailwayConfig {
    pub fn new(uuid: &str) -> Result<Self, MembershipError> {
        Ok(Self {
            membership: UuidAllowlist::single(uuid)?,
            gameplay: Default::default(),
            yard_policy: YardPolicy::default(),
            session_policy: SessionPolicy::Railway60,
            preview: NormalPreview::Off,
            region_save_dir: None,
        })
    }
    pub fn gameplay(&self) -> crate::gameplay_mode::GameplayMode {
        self.gameplay
    }
    /// Pure source configuration; this does not change membership, process
    /// resources or deployment permission.
    pub fn with_gameplay(mut self, gameplay: crate::gameplay_mode::GameplayMode) -> Self {
        self.gameplay = gameplay;
        self
    }
    pub fn yard_policy(&self) -> YardPolicy {
        self.yard_policy
    }
    pub fn with_yard_policy(mut self, yard_policy: YardPolicy) -> Self {
        self.yard_policy = yard_policy;
        self
    }
    pub fn session_policy(&self) -> SessionPolicy {
        self.session_policy
    }
    pub fn with_session_policy(
        mut self,
        policy: SessionPolicy,
    ) -> Result<Self, RailwayConfigError> {
        if !matches!(policy, SessionPolicy::Railway60 | SessionPolicy::Alpha30) {
            return Err(RailwayConfigError);
        }
        self.session_policy = policy;
        Ok(self)
    }
    pub fn with_world_mode(mut self, mode: RailwayWorldMode) -> Self {
        self.preview = match mode {
            RailwayWorldMode::Yard => NormalPreview::Off,
            RailwayWorldMode::NormalSurfacePreview => NormalPreview::Surface,
            RailwayWorldMode::NormalRegionPreview => NormalPreview::Region,
            RailwayWorldMode::OverworldStreaming => NormalPreview::OverworldStreaming,
        };
        self
    }
    pub fn world_mode(&self) -> RailwayWorldMode {
        match self.preview {
            NormalPreview::Off => RailwayWorldMode::Yard,
            NormalPreview::Surface => RailwayWorldMode::NormalSurfacePreview,
            NormalPreview::Region => RailwayWorldMode::NormalRegionPreview,
            NormalPreview::OverworldStreaming => RailwayWorldMode::OverworldStreaming,
        }
    }
    /// Explicit one-chunk preview. The worker refuses persistence for this mode.
    pub fn with_normal_surface_preview(mut self) -> Self {
        self.preview = NormalPreview::Surface;
        self
    }
    pub fn normal_surface_preview(&self) -> bool {
        self.preview == NormalPreview::Surface
    }
    pub fn with_normal_region_preview(mut self) -> Self {
        self.preview = NormalPreview::Region;
        self
    }
    pub fn normal_region_preview(&self) -> bool {
        self.preview == NormalPreview::Region
    }
    pub fn with_overworld_streaming(mut self) -> Self {
        self.preview = NormalPreview::OverworldStreaming;
        self
    }
    pub fn overworld_streaming(&self) -> bool {
        self.preview == NormalPreview::OverworldStreaming
    }
    pub fn with_region_save_dir(mut self, dir: Option<std::path::PathBuf>) -> Self {
        self.region_save_dir = dir;
        self
    }
    pub fn region_save_dir(&self) -> Option<&std::path::Path> {
        self.region_save_dir.as_deref()
    }
    pub fn bind(&self) -> SocketAddr {
        SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 25565))
    }
    pub fn membership(&self) -> &UuidAllowlist {
        &self.membership
    }
}
pub const fn worker_limit(policy: SessionPolicy) -> Duration {
    match policy {
        SessionPolicy::Alpha30 => ALPHA30_WORKER_LIMIT,
        _ => WORKER_LIMIT,
    }
}
/// Scheduling only, never authentication or launch authority. All connection
/// budgets are declared at accept, before challenge/cipher/service I/O.
pub fn accept_deadline(started: Instant, ready: Instant) -> Option<Instant> {
    accept_deadline_for_policy(SessionPolicy::Railway60, started, ready)
}
pub fn accept_deadline_for_policy(
    policy: SessionPolicy,
    started: Instant,
    ready: Instant,
) -> Option<Instant> {
    if ready < started || ready >= started + STARTUP_LIMIT {
        return None;
    }
    let whole = Duration::from_secs(policy.whole_seconds());
    Some((ready + IDLE_LIMIT).min(started + worker_limit(policy) - whole))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_existing_tcp_port_and_real_uuid_policy_without_world_path()
    -> Result<(), MembershipError> {
        let uuid = "01010101-0101-0101-0101-010101010101";
        let config = RailwayConfig::new(uuid)?;
        assert_eq!(config.bind().to_string(), "0.0.0.0:25565");
        assert!(!config.normal_surface_preview());
        assert!(config.membership().contains(&[1; 16]));
        assert!(!format!("{config:?}").contains(uuid));
        assert!(
            config
                .with_normal_surface_preview()
                .normal_surface_preview()
        );
        for invalid in ["", "00000000-0000-0000-0000-000000000000", "*"] {
            assert!(RailwayConfig::new(invalid).is_err());
        }
        Ok(())
    }
    #[test]
    fn headless_wait_is_bounded_without_extending_connection_budgets() -> Result<(), String> {
        let started = Instant::now();
        for offset in [0, 1, 9] {
            let ready = started + Duration::from_secs(offset);
            let accept = accept_deadline(started, ready).ok_or("ready refused")?;
            assert_eq!(accept, ready + IDLE_LIMIT);
            assert!(accept + Duration::from_secs(78) <= started + WORKER_LIMIT);
        }
        assert!(accept_deadline(started, started + STARTUP_LIMIT).is_none());
        assert!(accept_deadline(started + Duration::from_secs(1), started).is_none());
        assert_eq!(
            crate::config::FinitePolicy::FIXED.auth_limit,
            Duration::from_secs(10)
        );
        assert_eq!(
            crate::config::FinitePolicy::FIXED.whole_limit,
            Duration::from_secs(30)
        );
        assert_eq!(
            crate::config::FinitePolicy::FIXED.maximum_play_envelopes,
            16
        );
        Ok(())
    }

    #[test]
    fn alpha30_accept_bounds_and_finite_env_parsers() -> Result<(), String> {
        let started = Instant::now();
        for offset in [0, 1, 9] {
            let ready = started + Duration::from_secs(offset);
            let accept = accept_deadline_for_policy(SessionPolicy::Alpha30, started, ready)
                .ok_or("alpha30 ready refused")?;
            assert_eq!(accept, ready + IDLE_LIMIT);
            assert!(
                accept + Duration::from_secs(SessionPolicy::Alpha30.whole_seconds())
                    <= started + ALPHA30_WORKER_LIMIT
            );
        }
        assert_eq!(
            session_policy_from_option(None),
            Ok(SessionPolicy::Railway60)
        );
        assert_eq!(
            session_policy_from_option(Some(OsStr::new("railway60"))),
            Ok(SessionPolicy::Railway60)
        );
        assert_eq!(
            session_policy_from_option(Some(OsStr::new("alpha30"))),
            Ok(SessionPolicy::Alpha30)
        );
        for invalid in ["", "diagnostic", "ALPHA30", "railway60 "] {
            assert_eq!(
                session_policy_from_option(Some(OsStr::new(invalid))),
                Err(RailwayConfigError)
            );
        }
        assert_eq!(
            RailwayWorldMode::from_option(None),
            Ok(RailwayWorldMode::Yard)
        );
        for mode in RailwayWorldMode::ALL {
            assert_eq!(
                RailwayWorldMode::from_option(Some(OsStr::new(mode.label()))),
                Ok(mode)
            );
        }
        for invalid in ["", "yard ", "YARD", "preview"] {
            assert_eq!(
                RailwayWorldMode::from_option(Some(OsStr::new(invalid))),
                Err(RailwayConfigError)
            );
        }
        Ok(())
    }

    #[test]
    fn region_save_dir_redacts_path_in_debug_output() -> Result<(), String> {
        let secret = std::path::PathBuf::from(if cfg!(windows) {
            r"C:\owned\secret-region-save"
        } else {
            "/owned/secret-region-save"
        });
        let config = RailwayConfig::new("00000000-0000-4000-8000-000000000001")
            .map_err(|_| "valid uuid")?
            .with_normal_region_preview()
            .with_region_save_dir(Some(secret));
        assert!(config.region_save_dir().is_some());
        let rendered = format!("{config:?}");
        assert!(!rendered.contains("secret-region-save"));
        assert!(rendered.contains("[redacted]"));
        Ok(())
    }
}
