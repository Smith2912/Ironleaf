//! Pure bounded host opt-in, without address resolution or socket operations.
use ironleaf_java::{
    StatusInfo,
    candidate::CandidateLimits,
    connections::{ConnectionLimits, SweepBudget},
    driver::DriveBudget,
    stream::{ProcessBudget, StreamLimits},
};
use std::{net::SocketAddr, time::Duration};

pub const MAX_CONNECTIONS: usize = 8;
pub const SCRATCH_BYTES: usize = 1024;
pub const LOOP_PAUSE: Duration = Duration::from_millis(10);
pub const CONNECTION_LIFETIME: Duration = Duration::from_secs(5);
pub const DRAIN_GRACE: Duration = Duration::from_secs(1);
pub const USAGE: &str = "Experimental Ironleaf status host (disabled by default).\nOpt in: ironleaf-status-host --status-only --bind 127.0.0.1:25565 --run-for-seconds 60\nLiteral loopback address only; 1..300 seconds. Login/transfer/gameplay unavailable.\nTimed shutdown drains for at most one second, then cancels pending state. Ctrl+C is OS termination.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostConfig {
    address: SocketAddr,
    run_for: Duration,
}
impl HostConfig {
    pub fn bind_address(&self) -> SocketAddr {
        self.address
    }
    pub fn run_for(&self) -> Duration {
        self.run_for
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Launch {
    Disabled,
    Help,
    StatusOnly(HostConfig),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigError {
    TooManyArguments,
    ArgumentTooLong,
    UnknownArgument,
    DuplicateArgument,
    MissingValue,
    MissingOptIn,
    MissingBind,
    InvalidAddress,
    NotLoopback,
    InvalidPort,
    InvalidDuration,
}

/// Flags are accepted once in any order. No DNS, wildcard or implicit public bind.
pub fn parse_launch(args: &[&str]) -> Result<Launch, ConfigError> {
    if args.len() > 6 {
        return Err(ConfigError::TooManyArguments);
    }
    if args.iter().any(|arg| arg.len() > 64) {
        return Err(ConfigError::ArgumentTooLong);
    }
    if args.is_empty() {
        return Ok(Launch::Disabled);
    }
    if args == ["--help"] {
        return Ok(Launch::Help);
    }
    let mut enabled = false;
    let mut address = None;
    let mut seconds = None;
    let mut index = 0;
    while index < args.len() {
        match args[index] {
            "--status-only" => {
                if enabled {
                    return Err(ConfigError::DuplicateArgument);
                }
                enabled = true;
                index += 1;
            }
            "--bind" => {
                if address.is_some() {
                    return Err(ConfigError::DuplicateArgument);
                }
                let value = args.get(index + 1).ok_or(ConfigError::MissingValue)?;
                let parsed: SocketAddr = value.parse().map_err(|_| ConfigError::InvalidAddress)?;
                if !parsed.ip().is_loopback() {
                    return Err(ConfigError::NotLoopback);
                }
                if parsed.port() == 0 {
                    return Err(ConfigError::InvalidPort);
                }
                address = Some(parsed);
                index += 2;
            }
            "--run-for-seconds" => {
                if seconds.is_some() {
                    return Err(ConfigError::DuplicateArgument);
                }
                let value = args.get(index + 1).ok_or(ConfigError::MissingValue)?;
                if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
                    return Err(ConfigError::InvalidDuration);
                }
                let parsed: u64 = value.parse().map_err(|_| ConfigError::InvalidDuration)?;
                if !(1..=300).contains(&parsed) {
                    return Err(ConfigError::InvalidDuration);
                }
                seconds = Some(parsed);
                index += 2;
            }
            _ => return Err(ConfigError::UnknownArgument),
        }
    }
    if !enabled {
        return Err(ConfigError::MissingOptIn);
    }
    Ok(Launch::StatusOnly(HostConfig {
        address: address.ok_or(ConfigError::MissingBind)?,
        run_for: Duration::from_secs(seconds.unwrap_or(60)),
    }))
}

pub fn candidate_limits() -> CandidateLimits {
    CandidateLimits {
        maximum_frame_body_bytes: 4096,
        maximum_status_json_bytes: 1024,
    }
}
pub fn stream_limits() -> StreamLimits {
    StreamLimits {
        maximum_input_bytes: 4099,
        maximum_output_bytes: 8198,
        maximum_output_frames: 2,
    }
}
pub fn connection_limits() -> ConnectionLimits {
    ConnectionLimits {
        maximum_connections: MAX_CONNECTIONS,
        maximum_reserved_input_bytes: 32792,
        maximum_reserved_output_bytes: 65584,
        maximum_reserved_scratch_bytes: 8192,
        maximum_reserved_output_frames: 16,
        maximum_transient_bytes: 8192,
    }
}
pub fn sweep_budget() -> SweepBudget {
    SweepBudget {
        maximum_visits: MAX_CONNECTIONS,
        per_connection: DriveBudget {
            maximum_read_operations: 2,
            maximum_write_operations: 2,
            maximum_read_bytes: 2048,
            maximum_write_bytes: 2048,
            processing: ProcessBudget {
                maximum_frames: 3,
                maximum_frame_bytes: 8198,
            },
        },
        aggregate: DriveBudget {
            maximum_read_operations: 16,
            maximum_write_operations: 16,
            maximum_read_bytes: 16384,
            maximum_write_bytes: 16384,
            processing: ProcessBudget {
                maximum_frames: 24,
                maximum_frame_bytes: 65584,
            },
        },
    }
}
pub fn status_info() -> StatusInfo<'static> {
    StatusInfo {
        description: "Experimental Ironleaf - status only; gameplay and authentication unavailable",
        version_name: "Ironleaf experimental Java26.3 status candidate",
        online: 0,
        maximum: 0,
    }
}
