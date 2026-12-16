//! Pure configuration for the separate opt-in development binary.
use ironleaf_host::uuid_allowlist::UuidAllowlist;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
#[derive(Debug)]
pub struct DevConfig {
    port: u16,
    membership: UuidAllowlist,
    gameplay: crate::gameplay_mode::GameplayMode,
}
impl DevConfig {
    pub fn gameplay(&self) -> crate::gameplay_mode::GameplayMode {
        self.gameplay
    }
    /// Changes model policy only; loopback, membership and finite limits remain
    /// owned by this development configuration and its runtime caller.
    pub fn with_gameplay(mut self, gameplay: crate::gameplay_mode::GameplayMode) -> Self {
        self.gameplay = gameplay;
        self
    }
    pub fn bind(&self) -> SocketAddr {
        SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, self.port))
    }
    pub fn membership(&self) -> &UuidAllowlist {
        &self.membership
    }
}
#[derive(Debug)]
pub enum DevCommand {
    Help,
    Check(DevConfig),
    Serve(DevConfig),
}
#[derive(Debug, PartialEq, Eq)]
pub enum DevConfigError {
    Arguments,
    Length,
    Port,
    Membership,
}
pub fn parse(arguments: &[&str]) -> Result<DevCommand, DevConfigError> {
    if arguments.len() > 5 {
        return Err(DevConfigError::Arguments);
    }
    if arguments.iter().any(|s| s.len() > 128) {
        return Err(DevConfigError::Length);
    }
    if arguments.is_empty() || arguments == ["--help"] {
        return Ok(DevCommand::Help);
    }
    let checking = match arguments[0] {
        "--check-config" => true,
        "--serve" => false,
        _ => return Err(DevConfigError::Arguments),
    };
    if ![3, 5].contains(&arguments.len()) {
        return Err(DevConfigError::Arguments);
    }
    let mut port = None;
    let mut membership = None;
    for pair in arguments[1..].as_chunks::<2>().0 {
        match pair[0] {
            "--allow-uuid" if membership.is_none() => {
                membership =
                    Some(UuidAllowlist::single(pair[1]).map_err(|_| DevConfigError::Membership)?);
            }
            "--port" if port.is_none() => {
                if pair[1].is_empty()
                    || pair[1].len() > 5
                    || !pair[1].bytes().all(|b| b.is_ascii_digit())
                {
                    return Err(DevConfigError::Port);
                }
                let value = pair[1].parse::<u16>().map_err(|_| DevConfigError::Port)?;
                if value == 0 {
                    return Err(DevConfigError::Port);
                }
                port = Some(value);
            }
            _ => return Err(DevConfigError::Arguments),
        }
    }
    let config = DevConfig {
        port: port.unwrap_or(25565),
        membership: membership.ok_or(DevConfigError::Membership)?,
        gameplay: Default::default(),
    };
    Ok(if checking {
        DevCommand::Check(config)
    } else {
        DevCommand::Serve(config)
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    const UUID: &str = "01010101-0101-0101-0101-010101010101";
    #[test]
    fn explicit_serve_requires_membership_and_only_constructs_ipv4_loopback()
    -> Result<(), DevConfigError> {
        assert!(matches!(parse(&[])?, DevCommand::Help));
        for mode in ["--serve", "--check-config"] {
            for port in ["1", "25565", "65535"] {
                let command = parse(&[mode, "--port", port, "--allow-uuid", UUID])?;
                let config = match command {
                    DevCommand::Check(c) | DevCommand::Serve(c) => c,
                    _ => return Err(DevConfigError::Arguments),
                };
                assert_eq!(config.bind().ip(), Ipv4Addr::LOCALHOST);
                assert_eq!(config.bind().port().to_string(), port);
                assert!(config.membership().contains(&[1; 16]));
                assert!(!format!("{config:?}").contains(UUID));
            }
        }
        Ok(())
    }
    #[test]
    fn malformed_duplicate_and_runtime_override_options_are_refused() {
        for bad in [
            vec!["--serve"],
            vec!["--serve", "--port", "25565"],
            vec!["--serve", "--allow-uuid", UUID, "--bind", "0.0.0.0:25565"],
            vec!["--serve", "--allow-uuid", UUID, "--offline", "true"],
            vec!["--serve", "--allow-uuid", UUID, "--world", "/pumpkin"],
            vec!["--serve", "--allow-uuid", UUID, "--timeout", "999"],
            vec!["--serve", "--allow-uuid", UUID, "--allow-uuid", UUID],
            vec!["--serve", "--port", "1", "--port", "2"],
            vec![
                "--serve",
                "--allow-uuid",
                "00000000-0000-0000-0000-000000000000",
            ],
        ] {
            assert!(parse(&bad).is_err());
        }
        for port in ["", "0", "65536", "999999", "-1", "+1", " 1", "localhost"] {
            assert!(parse(&["--serve", "--allow-uuid", UUID, "--port", port]).is_err());
        }
        let long = "a".repeat(129);
        assert!(parse(&["--serve", "--allow-uuid", &long]).is_err());
    }
}
