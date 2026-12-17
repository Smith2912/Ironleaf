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
pub const BUG_REPORT_URL_ENV: &str = "IRONLEAF_BUG_REPORT_URL";
pub const WORLD_SEED_ENV: &str = "IRONLEAF_WORLD_SEED";
pub const RECOVER_FALLEN_ENV: &str = "IRONLEAF_RECOVER_FALLEN_FROM";
pub const CHAT_AUTHORITY_ENV: &str = "IRONLEAF_CHAT_AUTHORITY_DER";
pub const VERBOSE_DIAGNOSTICS_ENV: &str = "IRONLEAF_VERBOSE_DIAGNOSTICS";
pub const OPERATOR_UUIDS_ENV: &str = "IRONLEAF_OPERATOR_UUIDS";
pub const ALLOWED_UUID_ENV: &str = "IRONLEAF_ALLOWED_UUID";
pub const ALLOWED_UUIDS_ENV: &str = "IRONLEAF_ALLOWED_UUIDS";

/// Read a bounded server-supplied PKCS#1 public key before opening a world.
/// Accept only regular files. Configuration errors never reveal the path.
pub fn load_chat_authority(path: Option<&OsStr>) -> Result<Option<Vec<u8>>, RailwayConfigError> {
    use std::io::Read;
    let Some(path) = path.map(std::path::Path::new) else {
        return Ok(None);
    };
    if !path.is_absolute() || !path.is_file() {
        return Err(RailwayConfigError);
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(1025).read_to_end(&mut bytes))
        .map_err(|_| RailwayConfigError)?;
    if !valid_authority(&bytes) {
        return Err(RailwayConfigError);
    }
    Ok(Some(bytes))
}

// Only a sequence of two positive, minimally encoded RSA integers can
// be a PKCS#1 public key. The existing signature verifier authenticates
// certificates and messages. Reject malformed trust anchors at preflight.
fn valid_authority(bytes: &[u8]) -> bool {
    let [0x30, 0x82, a, b, 0x02, 0x82, c, d, rest @ ..] = bytes else {
        return false;
    };
    if bytes.len() > 1024 || usize::from(u16::from_be_bytes([*a, *b])) != bytes.len() - 4 {
        return false;
    }
    let len = usize::from(u16::from_be_bytes([*c, *d]));
    let Some((modulus, tail)) = rest.split_at_checked(len) else {
        return false;
    };
    let [0x02, size, exponent @ ..] = tail else {
        return false;
    };
    let significant = modulus.strip_prefix(&[0]).unwrap_or(modulus);
    let valid_sign = match modulus {
        [0, first, ..] => *first >= 0x80,
        [first, ..] => *first < 0x80,
        [] => false,
    };
    valid_sign
        && (significant.len() > 256 || (significant.len() == 256 && significant[0] >= 0x80))
        && modulus.last().is_some_and(|b| b % 2 == 1)
        && usize::from(*size) == exponent.len()
        && (1..=5).contains(size)
        && exponent[0] < 0x80
        && (exponent[0] != 0 || exponent.get(1).is_some_and(|b| *b >= 0x80))
        && exponent.last().is_some_and(|b| b % 2 == 1)
        && exponent != [1]
}

