//! Strict Linux dummy-worker backend. No native/HTTP execution or host setting edits.
use crate::core::{DummyMode, ExitSummary, Worker, WorkerError};
use std::path::{Path, PathBuf};
use std::time::Instant;

pub(crate) struct LaunchSpec {
    path: PathBuf,
    mode: DummyMode,
    deadline: Instant,
}
pub(crate) fn validate(
    path: &Path,
    mode: DummyMode,
    deadline: Instant,
) -> Result<LaunchSpec, WorkerError> {
    if !cfg!(all(
        target_os = "linux",
        target_arch = "x86_64",
        target_env = "gnu"
    )) {
        return Err(WorkerError::UnsupportedPlatform);
    }
    let path = path.canonicalize().map_err(|_| WorkerError::Launch)?;
    if !path.is_file() || !path.is_absolute() {
        return Err(WorkerError::Launch);
    }
    // Immutable qualified binaries/runtime are deployment prerequisites. Path
    // metadata is not an atomic executable hash/pin or protection against TOCTOU.
    for helper in ["/usr/bin/prlimit", "/usr/bin/bwrap"] {
        if !Path::new(helper).is_file() {
            return Err(WorkerError::ContainmentUnavailable);
        }
    }
    Ok(LaunchSpec {
        path,
        mode,
        deadline,
    })
}
pub(crate) fn launch(spec: LaunchSpec) -> Result<Box<dyn Worker + Send>, WorkerError> {
    #[cfg(all(target_os = "linux", target_arch = "x86_64", target_env = "gnu"))]
    {
        linux::launch(spec)
    }
    #[cfg(not(all(target_os = "linux", target_arch = "x86_64", target_env = "gnu")))]
    {
        let _ = spec;
        Err(WorkerError::UnsupportedPlatform)
    }
}

