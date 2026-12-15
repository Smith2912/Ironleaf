//! Production launch boundary. Ordinary/default builds remain closed. The
//! guarded build requires a live, privately held supervisor lease; arguments,
//! environment values and saved qualification receipts cannot construct it.
use crate::config::{Config, ConfigError, MAXIMUM_ARGUMENT_BYTES};

#[derive(Debug, Clone, PartialEq)]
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
    if arguments.len() > 11 {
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
        "--serve-shared" => false,
        _ => return Err(ConfigError::Arguments),
    };
    if checking && arguments.len() == 1 {
        return Ok(Launch::CheckConfig(Config::check_default()?));
    }
    if ![5, 7, 9, 11].contains(&arguments.len()) {
        return Err(ConfigError::Arguments);
    }
    let mut bind = None;
    let mut world = None;
    let mut allowed_uuid = None;
    let mut resume = false;
    let mut epoch = None;
    let mut session_policy = None;
    for pair in arguments[1..].as_chunks::<2>().0 {
        match pair[0] {
            "--bind" if bind.is_none() => bind = Some(pair[1]),
            "--fresh-world" if world.is_none() => world = Some(pair[1]),
            "--resume-world" if world.is_none() => {
                world = Some(pair[1]);
                resume = true;
            }
            "--epoch" if epoch.is_none() => epoch = Some(pair[1]),
            "--allow-uuid" if allowed_uuid.is_none() => allowed_uuid = Some(pair[1]),
            "--session-policy" if session_policy.is_none() => session_policy = Some(pair[1]),
            _ => return Err(ConfigError::Arguments),
        }
    }
    let mut config = Config::checked(
        bind.ok_or(ConfigError::Arguments)?,
        world.ok_or(ConfigError::Arguments)?,
    )?;
    if arguments[0] == "--serve-shared" {
        config = config.with_shared_frontend();
    }
    if let Some(uuid) = allowed_uuid {
        config = config.with_allowed_uuid(uuid)?;
    }
    match (resume, epoch) {
        (true, Some(value)) => config = config.with_resume_epoch(value)?,
        (false, None) => {}
        _ => return Err(ConfigError::Epoch),
    }
    if let Some(policy) = session_policy {
        if arguments[0] != "--serve-shared" || policy != "alpha30" {
            return Err(ConfigError::Arguments);
        }
        config = config.with_shared_alpha30()?;
    }
    Ok(if checking {
        Launch::CheckConfig(config)
    } else {
        Launch::Serve(config)
    })
}

