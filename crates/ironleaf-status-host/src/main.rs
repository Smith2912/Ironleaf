use ironleaf_status_host::{
    config::{Launch, USAGE, parse_launch},
    runtime,
};
use std::process::ExitCode;

fn main() -> ExitCode {
    // Arguments originate at the local host. Reject before any socket API.
    let mut args = Vec::new();
    if args.try_reserve_exact(6).is_err() {
        eprintln!("argument allocation failed");
        return ExitCode::FAILURE;
    }
    for arg in std::env::args_os().skip(1) {
        if args.len() == 6 {
            eprintln!("too many arguments\n{USAGE}");
            return ExitCode::FAILURE;
        }
        let Some(arg) = arg.to_str() else {
            eprintln!("arguments must be UTF-8");
            return ExitCode::FAILURE;
        };
        if arg.len() > 64 {
            eprintln!("argument too long");
            return ExitCode::FAILURE;
        }
        args.push(arg.to_owned());
    }
    let mut borrowed = Vec::new();
    if borrowed.try_reserve_exact(args.len()).is_err() {
        eprintln!("argument allocation failed");
        return ExitCode::FAILURE;
    }
    borrowed.extend(args.iter().map(String::as_str));
    match parse_launch(&borrowed) {
        Ok(Launch::Disabled | Launch::Help) => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("configuration rejected: {error:?}\n{USAGE}");
            ExitCode::FAILURE
        }
        Ok(Launch::StatusOnly(config)) => match runtime::run(&config) {
            Ok(report) => {
                println!("status host stopped: {report:?}");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("status host failed: {error:?}");
                ExitCode::FAILURE
            }
        },
    }
}
