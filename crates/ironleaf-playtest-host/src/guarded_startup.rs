//! Live supervisor custody for the guarded production build.
//!
//! The outer controller must charge capacity and start its independent watchdog
//! before creating the resource domain. The inner supervisor starts its own
//! watchdog before creating the worker and sends the arm frame after the child's
//! exact observations. Keeping the control pipe open retains custody. Loss or an
//! unsolicited/malformed acknowledgement aborts this worker while admission is
//! live. A saved receipt, flag, UUID, environment value or mock cannot call the
//! private constructor.
#![cfg(feature = "guarded-launch")]

use std::{
    fs,
    io::{self, Read, Write},
    process,
    sync::{Arc, Condvar, Mutex, MutexGuard},
    thread::{self, JoinHandle},
};

pub(crate) const QUALIFIED_MANIFEST_SHA256: &str =
    "fc5152cf15b5f27496c8bc27b77351758046b835c301d78f2929d2900be3bb1d";
const ARM_PREFIX: &str = "IRONLEAF-GUARDED-START-V1";
const ACK_PREFIX: &str = "IRONLEAF-GUARDED-CUSTODY-V1";
const FINISH_PREFIX: &str = "IRONLEAF-GUARDED-FINISH-V1";
const CHALLENGE_PREFIX: &str = "IRONLEAF-GUARDED-CHALLENGE-V1";
const MAXIMUM_CONTROL_LINE: usize = 192;
const MAXIMUM_MEMORY_BYTES: u64 = 536_870_912;
const MAXIMUM_PIDS: u64 = 32;
const MAXIMUM_OPEN_FILES: u64 = 128;
const SUPERVISOR_PATH: &str = "/usr/local/bin/ironleaf-playtest-supervisor";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GuardError {
    UnsupportedPlatform,
    Observation,
    Control,
    Thread,
}

struct State {
    finish_sent: bool,
    acknowledged: bool,
}

/// A non-cloneable live lease. Dropping it before the supervisor acknowledges
/// retained cleanup/capacity custody terminates the process fail closed.
pub(crate) struct SupervisorLease {
    nonce: [u8; 16],
    state: Arc<(Mutex<State>, Condvar)>,
    reader: Option<JoinHandle<()>>,
    completed: bool,
}

impl SupervisorLease {
    pub(crate) fn acquire() -> Result<Self, GuardError> {
        let profile = worker_profile()?;
        observe_containment()?;
        verify_supervisor_parent()?;
        verify_fixed_environment()?;

        let mut input = io::stdin();
        let nonce = generate_nonce()?;
        let mut output = io::stdout().lock();
        writeln!(output, "{CHALLENGE_PREFIX} {}", encode_nonce(nonce))
            .and_then(|()| output.flush())
            .map_err(|_| GuardError::Control)?;
        let arm = read_line(&mut input)?;
        if parse_arm(&arm, profile)? != nonce {
            return Err(GuardError::Control);
        }
        let state = Arc::new((
            Mutex::new(State {
                finish_sent: false,
                acknowledged: false,
            }),
            Condvar::new(),
        ));
        let reader_state = state.clone();
        let reader = thread::Builder::new()
            .name("guarded-supervisor-lease".to_owned())
            .spawn(move || monitor(input, nonce, reader_state))
            .map_err(|_| GuardError::Thread)?;
        Ok(Self {
            nonce,
            state,
            reader: Some(reader),
            completed: false,
        })
    }

