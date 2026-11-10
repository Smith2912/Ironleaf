//! Fixed single-worker supervisor for the guarded playtest artifact.
//! Host-global capacity and container-domain cleanup remain externally owned.
use std::{
    io::{Read, Write},
    path::Path,
    process::{Child, Command, ExitCode, ExitStatus, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

const HOST: &str = "/usr/local/bin/ironleaf-playtest-host";
const MANIFEST: &str = "fc5152cf15b5f27496c8bc27b77351758046b835c301d78f2929d2900be3bb1d";
const CHALLENGE: &str = "IRONLEAF-GUARDED-CHALLENGE-V1";
const ARM: &str = "IRONLEAF-GUARDED-START-V1";
const FINISH: &str = "IRONLEAF-GUARDED-FINISH-V1";
const ACK: &str = "IRONLEAF-GUARDED-CUSTODY-V1";
const DIAGNOSTIC_WHOLE_LIMIT: Duration = Duration::from_secs(35);
const WORKER_GRACE: Duration = Duration::from_secs(5);
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SelectedProfile {
    Diagnostic,
    SharedAlpha30,
}
impl SelectedProfile {
    fn watchdog_limit(self) -> Duration {
        match self {
            Self::Diagnostic => DIAGNOSTIC_WHOLE_LIMIT,
            Self::SharedAlpha30 => {
                Duration::from_secs(ironleaf_session_policy::SessionPolicy::Alpha30.whole_seconds())
                    + WORKER_GRACE
            }
        }
    }
}
const POLL: Duration = Duration::from_millis(10);
const MAXIMUM_CONTROL_LINE: usize = 192;

fn main() -> ExitCode {
    match supervise() {
        Ok(status) => status
            .code()
            .and_then(|code| u8::try_from(code).ok())
            .map_or(ExitCode::FAILURE, ExitCode::from),
        Err(error) => {
            eprintln!("guarded supervisor refused: {error}");
            ExitCode::from(78)
        }
    }
}

fn supervise() -> Result<ExitStatus, &'static str> {
    if std::process::id() != 1 || !Path::new(HOST).is_file() {
        return Err("protected PID1 container layout required");
    }
    let (arguments, profile) = launcher_arguments()?;
    let started = Instant::now();
    let mut child = Command::new(HOST);
    child
        .args(arguments)
        .current_dir("/var/lib/ironleaf-playtest")
        .env_clear()
        .envs(fixed_environment())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    let mut child = child.spawn().map_err(|_| "worker spawn failed")?;
    let mut input = child.stdin.take().ok_or("worker input unavailable")?;
    let mut output = child.stdout.take().ok_or("worker output unavailable")?;
    let cancel = Arc::new(AtomicBool::new(false));
    let (sender, receiver) = mpsc::sync_channel(1);
    let watch_cancel = cancel.clone();
    let watcher = thread::Builder::new()
        .name("guarded-whole-watchdog".to_owned())
        .spawn(move || {
            let result = watch(
                &mut child,
                started + profile.watchdog_limit(),
                &watch_cancel,
            );
            let _ = sender.send(result);
        })
        .map_err(|_| "watchdog start failed")?;

    let protocol = (|| {
        let challenge = read_line(&mut output)?;
        let nonce = parse(&challenge, CHALLENGE)?;
        validate_nonce(nonce)?;
        match profile {
            SelectedProfile::Diagnostic => writeln!(input, "{ARM} {MANIFEST} {nonce}"),
            SelectedProfile::SharedAlpha30 => writeln!(input, "{ARM} {MANIFEST} alpha30 {nonce}"),
        }
        .map_err(|_| "arm write failed")?;
        input.flush().map_err(|_| "arm flush failed")?;
        let finish = read_line(&mut output)?;
        if parse(&finish, FINISH)? != nonce {
            return Err("finish nonce mismatch");
        }
        writeln!(input, "{ACK} {nonce}").map_err(|_| "ack write failed")?;
        input.flush().map_err(|_| "ack flush failed")?;
        Ok(())
    })();
    if protocol.is_err() {
        cancel.store(true, Ordering::Release);
    }
    drop(input);
    drop(output);
    let outcome = receiver.recv().map_err(|_| "watchdog result lost")?;
    watcher.join().map_err(|_| "watchdog join failed")?;
    protocol?;
    outcome
}

fn watch(
    child: &mut Child,
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<ExitStatus, &'static str> {
    loop {
        if let Some(status) = child.try_wait().map_err(|_| "worker wait failed")? {
            return Ok(status);
        }
        if cancel.load(Ordering::Acquire) {
            return terminate_reap(child, "worker control-loss kill failed");
        }
        if Instant::now() >= deadline {
            return terminate_reap(child, "worker deadline kill failed");
        }
        thread::sleep(POLL);
    }
}

fn terminate_reap(child: &mut Child, kill_error: &'static str) -> Result<ExitStatus, &'static str> {
    match child.kill() {
        Ok(()) => child.wait().map_err(|_| "worker reap failed"),
        Err(_) => match child.try_wait().map_err(|_| "worker wait failed")? {
            Some(status) => Ok(status),
            None => Err(kill_error),
        },
    }
}

fn launcher_arguments() -> Result<(Vec<std::ffi::OsString>, SelectedProfile), &'static str> {
    if std::env::args_os().count() != 1 {
        return Err("supervisor arguments rejected");
    }
    for name in [
        "LD_PRELOAD",
        "LD_AUDIT",
        "LD_LIBRARY_PATH",
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy",
    ] {
        if std::env::var_os(name).is_some() {
            return Err("ambient supervisor environment rejected");
        }
    }
    let uuid = std::env::var("IRONLEAF_ALLOWED_UUID")
        .map_err(|_| "one private membership UUID required")?;
    let mode = std::env::var_os("IRONLEAF_WORLD_MODE")
        .map(|v| v.into_string().map_err(|_| "world mode rejected"))
        .transpose()?
        .unwrap_or_else(|| "fresh".to_owned());
    let selection = std::env::var_os("IRONLEAF_SESSION_POLICY")
        .map(|v| v.into_string().map_err(|_| "session policy rejected"))
        .transpose()?;
    let epoch = std::env::var_os("IRONLEAF_WORLD_EPOCH")
        .map(|v| v.into_string().map_err(|_| "resume epoch rejected"))
        .transpose()?;
    build_launcher_arguments(selection.as_deref(), &mode, epoch.as_deref(), &uuid)
}
fn build_launcher_arguments(
    selection: Option<&str>,
    mode: &str,
    epoch: Option<&str>,
    uuid: &str,
) -> Result<(Vec<std::ffi::OsString>, SelectedProfile), &'static str> {
    let profile = match selection {
        None => SelectedProfile::Diagnostic,
        Some("alpha30") if mode == "resume" => SelectedProfile::SharedAlpha30,
        _ => return Err("session policy rejected"),
    };
    let program = if profile == SelectedProfile::SharedAlpha30 {
        "--serve-shared"
    } else {
        "--serve"
    };
    let mut values: Vec<std::ffi::OsString> =
        vec![program.into(), "--bind".into(), "0.0.0.0:25565".into()];
    match mode {
        "fresh" if epoch.is_none() => {
            values.extend([
                "--fresh-world".into(),
                "/var/lib/ironleaf-playtest/fresh-world".into(),
            ]);
        }
        "resume" => {
            let epoch = epoch.ok_or("resume epoch required")?;
            values.extend([
                "--resume-world".into(),
                "/var/lib/ironleaf-playtest/fresh-world".into(),
                "--epoch".into(),
                epoch.into(),
            ]);
        }
        _ => return Err("world mode rejected"),
    }
    values.extend(["--allow-uuid".into(), uuid.into()]);
    if profile == SelectedProfile::SharedAlpha30 {
        values.extend(["--session-policy".into(), "alpha30".into()]);
    }
    let borrowed: Vec<&str> = values
        .iter()
        .map(|v| v.to_str().ok_or("nonutf8 argument"))
        .collect::<Result<_, _>>()?;
    if !matches!(
        ironleaf_playtest_host::launch::parse_launch(&borrowed),
        Ok(ironleaf_playtest_host::launch::Launch::Serve(_))
    ) {
        return Err("worker arguments rejected");
    }
    Ok((values, profile))
}

