//! Production launch boundary. Ordinary/default builds remain closed. The
//! guarded build requires a live, privately held supervisor lease; arguments,
//! environment values and saved qualification receipts cannot construct it.
use crate::config::{Config, ConfigError, MAXIMUM_ARGUMENT_BYTES};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Launch {
    Disabled,
    Help,
    CheckConfig(Config),
    Serve(Config),
}
/// Parse arguments excluding argv[0]. CheckConfig is pure validation only;
/// Serve still crosses the closed qualification boundary before any effects.
pub fn parse_launch(arguments: &[&str]) -> Result<Launch, ConfigError> {
    if arguments.is_empty() {
        return Ok(Launch::Disabled);
    }
    if arguments.len() > 9 {
        return Err(ConfigError::Arguments);
    }
    if arguments
        .iter()
        .any(|value| value.len() > MAXIMUM_ARGUMENT_BYTES)
    {
        return Err(ConfigError::ArgumentLength);
    }
    if arguments == ["--help"] {
        return Ok(Launch::Help);
    }
    let checking = match arguments[0] {
        "--check-config" => true,
        "--serve" => false,
        _ => return Err(ConfigError::Arguments),
    };
    if checking && arguments.len() == 1 {
        return Ok(Launch::CheckConfig(Config::check_default()?));
    }
    if ![5, 7, 9].contains(&arguments.len()) {
        return Err(ConfigError::Arguments);
    }
    let mut bind = None;
    let mut world = None;
    let mut allowed_uuid = None;
    let mut resume = false;
    let mut epoch = None;
    for pair in arguments[1..].chunks_exact(2) {
        match pair[0] {
            "--bind" if bind.is_none() => bind = Some(pair[1]),
            "--fresh-world" if world.is_none() => world = Some(pair[1]),
            "--resume-world" if world.is_none() => {
                world = Some(pair[1]);
                resume = true;
            }
            "--epoch" if epoch.is_none() => epoch = Some(pair[1]),
            "--allow-uuid" if allowed_uuid.is_none() => allowed_uuid = Some(pair[1]),
            _ => return Err(ConfigError::Arguments),
        }
    }
    let mut config = Config::checked(
        bind.ok_or(ConfigError::Arguments)?,
        world.ok_or(ConfigError::Arguments)?,
    )?;
    if let Some(uuid) = allowed_uuid {
        config = config.with_allowed_uuid(uuid)?;
    }
    match (resume, epoch) {
        (true, Some(value)) => config = config.with_resume_epoch(value)?,
        (false, None) => {}
        _ => return Err(ConfigError::Epoch),
    }
    Ok(if checking {
        Launch::CheckConfig(config)
    } else {
        Launch::Serve(config)
    })
}
#[derive(Debug)]
pub enum LaunchError {
    SessionRetained(Box<ironleaf_host::session_custody::SessionCustody>),
    SessionStore(Box<crate::session_custody::CustodyStoreFailure>),
    SessionRetirement(Box<ironleaf_integration::fractional_survival::FractionalRetirementFailure>),
    Resume(Box<crate::world_session::ResumeFailure>),
    ResumeStage(Box<crate::world_session::ResumeStageBlocked>),
    QualificationIncomplete,
    GuardedControl,
    Runtime(&'static str),
    World(Box<crate::world_session::TerminalBlocked>),
}
impl PartialEq for LaunchError {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::SessionRetained(a), Self::SessionRetained(b)) => {
                core::ptr::eq(a.as_ref(), b.as_ref())
            }
            (Self::SessionStore(a), Self::SessionStore(b)) => core::ptr::eq(a.as_ref(), b.as_ref()),
            (Self::SessionRetirement(a), Self::SessionRetirement(b)) => {
                core::ptr::eq(a.as_ref(), b.as_ref())
            }
            (Self::QualificationIncomplete, Self::QualificationIncomplete) => true,
            (Self::GuardedControl, Self::GuardedControl) => true,
            (Self::Runtime(a), Self::Runtime(b)) => a == b,
            (Self::World(a), Self::World(b)) => core::ptr::eq(a.as_ref(), b.as_ref()),
            (Self::Resume(a), Self::Resume(b)) => core::ptr::eq(a.as_ref(), b.as_ref()),
            (Self::ResumeStage(a), Self::ResumeStage(b)) => core::ptr::eq(a.as_ref(), b.as_ref()),
            _ => false,
        }
    }
}
impl Eq for LaunchError {}
#[cfg(not(feature = "guarded-launch"))]
enum Unqualified {}
pub(crate) struct LaunchPermit {
    #[cfg(feature = "guarded-launch")]
    lease: crate::guarded_startup::SupervisorLease,
    #[cfg(not(feature = "guarded-launch"))]
    _unqualified: Unqualified,
}
#[cfg(feature = "guarded-launch")]
fn qualification_gate() -> Result<LaunchPermit, LaunchError> {
    crate::guarded_startup::SupervisorLease::acquire()
        .map(|lease| LaunchPermit { lease })
        .map_err(|_| LaunchError::GuardedControl)
}
#[cfg(not(feature = "guarded-launch"))]
fn qualification_gate() -> Result<LaunchPermit, LaunchError> {
    Err(LaunchError::QualificationIncomplete)
}
impl LaunchPermit {
    #[cfg(feature = "guarded-launch")]
    fn finish(self) -> Result<(), LaunchError> {
        self.lease.finish().map_err(|_| LaunchError::GuardedControl)
    }
    #[cfg(not(feature = "guarded-launch"))]
    fn finish(self) -> Result<(), LaunchError> {
        match self._unqualified {}
    }
}
fn prepare_launch(config: Config, permit: &LaunchPermit) -> Result<(), LaunchError> {
    #[cfg(feature = "native-http")]
    {
        crate::runtime::serve_once(config, permit)
    }
    #[cfg(not(feature = "native-http"))]
    {
        let _ = config;
        match permit._unqualified {}
    }
}
fn serve_with(
    config: Config,
    prepare: impl FnOnce(Config, &LaunchPermit) -> Result<(), LaunchError>,
) -> Result<(), LaunchError> {
    let permit = qualification_gate()?;
    let result = prepare(config, &permit);
    preserve_preparation_result(result, permit.finish())
}
fn preserve_preparation_result(
    prepared: Result<(), LaunchError>,
    finished: Result<(), LaunchError>,
) -> Result<(), LaunchError> {
    match (prepared, finished) {
        (Err(error), Err(_cleanup)) => {
            eprintln!(
                "Original supervisor completion also failed; retained preparation custody returned unchanged. Cleanup remains unconfirmed."
            );
            Err(error)
        }
        (Err(error), Ok(())) => Err(error),
        (Ok(()), finish) => finish,
    }
}
/// Fails before world creation, native setup, runtime creation, authentication
/// or binding. An absent qualified cleanup/runtime backend remains a blocker.
pub fn serve(config: Config) -> Result<(), LaunchError> {
    serve_with(config, prepare_launch)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supervisor_failure_cannot_replace_owned_private_session_state() -> Result<(), String> {
        let (_, bootstrap) = crate::assembly::assemble()?;
        let (editor, actor, cursor) = bootstrap
            .into_session_parts()
            .map_err(|error| format!("{error:?}"))?;
        let custody = ironleaf_host::session_custody::SessionCustody::from_parts(
            editor, actor, cursor, [7; 16],
        );
        let result = preserve_preparation_result(
            Err(LaunchError::SessionRetained(Box::new(custody))),
            Err(LaunchError::GuardedControl),
        );
        let Err(LaunchError::SessionRetained(custody)) = result else {
            return Err("retained custody replaced".into());
        };
        assert_eq!(custody.item_count(), 8);
        assert!(custody.matches_identity(&[7; 16]));
        assert_eq!(
            preserve_preparation_result(Ok(()), Err(LaunchError::GuardedControl)),
            Err(LaunchError::GuardedControl)
        );
        assert_eq!(preserve_preparation_result(Ok(()), Ok(())), Ok(()));
        Ok(())
    }
    #[test]
    fn default_disabled_help_and_check_are_explicit() -> Result<(), ConfigError> {
        assert_eq!(parse_launch(&[])?, Launch::Disabled);
        assert_eq!(parse_launch(&["--help"])?, Launch::Help);
        assert!(matches!(
            parse_launch(&["--check-config"]),
            Ok(Launch::CheckConfig(_))
        ));
        Ok(())
    }
    #[test]
    fn full_config_modes_and_flag_order_parse_without_effects() -> Result<(), ConfigError> {
        for mode in ["--check-config", "--serve"] {
            let launch = parse_launch(&[
                mode,
                "--fresh-world",
                "/var/lib/ironleaf-playtest/fresh_a",
                "--bind",
                "0.0.0.0:25565",
            ])?;
            assert!(matches!(launch, Launch::CheckConfig(_) | Launch::Serve(_)));
        }
        Ok(())
    }
    #[test]
    fn rejects_missing_duplicate_unknown_and_budget_override_flags() {
        for arguments in [
            vec!["--serve"],
            vec!["--serve", "--bind", "0.0.0.0:25565"],
            vec![
                "--serve",
                "--bind",
                "0.0.0.0:25565",
                "--bind",
                "127.0.0.1:25565",
            ],
            vec![
                "--serve",
                "--whole-seconds",
                "60",
                "--fresh-world",
                "/var/lib/ironleaf-playtest/a",
            ],
            vec![
                "--serve",
                "--qualified",
                "yes",
                "--fresh-world",
                "/var/lib/ironleaf-playtest/a",
            ],
            vec!["--help", "--serve"],
            vec![
                "--serve",
                "--bind",
                "0.0.0.0:25565",
                "--fresh-world",
                "/pumpkin",
            ],
        ] {
            assert!(parse_launch(&arguments).is_err());
        }
    }
    #[test]
    #[cfg(not(feature = "guarded-launch"))]
    fn production_gate_blocks_before_any_preparation_operation() -> Result<(), ConfigError> {
        let config = Config::checked("0.0.0.0:25565", "/var/lib/ironleaf-playtest/gate-check")?;
        let mut operations = 0usize;
        let result = serve_with(config.clone(), |_, _| {
            operations += 1;
            Ok(())
        });
        assert_eq!(result, Err(LaunchError::QualificationIncomplete));
        assert_eq!(operations, 0);
        assert_eq!(serve(config), Err(LaunchError::QualificationIncomplete));
        Ok(())
    }
}
