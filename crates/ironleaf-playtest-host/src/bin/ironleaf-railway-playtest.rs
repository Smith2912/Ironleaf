//! Fixed headless worker; the existing service's source entrypoint owns restart.
use ironleaf_playtest_host::{
    railway_config::RailwayConfig,
    railway_playtest::{self, RailwayError},
};
use std::process::ExitCode;
fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args_os().skip(1).take(2).collect();
    let checking = if arguments == ["--check-config"] {
        true
    } else if arguments == ["--serve"] {
        false
    } else {
        eprintln!(
            "Use --check-config or --serve; source/environment selects only the fixed Railway TCP25565 worker."
        );
        return ExitCode::from(64);
    };
    let Ok(uuid) = std::env::var("IRONLEAF_ALLOWED_UUID") else {
        eprintln!("One eligible UUID is required");
        return ExitCode::from(78);
    };
    let Ok(config) = RailwayConfig::new(&uuid) else {
        eprintln!("Eligible UUID configuration refused");
        return ExitCode::from(78);
    };
    if checking {
        println!(
            "Original Railway worker config valid: TCP25565; fixed 60-second Play profile; in-memory world; no runtime/native/network started."
        );
        return ExitCode::SUCCESS;
    }
    match railway_playtest::run(config) {
        Ok(()) => ExitCode::SUCCESS,
        Err(RailwayError::Setup(reason)) => {
            eprintln!("Original Railway worker setup refused: {reason}");
            ExitCode::from(78)
        }
        Err(RailwayError::Connection(reason)) => {
            eprintln!(
                "Original Railway pre-login/status connection ended: {reason}; authentication not started"
            );
            ExitCode::from(1)
        }
        Err(RailwayError::Session(error)) => {
            // Runtime reasons are code-owned static literals, never error stacks,
            // peer names/addresses, service responses or cryptographic payloads.
            let reason = match error {
                ironleaf_playtest_host::launch::LaunchError::Runtime(reason) => reason,
                _ => "non-runtime session refusal",
            };
            eprintln!("Original Railway login/session ended: {reason}; world discarded");
            ExitCode::from(1)
        }
    }
}