#[cfg(all(test, feature = "native-http"))]
mod shared_selection_tests {
    use super::*;
    #[test]
    fn alpha30_requires_explicit_shared_resume_and_preserves_fixed_caps() -> Result<(), ConfigError>
    {
        use ironleaf_session_policy::SessionPolicy;
        use std::time::Duration;
        let mut args = [
            "--serve-shared",
            "--bind",
            "127.0.0.1:25565",
            "--resume-world",
            "/var/lib/ironleaf-playtest/selected",
            "--epoch",
            "2",
            "--session-policy",
            "alpha30",
        ];
        let Launch::Serve(config) = parse_launch(&args)? else {
            return Err(ConfigError::Arguments);
        };
        let profile = config.shared_session_policy();
        assert_eq!(profile, SessionPolicy::Alpha30);
        let finite = config.policy();
        assert_eq!(finite.auth_limit, Duration::from_secs(10));
        assert_eq!(finite.whole_limit, Duration::from_secs(1830));
        assert_eq!(finite.maximum_play_envelopes, profile.envelopes());
        assert_eq!(
            finite.maximum_updates_per_direction,
            profile.cipher_updates() as usize
        );
        assert_eq!(
            finite.maximum_bytes_per_direction,
            profile.cipher_bytes() as usize
        );
        assert_eq!(
            finite.maximum_update_bytes,
            crate::config::FinitePolicy::FIXED.maximum_update_bytes
        );
        assert_eq!(
            finite.shutdown_outgoing_bytes,
            crate::config::FinitePolicy::FIXED.shutdown_outgoing_bytes
        );
        args[0] = "--serve";
        assert!(parse_launch(&args).is_err());
        args[0] = "--serve-shared";
        args[8] = "unknown";
        assert!(parse_launch(&args).is_err());
        let fresh = [
            "--serve-shared",
            "--bind",
            "127.0.0.1:25565",
            "--fresh-world",
            "/var/lib/ironleaf-playtest/selected",
            "--session-policy",
            "alpha30",
        ];
        assert!(parse_launch(&fresh).is_err());
        let duplicate = [
            "--serve-shared",
            "--bind",
            "127.0.0.1:25565",
            "--resume-world",
            "/var/lib/ironleaf-playtest/selected",
            "--epoch",
            "2",
            "--session-policy",
            "alpha30",
            "--session-policy",
            "alpha30",
        ];
        assert!(parse_launch(&duplicate).is_err());
        Ok(())
    }
    #[test]
    fn explicit_shared_selection_preserves_legacy_default() -> Result<(), ConfigError> {
        let args = [
            "--serve-shared",
            "--bind",
            "127.0.0.1:25565",
            "--fresh-world",
            "/var/lib/ironleaf-playtest/selected",
        ];
        let Launch::Serve(selected) = parse_launch(&args)? else {
            return Err(ConfigError::Arguments);
        };
        assert!(selected.shared_frontend());
        let legacy = [
            "--serve",
            "--bind",
            "127.0.0.1:25565",
            "--fresh-world",
            "/var/lib/ironleaf-playtest/selected",
        ];
        let Launch::Serve(default) = parse_launch(&legacy)? else {
            return Err(ConfigError::Arguments);
        };
        assert!(!default.shared_frontend());
        Ok(())
    }
}
#[derive(Debug)]
pub enum LaunchError {
    #[cfg(feature = "native-http")]
    UnstartedNative(
        crate::session_pipeline::NativeCustodySlot<
            crate::session_pipeline::UnstartedNativeCustody<
                ironleaf_host::session_authority::OwnedSliceAuthority,
            >,
        >,
    ),
    #[cfg(feature = "native-http")]
    ClosedNative(
        crate::session_pipeline::NativeCustodySlot<crate::session_pipeline::ClosedNativeCustody>,
    ),
    SessionRetained(Box<ironleaf_host::session_custody::SessionCustody>),
    SessionStore(Box<crate::session_custody::CustodyStoreFailure>),
    SessionRetirement(Box<ironleaf_integration::fractional_survival::FractionalRetirementFailure>),
    Resume(Box<crate::world_session::ResumeFailure>),
    ResumeStage(Box<crate::world_session::ResumeStageBlocked>),
    QualificationIncomplete,
    SharedUnresolved,
    GuardedControl,
    Runtime(&'static str),
    World(Box<crate::world_session::TerminalBlocked>),
}
impl PartialEq for LaunchError {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            #[cfg(feature = "native-http")]
            (Self::UnstartedNative(a), Self::UnstartedNative(b)) => a.same_slot(b),
            #[cfg(feature = "native-http")]
            (Self::ClosedNative(a), Self::ClosedNative(b)) => a.same_slot(b),
            (Self::SessionRetained(a), Self::SessionRetained(b)) => {
                core::ptr::eq(a.as_ref(), b.as_ref())
            }
            (Self::SessionStore(a), Self::SessionStore(b)) => core::ptr::eq(a.as_ref(), b.as_ref()),
            (Self::SessionRetirement(a), Self::SessionRetirement(b)) => {
                core::ptr::eq(a.as_ref(), b.as_ref())
            }
            (Self::QualificationIncomplete, Self::QualificationIncomplete) => true,
            (Self::SharedUnresolved, Self::SharedUnresolved) => true,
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
impl LaunchError {
    /// Before a terminal handback is available, ordinary setup/runtime errors
    /// leave persisted custody unchanged. Errors retaining session owners may
    /// follow accepted mutations, so an older save must remain fenced. This
    /// borrows the error: its complete private recovery owner stays untouched.
    #[cfg(any(feature = "native-http", test))]
    pub(crate) fn retain_failed_session_fence(
        &self,
        store: &mut crate::session_custody::SessionStore,
    ) {
        if !matches!(self, Self::Runtime(_)) {
            store.retain_uncertain_session();
        }
    }
}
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
/// Records that the dedicated CLI installed its process-wide fatal panic policy.
/// This is process-global: only the dedicated shared CLI should opt into it,
/// and the hook must not be replaced while shared owners exist.
pub struct SharedCliPanicPolicy {
    _private: (),
}

/// Install before acquiring a permit, store, native or shared owner. A Rust
/// panic is process-terminal before unwinding; exit 74 is unresolved, not a
/// cleanup, checkpoint, durability or supervisor acknowledgement.
/// The hook intentionally remains installed through process termination.
pub fn install_shared_cli_panic_policy() -> SharedCliPanicPolicy {
    std::panic::set_hook(Box::new(|_| std::process::exit(74)));
    SharedCliPanicPolicy { _private: () }
}

/// Dedicated CLI entry. Its token records installation of the process policy;
/// unrelated embedding applications must not treat this as a general API.
pub fn serve_shared_cli(config: Config, _policy: SharedCliPanicPolicy) -> Result<(), LaunchError> {
    if !config.shared_frontend() {
        return Err(LaunchError::QualificationIncomplete);
    }
    #[cfg(feature = "native-http")]
    let mut context_slot = crate::shared_frontend::SharedContextSlot::try_reserve()
        .map_err(|_| LaunchError::QualificationIncomplete)?;
    let permit = qualification_gate()?;
    #[cfg(feature = "native-http")]
    {
        let mut admission = crate::session_loop::SharedAdmissionSlot::new();
        let mut frame = crate::shared_frontend::SharedRunFrame::new();
        let result = crate::shared_frontend::serve_shared_retained(
            config,
            &permit,
            &mut admission,
            &mut context_slot,
            &mut frame,
        );
        match result {
            Ok(receipt) => {
                eprintln!(
                    "shared checkpoint confirmed generation={}",
                    receipt.generation()
                );
                drop(frame);
                drop(admission);
                drop(context_slot);
                permit.finish()
            }
            Err(fault) if frame.has_custody() => {
                use std::io::Write;
                let generation = frame.retained_checkpoint_generation();
                let _ = writeln!(
                    std::io::stderr().lock(),
                    "shared session fault={fault:?} retained_checkpoint_generation={generation:?}; receipt observation does not establish native closure or supervisor completion"
                );
                crate::shared_frontend::fatal_unresolved(&frame)
            }
            Err(_) => {
                drop(frame);
                drop(admission);
                drop(context_slot);
                preserve_preparation_result(
                    Err(LaunchError::QualificationIncomplete),
                    permit.finish(),
                )
            }
        }
    }
    #[cfg(not(feature = "native-http"))]
    {
        let _ = config;
        preserve_preparation_result(Err(LaunchError::QualificationIncomplete), permit.finish())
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
    fn terminal_failure_keeps_motion_owner_and_actual_writer_fence_without_native_work()
    -> Result<(), String> {
        use ironleaf_host::{motion_checkpoint::capture_snapshot, session_custody::SessionCustody};
        use ironleaf_sim::{ground_locomotion::GroundControls, player_motion::MotionSnapshot};
        use std::{
            fs,
            sync::atomic::{AtomicU64, Ordering},
        };
        static NEXT: AtomicU64 = AtomicU64::new(0);
        struct Root(std::path::PathBuf);
        impl Drop for Root {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let base = fs::canonicalize(std::env::temp_dir()).map_err(|e| e.to_string())?;
        let mut created = None;
        for _ in 0..32 {
            let path = base.join(format!(
                "ironleaf-terminal-fence-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => {
                    created = Some(Root(path));
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.to_string()),
            }
        }
        let root = created.ok_or("owned temporary root capacity")?;
        let mut store = crate::session_custody::SessionStore::open(&root.0, None)
            .map_err(|e| format!("{e:?}"))?;
        let (_, bootstrap) = crate::assembly::assemble()?;
        let mut parts = bootstrap
            .into_session_parts()
            .map_err(|e| format!("{e:?}"))?;
        assert!(parts.motion.is_none());
        let p = parts.actor.position;
        let snapshot = MotionSnapshot {
            position: [
                f64::from(p.x) + 0.25,
                f64::from(p.y) + 0.5,
                f64::from(p.z) + 0.75,
            ],
            vertical_velocity: -0.25,
            grounded: false,
            jump_held: true,
            jump_delay: 0,
            controls: GroundControls {
                crouching: true,
                sprinting: false,
                jump_requested: false,
            },
        };
        parts.motion = Some(snapshot);
        let custody = SessionCustody::from_motion_parts(parts, [7; 16]);
        let before = custody
            .record(crate::config::WORLD_NAMESPACE)
            .map_err(|e| format!("{e:?}"))?;
        let error = LaunchError::SessionRetained(Box::new(custody));
        let LaunchError::SessionRetained(ref custody) = error else {
            return Err("fixture".into());
        };
        let address = custody.as_ref() as *const SessionCustody;
        error.retain_failed_session_fence(&mut store);
        drop(store);
        assert!(root.0.join(".ironleaf-writer.lock").exists());
        assert!(!root.0.join("playable.ilpf").exists());
        assert!(crate::session_custody::SessionStore::open(&root.0, None).is_err());
        let LaunchError::SessionRetained(custody) = error else {
            return Err("error replaced".into());
        };
        assert_eq!(custody.as_ref() as *const SessionCustody, address);
        assert_eq!(
            custody
                .record(crate::config::WORLD_NAMESPACE)
                .map_err(|e| format!("{e:?}"))?,
            before
        );
        assert_eq!(
            capture_snapshot(0, 0, custody.motion_snapshot().ok_or("lost motion")?),
            capture_snapshot(0, 0, snapshot)
        );
        assert_eq!(custody.item_count(), 8);
        Ok(())
    }
    #[test]
    fn supervisor_failure_cannot_replace_owned_private_session_state() -> Result<(), String> {
        let (_, bootstrap) = crate::assembly::assemble()?;
        let parts = bootstrap
            .into_session_parts()
            .map_err(|error| format!("{error:?}"))?;
        let custody =
            ironleaf_host::session_custody::SessionCustody::from_motion_parts(parts, [7; 16]);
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