fn fixed_environment() -> [(&'static str, &'static str); 11] {
    [
        ("PATH", "/usr/bin:/bin"),
        ("LANG", "C"),
        (
            "OPENSSL_CONF",
            "/opt/ironleaf/native/openssl-3.5.9/openssl.cnf",
        ),
        (
            "OPENSSL_MODULES",
            "/opt/ironleaf/native/openssl-3.5.9/lib/ossl-modules",
        ),
        (
            "OPENSSL_ENGINES",
            "/opt/ironleaf/native/openssl-3.5.9/lib/engines-3",
        ),
        ("OPENSSL_DIR", "/opt/ironleaf/native/openssl-3.5.9"),
        (
            "IRONLEAF_OPENSSL_359_PREFIX",
            "/opt/ironleaf/native/openssl-3.5.9",
        ),
        ("OPENSSL_NO_VENDOR", "1"),
        ("SSL_CERT_FILE", "/etc/ssl/certs/ca-certificates.crt"),
        (
            "SSL_CERT_DIR",
            "/opt/ironleaf/native/openssl-3.5.9/empty-certs",
        ),
        ("RUST_BACKTRACE", "0"),
    ]
}

fn read_line(input: &mut impl Read) -> Result<String, &'static str> {
    let mut line = Vec::new();
    line.try_reserve_exact(MAXIMUM_CONTROL_LINE)
        .map_err(|_| "control allocation failed")?;
    let mut byte = [0_u8; 1];
    for _ in 0..MAXIMUM_CONTROL_LINE {
        input
            .read_exact(&mut byte)
            .map_err(|_| "control read failed")?;
        if byte[0] == b'\n' {
            return String::from_utf8(line).map_err(|_| "control UTF-8 rejected");
        }
        if !byte[0].is_ascii_graphic() && byte[0] != b' ' {
            return Err("control byte rejected");
        }
        line.push(byte[0]);
    }
    Err("control line cap")
}