    pub(crate) fn finish(mut self) -> Result<(), GuardError> {
        {
            let mut state = lock(&self.state.0);
            if state.finish_sent || state.acknowledged {
                process::abort();
            }
            let mut output = io::stdout().lock();
            writeln!(output, "{FINISH_PREFIX} {}", encode_nonce(self.nonce))
                .and_then(|()| output.flush())
                .map_err(|_| GuardError::Control)?;
            state.finish_sent = true;
        }

        let mut state = lock(&self.state.0);
        while !state.acknowledged {
            state = self
                .state
                .1
                .wait(state)
                .unwrap_or_else(|_| process::abort());
        }
        drop(state);
        let reader = self.reader.take().ok_or(GuardError::Thread)?;
        if reader.join().is_err() {
            process::abort();
        }
        self.completed = true;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WorkerProfile {
    Diagnostic,
    SharedAlpha30,
}
fn worker_profile() -> Result<WorkerProfile, GuardError> {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|v| v.into_string().map_err(|_| GuardError::Control))
        .collect::<Result<_, _>>()?;
    let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
    match crate::launch::parse_launch(&borrowed) {
        Ok(crate::launch::Launch::Serve(config)) if !config.shared_frontend() => {
            Ok(WorkerProfile::Diagnostic)
        }
        Ok(crate::launch::Launch::Serve(config))
            if config.shared_frontend()
                && config.shared_session_policy()
                    == ironleaf_session_policy::SessionPolicy::Alpha30 =>
        {
            Ok(WorkerProfile::SharedAlpha30)
        }
        _ => Err(GuardError::Control),
    }
}
fn parse_arm(line: &[u8], profile: WorkerProfile) -> Result<[u8; 16], GuardError> {
    if profile == WorkerProfile::Diagnostic {
        return parse_control_line(line, ARM_PREFIX, true);
    }
    let text = core::str::from_utf8(line).map_err(|_| GuardError::Control)?;
    let mut fields = text.split(' ');
    if fields.next() != Some(ARM_PREFIX)
        || fields.next() != Some(QUALIFIED_MANIFEST_SHA256)
        || fields.next() != Some("alpha30")
    {
        return Err(GuardError::Control);
    }
    let nonce = decode_nonce(fields.next().ok_or(GuardError::Control)?)?;
    if fields.next().is_some() {
        return Err(GuardError::Control);
    }
    Ok(nonce)
}

impl Drop for SupervisorLease {
    fn drop(&mut self) {
        if !self.completed {
            process::abort();
        }
    }
}

fn monitor(mut input: io::Stdin, nonce: [u8; 16], state: Arc<(Mutex<State>, Condvar)>) {
    let line = read_line(&mut input).unwrap_or_else(|_| process::abort());
    let acknowledged =
        parse_control_line(&line, ACK_PREFIX, false).unwrap_or_else(|_| process::abort());
    if acknowledged != nonce {
        process::abort();
    }
    let mut current = lock(&state.0);
    if !current.finish_sent || current.acknowledged {
        process::abort();
    }
    current.acknowledged = true;
    state.1.notify_one();
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|_| process::abort())
}

fn read_line(input: &mut impl Read) -> Result<Vec<u8>, GuardError> {
    let mut line = Vec::new();
    line.try_reserve_exact(MAXIMUM_CONTROL_LINE)
        .map_err(|_| GuardError::Control)?;
    let mut byte = [0_u8; 1];
    for _ in 0..MAXIMUM_CONTROL_LINE {
        input
            .read_exact(&mut byte)
            .map_err(|_| GuardError::Control)?;
        if byte[0] == b'\n' {
            return Ok(line);
        }
        if !byte[0].is_ascii_graphic() && byte[0] != b' ' {
            return Err(GuardError::Control);
        }
        line.push(byte[0]);
    }
    Err(GuardError::Control)
}

fn parse_control_line(
    line: &[u8],
    prefix: &str,
    require_manifest: bool,
) -> Result<[u8; 16], GuardError> {
    let text = core::str::from_utf8(line).map_err(|_| GuardError::Control)?;
    let mut fields = text.split(' ');
    if fields.next() != Some(prefix) {
        return Err(GuardError::Control);
    }
    if require_manifest && fields.next() != Some(QUALIFIED_MANIFEST_SHA256) {
        return Err(GuardError::Control);
    }
    let nonce = decode_nonce(fields.next().ok_or(GuardError::Control)?)?;
    if fields.next().is_some() {
        return Err(GuardError::Control);
    }
    Ok(nonce)
}

