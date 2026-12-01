//! Pure configuration/timing for the original Railway playtest worker.
use ironleaf_host::uuid_allowlist::{MembershipError, UuidAllowlist};
use std::{
    net::{Ipv4Addr, SocketAddr, SocketAddrV4},
    time::{Duration, Instant},
};
pub const STARTUP_LIMIT: Duration = Duration::from_secs(10);
pub const IDLE_LIMIT: Duration = Duration::from_secs(120);
pub const WORKER_LIMIT: Duration = Duration::from_secs(210);
#[derive(Debug)]
pub struct RailwayConfig {
    membership: UuidAllowlist,
    gameplay: crate::gameplay_mode::GameplayMode,
    preview: NormalPreview,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NormalPreview {
    Off,
    Surface,
    Region,
}
impl RailwayConfig {
    pub fn new(uuid: &str) -> Result<Self, MembershipError> {
        Ok(Self {
            membership: UuidAllowlist::single(uuid)?,
            gameplay: Default::default(),
            preview: NormalPreview::Off,
        })
    }
    pub fn gameplay(&self) -> crate::gameplay_mode::GameplayMode {
        self.gameplay
    }
    /// Pure source configuration; this does not change the fixed Railway
    /// session policy, membership, process resources or deployment permission.
    pub fn with_gameplay(mut self, gameplay: crate::gameplay_mode::GameplayMode) -> Self {
        self.gameplay = gameplay;
        self
    }
    /// Explicit one-chunk preview. The worker refuses persistence for this mode.
    pub fn with_normal_surface_preview(mut self) -> Self {
        self.preview = NormalPreview::Surface;
        self
    }
    pub(crate) fn normal_surface_preview(&self) -> bool {
        self.preview == NormalPreview::Surface
    }
    pub fn with_normal_region_preview(mut self) -> Self {
        self.preview = NormalPreview::Region;
        self
    }
    pub(crate) fn normal_region_preview(&self) -> bool {
        self.preview == NormalPreview::Region
    }
    pub fn bind(&self) -> SocketAddr {
        SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 25565))
    }
    pub fn membership(&self) -> &UuidAllowlist {
        &self.membership
    }
}
/// Scheduling only, never authentication or launch authority. All connection
/// budgets are declared at accept, before challenge/cipher/service I/O.
pub fn accept_deadline(started: Instant, ready: Instant) -> Option<Instant> {
    if ready < started || ready >= started + STARTUP_LIMIT {
        return None;
    }
    Some((ready + IDLE_LIMIT).min(started + WORKER_LIMIT - Duration::from_secs(78)))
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
}
