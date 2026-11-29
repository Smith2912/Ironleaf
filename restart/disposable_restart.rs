#![cfg(all(target_os = "linux", feature = "railway-playtest"))]

use ironleaf_host::session_custody::SessionCustody;
use ironleaf_playtest_host::{
    assembly, config::WORLD_NAMESPACE, session_custody::SessionStore, yard_policy::YardPolicy,
};
use ironleaf_session_policy::SessionPolicy;
use std::{
    fs,
    io::{Read, Write},
    net::TcpStream,
    path::{Path, PathBuf},
    process::{Child, Command},
    thread,
    time::{Duration, Instant},
};

const UUID: &str = "07070707-0707-0707-0707-070707070707";
// Protocol 777, host "x", port 25565, status intent, status request, and ping.
const STATUS_REQUEST: &[u8] = &[
    8, 0, 0x89, 6, 1, b'x', 0x63, 0xdd, 1, 1, 0, 9, 1, 1, 2, 3, 4, 5, 6, 7, 8,
];
const PONG: &[u8] = &[9, 1, 1, 2, 3, 4, 5, 6, 7, 8];

struct Worker(Child);

impl Drop for Worker {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

fn run_worker(root: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let worker_path = fs::canonicalize(env!("CARGO_BIN_EXE_ironleaf-railway-playtest"))?;
    let verified_path = fs::canonicalize(
        std::env::var_os("IRONLEAF_TEST_VERIFIED_WORKER").ok_or("missing verified worker path")?,
    )?;
    if worker_path != verified_path {
        return Err("Cargo's worker path differs from the verified artifact".into());
    }
    let mut command = Command::new(worker_path);
    command.env_clear();
    for name in ["LD_LIBRARY_PATH", "OPENSSL_CONF", "OPENSSL_MODULES"] {
        command.env(
            name,
            std::env::var_os(name).ok_or("missing pinned OpenSSL environment")?,
        );
    }
    let mut worker = Worker(
        command
            .arg("--serve")
            .env("IRONLEAF_SESSION_ROOT", root)
            .env("IRONLEAF_SESSION_EPOCH", "1")
            .env("IRONLEAF_YARD_PROFILE", "legacy8")
            .env("IRONLEAF_ALLOWED_UUID", UUID)
            .stdin(std::process::Stdio::null())
            .spawn()?,
    );
    let deadline = Instant::now() + Duration::from_secs(16);
    let mut stream = loop {
        if worker.0.try_wait()?.is_some() || Instant::now() >= deadline {
            return Err("worker exited or failed to listen before deadline".into());
        }
        match TcpStream::connect_timeout(
            &([127, 0, 0, 1], 25565).into(),
            Duration::from_millis(200),
        ) {
            Ok(stream) => break stream,
            Err(error) if error.kind() == std::io::ErrorKind::ConnectionRefused => {
                thread::sleep(Duration::from_millis(25));
            }
            Err(error) => return Err(error.into()),
        }
    };
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    stream.write_all(STATUS_REQUEST)?;
    let mut response = Vec::new();
    stream.take(16_385).read_to_end(&mut response)?;
    if response.len() > 16_384
        || !response.ends_with(PONG)
        || !response
            .windows(b"\"protocol\":777".len())
            .any(|part| part == b"\"protocol\":777")
        || !response
            .windows(b"Original Ironleaf private playtest".len())
            .any(|part| part == b"Original Ironleaf private playtest")
    {
        return Err("invalid Ironleaf status or pong".into());
    }
    while Instant::now() < deadline {
        if let Some(status) = worker.0.try_wait()? {
            if status.success() {
                return Ok(());
            }
            return Err(format!("worker exit {status}").into());
        }
        thread::sleep(Duration::from_millis(25));
    }
    Err("worker did not exit after status".into())
}

#[test]
fn same_disposable_checkpoint_survives_two_clean_worker_exits()
-> Result<(), Box<dyn std::error::Error>> {
    // The isolated runner creates an empty, private directory and grants the
    // test process sole custody. The harness leaves deletion to that owner.
    let root = PathBuf::from(
        std::env::var_os("IRONLEAF_TEST_DISPOSABLE_ROOT").ok_or("missing disposable root")?,
    );
    if !root.is_absolute()
        || fs::read_dir(&root)?.next().is_some()
        || fs::symlink_metadata(&root)?.file_type().is_symlink()
    {
        return Err("expected an absolute, empty, owned fixture root".into());
    }
    let profile = assembly::resource_yard_motion_profile()?;
    let (_, bootstrap) = assembly::assemble_gameplay(
        SessionPolicy::Railway60,
        YardPolicy::Legacy8.gameplay(profile),
    )?;
    let (store, projection) = SessionStore::open(&root, None)
        .map_err(|error| format!("{error:?}"))?
        .prepare_bootstrap_reservation(&bootstrap)
        .map_err(|error| format!("{error:?}"))?;
    assert!(projection.is_none());
    let parts = bootstrap
        .into_session_parts()
        .map_err(|error| format!("{error:?}"))?;
    let custody = SessionCustody::from_motion_parts(parts, [7; 16]);
    let expected = custody
        .record(WORLD_NAMESPACE)
        .map_err(|error| format!("{error:?}"))?;
    let saved = store
        .checkpoint(custody, Instant::now() + Duration::from_secs(2))
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(saved.generation, 1);
    drop(saved);
    let checkpoint = root.join("playable.ilpf");
    let bytes = fs::read(&checkpoint)?;
    for launch in 1..=2 {
        run_worker(&root)?;
        assert_eq!(fs::read(&checkpoint)?, bytes);
        let reopened = SessionStore::open(&root, Some(1)).map_err(|error| format!("{error:?}"))?;
        let loaded = reopened.resumed().ok_or("missing resumed fixture")?;
        assert!(loaded.matches_identity(&[7; 16]));
        assert_eq!(
            loaded
                .record(WORLD_NAMESPACE)
                .map_err(|error| format!("{error:?}"))?,
            expected
        );
        println!(
            "launch {launch}: Ironleaf status and pong; worker exit 0; generation 1 and fixture record unchanged"
        );
    }
    Ok(())
}
