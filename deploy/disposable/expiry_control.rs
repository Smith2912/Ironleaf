//! Original opt-in deployment control; no gameplay, save, auth or network IO.
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

const PROJECT: &str = "1b356c1f-9ae3-4808-a6c1-1ae35a36d812";
const ENVIRONMENT: &str = "32097378-36b9-45c6-8ecc-ef9d3244a4dd";
const ORIGINAL_SERVICE: &str = "0da3f945-d423-467c-8936-863013def4dc";
const WINDOW_SECONDS: u64 = 1800;
const TIMEOUT: &str = "/usr/bin/timeout";
const ENTRYPOINT: &str = "/usr/local/bin/ironleaf-railway-entrypoint";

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
    root: &'a str,
    epoch: &'a str,
    profile: &'a str,
}

#[derive(Debug, PartialEq, Eq)]
struct ExecPlan {
    program: &'static str,
    arguments: Vec<String>,
    remaining: u64,
    expires: u64,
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

fn plan(context: &Context<'_>, issued: &str, expires: &str, now: u64) -> Result<ExecPlan, Refusal> {
    if context.project != PROJECT
        || context.environment != ENVIRONMENT
        || !uuid(context.actual_service)
        || context.actual_service != context.approved_service
        || context.actual_service == ORIGINAL_SERVICE
        || context.root != "/app"
        || context.epoch != "fresh"
        || context.profile != "legacy8"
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

fn environment_plan() -> Result<ExecPlan, Refusal> {
    let names = [
        "RAILWAY_PROJECT_ID",
        "RAILWAY_ENVIRONMENT_ID",
        "RAILWAY_SERVICE_ID",
        "IRONLEAF_DISPOSABLE_SERVICE_ID",
        "IRONLEAF_SESSION_ROOT",
        "IRONLEAF_SESSION_EPOCH",
        "IRONLEAF_YARD_PROFILE",
        "IRONLEAF_DISPOSABLE_ISSUED_UNIX",
        "IRONLEAF_DISPOSABLE_EXPIRES_UNIX",
    ];
    let values = names
        .iter()
        .map(|name| std::env::var(name).map_err(|_| Refusal::Configuration))
        .collect::<Result<Vec<_>, _>>()?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Refusal::Clock)?
        .as_secs();
    plan(
        &Context {
            project: &values[0],
            environment: &values[1],
            actual_service: &values[2],
            approved_service: &values[3],
            root: &values[4],
            epoch: &values[5],
            profile: &values[6],
        },
        &values[7],
        &values[8],
        now,
    )
}

fn main() -> ExitCode {
    if std::env::args_os().skip(1).next().is_some() {
        eprintln!("Original disposable control refused arguments");
        return ExitCode::from(64);
    }
    let Ok(plan) = environment_plan() else {
        // Do not print environment values or change any admission/auth check.
        eprintln!("Original disposable control refused configuration or expired grant");
        return ExitCode::from(78);
    };
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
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
        let _ = plan;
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
            root: "/app",
            epoch: "fresh",
            profile: "legacy8",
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
    fn production_exec_plan_has_fixed_program_signal_and_cleanup_arguments() {
        let actual = at(ISSUED + 37).unwrap();
        assert_eq!(actual.program, "/usr/bin/timeout");
        assert_eq!(
            actual.arguments,
            ["--signal=TERM", "--kill-after=2s", "1763s", ENTRYPOINT]
        );
        assert!(
            !actual
                .arguments
                .iter()
                .any(|value| value == "--foreground" || value == "--preserve-status")
        );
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
    fn only_explicit_fresh_owned_root_and_legacy_policy_are_admitted() {
        for root in ["/pumpkin", "/app/other", "", "."] {
            let mut value = context();
            value.root = root;
            assert_eq!(
                plan(&value, "1700000000", "1700001800", ISSUED),
                Err(Refusal::Configuration)
            );
        }
        let mut value = context();
        value.epoch = "7";
        assert_eq!(
            plan(&value, "1700000000", "1700001800", ISSUED),
            Err(Refusal::Configuration)
        );
        let mut value = context();
        value.profile = "material64";
        assert_eq!(
            plan(&value, "1700000000", "1700001800", ISSUED),
            Err(Refusal::Configuration)
        );
    }
}