fn decode_nonce(text: &str) -> Result<[u8; 16], GuardError> {
    if text.len() != 32
        || !text
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return Err(GuardError::Control);
    }
    let mut output = [0_u8; 16];
    for (index, pair) in text.as_bytes().chunks_exact(2).enumerate() {
        output[index] = (hex(pair[0])? << 4) | hex(pair[1])?;
    }
    if output == [0; 16] {
        return Err(GuardError::Control);
    }
    Ok(output)
}

fn hex(byte: u8) -> Result<u8, GuardError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        _ => Err(GuardError::Control),
    }
}

fn encode_nonce(nonce: [u8; 16]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(32);
    for byte in nonce {
        output.push(char::from(HEX[usize::from(byte >> 4)]));
        output.push(char::from(HEX[usize::from(byte & 15)]));
    }
    output
}

fn verify_fixed_environment() -> Result<(), GuardError> {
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
        if std::env::var_os(name).is_some_and(|value| !value.is_empty()) {
            return Err(GuardError::Observation);
        }
    }
    for (name, expected) in [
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
    ] {
        if std::env::var_os(name).as_deref() != Some(std::ffi::OsStr::new(expected)) {
            return Err(GuardError::Observation);
        }
    }
    Ok(())
}

fn generate_nonce() -> Result<[u8; 16], GuardError> {
    let mut nonce = [0_u8; 16];
    getrandom::fill(&mut nonce).map_err(|_| GuardError::Observation)?;
    if nonce == [0; 16] {
        return Err(GuardError::Observation);
    }
    Ok(nonce)
}

fn verify_supervisor_parent() -> Result<(), GuardError> {
    let status = bounded_text("/proc/self/status", 64 * 1024)?;
    let parent: u32 = status_value(&status, "PPid:")?
        .parse()
        .map_err(|_| GuardError::Observation)?;
    if parent == 0 {
        return Err(GuardError::Observation);
    }
    let executable =
        fs::read_link(format!("/proc/{parent}/exe")).map_err(|_| GuardError::Observation)?;
    if executable != std::path::Path::new(SUPERVISOR_PATH) {
        return Err(GuardError::Observation);
    }
    let stdin = fs::read_link("/proc/self/fd/0").map_err(|_| GuardError::Observation)?;
    let stdout = fs::read_link("/proc/self/fd/1").map_err(|_| GuardError::Observation)?;
    if !stdin.to_string_lossy().starts_with("pipe:[")
        || !stdout.to_string_lossy().starts_with("pipe:[")
        || !parent_owns_pipe(parent, &stdin)?
        || !parent_owns_pipe(parent, &stdout)?
    {
        return Err(GuardError::Observation);
    }
    Ok(())
}

fn parent_owns_pipe(parent: u32, target: &std::path::Path) -> Result<bool, GuardError> {
    let entries =
        fs::read_dir(format!("/proc/{parent}/fd")).map_err(|_| GuardError::Observation)?;
    for (count, entry) in entries.enumerate() {
        if count >= MAXIMUM_OPEN_FILES as usize {
            return Err(GuardError::Observation);
        }
        let entry = entry.map_err(|_| GuardError::Observation)?;
        if fs::read_link(entry.path()).map_err(|_| GuardError::Observation)? == target {
            return Ok(true);
        }
    }
    Ok(false)
}

fn observe_containment() -> Result<(), GuardError> {
    if !cfg!(all(
        target_os = "linux",
        target_arch = "x86_64",
        target_env = "gnu"
    )) {
        return Err(GuardError::UnsupportedPlatform);
    }
    let status = bounded_text("/proc/self/status", 64 * 1024)?;
    require_status_nonroot(&status, "Uid:")?;
    require_status_nonroot(&status, "Gid:")?;
    for capability in ["CapInh:", "CapPrm:", "CapEff:", "CapBnd:", "CapAmb:"] {
        require_status(&status, capability, "0000000000000000")?;
    }
    require_status(&status, "NoNewPrivs:", "1")?;
    require_status(&status, "Seccomp:", "2")?;

    let limits = bounded_text("/proc/self/limits", 64 * 1024)?;
    require_limit(&limits, "Max open files", MAXIMUM_OPEN_FILES)?;
    require_zero_limit(&limits, "Max core file size")?;
    require_cgroup_limit("/sys/fs/cgroup/memory.max", MAXIMUM_MEMORY_BYTES)?;
    require_cgroup_limit("/sys/fs/cgroup/pids.max", MAXIMUM_PIDS)?;
    require_one_cpu("/sys/fs/cgroup/cpu.max")?;
    require_mounts()?;
    Ok(())
}

