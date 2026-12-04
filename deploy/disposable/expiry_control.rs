//! Original opt-in deployment control; no gameplay, save, auth or network IO.
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

const PROJECT: &str = "1b356c1f-9ae3-4808-a6c1-1ae35a36d812";
const ENVIRONMENT: &str = "32097378-36b9-45c6-8ecc-ef9d3244a4dd";
const ORIGINAL_SERVICE: &str = "0da3f945-d423-467c-8936-863013def4dc";
const WINDOW_SECONDS: u64 = 1800;
const TIMEOUT: &str = "/usr/bin/timeout";
const ENTRYPOINT: &str = "/usr/local/bin/ironleaf-disposable-entrypoint";
const CONTROL_ROOT: &str = "/tmp/ironleaf-disposable-control";
const MAXIMUM_ATTEMPTS: u8 = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Refusal {
    Configuration,
    Epoch,
    Window,
    Clock,
    Expired,
}

struct Context<'a> {
    project: &'a str,
    environment: &'a str,
    actual_service: &'a str,
    approved_service: &'a str,
    root: Option<&'a str>,
    epoch: Option<&'a str>,
    profile: &'a str,
    world_mode: &'a str,
    session_policy: &'a str,
}

#[derive(Debug, PartialEq, Eq)]
struct ExecPlan {
    program: &'static str,
    arguments: Vec<String>,
    remaining: u64,
    expires: u64,
}

fn refresh_remaining(mut plan: ExecPlan, now: u64) -> Result<ExecPlan, Refusal> {
    let remaining = plan
        .expires
        .checked_sub(now)
        .filter(|value| *value > 0)
        .ok_or(Refusal::Expired)?;
    if remaining > plan.remaining || remaining > WINDOW_SECONDS {
        return Err(Refusal::Clock);
    }
    plan.remaining = remaining;
    *plan.arguments.get_mut(2).ok_or(Refusal::Configuration)? = format!("{remaining}s");
    Ok(plan)
}

fn unix_now() -> Result<u64, Refusal> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Refusal::Clock)
        .map(|duration| duration.as_secs())
}

fn uuid(value: &str) -> bool {
    value.len() == 36
        && value.bytes().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_digit() || matches!(byte, b'a'..=b'f')
            }
        })
}

fn epoch(value: &str) -> Result<u64, Refusal> {
    // A finite canonical Unix-seconds domain (through year2286), no signs,
    // whitespace, Unicode digits, leading zero or shell arithmetic input.
    if value.len() != 10
        || value.starts_with('0')
        || !value.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(Refusal::Epoch);
    }
    value.parse().map_err(|_| Refusal::Epoch)
}

fn grant(
    service: &str,
    deployment: &str,
    replica: &str,
    issued: &str,
    expires: &str,
) -> Result<Vec<u8>, Refusal> {
    if !uuid(service)
        || service == ORIGINAL_SERVICE
        || !uuid(deployment)
        || !uuid(replica)
        || epoch(expires)?.checked_sub(epoch(issued)?) != Some(WINDOW_SECONDS)
    {
        return Err(Refusal::Configuration);
    }
    Ok(format!("ironleaf-disposable-v1\n{service}\n{deployment}\n{replica}\n{issued}\n{expires}\n{MAXIMUM_ATTEMPTS}\n").into_bytes())
}

