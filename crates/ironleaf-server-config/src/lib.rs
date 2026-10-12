//! Pure prospective server settings. Parsing grants no authentication, admission,
//! filesystem freshness, socket ownership, or deployment authority.
use std::{
    net::{IpAddr, SocketAddr},
    path::{Component, Path, PathBuf},
};

pub const MAX_ARGUMENTS: usize = 160;
pub const MAX_ARGUMENT_BYTES: usize = 4096;
pub const MAX_ALLOWLIST: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admission {
    Closed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PlayerUuid([u8; 16]);
impl PlayerUuid {
    pub fn bytes(self) -> [u8; 16] {
        self.0
    }
    pub fn parse(value: &str) -> Result<Self, ConfigError> {
        let bytes = value.as_bytes();
        if bytes.len() != 36 {
            return Err(ConfigError::InvalidUuid);
        }
        let mut result = [0; 16];
        let mut nibble = 0;
        for (index, &byte) in bytes.iter().enumerate() {
            if [8, 13, 18, 23].contains(&index) {
                if byte != b'-' {
                    return Err(ConfigError::InvalidUuid);
                }
                continue;
            }
            let digit = match byte {
                b'0'..=b'9' => byte - b'0',
                b'a'..=b'f' => byte - b'a' + 10,
                b'A'..=b'F' => byte - b'A' + 10,
                _ => return Err(ConfigError::InvalidUuid),
            };
            result[nibble / 2] = (result[nibble / 2] << 4) | digit;
            nibble += 1;
        }
        if result == [0; 16] {
            return Err(ConfigError::InvalidUuid);
        }
        Ok(Self(result))
    }
}
impl std::fmt::Debug for PlayerUuid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PlayerUuid([redacted])")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub connections: usize,
    pub pending_auth: usize,
    pub auth_seconds: u64,
    pub session_seconds: u64,
    pub play_envelopes: usize,
    pub frame_bytes: usize,
    pub input_bytes: usize,
    pub output_bytes: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            connections: 4,
            pending_auth: 2,
            auth_seconds: 10,
            session_seconds: 30,
            play_envelopes: 16,
            frame_bytes: 4096,
            input_bytes: 8192,
            output_bytes: 65536,
        }
    }
}
impl Limits {
    pub fn validate(self) -> Result<(), ConfigError> {
        if !(1..=4).contains(&self.connections)
            || !(1..=self.connections).contains(&self.pending_auth)
            || !(1..=10).contains(&self.auth_seconds)
            || !(self.auth_seconds..=30).contains(&self.session_seconds)
            || !(1..=16).contains(&self.play_envelopes)
            || !(1..=4096).contains(&self.frame_bytes)
            || !(1..=8192).contains(&self.input_bytes)
            || !(1..=65536).contains(&self.output_bytes)
            || self.input_bytes < self.frame_bytes + 3
            || self.output_bytes < self.frame_bytes + 3
        {
            return Err(ConfigError::InvalidLimits);
        }
        Ok(())
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct ServerConfig {
    bind: SocketAddr,
    fresh_world_root: PathBuf,
    allowlist: Vec<PlayerUuid>,
    limits: Limits,
}
impl std::fmt::Debug for ServerConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServerConfig")
            .field("admission", &Admission::Closed)
            .field("bind", &self.bind)
            .field("fresh_world_root", &"[redacted]")
            .field("allowlist_entries", &self.allowlist.len())
            .field("limits", &self.limits)
            .finish()
    }
}
impl ServerConfig {
    pub fn admission(&self) -> Admission {
        Admission::Closed
    }
    pub fn bind(&self) -> SocketAddr {
        self.bind
    }
    pub fn fresh_world_root(&self) -> &Path {
        &self.fresh_world_root
    }
    pub fn allowlist(&self) -> &[PlayerUuid] {
        &self.allowlist
    }
    pub fn limits(&self) -> Limits {
        self.limits
    }
    /// Membership only, never authorization. The integrator must authenticate
    /// the service-bound identity and keep admission closed independently.
    pub fn contains_player(&self, uuid: PlayerUuid) -> bool {
        self.allowlist.contains(&uuid)
    }
    /// Pure lexical guard. Does not resolve symlinks or prove a directory fresh.
    /// The host must separately establish filesystem custody before activation.
    pub fn validate_separation(&self, protected_roots: &[&Path]) -> Result<(), ConfigError> {
        for root in protected_roots {
            validate_root(root)?;
            if self.fresh_world_root.starts_with(root) || root.starts_with(&self.fresh_world_root) {
                return Err(ConfigError::OverlappingWorldRoot);
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigError {
    ArgumentLimit,
    ArgumentBytes,
    UnknownFlag,
    DuplicateFlag,
    MissingValue,
    MissingField,
    InvalidBind,
    InvalidPort,
    InvalidWorldRoot,
    OverlappingWorldRoot,
    InvalidUuid,
    DuplicateUuid,
    AllowlistLimit,
    InvalidLimits,
}

fn validate_root(path: &Path) -> Result<(), ConfigError> {
    if !path.is_absolute()
        || path.parent().is_none()
        || path
            .components()
            .any(|c| matches!(c, Component::CurDir | Component::ParentDir))
        || path.as_os_str().is_empty()
    {
        return Err(ConfigError::InvalidWorldRoot);
    }
    // Path::components normalizes interior dots; reject them in the text too.
    if path
        .to_str()
        .is_none_or(|s| s.contains('\0') || s.split('/').any(|p| p == "." || p == ".."))
    {
        return Err(ConfigError::InvalidWorldRoot);
    }
    Ok(())
}
fn number(value: &str) -> Result<u64, ConfigError> {
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ConfigError::InvalidLimits);
    }
    value.parse().map_err(|_| ConfigError::InvalidLimits)
}
/// Explicit IP and port required. No DNS, environment reads, files, or sockets.
/// Repeated --allow-uuid is permitted; all other flags occur once. Empty allowlist
/// is valid and matches nobody. There is deliberately no admission-enable flag.
pub fn parse(args: &[&str]) -> Result<ServerConfig, ConfigError> {
    if args.len() > MAX_ARGUMENTS {
        return Err(ConfigError::ArgumentLimit);
    }
    if args
        .iter()
        .try_fold(0usize, |n, s| n.checked_add(s.len()))
        .is_none_or(|n| n > MAX_ARGUMENT_BYTES)
    {
        return Err(ConfigError::ArgumentBytes);
    }
    let mut bind = None;
    let mut port = None;
    let mut root = None;
    let mut allowlist = Vec::new();
    let mut limits = Limits::default();
    let mut seen = 0u16;
    let mut index = 0;
    while index < args.len() {
        let flag = args[index];
        let slot = match flag {
            "--bind" => 0,
            "--port" => 1,
            "--fresh-world-root" => 2,
            "--connections" => 3,
            "--pending-auth" => 4,
            "--auth-seconds" => 5,
            "--session-seconds" => 6,
            "--play-envelopes" => 7,
            "--frame-bytes" => 8,
            "--input-bytes" => 9,
            "--output-bytes" => 10,
            "--allow-uuid" => 11,
            _ => return Err(ConfigError::UnknownFlag),
        };
        if slot != 11 && seen & (1 << slot) != 0 {
            return Err(ConfigError::DuplicateFlag);
        }
        seen |= 1 << slot;
        let value = *args.get(index + 1).ok_or(ConfigError::MissingValue)?;
        match slot {
            0 => {
                bind = Some(
                    value
                        .parse::<IpAddr>()
                        .map_err(|_| ConfigError::InvalidBind)?,
                );
            }
            1 => {
                let n = number(value).map_err(|_| ConfigError::InvalidPort)?;
                port = Some(
                    u16::try_from(n)
                        .ok()
                        .filter(|p| *p != 0)
                        .ok_or(ConfigError::InvalidPort)?,
                );
            }
            2 => {
                let path = PathBuf::from(value);
                validate_root(&path)?;
                root = Some(path);
            }
            11 => {
                let uuid = PlayerUuid::parse(value)?;
                if allowlist.contains(&uuid) {
                    return Err(ConfigError::DuplicateUuid);
                }
                if allowlist.len() == MAX_ALLOWLIST {
                    return Err(ConfigError::AllowlistLimit);
                }
                allowlist.push(uuid);
            }
            _ => {
                let n = number(value)?;
                if slot == 5 {
                    limits.auth_seconds = n;
                } else if slot == 6 {
                    limits.session_seconds = n;
                } else {
                    let n = usize::try_from(n).map_err(|_| ConfigError::InvalidLimits)?;
                    match slot {
                        3 => limits.connections = n,
                        4 => limits.pending_auth = n,
                        7 => limits.play_envelopes = n,
                        8 => limits.frame_bytes = n,
                        9 => limits.input_bytes = n,
                        10 => limits.output_bytes = n,
                        _ => return Err(ConfigError::UnknownFlag),
                    }
                }
            }
        }
        index += 2;
    }
    limits.validate()?;
    Ok(ServerConfig {
        bind: SocketAddr::new(
            bind.ok_or(ConfigError::MissingField)?,
            port.ok_or(ConfigError::MissingField)?,
        ),
        fresh_world_root: root.ok_or(ConfigError::MissingField)?,
        allowlist,
        limits,
    })
}
