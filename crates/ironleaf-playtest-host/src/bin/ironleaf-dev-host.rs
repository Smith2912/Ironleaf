//! Explicit opt-in Linux development binary; no default/protected launch route.
use ironleaf_playtest_host::{
    assembly,
    dev_config::{self, DevCommand},
    development,
};
use std::process::ExitCode;
const USAGE: &str = "Ironleaf ORIGINAL development host (Linux x86-64 GNU)\n\
Usage: ironleaf-dev-host --check-config --allow-uuid UUID [--port PORT]\n\
       ironleaf-dev-host --serve --allow-uuid UUID [--port PORT]\n\
IPv4 loopback only; online authentication; disposable in-memory world.\n\
30s total, 10s authentication, 16 active Play envelopes. Enter/EOF requests stop.\n\
Ctrl+C is an immediate OS termination, not a graceful disconnect.\n\
No guaranteed ordinary-client join; no qualification or persistent save.\n\
Live execution requires separate approval and a hard external process timeout.";
fn main() -> ExitCode {
    let mut arguments = Vec::new();
    for argument in std::env::args_os().skip(1) {
        if arguments.len() >= 5 {
            eprintln!("too many development arguments");
            return ExitCode::from(64);
        }
        let Some(value) = argument.to_str().filter(|s| s.len() <= 128) else {
            eprintln!("bounded UTF8 arguments required");
            return ExitCode::from(64);
        };
        arguments.push(value.to_owned());
    }
    let borrowed: Vec<_> = arguments.iter().map(String::as_str).collect();
    match dev_config::parse(&borrowed) {
        Ok(DevCommand::Help) => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Ok(DevCommand::Check(config)) => match assembly::assemble() {
            Ok(_) => {
                println!(
                    "Development configuration valid for {}; no runtime, native, listener or world write.",
                    config.bind()
                );
                ExitCode::SUCCESS
            }
            Err(_) => {
                eprintln!("in-memory assembly rejected");
                ExitCode::from(78)
            }
        },
        Ok(DevCommand::Serve(config)) => match development::run(config) {
            Ok(()) => {
                println!("Development session ended; in-memory world discarded.");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("Development session ended: {error:?}; in-memory world discarded.");
                ExitCode::from(78)
            }
        },
        Err(error) => {
            eprintln!("Development configuration rejected: {error:?}\n{USAGE}");
            ExitCode::from(64)
        }
    }
}