fn read_marker(path: &Path) -> io::Result<Vec<u8>> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() || metadata.file_type().is_symlink() || metadata.len() > 512 {
        return Err(io::Error::other("refused marker shape"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if metadata.uid() != 2626 || metadata.mode() & 0o777 != 0o600 || metadata.nlink() != 1 {
            return Err(io::Error::other("refused marker ownership"));
        }
    }
    let mut file = File::open(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let opened = file.metadata()?;
        if opened.dev() != metadata.dev() || opened.ino() != metadata.ino() {
            return Err(io::Error::other("marker identity changed"));
        }
    }
    let mut bytes = Vec::new();
    Read::by_ref(&mut file).take(513).read_to_end(&mut bytes)?;
    if bytes.len() > 512 {
        return Err(io::Error::other("marker byte limit"));
    }
    Ok(bytes)
}

fn marker_root(root: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(root)?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err(io::Error::other("refused control root"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if metadata.uid() != 2626 || metadata.mode() & 0o777 != 0o700 {
            return Err(io::Error::other("refused control root ownership"));
        }
    }
    Ok(())
}

fn new_marker(path: &Path, expected: &[u8]) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(expected)?;
    file.sync_all()?;
    #[cfg(unix)]
    File::open(
        path.parent()
            .ok_or_else(|| io::Error::other("marker parent"))?,
    )?
    .sync_all()?;
    Ok(())
}

fn claim_window(root: &Path, expected: &[u8]) -> io::Result<()> {
    marker_root(root)?;
    if read_marker(&root.join("grant"))? != expected {
        return Err(io::Error::other("wrong instance grant"));
    }
    // Exclusive and never removed/refunded: restarting this control fails
    // closed instead of restoring a fresh attempt budget.
    new_marker(&root.join("window-consumed"), expected)
}

fn reserve_attempt(root: &Path, expected: &[u8]) -> io::Result<Option<u8>> {
    marker_root(root)?;
    if read_marker(&root.join("grant"))? != expected
        || read_marker(&root.join("window-consumed"))? != expected
    {
        return Err(io::Error::other("unadmitted window"));
    }
    for index in 0..MAXIMUM_ATTEMPTS {
        let path = root.join(format!("attempt-{index:02}"));
        match new_marker(&path, expected) {
            Ok(()) => return Ok(Some(index)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                if read_marker(&path)? != expected {
                    return Err(io::Error::other("wrong attempt lineage"));
                }
            }
            Err(error) => return Err(error),
        }
    }
    Ok(None)
}

fn environment_grant() -> Result<Vec<u8>, Refusal> {
    let value = |name| std::env::var(name).map_err(|_| Refusal::Configuration);
    grant(
        &value("RAILWAY_SERVICE_ID")?,
        &value("RAILWAY_DEPLOYMENT_ID")?,
        &value("RAILWAY_REPLICA_ID")?,
        &value("IRONLEAF_DISPOSABLE_ISSUED_UNIX")?,
        &value("IRONLEAF_DISPOSABLE_EXPIRES_UNIX")?,
    )
}

fn plan(context: &Context<'_>, issued: &str, expires: &str, now: u64) -> Result<ExecPlan, Refusal> {
    let valid_profile = matches!(context.profile, "legacy8" | "material64");
    let valid_policy = matches!(context.session_policy, "railway60" | "alpha30");
    let valid_persistence = match context.world_mode {
        "yard" => context.root == Some("/app") && context.epoch == Some("fresh"),
        "normal-surface-preview" | "normal-region-preview" => {
            context.root.is_none() && context.epoch.is_none()
        }
        _ => false,
    };
    if context.project != PROJECT
        || context.environment != ENVIRONMENT
        || !uuid(context.actual_service)
        || context.actual_service != context.approved_service
        || context.actual_service == ORIGINAL_SERVICE
        || !valid_profile
        || !valid_policy
        || !valid_persistence
    {
        return Err(Refusal::Configuration);
    }
    let issued = epoch(issued)?;
    let expires = epoch(expires)?;
    if expires.checked_sub(issued) != Some(WINDOW_SECONDS) {
        return Err(Refusal::Window);
    }
    if now < issued {
        return Err(Refusal::Clock);
    }
    let remaining = expires
        .checked_sub(now)
        .filter(|value| *value > 0)
        .ok_or(Refusal::Expired)?;
    if remaining > WINDOW_SECONDS {
        return Err(Refusal::Window);
    }
    Ok(ExecPlan {
        program: TIMEOUT,
        arguments: vec![
            "--signal=TERM".into(),
            "--kill-after=2s".into(),
            format!("{remaining}s"),
            ENTRYPOINT.into(),
        ],
        remaining,
        expires,
    })
}

fn optional_env(name: &str) -> Result<Option<String>, Refusal> {
    match std::env::var(name) {
        Ok(value) => Ok(Some(value)),
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(std::env::VarError::NotUnicode(_)) => Err(Refusal::Configuration),
    }
}

fn environment_plan() -> Result<ExecPlan, Refusal> {
    let names = [
        "RAILWAY_PROJECT_ID",
        "RAILWAY_ENVIRONMENT_ID",
        "RAILWAY_SERVICE_ID",
        "IRONLEAF_DISPOSABLE_SERVICE_ID",
        "IRONLEAF_YARD_PROFILE",
        "IRONLEAF_DISPOSABLE_ISSUED_UNIX",
        "IRONLEAF_DISPOSABLE_EXPIRES_UNIX",
    ];
    let values = names
        .iter()
        .map(|name| std::env::var(name).map_err(|_| Refusal::Configuration))
        .collect::<Result<Vec<_>, _>>()?;
    let root = optional_env("IRONLEAF_SESSION_ROOT")?;
    let epoch = optional_env("IRONLEAF_SESSION_EPOCH")?;
    let world_mode = optional_env("IRONLEAF_WORLD_MODE")?;
    let session_policy = optional_env("IRONLEAF_SESSION_POLICY")?;
    let now = unix_now()?;
    plan(
        &Context {
            project: &values[0],
            environment: &values[1],
            actual_service: &values[2],
            approved_service: &values[3],
            root: root.as_deref(),
            epoch: epoch.as_deref(),
            profile: &values[4],
            world_mode: world_mode.as_deref().unwrap_or("yard"),
            session_policy: session_policy.as_deref().unwrap_or("railway60"),
        },
        &values[5],
        &values[6],
        now,
    )
}

fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args_os().skip(1).take(2).collect();
    let reserving = arguments == ["--reserve-attempt"];
    if !arguments.is_empty() && !reserving {
        eprintln!("Original disposable control refused arguments");
        return ExitCode::from(64);
    }
    let Ok(initial_plan) = environment_plan() else {
        // Do not print environment values or change any admission/auth check.
        eprintln!("Original disposable control refused configuration or expired grant");
        return ExitCode::from(78);
    };
    let Ok(expected) = environment_grant() else {
        eprintln!("Original disposable control refused instance grant context");
        return ExitCode::from(78);
    };
    if reserving {
        return match reserve_attempt(Path::new(CONTROL_ROOT), &expected) {
            Ok(Some(_)) => match unix_now().and_then(|now| refresh_remaining(initial_plan, now)) {
                Ok(_) => ExitCode::SUCCESS,
                Err(_) => ExitCode::from(78),
            },
            Ok(None) => ExitCode::from(90),
            Err(_) => ExitCode::from(78),
        };
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let mut waiting_plan = initial_plan;
        // Only an operator-published exact instance grant can start workers.
        // Fresh containers have no grant; they hold only until the SAME expiry.
        loop {
            if waiting_plan.remaining == 0 {
                return ExitCode::from(78);
            }
            match marker_root(Path::new(CONTROL_ROOT)) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    let Ok(current) = environment_plan() else {
                        return ExitCode::from(78);
                    };
                    waiting_plan = current;
                    continue;
                }
                Err(_) => return ExitCode::from(78),
            }
            match read_marker(&Path::new(CONTROL_ROOT).join("grant")) {
                Ok(bytes) if bytes == expected => break,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                _ => return ExitCode::from(78),
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
            let Ok(current) = environment_plan() else {
                return ExitCode::from(78);
            };
            waiting_plan = current;
        }
        let Ok(current) = environment_plan() else {
            return ExitCode::from(78);
        };
        let plan = current;
        if claim_window(Path::new(CONTROL_ROOT), &expected).is_err() {
            return ExitCode::from(78);
        }
        // File and directory sync may consume the whole allowance. Sample
        // after it, shorten the exec duration, and never refund a marker.
        let Ok(plan) = unix_now().and_then(|now| refresh_remaining(plan, now)) else {
            return ExitCode::from(78);
        };
        eprintln!(
            "Original disposable deadline admitted remaining_seconds={} expires_unix={}",
            plan.remaining, plan.expires
        );
        // Replace this process. No supervisor-owned child, retry, shell/eval or
        // refreshed deadline. GNU timeout owns Linux process-group signaling;
        // the original entrypoint retains its TERM forwarding and per-worker
        // bounds. Real target-image signal behavior still requires validation.
        let _error = std::process::Command::new(plan.program)
            .args(&plan.arguments)
            .exec();
        eprintln!("Original disposable control could not exec its fixed timeout");
        ExitCode::from(70)
    }
    #[cfg(not(unix))]
    {
        let _ = initial_plan;
        eprintln!("Original disposable control requires the approved Unix runtime");
        ExitCode::from(78)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ISSUED: u64 = 1_700_000_000;
    const NEW_SERVICE: &str = "11111111-2222-3333-4444-555555555555";
    fn context() -> Context<'static> {
        Context {
            project: PROJECT,
            environment: ENVIRONMENT,
            actual_service: NEW_SERVICE,
            approved_service: NEW_SERVICE,
            root: Some("/app"),
            epoch: Some("fresh"),
            profile: "legacy8",
            world_mode: "yard",
            session_policy: "railway60",
        }
    }
    fn at(now: u64) -> Result<ExecPlan, Refusal> {
        plan(
            &context(),
            &ISSUED.to_string(),
            &(ISSUED + WINDOW_SECONDS).to_string(),
            now,
        )
    }
    #[test]
    fn canonical_epoch_refuses_missing_malformed_and_unbounded_input() {
        for value in [
            "",
            "0",
            "170000000",
            "0170000000",
            "+1700000000",
            "-1700000000",
            "1700000000 ",
            " 1700000000",
            "1700000000\n",
            "17000000000",
            "１７００００００００",
            "17000;0000",
        ] {
            assert_eq!(epoch(value), Err(Refusal::Epoch), "{value:?}");
        }
        assert_eq!(epoch("1700000000"), Ok(ISSUED));
        assert_eq!(epoch("9999999999"), Ok(9_999_999_999));
    }
    #[test]
    fn exact_window_and_last_second_are_bounded() {
        assert_eq!(at(ISSUED).unwrap().remaining, 1800);
        assert_eq!(at(ISSUED + 1799).unwrap().remaining, 1);
    }
    #[test]
    fn same_grant_across_process_restarts_never_refreshes_expiry() {
        let starts = [ISSUED, ISSUED + 10, ISSUED + 600, ISSUED + 1799];
        let mut previous = 1801;
        for now in starts {
            let current = at(now).unwrap();
            assert_eq!(current.expires, ISSUED + 1800);
            assert!(current.remaining < previous);
            assert_eq!(now + current.remaining, ISSUED + 1800);
            previous = current.remaining;
        }
    }
    #[test]
    fn expired_and_future_clock_grants_refuse_before_exec_plan() {
        assert_eq!(at(ISSUED + 1800), Err(Refusal::Expired));
        assert_eq!(at(ISSUED + 1801), Err(Refusal::Expired));
        assert_eq!(at(ISSUED - 1), Err(Refusal::Clock));
    }
    #[test]
    fn operator_cannot_choose_longer_shorter_zero_or_reversed_window() {
        for delta in [0, 1, 1799, 1801, 999_999] {
            assert_eq!(
                plan(
                    &context(),
                    &ISSUED.to_string(),
                    &(ISSUED + delta).to_string(),
                    ISSUED
                ),
                Err(Refusal::Window)
            );
        }
        assert_eq!(
            plan(
                &context(),
                &ISSUED.to_string(),
                &(ISSUED - 1).to_string(),
                ISSUED
            ),
            Err(Refusal::Window)
        );
    }
    #[test]
    fn bounded_production_exec_plan_has_fixed_program_signal_and_cleanup_arguments() {
        let actual = at(ISSUED + 37).unwrap();
        assert_eq!(actual.program, "/usr/bin/timeout");
        assert_eq!(
            actual.arguments,
            ["--signal=TERM", "--kill-after=2s", "1763s", ENTRYPOINT]
        );
        assert!(!actual
            .arguments
            .iter()
            .any(|value| value == "--foreground" || value == "--preserve-status"));
    }
    #[test]
    fn wrong_project_environment_or_service_cannot_target_original() {
        let mut value = context();
        value.project = "wrong";
        assert_eq!(
            plan(&value, "1700000000", "1700001800", ISSUED),
            Err(Refusal::Configuration)
        );
        let mut value = context();
        value.environment = "wrong";
        assert_eq!(
            plan(&value, "1700000000", "1700001800", ISSUED),
            Err(Refusal::Configuration)
        );
        let mut value = context();
        value.actual_service = ORIGINAL_SERVICE;
        value.approved_service = ORIGINAL_SERVICE;
        assert_eq!(
            plan(&value, "1700000000", "1700001800", ISSUED),
            Err(Refusal::Configuration)
        );
        let mut value = context();
        value.approved_service = ORIGINAL_SERVICE;
        assert_eq!(
            plan(&value, "1700000000", "1700001800", ISSUED),
            Err(Refusal::Configuration)
        );
        let mut value = context();
        value.actual_service = "not-a-service";
        value.approved_service = "not-a-service";
        assert_eq!(
            plan(&value, "1700000000", "1700001800", ISSUED),
            Err(Refusal::Configuration)
        );
    }
    #[test]
    fn only_explicit_finite_modes_profiles_and_session_policies_are_admitted() {
        for root in [
            Some("/pumpkin"),
            Some("/app/other"),
            Some(""),
            Some("."),
            None,
        ] {
            let mut value = context();
            value.root = root;
            assert_eq!(
                plan(&value, "1700000000", "1700001800", ISSUED),
                Err(Refusal::Configuration)
            );
        }
        for epoch in [Some("7"), None] {
            let mut value = context();
            value.epoch = epoch;
            assert_eq!(
                plan(&value, "1700000000", "1700001800", ISSUED),
                Err(Refusal::Configuration)
            );
        }
        for profile in ["legacy8", "material64"] {
            let mut value = context();
            value.profile = profile;
            assert!(plan(&value, "1700000000", "1700001800", ISSUED).is_ok());
        }
        let mut value = context();
        value.profile = "other";
        assert_eq!(
            plan(&value, "1700000000", "1700001800", ISSUED),
            Err(Refusal::Configuration)
        );
        let mut value = context();
        value.session_policy = "alpha30";
        assert!(plan(&value, "1700000000", "1700001800", ISSUED).is_ok());
        let mut value = context();
        value.session_policy = "other";
        assert_eq!(
            plan(&value, "1700000000", "1700001800", ISSUED),
            Err(Refusal::Configuration)
        );
        for world_mode in ["normal-region-preview", "normal-surface-preview"] {
            let mut value = context();
            value.world_mode = world_mode;
            assert_eq!(
                plan(&value, "1700000000", "1700001800", ISSUED),
                Err(Refusal::Configuration)
            );
            value.root = None;
            value.epoch = None;
            value.profile = "material64";
            value.session_policy = "alpha30";
            assert!(plan(&value, "1700000000", "1700001800", ISSUED).is_ok());
        }
        let mut value = context();
        value.world_mode = "unknown";
        assert_eq!(
            plan(&value, "1700000000", "1700001800", ISSUED),
            Err(Refusal::Configuration)
        );
    }

    fn bounded_root() -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!(
            "ironleaf-expiry-contract-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        }
        root
    }
    fn bounded_grant() -> Vec<u8> {
        grant(
            NEW_SERVICE,
            "22222222-2222-3333-4444-555555555555",
            "33333333-2222-3333-4444-555555555555",
            "1700000000",
            "1700001800",
        )
        .unwrap()
    }
    fn bounded_cleanup(root: &Path) {
        // Exact owned fixture only; no recursive delete or game/server data.
        for item in fs::read_dir(root).unwrap() {
            fs::remove_file(item.unwrap().path()).unwrap();
        }
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn bounded_grant_is_exact_instance_and_fixed_total() {
        let value = bounded_grant();
        assert_eq!(value, b"ironleaf-disposable-v1\n11111111-2222-3333-4444-555555555555\n22222222-2222-3333-4444-555555555555\n33333333-2222-3333-4444-555555555555\n1700000000\n1700001800\n32\n");
        assert!(grant(
            ORIGINAL_SERVICE,
            NEW_SERVICE,
            NEW_SERVICE,
            "1700000000",
            "1700001800"
        )
        .is_err());
        assert!(grant(NEW_SERVICE, "bad", NEW_SERVICE, "1700000000", "1700001800").is_err());
    }
    #[test]
    fn bounded_atomic_claim_refuses_control_restart_without_reset() {
        let root = bounded_root();
        let value = bounded_grant();
        new_marker(&root.join("grant"), &value).unwrap();
        claim_window(&root, &value).unwrap();
        assert!(claim_window(&root, &value).is_err());
        assert_eq!(reserve_attempt(&root, &value).unwrap(), Some(0));
        assert!(claim_window(&root, &value).is_err());
        assert_eq!(reserve_attempt(&root, &value).unwrap(), Some(1));
        bounded_cleanup(&root);
    }
    #[test]
    fn bounded_attempts_reserve_before_work_and_never_refund_failures() {
        let root = bounded_root();
        let value = bounded_grant();
        new_marker(&root.join("grant"), &value).unwrap();
        claim_window(&root, &value).unwrap();
        // Every call is a new filesystem observation, as for separate control
        // invocations. No in-memory counter can reset the reserved slots.
        for expected in 0..MAXIMUM_ATTEMPTS {
            assert_eq!(reserve_attempt(&root, &value).unwrap(), Some(expected));
        }
        assert_eq!(reserve_attempt(&root, &value).unwrap(), None);
        assert_eq!(reserve_attempt(&root, &value).unwrap(), None);
        bounded_cleanup(&root);
    }
    #[test]
    fn bounded_new_container_or_changed_replica_has_no_admission() {
        let root = bounded_root();
        let value = bounded_grant();
        assert!(claim_window(&root, &value).is_err());
        assert!(reserve_attempt(&root, &value).is_err());
        new_marker(&root.join("grant"), &value).unwrap();
        let other = grant(
            NEW_SERVICE,
            NEW_SERVICE,
            NEW_SERVICE,
            "1700000000",
            "1700001800",
        )
        .unwrap();
        assert!(claim_window(&root, &other).is_err());
        assert!(reserve_attempt(&root, &other).is_err());
        bounded_cleanup(&root);
    }
    #[test]
    fn post_io_expiry_refuses_without_refunding_durable_reservations() {
        let root = bounded_root();
        let value = bounded_grant();
        new_marker(&root.join("grant"), &value).unwrap();
        let before_claim = at(ISSUED + 1799).unwrap();
        claim_window(&root, &value).unwrap();
        assert_eq!(
            refresh_remaining(before_claim, ISSUED + 1802),
            Err(Refusal::Expired)
        );
        assert!(claim_window(&root, &value).is_err());
        let before_slot = at(ISSUED + 1799).unwrap();
        assert_eq!(reserve_attempt(&root, &value).unwrap(), Some(0));
        assert_eq!(
            refresh_remaining(before_slot, ISSUED + 1800),
            Err(Refusal::Expired)
        );
        assert_eq!(read_marker(&root.join("attempt-00")).unwrap(), value);
        bounded_cleanup(&root);
    }
    #[test]
    fn post_io_remaining_shortens_exec_and_refuses_backwards_clock() {
        let value = refresh_remaining(at(ISSUED + 1790).unwrap(), ISSUED + 1795).unwrap();
        assert_eq!(value.remaining, 5);
        assert_eq!(value.arguments[2], "5s");
        assert_eq!(value.expires, ISSUED + 1800);
        assert_eq!(refresh_remaining(value, ISSUED + 1794), Err(Refusal::Clock));
    }
}