fn parse<'a>(line: &'a str, prefix: &str) -> Result<&'a str, &'static str> {
    let mut fields = line.split(' ');
    if fields.next() != Some(prefix) {
        return Err("control prefix rejected");
    }
    let nonce = fields.next().ok_or("control nonce missing")?;
    if fields.next().is_some() {
        return Err("control fields rejected");
    }
    Ok(nonce)
}

fn validate_nonce(nonce: &str) -> Result<(), &'static str> {
    if nonce.len() == 32
        && nonce != "00000000000000000000000000000000"
        && nonce
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    {
        Ok(())
    } else {
        Err("control nonce rejected")
    }
}

#[cfg(test)]
mod profile_tests {
    use super::*;
    #[test]
    fn shared_profile_requires_resume_and_builds_exact_worker_selection() -> Result<(), &'static str>
    {
        let uuid = "00000000-0000-0000-0000-000000000001";
        let (args, profile) = build_launcher_arguments(Some("alpha30"), "resume", Some("2"), uuid)?;
        let text: Vec<&str> = args
            .iter()
            .map(|arg| arg.to_str().ok_or("utf8"))
            .collect::<Result<_, _>>()?;
        assert_eq!(text[0], "--serve-shared");
        assert_eq!(&text[text.len() - 2..], ["--session-policy", "alpha30"]);
        assert_eq!(profile.watchdog_limit(), Duration::from_secs(1835));
        assert!(build_launcher_arguments(Some("alpha30"), "fresh", None, uuid).is_err());
        assert!(build_launcher_arguments(Some("unknown"), "resume", Some("2"), uuid).is_err());
        assert!(build_launcher_arguments(Some("alpha30"), "resume", Some("0"), uuid).is_err());
        let (legacy, profile) = build_launcher_arguments(None, "fresh", None, uuid)?;
        assert_eq!(legacy[0], "--serve");
        assert_eq!(profile.watchdog_limit(), Duration::from_secs(35));
        Ok(())
    }
}
