//! Separate development entry point; no protected permit or qualification claim.
//! One loopback session and in-memory world. Native/TLS work is cooperative;
//! an external process timeout is required for a hard wall-clock stop.
use crate::{
    assembly,
    config::FinitePolicy,
    dev_config::DevConfig,
    launch::LaunchError,
    session_loop::{self, SessionInput},
};
use ironleaf_attempt_budget_candidate::Cancellation;
use ironleaf_native_offline_candidate::{KeyMode, NativeLogin};
use std::{
    io::{self, Read},
    net::TcpListener,
    time::{Duration, Instant},
};

// No allocation, line accumulation, signal dependency or unbounded log stream.
// One byte, EOF or input error requests stop. The sole console thread can remain
// blocked until process exit; it is never joined on the session shutdown path.
fn read_stop(mut input: impl Read, stop: &Cancellation) {
    let mut byte = [0u8; 1];
    loop {
        match input.read(&mut byte) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            _ => {
                stop.cancel();
                return;
            }
        }
    }
}
fn check(stop: &Cancellation, deadline: Instant) -> Result<(), LaunchError> {
    if stop.is_cancelled() {
        Err(LaunchError::Runtime("development stop requested"))
    } else if Instant::now() >= deadline {
        Err(LaunchError::Runtime("original auth deadline expired"))
    } else {
        Ok(())
    }
}
/// Effectful opt-in development mode. Never called by protected launch/checks.
/// Requires separate authorization before listening or running native/auth work.
pub fn run(config: DevConfig) -> Result<(), LaunchError> {
    let stop = Cancellation::new();
    let console_stop = stop.clone();
    std::thread::Builder::new()
        .name("development-console-stop".into())
        .spawn(move || read_stop(io::stdin(), &console_stop))
        .map_err(|_| LaunchError::Runtime("development console thread unavailable"))?;
    let result = run_inner(config, &stop);
    match result {
        Err(LaunchError::Runtime(
            "development stop requested" | "development authentication stopped or expired",
        )) if stop.is_cancelled() => Ok(()),
        other => other,
    }
}
fn run_inner(config: DevConfig, stop: &Cancellation) -> Result<(), LaunchError> {
    let started = Instant::now();
    let auth_deadline = started + FinitePolicy::FIXED.auth_limit;
    let whole_deadline = started + FinitePolicy::FIXED.whole_limit;
    check(stop, auth_deadline)?;
    let (configuration, bootstrap) = assembly::assemble_gameplay(
        ironleaf_session_policy::SessionPolicy::Diagnostic,
        config.gameplay(),
    )
    .map_err(|_| LaunchError::Runtime("configured in-memory assembly failed"))?;
    let store = crate::session_custody::optional_from_environment()
        .map_err(|error| LaunchError::SessionStore(Box::new(error)))?;
    let (store, reservation) =
        crate::session_custody::prepare_optional_bootstrap_reservation(store, &bootstrap)
            .map_err(|error| LaunchError::SessionStore(Box::new(error)))?;
    let reservation = reservation.as_ref().unwrap_or(&bootstrap);
    let maximum_bootstrap_bytes = reservation.staged_bytes();
    let plan = assembly::session_plan(auth_deadline, whole_deadline, &configuration, reservation)
        .map_err(|_| LaunchError::Runtime("finite stage reservations rejected"))?;
    check(stop, auth_deadline)?;
    let login = NativeLogin::new(KeyMode::LegacyLogin1024)
        .map_err(|_| LaunchError::Runtime("native login initialization failed"))?;
    check(stop, auth_deadline)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| LaunchError::Runtime("async runtime initialization failed"))?;
    let result = runtime.block_on(async {
        check(stop, auth_deadline)?;
        let listener = TcpListener::bind(config.bind())
            .map_err(|_| LaunchError::Runtime("development loopback bind failed"))?;
        listener.set_nonblocking(true)
            .map_err(|_| LaunchError::Runtime("nonblocking listener setup failed"))?;
        println!("Development host at {}; one online-auth session, 30s total/16 Play envelopes. Press Enter to stop.", config.bind());
        for _ in 0..4096 {
            check(stop, auth_deadline)?;
            match listener.accept() {
                Ok((stream, peer)) => {
                    drop(listener);
                    if !peer.ip().is_loopback() {
                        return Err(LaunchError::Runtime("nonloopback development peer rejected"));
                    }
                    check(stop, auth_deadline)?;
                    return session_loop::run(SessionInput { stream, login, plan, configuration, bootstrap,
                        membership: config.membership(), started, auth_deadline, whole_deadline,
                        resumed: store.as_ref().and_then(|store| store.resumed()), maximum_bootstrap_bytes }, Some(stop)).await;
                },
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {},
                Err(_) => return Err(LaunchError::Runtime("development accept failed")),
            }
            tokio::time::sleep(Duration::from_millis(10).min(auth_deadline.saturating_duration_since(Instant::now()))).await;
        }
        Err(LaunchError::Runtime("accept poll budget exhausted"))
    });
    // Neither runtime drop nor process timeout is a native cleanup receipt.
    drop(runtime);
    let (custody, session_result) = match result {
        Ok(terminal) => terminal,
        Err(error) => {
            if let Some(mut store) = store {
                error.retain_failed_session_fence(&mut store);
            }
            return Err(error);
        }
    };
    let Some(store) = store else {
        eprintln!(
            "Private session retained at library boundary; no persistent session root configured. Reconnect persistence unsupported; process exit discards memory."
        );
        return Err(LaunchError::SessionRetained(Box::new(custody)));
    };
    let saved = store
        .checkpoint(custody, whole_deadline)
        .map_err(|error| LaunchError::SessionStore(Box::new(error)))?;
    eprintln!(
        "Private world/player session checkpoint confirmed generation={}",
        saved.generation
    );
    drop(saved);
    session_result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_console_byte_eof_and_failure_cancel_without_runtime_or_native_work() {
        for input in [b"\n".as_slice(), b"x".as_slice(), b"".as_slice()] {
            let stop = Cancellation::new();
            let witness = stop.clone();
            read_stop(std::io::Cursor::new(input), &stop);
            assert!(witness.is_cancelled());
            assert!(check(&stop, Instant::now() + Duration::from_secs(1)).is_err());
        }
        struct Fault;
        impl Read for Fault {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::ErrorKind::Other.into())
            }
        }
        let stop = Cancellation::new();
        read_stop(Fault, &stop);
        assert!(stop.is_cancelled());
    }
    #[test]
    fn stop_has_priority_and_expired_auth_cannot_proceed() {
        let now = Instant::now();
        let stop = Cancellation::new();
        assert_eq!(
            check(&stop, now),
            Err(LaunchError::Runtime("original auth deadline expired"))
        );
        stop.cancel();
        assert_eq!(
            check(&stop, now),
            Err(LaunchError::Runtime("development stop requested"))
        );
    }
}