fn bounded_text(path: &str, maximum: usize) -> Result<String, GuardError> {
    let file = fs::File::open(path).map_err(|_| GuardError::Observation)?;
    let mut bytes = Vec::new();
    file.take((maximum + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| GuardError::Observation)?;
    if bytes.len() > maximum {
        return Err(GuardError::Observation);
    }
    String::from_utf8(bytes).map_err(|_| GuardError::Observation)
}

fn status_value<'a>(status: &'a str, key: &str) -> Result<&'a str, GuardError> {
    status
        .lines()
        .find_map(|line| line.strip_prefix(key))
        .map(str::trim)
        .ok_or(GuardError::Observation)
}

fn require_status(status: &str, key: &str, expected: &str) -> Result<(), GuardError> {
    if status_value(status, key)? == expected {
        Ok(())
    } else {
        Err(GuardError::Observation)
    }
}

fn require_status_nonroot(status: &str, key: &str) -> Result<(), GuardError> {
    let values: Result<Vec<u32>, _> = status_value(status, key)?
        .split_whitespace()
        .map(str::parse)
        .collect();
    let values = values.map_err(|_| GuardError::Observation)?;
    if values.len() == 4 && values.iter().all(|value| *value != 0) {
        Ok(())
    } else {
        Err(GuardError::Observation)
    }
}

fn limit_values<'a>(limits: &'a str, name: &str) -> Result<(&'a str, &'a str), GuardError> {
    let line = limits
        .lines()
        .find(|line| line.starts_with(name))
        .ok_or(GuardError::Observation)?;
    let tail = line.get(name.len()..).ok_or(GuardError::Observation)?;
    let mut values = tail.split_whitespace();
    let soft = values.next().ok_or(GuardError::Observation)?;
    let hard = values.next().ok_or(GuardError::Observation)?;
    Ok((soft, hard))
}

fn require_limit(limits: &str, name: &str, maximum: u64) -> Result<(), GuardError> {
    let (soft, hard) = limit_values(limits, name)?;
    let soft: u64 = soft.parse().map_err(|_| GuardError::Observation)?;
    let hard: u64 = hard.parse().map_err(|_| GuardError::Observation)?;
    if soft <= maximum && hard <= maximum {
        Ok(())
    } else {
        Err(GuardError::Observation)
    }
}

fn require_zero_limit(limits: &str, name: &str) -> Result<(), GuardError> {
    let (soft, hard) = limit_values(limits, name)?;
    if soft == "0" && hard == "0" {
        Ok(())
    } else {
        Err(GuardError::Observation)
    }
}

fn require_cgroup_limit(path: &str, maximum: u64) -> Result<(), GuardError> {
    let value = bounded_text(path, 64)?;
    let value: u64 = value.trim().parse().map_err(|_| GuardError::Observation)?;
    if value > 0 && value <= maximum {
        Ok(())
    } else {
        Err(GuardError::Observation)
    }
}

fn require_one_cpu(path: &str) -> Result<(), GuardError> {
    let text = bounded_text(path, 64)?;
    let mut fields = text.split_whitespace();
    let quota: u64 = fields
        .next()
        .ok_or(GuardError::Observation)?
        .parse()
        .map_err(|_| GuardError::Observation)?;
    let period: u64 = fields
        .next()
        .ok_or(GuardError::Observation)?
        .parse()
        .map_err(|_| GuardError::Observation)?;
    if fields.next().is_none() && quota > 0 && period > 0 && quota <= period {
        Ok(())
    } else {
        Err(GuardError::Observation)
    }
}

