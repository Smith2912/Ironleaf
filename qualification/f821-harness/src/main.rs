//! Original external public-API receiver. No private fields/source inclusion.
#![forbid(unsafe_code)]
mod diagnostic;
pub mod production_replacement_drivers;
use ironleaf_attempt_budget_candidate::Cancellation;
use ironleaf_auth_admission_candidate::{
    AdmissionBlock, AdmissionError as E, ConnectionAdmissionOwner, HelloStep, ListenerSessionOwner,
    PendingSocketLogin,
};
use ironleaf_native_offline_candidate::{KeyMode, NativeLogin};
use std::{
    future::Future,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    task::Poll,
    time::{Duration, Instant},
};
fn show(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}
fn exact<T>(r: Result<T, E>, e: E) -> Result<(), String> {
    match r {
        Err(x) if x == e => Ok(()),
        _ => Err("exact error mismatch".into()),
    }
}
fn marker(s: &str) -> Result<(), String> {
    println!("MARK {s}");
    std::io::stdout().flush().map_err(show)
}
fn ack() -> Result<(), String> {
    let mut b = [1];
    std::io::stdin().read_exact(&mut b).map_err(show)?;
    if b != [0] {
        return Err("observer ACK".into());
    }
    Ok(())
}
fn status(ctl: &mut TcpStream, s: &str) -> Result<(), String> {
    ctl.write_all(s.as_bytes()).map_err(show)?;
    ctl.write_all(b"\n").map_err(show)
}
fn command(ctl: &mut TcpStream) -> Result<Option<u8>, String> {
    let mut b = [0];
    match ctl.read(&mut b) {
        Ok(1) => Ok(Some(b[0])),
        Ok(0) => Err("control EOF".into()),
        Ok(_) => Err("control count".into()),
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
            ) =>
        {
            Ok(None)
        }
        Err(e) => Err(show(e)),
    }
}
async fn wait_command(ctl: &mut TcpStream, deadline: Instant) -> Result<u8, String> {
    for _ in 0..4096 {
        if Instant::now() >= deadline {
            return Err("command deadline".into());
        }
        if let Some(c) = command(ctl)? {
            return Ok(c);
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    Err("command loop cap".into())
}
async fn accept(listener: &TcpListener, deadline: Instant) -> Result<TcpStream, String> {
    for _ in 0..4096 {
        if Instant::now() >= deadline {
            return Err("accept deadline".into());
        }
        match listener.accept() {
            Ok((s, p)) if p.ip().is_loopback() => return Ok(s),
            Ok(_) => return Err("nonloopback".into()),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(e) => return Err(show(e)),
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    Err("accept loop cap".into())
}
async fn socket_error(
    owner: &mut ConnectionAdmissionOwner,
    allow_cipher: bool,
) -> Result<(), String> {
    for _ in 0..1024 {
        match owner.poll_io() {
            Err(E::Socket) => return exact(owner.plaintext(), E::Cancelled),
            Err(e) => return Err(show(e)),
            Ok(s) => {
                if s.cipher_ready && !allow_cipher {
                    return Err("unexpected cipher readiness".into());
                }
                if s.closed {
                    return Err("unexpected successful closed step".into());
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    Err("expected Socket".into())
}

async fn run_replacement(case: &str) -> Result<(), String> {
    use production_replacement_drivers::{ReplacementCase, prepare, run_prepared_replacement};
    use std::path::Path;

    let replacement = match case {
        "replacement-full" => ReplacementCase::FullSession,
        "replacement-early-input" => ReplacementCase::EarlyConfigurationInput,
        "replacement-pending-output" => ReplacementCase::PendingOutputFault,
        "replacement-encrypted-continuation" => ReplacementCase::EncryptedContinuation,
        _ => return Err("unknown replacement case".into()),
    };
    let started = Instant::now();
    let auth_deadline = started + Duration::from_secs(9);
    let whole_deadline = started + Duration::from_secs(10);
    let prepared = prepare(replacement, auth_deadline, whole_deadline)?;

    marker("native-before")?;
    ack()?;
    let login = NativeLogin::new(KeyMode::LegacyLogin1024).map_err(show)?;
    marker("native-created")?;
    ack()?;

    let listener = TcpListener::bind(("127.0.0.1", 25477)).map_err(show)?;
    listener.set_nonblocking(true).map_err(show)?;
    let controls = TcpListener::bind(("127.0.0.1", 25479)).map_err(show)?;
    controls.set_nonblocking(true).map_err(show)?;
    marker("listeners-ready")?;
    let mut control = accept(&controls, auth_deadline).await?;
    drop(controls);
    control.set_nonblocking(true).map_err(show)?;
    let stream = accept(&listener, auth_deadline).await?;
    drop(listener);
    socket2::SockRef::from(&stream)
        .set_send_buffer_size(1024)
        .map_err(show)?;

    let world = Path::new("/tmp/ironleaf-f821-world");
    std::fs::create_dir(world).map_err(show)?;
    let store = ironleaf_playtest_host::world_session::open_fresh(world, &[Path::new("/pumpkin")])
        .map_err(show)?;
    let listener_session = ListenerSessionOwner::new();
    let cancellation = Cancellation::new();
    let membership = ironleaf_host::uuid_allowlist::UuidAllowlist::single(
        "00000000-0000-0000-0000-000000000001",
    )
    .map_err(show)?;
    let pending_notice = || status(&mut control, "actual-pending-output");
    let completed = run_prepared_replacement(
        prepared,
        stream,
        login,
        cancellation.clone(),
        &listener_session,
        pending_notice,
        &membership,
        store,
        *b"F821-FIXTURE-WLD",
        None,
        whole_deadline,
    )
    .await
    .map_err(show)?;
    if completed.case != replacement
        || completed.parts.world_id != *b"F821-FIXTURE-WLD"
        || completed.parts.generation != 1
    {
        return Err("replacement terminal checkpoint parts mismatch".into());
    }
    let visible = completed
        .parts
        .store
        .probe_playable(ironleaf_playtest_host::world_session::LIMITS)
        .map_err(show)?
        .ok_or("replacement checkpoint not visible")?;
    if visible.world_id() != *b"F821-FIXTURE-WLD" || visible.generation() != 1 {
        return Err("replacement checkpoint visibility mismatch".into());
    }
    println!("CHECKPOINT case={case} generation=1 visible=true");
    drop(completed);
    std::fs::remove_dir_all(world).map_err(show)?;
    cancellation.cancel();
    status(&mut control, "replacement-complete")?;
    Ok(())
}

async fn run(case: &str) -> Result<(), String> {
    let deadline =
        Instant::now() + Duration::from_millis(if case == "tls-deadline" { 2500 } else { 9000 });
    if case.starts_with("replacement-") {
        return run_replacement(case).await;
    }
    if case.starts_with("diag-") {
        return diagnostic::run(case, deadline).await;
    }
    marker("native-before")?;
    ack()?;
    let login = NativeLogin::new(KeyMode::LegacyLogin1024).map_err(show)?;
    marker("native-created")?;
    ack()?;
    let l = TcpListener::bind(("127.0.0.1", 25477)).map_err(show)?;
    l.set_nonblocking(true).map_err(show)?;
    let control = TcpListener::bind(("127.0.0.1", 25479)).map_err(show)?;
    control.set_nonblocking(true).map_err(show)?;
    marker("listeners-ready")?;
    let mut ctl = accept(&control, deadline).await?;
    drop(control);
    ctl.set_nonblocking(true).map_err(show)?;
    let stream = accept(&l, deadline).await?;
    drop(l);
    socket2::SockRef::from(&stream)
        .set_send_buffer_size(1024)
        .map_err(show)?;
    let flag = Cancellation::new();
    let listener_session = ListenerSessionOwner::new();
    let mut pending =
        PendingSocketLogin::new(stream, login, deadline, flag.clone(), &listener_session)
            .map_err(show)?;
    let mut parsed = false;
    for _ in 0..4096 {
        if pending.poll_hello().map_err(show)? == HelloStep::Parsed {
            parsed = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    if !parsed {
        return Err("Hello incomplete".into());
    }
    let mut owner = pending.into_auth().map_err(show)?;
    if case == "tcp-no-key" {
        let future = owner.obtain_candidate();
        drop(future);
    }
    let mut steps = 0usize;
    let mut read_total = 0usize;
    let mut written_total = 0usize;
    if case == "tcp-no-key" || case == "tcp-eof-before-key" {
        for _ in 0..4 {
            let s = owner.poll_io().map_err(show)?;
            if s.read != 0 || s.written != 0 || s.closed {
                marker(&format!("socket-step {s:?}"))?;
            }
            if s.cipher_ready || s.read != 0 {
                return Err("unexpected no-key state".into());
            }
            written_total += s.written;
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        status(&mut ctl, "request-drained")?;
        let c = wait_command(&mut ctl, deadline).await?;
        if case == "tcp-no-key" {
            if c != b'N' || Instant::now() >= deadline {
                return Err("no-key command".into());
            }
            exact(owner.obtain_candidate().await, E::Refused)?;
            if Instant::now() >= deadline {
                return Err("no-key expiry".into());
            }
        } else {
            if c != b'X' {
                return Err("EOF command".into());
            }
            socket_error(&mut owner, false).await?;
        }
    } else if case == "tcp-malformed-key" || case == "tcp-rejected-pair" {
        socket_error(&mut owner, false).await?;
    } else {
        let mut ready = false;
        for _ in 0..4096 {
            let s = owner.poll_io().map_err(show)?;
            if s.read != 0 || s.written != 0 || s.closed {
                marker(&format!("socket-step {s:?}"))?;
            }
            steps += 1;
            read_total += s.read;
            written_total += s.written;
            if s.cipher_ready {
                ready = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        if !ready {
            return Err("KEY incomplete".into());
        }
        status(&mut ctl, "cipher-ready")?;
        if case == "tcp-tail-refusal" {
            let mut decoded = Vec::new();
            let mut saw_backpressure = false;
            for _ in 0..32 {
                let bytes = owner.plaintext().map_err(show)?.to_vec();
                if !bytes.is_empty() {
                    let s = owner.poll_io().map_err(show)?;
                    if s.read != 0 || s.written != 0 || s.closed {
                        marker(&format!("socket-step {s:?}"))?;
                    }
                    if s.read != 0 {
                        return Err("retained plaintext did not block read".into());
                    }
                    saw_backpressure = true;
                    decoded.extend_from_slice(&bytes);
                    owner.consume_plaintext(bytes.len()).map_err(show)?;
                }
                if decoded.len() == 5000 {
                    break;
                }
                let s = owner.poll_io().map_err(show)?;
                if s.read != 0 || s.written != 0 || s.closed {
                    marker(&format!("socket-step {s:?}"))?;
                }
                read_total += s.read;
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            if !saw_backpressure
                || decoded.len() != 5000
                || decoded
                    .iter()
                    .enumerate()
                    .any(|(i, b)| *b != ((i * 13) % 256) as u8)
            {
                return Err("tail/backpressure plaintext".into());
            }
            owner.stage_refusal().map_err(show)?;
            exact(owner.obtain_candidate().await, E::Refused)?;
            let mut closed = false;
            for _ in 0..1024 {
                let s = owner.poll_io().map_err(show)?;
                if s.read != 0 || s.written != 0 || s.closed {
                    marker(&format!("socket-step {s:?}"))?;
                }
                written_total += s.written;
                if s.closed {
                    closed = true;
                    break;
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            if !closed {
                return Err("refusal drain".into());
            }
        } else if case == "tcp-eof-after-cipher" {
            if wait_command(&mut ctl, deadline).await? != b'X' {
                return Err("EOF command".into());
            }
            socket_error(&mut owner, true).await?;
        } else {
            if wait_command(&mut ctl, deadline).await? != b'B' {
                return Err("begin command".into());
            }
            let mut result = {
                let mut future = Box::pin(owner.obtain_candidate());
                let mut deferred = false;
                let mut polls = 0;
                loop {
                    polls += 1;
                    if polls > 4096 {
                        return Err("future poll cap".into());
                    }
                    let polled =
                        std::future::poll_fn(|cx| Poll::Ready(future.as_mut().poll(cx))).await;
                    if let Poll::Ready(value) = polled {
                        break Some(value);
                    }
                    if let Some(c) = command(&mut ctl)? {
                        match c {
                            b'C' => flag.cancel(),
                            b'D' => {
                                drop(future);
                                break None;
                            }
                            b'E' => {
                                deferred = true;
                                status(&mut ctl, "deferred-await")?
                            }
                            _ => return Err("pending command".into()),
                        }
                    }
                    if deferred && case != "tls-eof-await" {
                        return Err("wrong deferred case".into());
                    }
                    if Instant::now() > deadline + Duration::from_millis(250) {
                        return Err("future deadline cap".into());
                    }
                    tokio::time::sleep(Duration::from_millis(1)).await;
                }
            };
            match result.take() {
                None => {
                    if case != "tls-future-drop" {
                        return Err("unexpected future drop".into());
                    }
                    status(&mut ctl, "future-dropped")?;
                }
                Some(Ok(candidate)) => {
                    if !matches!(case, "tls-valid-drop" | "tls-eof-await" | "tls-eof-held") {
                        return Err("unexpected candidate".into());
                    }
                    let mut uuid = [0; 16];
                    uuid[15] = 1;
                    if candidate.admission() != AdmissionBlock::QualificationIncomplete
                        || candidate.candidate_uuid().map_err(show)? != uuid
                        || candidate.requested_name().map_err(show)? != "Fixture77"
                        || candidate.returned_name().map_err(show)? != Some("Fixture77")
                        || !candidate.properties().map_err(show)?.is_empty()
                        || !candidate.actions().map_err(show)?.is_empty()
                        || candidate.generation().map_err(show)? != 1
                        || candidate.attempt().map_err(show)? != 1
                    {
                        return Err("sealed blocked candidate".into());
                    }
                    status(&mut ctl, "held-result")?;
                    if case == "tls-eof-held" {
                        if wait_command(&mut ctl, deadline).await? != b'H' {
                            return Err("held EOF command".into());
                        }
                        if candidate.candidate_uuid().map_err(show)? != uuid {
                            return Err("deferred held result".into());
                        }
                        status(&mut ctl, "deferred-held")?;
                    }
                    if wait_command(&mut ctl, deadline).await? != b'R' {
                        return Err("result drop command".into());
                    }
                    drop(candidate);
                }
                Some(Err(error)) => {
                    if error != E::Service {
                        return Err(format!("expected exact Service, got {error:?}"));
                    }
                    if case == "tls-cancel" && !flag.is_cancelled() {
                        return Err("cancellation missing".into());
                    }
                    if case == "tls-deadline" && Instant::now() < deadline {
                        return Err("deadline not reached".into());
                    }
                    if matches!(
                        case,
                        "tls-valid-drop" | "tls-eof-await" | "tls-eof-held" | "tls-future-drop"
                    ) {
                        return Err("unexpected service failure".into());
                    }
                    status(&mut ctl, "error-Service")?;
                }
            }
            drop(result);
            exact(owner.poll_io(), E::Cancelled)?;
        }
    }
    marker(&format!(
        "kernel-custody steps={steps} read={read_total} written={written_total}; no manufactured partial count"
    ))?;
    status(&mut ctl, "passed")?;
    Ok(())
}
fn main() {
    let case = std::env::args().nth(1).unwrap_or_default();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    let result = rt.map_err(show).and_then(|rt| rt.block_on(run(&case)));
    match result {
        Ok(()) => {
            if marker("passed").and_then(|_| ack()).is_err() {
                std::process::exit(1)
            }
        }
        Err(error) => {
            eprintln!("fixture: {error}");
            std::process::exit(1)
        }
    }
}