#[cfg(all(target_os = "linux", target_arch = "x86_64", target_env = "gnu"))]
mod linux {
    use super::*;
    use std::{
        fs,
        io::{Read, Write},
        os::unix::process::ExitStatusExt,
        process::{Child, Command, Stdio},
        sync::mpsc::{self, Receiver, TryRecvError},
        thread::{self, JoinHandle},
    };
    const FRAME_CAP: usize = 96;
    const PROCESS_CAP: usize = 4096;
    const STATUS_CAP: usize = 8192;
    const PREFIX: &str = "IRONLEAF-WORKER-V1 ";
    #[derive(Clone, Copy, PartialEq, Eq)]
    struct Namespace(u64);
    fn namespace(text: &str) -> Result<Namespace, WorkerError> {
        let text = text
            .strip_prefix("pid:[")
            .and_then(|s| s.strip_suffix(']'))
            .ok_or(WorkerError::ContainmentUnavailable)?;
        if text.is_empty() || text.len() > 20 || !text.bytes().all(|b| b.is_ascii_digit()) {
            return Err(WorkerError::ContainmentUnavailable);
        }
        let value: u64 = text
            .parse()
            .map_err(|_| WorkerError::ContainmentUnavailable)?;
        if value == 0 {
            return Err(WorkerError::ContainmentUnavailable);
        }
        Ok(Namespace(value))
    }
    fn read_namespace(path: &Path) -> Result<Namespace, WorkerError> {
        let target = fs::read_link(path).map_err(|_| WorkerError::Unreaped)?;
        namespace(target.to_str().ok_or(WorkerError::Unreaped)?).map_err(|_| WorkerError::Unreaped)
    }
    fn ready(mut pipe: impl Read) -> Result<Namespace, WorkerError> {
        let mut bytes = [0_u8; FRAME_CAP];
        for n in 0..FRAME_CAP {
            pipe.read_exact(&mut bytes[n..n + 1])
                .map_err(|_| WorkerError::ContainmentUnavailable)?;
            if bytes[n] == b'\n' {
                let text = core::str::from_utf8(&bytes[..n])
                    .map_err(|_| WorkerError::ContainmentUnavailable)?;
                return namespace(
                    text.strip_prefix(PREFIX)
                        .ok_or(WorkerError::ContainmentUnavailable)?,
                );
            }
        }
        Err(WorkerError::ContainmentUnavailable)
    }
    fn status(pid: u32) -> Result<String, WorkerError> {
        let file =
            fs::File::open(format!("/proc/{pid}/status")).map_err(|_| WorkerError::Unreaped)?;
        let mut bytes = Vec::new();
        file.take((STATUS_CAP + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|_| WorkerError::Unreaped)?;
        if bytes.len() > STATUS_CAP {
            return Err(WorkerError::Unreaped);
        }
        String::from_utf8(bytes).map_err(|_| WorkerError::Unreaped)
    }
    fn parent(pid: u32) -> Result<u32, WorkerError> {
        let text = status(pid)?;
        text.lines()
            .find_map(|l| l.strip_prefix("PPid:"))
            .ok_or(WorkerError::Unreaped)?
            .trim()
            .parse()
            .map_err(|_| WorkerError::Unreaped)
    }
    fn descendant(mut pid: u32, owned: u32) -> Result<bool, WorkerError> {
        for _ in 0..8 {
            if pid == owned {
                return Ok(true);
            }
            pid = parent(pid)?;
            if pid == 0 {
                return Ok(false);
            }
        }
        Err(WorkerError::Unreaped)
    }
    // Never signals inspected PIDs. A bounded observation only; unreadable or
    // vanished task metadata refuses instead of inventing an empty namespace.
    fn scan(ns: Namespace, owned: Option<u32>) -> Result<bool, WorkerError> {
        let entries = fs::read_dir("/proc").map_err(|_| WorkerError::Unreaped)?;
        let mut found = false;
        for (count, entry) in entries.enumerate() {
            if count >= PROCESS_CAP {
                return Err(WorkerError::Unreaped);
            }
            let entry = entry.map_err(|_| WorkerError::Unreaped)?;
            let name = entry.file_name();
            let Some(text) = name.to_str() else {
                return Err(WorkerError::Unreaped);
            };
            if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            let pid: u32 = text.parse().map_err(|_| WorkerError::Unreaped)?;
            if read_namespace(&entry.path().join("ns/pid"))? == ns {
                if let Some(owned) = owned {
                    if !descendant(pid, owned)? {
                        return Err(WorkerError::Unreaped);
                    }
                    let text = status(pid)?;
                    let nspid = text
                        .lines()
                        .find_map(|l| l.strip_prefix("NSpid:"))
                        .ok_or(WorkerError::Unreaped)?;
                    if nspid.split_whitespace().last() != Some("1") {
                        return Err(WorkerError::Unreaped);
                    }
                }
                found = true;
            }
        }
        Ok(found)
    }
    struct Contained {
        child: Child,
        receive: Receiver<Result<Namespace, WorkerError>>,
        reader: Option<JoinHandle<()>>,
        namespace: Option<Namespace>,
        armed: bool,
        reaped: bool,
        ownership_lost: bool,
        deadline: Instant,
    }
    impl Contained {
        fn capture(&mut self) -> Result<bool, WorkerError> {
            if self.namespace.is_some() {
                return Ok(true);
            }
            match self.receive.try_recv() {
                Ok(Ok(ns)) => {
                    if ns == read_namespace(Path::new("/proc/self/ns/pid"))? {
                        return Err(WorkerError::ContainmentUnavailable);
                    }
                    self.namespace = Some(ns);
                    Ok(true)
                }
                Ok(Err(e)) => Err(e),
                Err(TryRecvError::Empty) => Ok(false),
                Err(TryRecvError::Disconnected) => Err(WorkerError::ContainmentUnavailable),
            }
        }
        fn join_reader(&mut self) -> Result<(), WorkerError> {
            if let Some(reader) = self.reader.take() {
                reader.join().map_err(|_| WorkerError::Unreaped)?;
            }
            Ok(())
        }
    }
    impl Worker for Contained {
        fn arm(&mut self) -> Result<bool, WorkerError> {
            if self.armed {
                return Ok(true);
            }
            if !self.capture()? {
                return Ok(false);
            }
            if !scan(
                self.namespace.ok_or(WorkerError::Unreaped)?,
                Some(self.child.id()),
            )? {
                return Err(WorkerError::ContainmentUnavailable);
            }
            if Instant::now() >= self.deadline {
                return Err(WorkerError::InvalidDeadline);
            }
            let mut input = self
                .child
                .stdin
                .take()
                .ok_or(WorkerError::ContainmentUnavailable)?;
            input
                .write_all(&[1])
                .map_err(|_| WorkerError::ContainmentUnavailable)?;
            self.armed = true;
            Ok(true)
        }
        fn try_reap(&mut self) -> Result<Option<ExitSummary>, WorkerError> {
            if self.ownership_lost {
                return Err(WorkerError::Unreaped);
            }
            match self.child.try_wait() {
                Ok(Some(exit)) => {
                    self.reaped = true;
                    Ok(Some(ExitSummary {
                        code: exit.code(),
                        signal: exit.signal(),
                    }))
                }
                Ok(None) => Ok(None),
                Err(_) => {
                    self.ownership_lost = true;
                    Err(WorkerError::Unreaped)
                }
            }
        }
        fn terminate_whole(&mut self) -> Result<(), WorkerError> {
            if self.ownership_lost {
                return Err(WorkerError::Unreaped);
            }
            if self.reaped {
                return Ok(());
            }
            // Only our unreaped Child. No PID adoption/process-group signalling.
            // Trusted Bwrap PID1+parent-death containment is independently qualified.
            self.child.kill().map_err(|_| WorkerError::Unreaped)
        }
        fn reap(&mut self) -> Result<ExitSummary, WorkerError> {
            if self.ownership_lost {
                return Err(WorkerError::Unreaped);
            }
            match self.child.wait() {
                Ok(exit) => {
                    self.reaped = true;
                    Ok(ExitSummary {
                        code: exit.code(),
                        signal: exit.signal(),
                    })
                }
                Err(_) => {
                    self.ownership_lost = true;
                    Err(WorkerError::Unreaped)
                }
            }
        }
        fn verify_empty(&mut self) -> Result<(), WorkerError> {
            if !self.reaped || self.ownership_lost {
                return Err(WorkerError::Unreaped);
            }
            self.join_reader()?;
            if !self.capture()? {
                return Err(WorkerError::Unreaped);
            }
            if scan(self.namespace.ok_or(WorkerError::Unreaped)?, None)? {
                return Err(WorkerError::Unreaped);
            }
            Ok(())
        }
    }
    impl Drop for Contained {
        fn drop(&mut self) {
            if !self.reaped && !self.ownership_lost {
                let _ = self.child.kill();
                let _ = self.child.wait();
            }
            let _ = self.join_reader();
        }
    }
    pub(super) fn launch(spec: LaunchSpec) -> Result<Box<dyn Worker + Send>, WorkerError> {
        let mut command = Command::new("/usr/bin/prlimit");
        command
            .env_clear()
            .current_dir("/")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .args([
                "--as=268435456",
                "--cpu=5:6",
                "--core=0",
                "--fsize=131072",
                "--nofile=64",
                "--nproc=32",
                "--",
                "/usr/bin/bwrap",
                "--unshare-user",
                "--unshare-pid",
                "--unshare-net",
                "--unshare-ipc",
                "--unshare-uts",
                "--disable-userns",
                "--as-pid-1",
                "--new-session",
                "--die-with-parent",
                "--cap-drop",
                "ALL",
                "--ro-bind",
                "/usr",
                "/usr",
                "--ro-bind",
                "/lib",
                "/lib",
                "--ro-bind",
                "/lib64",
                "/lib64",
                "--proc",
                "/proc",
                "--dev",
                "/dev",
                "--size",
                "8388608",
                "--tmpfs",
                "/scratch",
                "--symlink",
                "/scratch",
                "/tmp",
                "--clearenv",
                "--setenv",
                "LANG",
                "C",
                "--setenv",
                "LC_ALL",
                "C",
                "--chdir",
                "/scratch",
                "--ro-bind",
            ])
            .arg(&spec.path)
            .args(["/worker", "--", "/worker"])
            .arg(match spec.mode {
                DummyMode::ImmediateExit => "exit",
                DummyMode::Crash => "crash",
                DummyMode::Wait => "wait",
                DummyMode::IgnoreTerm => "ignore-term",
                DummyMode::BlockedDescendant => "descendant",
            });
        let mut child = command.spawn().map_err(|_| WorkerError::Launch)?;
        let Some(output) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(WorkerError::Unreaped);
        };
        let (send, receive) = mpsc::sync_channel(1);
        let reader = match thread::Builder::new()
            .name("worker-ready".into())
            .spawn(move || {
                let _ = send.send(ready(output));
            }) {
            Ok(reader) => reader,
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(WorkerError::Unreaped);
            }
        };
        Ok(Box::new(Contained {
            child,
            receive,
            reader: Some(reader),
            namespace: None,
            armed: false,
            reaped: false,
            ownership_lost: false,
            deadline: spec.deadline,
        }))
    }
}
