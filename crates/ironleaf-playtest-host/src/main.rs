//! Production launcher; no configuration can open unqualified gameplay admission.
use ironleaf_playtest_host::{
    assembly,
    config::MAXIMUM_ARGUMENT_BYTES,
    launch::{self, Launch},
};
use std::process::ExitCode;

const USAGE: &str = "Ironleaf original private playtest host\n\
Usage: ironleaf-playtest-host --help\n\
       ironleaf-playtest-host --check-config [--bind IP:PORT --fresh-world /var/lib/ironleaf-playtest/RUN_ID]\n\
       ironleaf-playtest-host --serve --bind IP:PORT --fresh-world /var/lib/ironleaf-playtest/RUN_ID --allow-uuid UUID\n\
       ironleaf-playtest-host --serve --bind IP:PORT --resume-world /var/lib/ironleaf-playtest/RUN_ID --epoch N --allow-uuid UUID\n\
       ironleaf-playtest-host --serve-shared --bind IP:PORT --resume-world /var/lib/ironleaf-playtest/RUN_ID --epoch N --allow-uuid UUID\n\
       ironleaf-playtest-host --serve-shared --bind IP:PORT --resume-world /var/lib/ironleaf-playtest/RUN_ID --epoch N --allow-uuid UUID --session-policy alpha30\n\
Direct/default admission remains closed. A guarded build requires live supervisor custody.\n\
Private membership requires one configured UUID matched only against sealed service identity.\n\
Check-config validates source configuration and original assembly only; no listener, native call or world write.";

fn main() -> ExitCode {
    let mut arguments = Vec::new();
    for argument in std::env::args_os().skip(1) {
        if arguments.len() == 11 {
            eprintln!("too many arguments\n{USAGE}");
            return ExitCode::from(64);
        }
        let Some(argument) = argument.to_str() else {
            eprintln!("argument must be UTF-8");
            return ExitCode::from(64);
        };
        if argument.len() > MAXIMUM_ARGUMENT_BYTES {
            eprintln!("argument exceeds bounded length");
            return ExitCode::from(64);
        }
        arguments.push(argument.to_owned());
    }
    let borrowed: Vec<_> = arguments.iter().map(String::as_str).collect();
    match launch::parse_launch(&borrowed) {
        Ok(Launch::Help) => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Ok(Launch::CheckConfig(config)) => match assembly::assemble() {
            Ok((configuration, bootstrap)) => {
                println!(
                    "Original configuration valid: bind={}, fresh-root={}, bootstrap-roles={}, configuration-bytes={}, native-http-compiled={}, guarded-launch-compiled={}; no launch attempted",
                    config.bind(),
                    config.fresh_world().display(),
                    bootstrap.queued_bootstrap(),
                    configuration.output_plan().total_bytes,
                    ironleaf_playtest_host::NATIVE_HTTP_COMPILED,
                    ironleaf_playtest_host::GUARDED_LAUNCH_COMPILED,
                );
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("original assembly rejected: {error}");
                ExitCode::from(78)
            }
        },
        Ok(Launch::Serve(config)) => match if config.shared_frontend() {
            let policy = launch::install_shared_cli_panic_policy();
            launch::serve_shared_cli(config, policy)
        } else {
            launch::serve(config)
        } {
            Ok(()) => ExitCode::SUCCESS,
            Err(launch::LaunchError::World(mut blocked)) => {
                blocked.retain_reconciliation_marker();
                eprintln!(
                    "terminal world failure: confirmed-sync={}; reconciliation marker and target/temp retained; automatic future open refused. No retry/cleanup. CLI exit can lose unsaved memory; marker is not recovery or durability.",
                    blocked.confirmed_sync()
                );
                ExitCode::from(74)
            }
            Err(launch::LaunchError::SharedUnresolved) => {
                eprintln!(
                    "shared session unresolved at process termination; reconciliation marker remains required. Native closure and checkpoint are unproved; supervisor cleanup is separate."
                );
                ExitCode::from(74)
            }
            Err(error) => {
                eprintln!("playtest launch refused: {error:?}");
                ExitCode::from(78)
            }
        },
        Ok(Launch::Disabled) => {
            eprintln!("playtest launch refused: QualificationIncomplete\n{USAGE}");
            ExitCode::from(78)
        }
        Err(error) => {
            eprintln!("configuration rejected: {error:?}\n{USAGE}");
            ExitCode::from(64)
        }
    }
}