pub fn parse_world_seed(value: Option<&OsStr>) -> Result<i64, RailwayConfigError> {
    match value {
        None => Ok(0),
        Some(raw) => {
            let s = raw.to_str().ok_or(RailwayConfigError)?.trim();
            if s.is_empty() {
                return Err(RailwayConfigError);
            }
            s.parse::<i64>().map_err(|_| RailwayConfigError)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RailwayConfigError;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RailwayWorldMode {
    #[default]
    Yard,
    NormalSurfacePreview,
    NormalRegionPreview,
    OverworldStreaming,
    OverworldMultiplayer,
}

impl RailwayWorldMode {
    pub const ALL: [Self; 5] = [
        Self::Yard,
        Self::NormalSurfacePreview,
        Self::NormalRegionPreview,
        Self::OverworldStreaming,
        Self::OverworldMultiplayer,
    ];

    pub fn from_option(value: Option<&OsStr>) -> Result<Self, RailwayConfigError> {
        match value {
            None => Ok(Self::Yard),
            Some(v) if v == "yard" => Ok(Self::Yard),
            Some(v) if v == "normal-surface-preview" => Ok(Self::NormalSurfacePreview),
            Some(v) if v == "normal-region-preview" => Ok(Self::NormalRegionPreview),
            Some(v) if v == "overworld-streaming" => Ok(Self::OverworldStreaming),
            Some(v) if v == "overworld-multiplayer" => Ok(Self::OverworldMultiplayer),
            Some(_) => Err(RailwayConfigError),
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Yard => "yard",
            Self::NormalSurfacePreview => "normal-surface-preview",
            Self::NormalRegionPreview => "normal-region-preview",
            Self::OverworldStreaming => "overworld-streaming",
            Self::OverworldMultiplayer => "overworld-multiplayer",
        }
    }

    pub const fn is_preview(self) -> bool {
        !matches!(self, Self::Yard)
    }

    pub const fn supports_region_save(self) -> bool {
        matches!(
            self,
            Self::NormalRegionPreview | Self::OverworldStreaming | Self::OverworldMultiplayer
        )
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

#[derive(Clone, PartialEq, Eq)]
pub struct MultiUuidAllowlist {
    entries: Vec<([u8; 16], UuidAllowlist)>,
}

impl std::fmt::Debug for MultiUuidAllowlist {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MultiUuidAllowlist")
            .field("count", &self.entries.len())
            .finish()
    }
}

fn parse_uuid_bytes(value: &str) -> Result<[u8; 16], MembershipError> {
    if value.len() != 36 || !value.is_ascii() {
        return Err(MembershipError::InvalidUuid);
    }
    let mut bytes = [0u8; 16];
    let mut n = 0;
    for (i, b) in value.bytes().enumerate() {
        if [8, 13, 18, 23].contains(&i) {
            if b != b'-' {
                return Err(MembershipError::InvalidUuid);
            }
            continue;
        }
        let digit = match b {
            b'0'..=b'9' => b - b'0',
            b'a'..=b'f' => b - b'a' + 10,
            b'A'..=b'F' => b - b'A' + 10,
            _ => return Err(MembershipError::InvalidUuid),
        };
        bytes[n / 2] = (bytes[n / 2] << 4) | digit;
        n += 1;
    }
    if bytes == [0; 16] {
        return Err(MembershipError::NilUuid);
    }
    Ok(bytes)
}

/// Admission has already checked membership. The same policy feeds
/// both the player's command level and the aggregate startup report.
pub(crate) fn initial_permission_level(
    operators: Option<&MultiUuidAllowlist>,
    uuid: &[u8; 16],
) -> u8 {
    match operators {
        None => 2,
        Some(list) if list.contains(uuid) => 4,
        Some(_) => 0,
    }
}

impl MultiUuidAllowlist {
    pub fn single(value: &str) -> Result<Self, MembershipError> {
        let bytes = parse_uuid_bytes(value)?;
        let allowlist = UuidAllowlist::single(value)?;
        Ok(Self {
            entries: vec![(bytes, allowlist)],
        })
    }

    pub fn from_sources(
        single: Option<&str>,
        multi_csv: Option<&str>,
    ) -> Result<Self, MembershipError> {
        let mut entries = Vec::new();
        if let Some(uuid) = single {
            Self::push_unique(&mut entries, uuid)?;
        }
        if let Some(csv) = multi_csv {
            if csv.is_empty() {
                return Err(MembershipError::InvalidUuid);
            }
            for item in csv.split(',') {
                Self::push_unique(&mut entries, item)?;
            }
        }
        if entries.is_empty() {
            return Err(MembershipError::InvalidUuid);
        }
        Ok(Self { entries })
    }

    fn push_unique(
        entries: &mut Vec<([u8; 16], UuidAllowlist)>,
        value: &str,
    ) -> Result<(), MembershipError> {
        let bytes = parse_uuid_bytes(value)?;
        let allowlist = UuidAllowlist::single(value)?;
        if !entries.iter().any(|(existing, _)| existing == &bytes) {
            entries.push((bytes, allowlist));
        }
        Ok(())
    }

    pub fn primary(&self) -> Option<&UuidAllowlist> {
        self.entries.first().map(|(_, allowlist)| allowlist)
    }

    pub fn contains(&self, uuid: &[u8; 16]) -> bool {
        self.entries.iter().any(|(bytes, _)| bytes == uuid)
    }

    pub fn allowlist_for(&self, uuid: &[u8; 16]) -> Option<&UuidAllowlist> {
        self.entries
            .iter()
            .find(|(bytes, _)| bytes == uuid)
            .map(|(_, allowlist)| allowlist)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn uuids(&self) -> Vec<[u8; 16]> {
        self.entries.iter().map(|(bytes, _)| *bytes).collect()
    }
}

pub struct RailwayConfig {
    membership: UuidAllowlist,
    multi_membership: MultiUuidAllowlist,
    operators: Option<MultiUuidAllowlist>,
    pub(crate) chat_authority: Option<Vec<u8>>,
    gameplay: crate::gameplay_mode::GameplayMode,
    yard_policy: YardPolicy,
    session_policy: SessionPolicy,
    preview: NormalPreview,
    world_seed: i64,
    bug_report_url: Option<String>,
    region_save_dir: Option<std::path::PathBuf>,
    pub(crate) recover_fallen_from: Option<u64>,
}
impl std::fmt::Debug for RailwayConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RailwayConfig")
            .field("membership", &self.membership)
            .field("multi_membership", &self.multi_membership)
            .field("gameplay", &self.gameplay)
            .field("yard_policy", &self.yard_policy)
            .field("session_policy", &self.session_policy)
            .field("preview", &self.preview)
            .field("world_seed", &self.world_seed)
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
    OverworldMultiplayer,
}
impl RailwayConfig {
    pub fn new(uuid: &str) -> Result<Self, MembershipError> {
        Self::from_uuid_sources(Some(uuid), None)
    }
    pub fn from_uuid_sources(
        single: Option<&str>,
        multi_csv: Option<&str>,
    ) -> Result<Self, MembershipError> {
        let multi_membership = MultiUuidAllowlist::from_sources(single, multi_csv)?;
        let membership = multi_membership
            .primary()
            .cloned()
            .ok_or(MembershipError::InvalidUuid)?;
        Ok(Self {
            membership,
            multi_membership,
            operators: None,
            chat_authority: None,
            gameplay: Default::default(),
            yard_policy: YardPolicy::default(),
            session_policy: SessionPolicy::Railway60,
            preview: NormalPreview::Off,
            world_seed: 0,
            bug_report_url: None,
            region_save_dir: None,
            recover_fallen_from: None,
        })
    }
    pub fn with_allowed_uuids_csv(mut self, csv: &str) -> Result<Self, MembershipError> {
        if csv.is_empty() {
            return Err(MembershipError::InvalidUuid);
        }
        for item in csv.split(',') {
            MultiUuidAllowlist::push_unique(&mut self.multi_membership.entries, item)?;
        }
        Ok(self)
    }
    /// Adding an operator never admits a new UUID to the world.
    pub fn with_operator_uuids_csv(mut self, csv: &str) -> Result<Self, RailwayConfigError> {
        if csv.len() > 128 * 37 - 1 {
            return Err(RailwayConfigError);
        }
        let operators =
            MultiUuidAllowlist::from_sources(None, Some(csv)).map_err(|_| RailwayConfigError)?;
        if !operators.uuids().iter().all(|uuid| self.allows_uuid(uuid)) {
            return Err(RailwayConfigError);
        }
        self.operators = Some(operators);
        Ok(self)
    }
    pub fn with_chat_authority(mut self, path: Option<&OsStr>) -> Result<Self, RailwayConfigError> {
        self.chat_authority = load_chat_authority(path)?;
        Ok(self)
    }
    pub fn operators(&self) -> Option<&MultiUuidAllowlist> {
        self.operators.as_ref()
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
    /// The persistent listener selects the multiplayer connection budget
    /// independently of the short worker policy in the environment.
    pub fn connection_policy(&self) -> SessionPolicy {
        if self.overworld_multiplayer() {
            SessionPolicy::Multiplayer
        } else {
            self.session_policy()
        }
    }

    /// Measured from accepting one connection, including the login phase.
    pub fn connection_deadline(&self, accepted: Instant) -> Instant {
        accepted + Duration::from_secs(self.connection_policy().whole_seconds())
    }

    /// Return counts at permission levels 0, 2 and 4. No UUIDs leave
    /// the membership boundary for reporting.
    pub fn multiplayer_permission_counts(&self) -> [usize; 3] {
        let mut counts = [0; 3];
        for (uuid, _) in &self.multi_membership.entries {
            let level = initial_permission_level(self.operators(), uuid);
            counts[usize::from(level / 2)] += 1;
        }
        counts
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
            RailwayWorldMode::OverworldMultiplayer => NormalPreview::OverworldMultiplayer,
        };
        self
    }
    pub fn world_mode(&self) -> RailwayWorldMode {
        match self.preview {
            NormalPreview::Off => RailwayWorldMode::Yard,
            NormalPreview::Surface => RailwayWorldMode::NormalSurfacePreview,
            NormalPreview::Region => RailwayWorldMode::NormalRegionPreview,
            NormalPreview::OverworldStreaming => RailwayWorldMode::OverworldStreaming,
            NormalPreview::OverworldMultiplayer => RailwayWorldMode::OverworldMultiplayer,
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
    pub fn with_overworld_multiplayer(mut self) -> Self {
        self.preview = NormalPreview::OverworldMultiplayer;
        self
    }
    pub fn overworld_multiplayer(&self) -> bool {
        self.preview == NormalPreview::OverworldMultiplayer
    }
    /// Optional public URL sent to clients as the built-in Bug Report link.
    pub fn with_bug_report_url(
        mut self,
        value: Option<&OsStr>,
    ) -> Result<Self, RailwayConfigError> {
        self.bug_report_url = match value {
            None => None,
            Some(raw) => {
                let url = raw.to_str().ok_or(RailwayConfigError)?;
                let host = url
                    .strip_prefix("https://")
                    .and_then(|s| s.split(['/', '?', '#']).next())
                    .ok_or(RailwayConfigError)?;
                if url.len() > 2048
                    || !url.bytes().all(|b| b.is_ascii_graphic() && b != b'\\')
                    || !host.split('.').all(|label| {
                        !label.is_empty()
                            && label.len() <= 63
                            && !label.starts_with('-')
                            && !label.ends_with('-')
                            && label
                                .bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                    })
                {
                    return Err(RailwayConfigError);
                }
                Some(url.to_owned())
            }
        };
        Ok(self)
    }
    pub fn bug_report_url(&self) -> Option<&str> {
        self.bug_report_url.as_deref()
    }
    pub fn with_world_seed(mut self, world_seed: i64) -> Self {
        self.world_seed = world_seed;
        self
    }
    pub fn world_seed(&self) -> i64 {
        self.world_seed
    }
    pub fn with_region_save_dir(mut self, dir: Option<std::path::PathBuf>) -> Self {
        self.region_save_dir = dir;
        self
    }
    pub fn region_save_dir(&self) -> Option<&std::path::Path> {
        self.region_save_dir.as_deref()
    }
    /// Operator opt-in for one specific existing safety copy. A regular
    /// server boot never searches a backup for missing animals.
    pub fn with_fall_recovery(mut self, raw: Option<&OsStr>) -> Result<Self, RailwayConfigError> {
        self.recover_fallen_from = None;
        let Some(raw) = raw else {
            return Ok(self);
        };
        let value = raw.to_str().ok_or(RailwayConfigError)?;
        if self.world_mode() != RailwayWorldMode::OverworldMultiplayer
            || self.region_save_dir.is_none()
            || value.len() > 20
            || value.starts_with('0')
            || !value.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(RailwayConfigError);
        }
        self.recover_fallen_from = Some(value.parse().map_err(|_| RailwayConfigError)?);
        Ok(self)
    }
    pub fn bind(&self) -> SocketAddr {
        SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 25565))
    }
    pub fn membership(&self) -> &UuidAllowlist {
        &self.membership
    }
    pub fn multi_membership(&self) -> &MultiUuidAllowlist {
        &self.multi_membership
    }
    pub fn allows_uuid(&self, uuid: &[u8; 16]) -> bool {
        self.multi_membership.contains(uuid)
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
    fn multiplayer_deadline_is_per_connection_and_ignores_short_worker_budgets()
    -> Result<(), RailwayConfigError> {
        let accepted = Instant::now();
        for (policy, seconds) in [
            (SessionPolicy::Railway60, 78),
            (SessionPolicy::Alpha30, 1830),
        ] {
            let short = RailwayConfig::new("01010101-0101-0101-0101-010101010101")
                .map_err(|_| RailwayConfigError)?
                .with_session_policy(policy)?;
            assert_eq!(
                short.connection_deadline(accepted),
                accepted + Duration::from_secs(seconds)
            );
            let multi = short.with_world_mode(RailwayWorldMode::OverworldMultiplayer);
            let end = multi.connection_deadline(accepted);
            assert!(accepted + Duration::from_secs(seconds) < end);
            assert_eq!(end, accepted + Duration::from_secs(86_400));
            assert_eq!(
                multi.connection_deadline(end),
                end + Duration::from_secs(86_400)
            );
        }
        Ok(())
    }

    #[test]
    fn animal_recovery_requires_explicit_persistent_multiplayer_generation()
    -> Result<(), RailwayConfigError> {
        let cfg = || {
            RailwayConfig::new("01010101-0101-0101-0101-010101010101")
                .map_err(|_| RailwayConfigError)
        };
        let world = || cfg().map(|c| c.with_world_mode(RailwayWorldMode::OverworldMultiplayer));
        let with_save = |c: RailwayConfig| c.with_region_save_dir(Some("world".into()));
        let from = Some(OsStr::new("7"));
        assert!(world()?.with_fall_recovery(from).is_err());
        assert!(with_save(cfg()?).with_fall_recovery(from).is_err());
        let saved = || world().map(with_save);
        assert_eq!(saved()?.with_fall_recovery(None)?.recover_fallen_from, None);
        assert_eq!(
            saved()?.with_fall_recovery(from)?.recover_fallen_from,
            Some(7)
        );
        for bad in ["", "0", "01", "+1", "-1", "1 ", "*", "18446744073709551616"] {
            assert!(saved()?.with_fall_recovery(Some(OsStr::new(bad))).is_err());
        }
        Ok(())
    }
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

    #[test]
    fn public_policy_is_checked_without_disclosing_values() -> Result<(), RailwayConfigError> {
        let key = include_bytes!("../../ironleaf-java/src/signed_chat/authority.bin");
        assert!(valid_authority(key));
        assert!(!valid_authority(&key[1..]));
        assert!(!valid_authority(&key[..key.len() - 1]));
        assert!(!valid_authority(&[0x30; 1025]));
        assert!(load_chat_authority(Some(OsStr::new("relative.der"))).is_err());
        let cfg = || {
            RailwayConfig::new("01010101-0101-0101-0101-010101010101")
                .map_err(|_| RailwayConfigError)
        };
        for invalid in [
            "http://example.org",
            "https://",
            "https://user@host",
            "https://a b",
        ] {
            assert!(
                cfg()?
                    .with_bug_report_url(Some(OsStr::new(invalid)))
                    .is_err()
            );
        }
        let url = "https://example.org/bugs?a=1&b=2";
        let valid = cfg()?.with_bug_report_url(Some(OsStr::new(url)))?;
        assert_eq!(valid.bug_report_url(), Some(url));
        assert!(!format!("{valid:?}").contains(url));
        Ok(())
    }

    #[test]
    fn operator_list_requires_existing_membership() -> Result<(), String> {
        let uuid = "01010101-0101-0101-0101-010101010101";
        let unknown = "02020202-0202-0202-0202-020202020202";
        let config = || RailwayConfig::new(uuid).map_err(|_| "invalid fixture".to_owned());
        assert!(config()?.operators().is_none());
        for input in [
            "",
            unknown,
            "invalid",
            &format!("{uuid},{unknown}"),
            &vec![uuid; 129].join(","),
        ] {
            assert!(config()?.with_operator_uuids_csv(input).is_err());
        }
        let configured = config()?
            .with_operator_uuids_csv(uuid)
            .map_err(|_| "valid operator")?;
        assert!(
            configured
                .operators()
                .is_some_and(|ops| ops.contains(&[1; 16]))
        );
        assert!(!format!("{configured:?}").contains(uuid));
        Ok(())
    }

    #[test]
    fn multi_uuid_allowlist_supports_single_multi_and_redacted_debug() -> Result<(), String> {
        let u1 = "01010101-0101-0101-0101-010101010101";
        let u2 = "02020202-0202-0202-0202-020202020202";
        let u3 = "03030303-0303-0303-0303-030303030303";
        let csv = format!("{u2},{u3},{u2}");
        let config = RailwayConfig::from_uuid_sources(Some(u1), Some(&csv))
            .map_err(|_| "valid multi uuid sources")?
            .with_world_mode(RailwayWorldMode::OverworldMultiplayer);
        assert!(config.overworld_multiplayer());
        assert_eq!(config.world_mode(), RailwayWorldMode::OverworldMultiplayer);
        assert!(config.world_mode().is_preview());
        assert!(config.world_mode().supports_region_save());
        assert_eq!(config.multi_membership().len(), 3);
        assert!(config.allows_uuid(&[1; 16]));
        assert!(config.allows_uuid(&[2; 16]));
        assert!(config.allows_uuid(&[3; 16]));
        assert!(!config.allows_uuid(&[4; 16]));
        assert!(config.membership().contains(&[1; 16]));
        assert!(!config.membership().contains(&[2; 16]));
        assert!(
            config
                .multi_membership()
                .allowlist_for(&[2; 16])
                .is_some_and(|a| a.contains(&[2; 16]) && !a.contains(&[1; 16]))
        );
        let debug = format!("{config:?}");
        assert!(!debug.contains(u1));
        assert!(!debug.contains(u2));
        assert!(!debug.contains(u3));

        let multi_only = RailwayConfig::from_uuid_sources(None, Some(&format!("{u2},{u3}")))
            .map_err(|_| "valid csv only")?;
        assert!(multi_only.allows_uuid(&[2; 16]));
        assert!(multi_only.allows_uuid(&[3; 16]));
        assert!(multi_only.membership().contains(&[2; 16]));

        for bad_csv in [
            "",
            ",",
            "01010101-0101-0101-0101-010101010101,",
            "00000000-0000-0000-0000-000000000000",
            "not-a-uuid",
        ] {
            assert!(RailwayConfig::from_uuid_sources(None, Some(bad_csv)).is_err());
        }
        assert!(RailwayConfig::from_uuid_sources(None, None).is_err());
        assert_eq!(parse_world_seed(None), Ok(0));
        assert_eq!(parse_world_seed(Some(OsStr::new("0"))), Ok(0));
        assert_eq!(
            parse_world_seed(Some(OsStr::new("-1234567890123"))),
            Ok(-1234567890123)
        );
        for bad in ["", "   ", "abc", "9999999999999999999999999"] {
            assert_eq!(
                parse_world_seed(Some(OsStr::new(bad))),
                Err(RailwayConfigError)
            );
        }
        Ok(())
    }
}