fn require_mounts() -> Result<(), GuardError> {
    let mounts = bounded_text("/proc/self/mountinfo", 256 * 1024)?;
    let mut root = 0_u8;
    let mut temporary = 0_u8;
    for line in mounts.lines() {
        let mut fields = line.split_whitespace();
        let mount_point = fields.nth(4).ok_or(GuardError::Observation)?;
        let options = fields.next().ok_or(GuardError::Observation)?;
        if mount_point == "/" {
            if options.split(',').any(|option| option == "ro") {
                root = root.checked_add(1).ok_or(GuardError::Observation)?;
            } else {
                return Err(GuardError::Observation);
            }
        } else if mount_point == "/tmp" {
            let options: Vec<_> = options.split(',').collect();
            if ["rw", "nosuid", "nodev", "noexec"]
                .iter()
                .all(|required| options.contains(required))
            {
                temporary = temporary.checked_add(1).ok_or(GuardError::Observation)?;
            } else {
                return Err(GuardError::Observation);
            }
        }
    }
    if root == 1 && temporary == 1 {
        Ok(())
    } else {
        Err(GuardError::Observation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profile_bound_arm_rejects_cross_profile_and_extra_fields() {
        let nonce = "0102030405060708090a0b0c0d0e0f10";
        let diagnostic = format!("{ARM_PREFIX} {QUALIFIED_MANIFEST_SHA256} {nonce}");
        let alpha = format!("{ARM_PREFIX} {QUALIFIED_MANIFEST_SHA256} alpha30 {nonce}");
        assert!(parse_arm(diagnostic.as_bytes(), WorkerProfile::Diagnostic).is_ok());
        assert!(parse_arm(alpha.as_bytes(), WorkerProfile::SharedAlpha30).is_ok());
        assert!(parse_arm(diagnostic.as_bytes(), WorkerProfile::SharedAlpha30).is_err());
        assert!(parse_arm(alpha.as_bytes(), WorkerProfile::Diagnostic).is_err());
        assert!(
            parse_arm(
                format!("{alpha} extra").as_bytes(),
                WorkerProfile::SharedAlpha30
            )
            .is_err()
        );
    }

    #[test]
    fn control_lines_are_exact_and_nonce_is_attempt_local() {
        let nonce = parse_control_line(
            format!("{ARM_PREFIX} {QUALIFIED_MANIFEST_SHA256} 0102030405060708090a0b0c0d0e0f10")
                .as_bytes(),
            ARM_PREFIX,
            true,
        );
        assert_eq!(
            nonce,
            Ok([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16])
        );
        for invalid in [
            format!("{ARM_PREFIX} {QUALIFIED_MANIFEST_SHA256} 00000000000000000000000000000000"),
            format!("{ARM_PREFIX} {QUALIFIED_MANIFEST_SHA256} 0102030405060708090A0B0C0D0E0F10"),
            format!("{ARM_PREFIX} deadbeef 0102030405060708090a0b0c0d0e0f10"),
            format!("{ARM_PREFIX} {QUALIFIED_MANIFEST_SHA256} 0102 extra"),
        ] {
            assert_eq!(
                parse_control_line(invalid.as_bytes(), ARM_PREFIX, true),
                Err(GuardError::Control)
            );
        }
    }

    #[test]
    fn bounded_parsers_refuse_weak_or_unlimited_observations() {
        let limits = "Max open files            128                  128                  files\nMax core file size        0                    0                    bytes\n";
        assert_eq!(require_limit(limits, "Max open files", 128), Ok(()));
        assert_eq!(require_zero_limit(limits, "Max core file size"), Ok(()));
        assert_eq!(
            require_limit(limits, "Max open files", 127),
            Err(GuardError::Observation)
        );
        assert_eq!(
            require_limit(
                "Max open files unlimited unlimited files\n",
                "Max open files",
                128
            ),
            Err(GuardError::Observation)
        );
    }
}
