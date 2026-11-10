//! Fail-closed outer custody for one bounded, private Docker attempt.
//!
//! This binary is only a source candidate until its exact host, daemon and
//! cleanup behavior pass the separately authorized closed failure matrix.
use std::{
    ffi::{OsStr, OsString},
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Component, Path, PathBuf},
    process::{Child, Command, ExitCode, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

const DOCKER: &str = "/usr/bin/docker";
const SHA256SUM: &str = "/usr/bin/sha256sum";
const SETSID: &str = "/usr/bin/setsid";
const CONTROLLER: &str = "/usr/local/bin/ironleaf-playtest-controller";
const DOCKER_CONFIG: &str = "/var/empty/ironleaf-docker-config";
const CONTROLLER_ROOT: &str = "/var/lib/ironleaf-controller";
const SLOT: &str = "/var/lib/ironleaf-controller/slot-0";
const RELEASE_PENDING: &str = "/var/lib/ironleaf-controller/release-pending";
const RECEIPTS: &str = "/var/lib/ironleaf-controller/receipts";
const PRODUCT_COMMIT: &str = "7af0a06c48bea2d45f46c413cf7577c1d183f882";
const MANIFEST: &str = "fc5152cf15b5f27496c8bc27b77351758046b835c301d78f2929d2900be3bb1d";
const OWNER_LABEL: &str = "ironleaf-guarded-v1";
const WHOLE_LIMIT: Duration = Duration::from_secs(45);
const INNER_GRACE: Duration = Duration::from_secs(5);
const OUTER_GRACE: Duration = Duration::from_secs(10);
const CLEANUP_LIMIT: Duration = Duration::from_secs(15);
const COMMAND_LIMIT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(10);
const OUTPUT_LIMIT: usize = 64 * 1024;
const BINARY_LIMIT: u64 = 128 * 1024 * 1024;
const CONTROLLER_MEMORY_LIMIT: u64 = 256 * 1024 * 1024;
const CONTROLLER_PIDS_LIMIT: u64 = 64;
const CONTROLLER_NOFILE_LIMIT: u64 = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Failure {
    Arguments,
    Environment,
    Capacity,
    Filesystem,
    Command,
    Output,
    Identity,
    Deadline,
    Cleanup,
}

struct Config {
    image: String,
    package_commit: String,
    package_tree: String,
    package_provenance_sha256: String,
    host_sha256: String,
    supervisor_sha256: String,
    allowed_uuid: String,
    shared_epoch: Option<String>,
}
impl Config {
    fn inner_limit(&self) -> Duration {
        if self.shared_epoch.is_some() {
            Duration::from_secs(ironleaf_session_policy::SessionPolicy::Alpha30.whole_seconds())
                + INNER_GRACE
        } else {
            Duration::from_secs(35)
        }
    }
    fn outer_limit(&self) -> Duration {
        if self.shared_epoch.is_some() {
            self.inner_limit() + OUTER_GRACE
        } else {
            WHOLE_LIMIT
        }
    }
}

struct Output {
    status: ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

struct CapacityLease {
    attempt: String,
}

struct Domain<'a> {
    config: &'a Config,
    lease: &'a CapacityLease,
    name: String,
    container: Option<String>,
    create_attempted: bool,
}

fn main() -> ExitCode {
    let result =
        if std::env::var_os("IRONLEAF_CONTROLLER_WATCHDOG").as_deref() == Some(OsStr::new("1")) {
            watchdog_entry()
        } else {
            frontend_entry()
        };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("guarded outer controller refused: {error:?}");
            ExitCode::from(78)
        }
    }
}

fn frontend_entry() -> Result<(), Failure> {
    let config = Config::parse()?;
    verify_fixed_tool(SETSID)?;
    verify_fixed_tool(CONTROLLER)?;
    let mut child = Command::new(SETSID);
    child
        .arg("--wait")
        .arg(CONTROLLER)
        .args(std::env::args_os().skip(1))
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("LANG", "C")
        .env("IRONLEAF_CONTROLLER_WATCHDOG", "1")
        .env("IRONLEAF_ALLOWED_UUID", &config.allowed_uuid)
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
    if child
        .spawn()
        .and_then(|mut child| child.wait())
        .map_err(|_| Failure::Command)?
        .success()
    {
        Ok(())
    } else {
        Err(Failure::Command)
    }
}

fn watchdog_entry() -> Result<(), Failure> {
    let config = Config::parse()?;
    verify_controller_host()?;
    CapacityLease::preflight()?;
    verify_image(&config)?;
    let attempt = fresh_nonce()?;
    let mut lease = CapacityLease::acquire(attempt)?;
    let started = Instant::now();
    lease.record("capacity-held", None)?;
    let mut domain = Domain::new(&config, &lease);
    let lifecycle = domain.run(started + config.outer_limit());
    let terminal = if lifecycle.is_ok() {
        "inner-exit"
    } else {
        "inner-failure"
    };
    let cleanup = domain.cleanup(terminal);
    let observed_container = domain.container.clone();
    drop(domain);
    match cleanup {
        Ok(container) => {
            lease.release(&config, &container, terminal)?;
            lifecycle
        }
        Err(_) => {
            let _ = lease.record("quarantined-cleanup-unknown", observed_container.as_deref());
            Err(Failure::Cleanup)
        }
    }
}

impl Config {
    fn parse() -> Result<Self, Failure> {
        let mut args = std::env::args_os();
        let _program = args.next().ok_or(Failure::Arguments)?;
        let mut image = None;
        let mut package_commit = None;
        let mut package_tree = None;
        let mut package_provenance_sha256 = None;
        let mut host_sha256 = None;
        let mut supervisor_sha256 = None;
        let mut session_policy = None;
        let mut shared_epoch = None;
        while let Some(name) = args.next() {
            let value = args.next().ok_or(Failure::Arguments)?;
            let value = value.into_string().map_err(|_| Failure::Arguments)?;
            match name.to_str() {
                Some("--image") if image.is_none() => image = Some(value),
                Some("--package-commit") if package_commit.is_none() => {
                    package_commit = Some(value);
                }
                Some("--package-tree") if package_tree.is_none() => package_tree = Some(value),
                Some("--package-provenance-sha256") if package_provenance_sha256.is_none() => {
                    package_provenance_sha256 = Some(value);
                }
                Some("--host-sha256") if host_sha256.is_none() => host_sha256 = Some(value),
                Some("--supervisor-sha256") if supervisor_sha256.is_none() => {
                    supervisor_sha256 = Some(value);
                }
                Some("--session-policy") if session_policy.is_none() => {
                    session_policy = Some(value)
                }
                Some("--world-epoch") if shared_epoch.is_none() => shared_epoch = Some(value),
                _ => return Err(Failure::Arguments),
            }
        }
        let image = image.ok_or(Failure::Arguments)?;
        if !image.strip_prefix("sha256:").is_some_and(valid_hex_64) {
            return Err(Failure::Arguments);
        }
        let package_commit = package_commit.ok_or(Failure::Arguments)?;
        let package_tree = package_tree.ok_or(Failure::Arguments)?;
        if !valid_hex_40(&package_commit) || !valid_hex_40(&package_tree) {
            return Err(Failure::Arguments);
        }
        let package_provenance_sha256 = package_provenance_sha256.ok_or(Failure::Arguments)?;
        if !valid_hex_64(&package_provenance_sha256) {
            return Err(Failure::Arguments);
        }
        let host_sha256 = host_sha256.ok_or(Failure::Arguments)?;
        let supervisor_sha256 = supervisor_sha256.ok_or(Failure::Arguments)?;
        if !valid_hex_64(&host_sha256) || !valid_hex_64(&supervisor_sha256) {
            return Err(Failure::Arguments);
        }
        let shared_epoch = selected_epoch(session_policy.as_deref(), shared_epoch.as_deref())?;
        let allowed_uuid =
            std::env::var("IRONLEAF_ALLOWED_UUID").map_err(|_| Failure::Environment)?;
        if !valid_uuid(&allowed_uuid) {
            return Err(Failure::Environment);
        }
        for name in [
            "IRONLEAF_WORLD_MODE",
            "IRONLEAF_WORLD_EPOCH",
            "IRONLEAF_SESSION_POLICY",
            "LD_PRELOAD",
            "LD_AUDIT",
            "LD_LIBRARY_PATH",
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "ALL_PROXY",
            "http_proxy",
            "https_proxy",
            "all_proxy",
            "DOCKER_HOST",
            "DOCKER_CONTEXT",
            "DOCKER_CONFIG",
        ] {
            if std::env::var_os(name).is_some() {
                return Err(Failure::Environment);
            }
        }
        Ok(Self {
            image,
            package_commit,
            package_tree,
            package_provenance_sha256,
            host_sha256,
            supervisor_sha256,
            allowed_uuid,
            shared_epoch,
        })
    }
}

impl CapacityLease {
    fn preflight() -> Result<(), Failure> {
        verify_private_directory(Path::new(CONTROLLER_ROOT))?;
        verify_private_directory(Path::new(RECEIPTS))?;
        for path in [SLOT, RELEASE_PENDING] {
            match fs::symlink_metadata(path) {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                _ => return Err(Failure::Capacity),
            }
        }
        Ok(())
    }

    fn acquire(attempt: String) -> Result<Self, Failure> {
        Self::preflight()?;
        let mut builder = fs::DirBuilder::new();
        builder.mode(0o700);
        builder.create(SLOT).map_err(|_| Failure::Capacity)?;
        match fs::symlink_metadata(RELEASE_PENDING) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            _ => {
                let _ = fs::remove_dir(SLOT);
                return Err(Failure::Capacity);
            }
        }
        let lease = Self { attempt };
        lease.record("capacity-acquired", None)?;
        Ok(lease)
    }

    fn record(&self, state: &str, container: Option<&str>) -> Result<(), Failure> {
        let container = container.unwrap_or("none");
        let content = format!(
            "schema=1\nattempt={}\nstate={state}\ncontainer={container}\nproduct_commit={PRODUCT_COMMIT}\nmanifest={MANIFEST}\n",
            self.attempt
        );
        write_atomic(Path::new(SLOT), "state", content.as_bytes())
    }

    fn release(&mut self, config: &Config, container: &str, terminal: &str) -> Result<(), Failure> {
        self.record("cleanup-confirmed", Some(container))?;
        let receipt = format!(
            "schema=1\nattempt={}\ncontainer={container}\nimage={}\npackage_commit={}\npackage_tree={}\nproduct_commit={PRODUCT_COMMIT}\nmanifest={MANIFEST}\nterminal={terminal}\ncleanup=confirmed-absent\ncapacity=release-authorized\n",
            self.attempt, config.image, config.package_commit, config.package_tree
        );
        let name = format!("{}.receipt", self.attempt);
        write_new(&Path::new(RECEIPTS).join(name), receipt.as_bytes())?;
        sync_directory(Path::new(RECEIPTS))?;
        write_new(Path::new(RELEASE_PENDING), self.attempt.as_bytes())?;
        sync_directory(Path::new(CONTROLLER_ROOT))?;
        fs::remove_file(Path::new(SLOT).join("state")).map_err(|_| Failure::Cleanup)?;
        sync_directory(Path::new(SLOT))?;
        fs::remove_dir(SLOT).map_err(|_| Failure::Cleanup)?;
        sync_directory(Path::new(CONTROLLER_ROOT))?;
        fs::remove_file(RELEASE_PENDING).map_err(|_| Failure::Cleanup)?;
        Ok(())
    }
}

impl<'a> Domain<'a> {
    fn new(config: &'a Config, lease: &'a CapacityLease) -> Self {
        Self {
            config,
            lease,
            name: format!("ironleaf-{}", lease.attempt),
            container: None,
            create_attempted: false,
        }
    }

    fn run(&mut self, deadline: Instant) -> Result<(), Failure> {
        self.lease.record("watchdog-live-before-create", None)?;
        self.create_attempted = true;
        let created = docker(&self.create_arguments(), command_deadline(deadline)?)?;
        if !created.status.success() {
            return Err(Failure::Command);
        }
        let container = parse_container_id(&created.stdout)?;
        self.container = Some(container.clone());
        self.lease.record("created", Some(&container))?;
        verify_container(
            self.config,
            &container,
            &self.name,
            &self.lease.attempt,
            deadline,
        )?;
        verify_binaries(self.config, &container, deadline)?;
        self.lease
            .record("verified-before-start", Some(&container))?;
        if self.config.shared_epoch.is_some()
            && deadline
                .checked_duration_since(Instant::now())
                .is_none_or(|left| left < self.config.inner_limit())
        {
            return Err(Failure::Deadline);
        }
        let attached = docker(
            &["start".into(), "--attach".into(), container.clone().into()],
            deadline,
        )?;
        self.lease.record("attach-returned", Some(&container))?;
        if attached.status.success() {
            Ok(())
        } else {
            Err(Failure::Command)
        }
    }

    fn create_arguments(&self) -> Vec<OsString> {
        let mut arguments = vec![
            "create".into(),
            "--name".into(),
            self.name.clone().into(),
            "--label".into(),
            format!("org.ironleaf.owner={OWNER_LABEL}").into(),
            "--label".into(),
            format!("org.ironleaf.attempt={}", self.lease.attempt).into(),
            "--network".into(),
            "none".into(),
            "--read-only".into(),
            "--cap-drop".into(),
            "ALL".into(),
            "--security-opt".into(),
            "no-new-privileges=true".into(),
            "--memory".into(),
            "536870912".into(),
            "--memory-swap".into(),
            "536870912".into(),
            "--pids-limit".into(),
            "32".into(),
            "--cpus".into(),
            "1".into(),
            "--shm-size".into(),
            "8388608".into(),
            "--ulimit".into(),
            "nofile=128:128".into(),
            "--ulimit".into(),
            "core=0:0".into(),
            "--ipc".into(),
            "private".into(),
            "--cgroupns".into(),
            "private".into(),
            "--restart".into(),
            "no".into(),
            "--log-driver".into(),
            "none".into(),
            "--stop-timeout".into(),
            "1".into(),
            "--tmpfs".into(),
            "/tmp:rw,noexec,nosuid,nodev,size=16777216,mode=1777".into(),
            "--tmpfs".into(),
            "/var/lib/ironleaf-playtest:rw,noexec,nosuid,nodev,size=67108864,mode=0700,uid=2626,gid=2626".into(),
            "--env".into(),
            format!("IRONLEAF_ALLOWED_UUID={}", self.config.allowed_uuid).into(),
        ];
        match self.config.shared_epoch.as_ref() {
            Some(epoch) => arguments.extend([
                "--env".into(),
                "IRONLEAF_WORLD_MODE=resume".into(),
                "--env".into(),
                format!("IRONLEAF_WORLD_EPOCH={epoch}").into(),
                "--env".into(),
                "IRONLEAF_SESSION_POLICY=alpha30".into(),
            ]),
            None => arguments.extend(["--env".into(), "IRONLEAF_WORLD_MODE=fresh".into()]),
        }
        arguments.push(self.config.image.clone().into());
        arguments
    }

    fn cleanup(&mut self, terminal: &str) -> Result<String, Failure> {
        if !self.create_attempted {
            return Err(Failure::Cleanup);
        }
        let container = self.container.clone().ok_or(Failure::Cleanup)?;
        let deadline = Instant::now()
            .checked_add(CLEANUP_LIMIT)
            .ok_or(Failure::Cleanup)?;
        let evidence_failed = self
            .lease
            .record("cleanup-started", Some(&container))
            .is_err();
        let state = docker(
            &[
                "container".into(),
                "inspect".into(),
                "--format".into(),
                "{{.State.Status}}\n{{.State.Running}}".into(),
                container.clone().into(),
            ],
            command_deadline(deadline)?,
        )?;
        if !state.status.success() {
            return Err(Failure::Cleanup);
        }
        let state = exact_text(&state.stdout)?;
        let mut fields = state.lines();
        let status = fields.next().ok_or(Failure::Cleanup)?;
        let running = fields.next().ok_or(Failure::Cleanup)?;
        if fields.next().is_some() {
            return Err(Failure::Cleanup);
        }
        let must_wait = match (status, running) {
            ("created", "false") => false,
            ("running" | "paused" | "restarting", "true") => {
                require_success(docker(
                    &[
                        "kill".into(),
                        "--signal".into(),
                        "KILL".into(),
                        container.clone().into(),
                    ],
                    command_deadline(deadline)?,
                )?)?;
                true
            }
            ("exited" | "dead", "false") => true,
            _ => return Err(Failure::Cleanup),
        };
        if must_wait {
            let waited = docker(
                &["wait".into(), container.clone().into()],
                command_deadline(deadline)?,
            )?;
            let waited = require_success(waited)?;
            let waited = exact_text(&waited.stdout)?;
            if waited.is_empty() || !waited.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(Failure::Cleanup);
            }
        }
        let removed = docker(
            &[
                "rm".into(),
                "--force".into(),
                "--volumes".into(),
                container.clone().into(),
            ],
            command_deadline(deadline)?,
        )?;
        require_success(removed)?;
        verify_absent(&container, &self.lease.attempt, deadline)?;
        remove_extracts()?;
        if evidence_failed {
            return Err(Failure::Cleanup);
        }
        self.lease.record(terminal, Some(&container))?;
        Ok(container)
    }
}

fn verify_controller_host() -> Result<(), Failure> {
    for path in [DOCKER, SHA256SUM, CONTROLLER] {
        verify_fixed_tool(path)?;
    }
    if fs::read_link("/proc/self/exe").map_err(|_| Failure::Environment)? != Path::new(CONTROLLER)
        || !session_is_self()?
    {
        return Err(Failure::Environment);
    }
    verify_empty_private_directory(Path::new(DOCKER_CONFIG))?;
    let status = bounded_file("/proc/self/status", 64 * 1024)?;
    require_nonroot_status(&status, "Uid:")?;
    require_nonroot_status(&status, "Gid:")?;
    for key in ["CapInh:", "CapPrm:", "CapEff:", "CapAmb:"] {
        require_status(&status, key, "0000000000000000")?;
    }
    require_status(&status, "NoNewPrivs:", "1")?;
    let limits = bounded_file("/proc/self/limits", 64 * 1024)?;
    require_limit(&limits, "Max open files", CONTROLLER_NOFILE_LIMIT)?;
    require_zero_limit(&limits, "Max core file size")?;
    let cgroup = cgroup_root()?;
    require_cgroup_limit(&cgroup.join("memory.max"), CONTROLLER_MEMORY_LIMIT)?;
    require_cgroup_limit(&cgroup.join("pids.max"), CONTROLLER_PIDS_LIMIT)?;
    require_one_cpu(&cgroup.join("cpu.max"))?;
    Ok(())
}

fn verify_fixed_tool(path: &str) -> Result<(), Failure> {
    let metadata = fs::symlink_metadata(path).map_err(|_| Failure::Environment)?;
    if metadata.file_type().is_file() && metadata.uid() == 0 && metadata.mode() & 0o6022 == 0 {
        Ok(())
    } else {
        Err(Failure::Environment)
    }
}

fn session_is_self() -> Result<bool, Failure> {
    let stat = bounded_file("/proc/self/stat", 4096)?;
    let suffix = stat
        .rsplit_once(") ")
        .map(|(_, suffix)| suffix)
        .ok_or(Failure::Environment)?;
    let mut fields = suffix.split_whitespace();
    let _state = fields.next().ok_or(Failure::Environment)?;
    let _parent = fields.next().ok_or(Failure::Environment)?;
    let _group = fields.next().ok_or(Failure::Environment)?;
    let session: u32 = fields
        .next()
        .ok_or(Failure::Environment)?
        .parse()
        .map_err(|_| Failure::Environment)?;
    Ok(session == std::process::id())
}

fn verify_image(config: &Config) -> Result<(), Failure> {
    let template = concat!(
        "{{.Id}}\n",
        "{{json .Config.Entrypoint}}\n",
        "{{json .Config.Cmd}}\n",
        "{{json .Config.Env}}\n",
        "{{.Config.User}}\n",
        "{{.Config.WorkingDir}}\n",
        "{{json .Config.Volumes}}\n",
        "{{len .Config.Labels}}\n",
        "{{index .Config.Labels \"org.ironleaf.package.commit\"}}\n",
        "{{index .Config.Labels \"org.ironleaf.package.tree\"}}\n",
        "{{index .Config.Labels \"org.ironleaf.package.provenance-sha256\"}}\n",
        "{{index .Config.Labels \"org.ironleaf.product.commit\"}}\n",
        "{{index .Config.Labels \"org.ironleaf.guard.manifest\"}}\n"
    );
    let output = docker(
        &[
            "image".into(),
            "inspect".into(),
            "--format".into(),
            template.into(),
            config.image.clone().into(),
        ],
        Instant::now()
            .checked_add(COMMAND_LIMIT)
            .ok_or(Failure::Deadline)?,
    )?;
    require_success(output).and_then(|output| {
        expect_lines(
            &output.stdout,
            &[
                &config.image,
                "[\"/usr/local/bin/ironleaf-playtest-supervisor\"]",
                "null",
                "[\"PATH=/usr/bin:/bin\"]",
                "2626:2626",
                "/var/lib/ironleaf-playtest",
                "null",
                "5",
                &config.package_commit,
                &config.package_tree,
                &config.package_provenance_sha256,
                PRODUCT_COMMIT,
                MANIFEST,
            ],
        )
    })
}

fn verify_container(
    config: &Config,
    container: &str,
    name: &str,
    attempt: &str,
    deadline: Instant,
) -> Result<(), Failure> {
    let template = concat!(
        "{{.Id}}\n{{.Image}}\n{{.Name}}\n{{.Path}}\n{{json .Args}}\n",
        "{{json .Config.Env}}\n{{.Config.User}}\n{{.Config.WorkingDir}}\n",
        "{{.HostConfig.NetworkMode}}\n{{.HostConfig.ReadonlyRootfs}}\n",
        "{{.HostConfig.PidsLimit}}\n{{.HostConfig.Memory}}\n{{.HostConfig.MemorySwap}}\n",
        "{{.HostConfig.NanoCpus}}\n{{.HostConfig.ShmSize}}\n",
        "{{json .HostConfig.CapDrop}}\n{{json .HostConfig.SecurityOpt}}\n",
        "{{json .HostConfig.CapAdd}}\n",
        "{{.HostConfig.RestartPolicy.Name}}\n{{.HostConfig.IpcMode}}\n",
        "{{.HostConfig.CgroupnsMode}}\n{{.HostConfig.AutoRemove}}\n",
        "{{.HostConfig.LogConfig.Type}}\n{{json .HostConfig.LogConfig.Config}}\n",
        "{{.HostConfig.Privileged}}\n{{.HostConfig.PidMode}}\n{{.HostConfig.UTSMode}}\n",
        "{{json .HostConfig.Ulimits}}\n{{len .HostConfig.Tmpfs}}\n",
        "{{index .HostConfig.Tmpfs \"/tmp\"}}\n",
        "{{index .HostConfig.Tmpfs \"/var/lib/ironleaf-playtest\"}}\n",
        "{{json .HostConfig.Binds}}\n{{json .HostConfig.Mounts}}\n",
        "{{json .HostConfig.VolumesFrom}}\n{{json .HostConfig.Devices}}\n",
        "{{json .HostConfig.DeviceRequests}}\n{{json .HostConfig.DeviceCgroupRules}}\n",
        "{{json .Config.Volumes}}\n{{json .HostConfig.PortBindings}}\n",
        "{{json .Config.ExposedPorts}}\n{{.HostConfig.PublishAllPorts}}\n",
        "{{.State.Status}}\n{{.State.Running}}\n",
        "{{len .Config.Labels}}\n",
        "{{index .Config.Labels \"org.ironleaf.owner\"}}\n",
        "{{index .Config.Labels \"org.ironleaf.attempt\"}}\n",
        "{{index .Config.Labels \"org.ironleaf.package.commit\"}}\n",
        "{{index .Config.Labels \"org.ironleaf.package.tree\"}}\n",
        "{{index .Config.Labels \"org.ironleaf.package.provenance-sha256\"}}\n",
        "{{index .Config.Labels \"org.ironleaf.product.commit\"}}\n",
        "{{index .Config.Labels \"org.ironleaf.guard.manifest\"}}\n"
    );
    let output = docker(
        &[
            "container".into(),
            "inspect".into(),
            "--format".into(),
            template.into(),
            container.into(),
        ],
        command_deadline(deadline)?,
    )?;
    let expected_env = match config.shared_epoch.as_ref() {
        None => format!(
            "[\"PATH=/usr/bin:/bin\",\"IRONLEAF_ALLOWED_UUID={}\",\"IRONLEAF_WORLD_MODE=fresh\"]",
            config.allowed_uuid
        ),
        Some(epoch) => format!(
            "[\"PATH=/usr/bin:/bin\",\"IRONLEAF_ALLOWED_UUID={}\",\"IRONLEAF_WORLD_MODE=resume\",\"IRONLEAF_WORLD_EPOCH={}\",\"IRONLEAF_SESSION_POLICY=alpha30\"]",
            config.allowed_uuid, epoch
        ),
    };
    let expected_name = format!("/{name}");
    let expected = [
        container,
        &config.image,
        &expected_name,
        "/usr/local/bin/ironleaf-playtest-supervisor",
        "[]",
        &expected_env,
        "2626:2626",
        "/var/lib/ironleaf-playtest",
        "none",
        "true",
        "32",
        "536870912",
        "536870912",
        "1000000000",
        "8388608",
        "[\"ALL\"]",
        "[\"no-new-privileges=true\"]",
        "null",
        "no",
        "private",
        "private",
        "false",
        "none",
        "{}",
        "false",
        "",
        "",
        "[{\"Name\":\"nofile\",\"Hard\":128,\"Soft\":128},{\"Name\":\"core\",\"Hard\":0,\"Soft\":0}]",
        "2",
        "rw,noexec,nosuid,nodev,size=16777216,mode=1777",
        "rw,noexec,nosuid,nodev,size=67108864,mode=0700,uid=2626,gid=2626",
        "null",
        "[]",
        "null",
        "[]",
        "null",
        "null",
        "null",
        "{}",
        "null",
        "false",
        "created",
        "false",
        "7",
        OWNER_LABEL,
        attempt,
        &config.package_commit,
        &config.package_tree,
        &config.package_provenance_sha256,
        PRODUCT_COMMIT,
        MANIFEST,
    ];
    require_success(output).and_then(|output| expect_lines(&output.stdout, &expected))
}

fn verify_binaries(config: &Config, container: &str, deadline: Instant) -> Result<(), Failure> {
    let root = Path::new(SLOT);
    for (inside, outside, expected) in [
        (
            "/usr/local/bin/ironleaf-playtest-host",
            root.join("host.bin"),
            config.host_sha256.as_str(),
        ),
        (
            "/usr/local/bin/ironleaf-playtest-supervisor",
            root.join("supervisor.bin"),
            config.supervisor_sha256.as_str(),
        ),
    ] {
        if outside.exists() || outside.is_symlink() {
            return Err(Failure::Identity);
        }
        let source = format!("{container}:{inside}");
        require_success(docker(
            &[
                "cp".into(),
                "--archive=false".into(),
                source.into(),
                outside.as_os_str().to_owned(),
            ],
            command_deadline(deadline)?,
        )?)?;
        let metadata = fs::symlink_metadata(&outside).map_err(|_| Failure::Identity)?;
        if !metadata.file_type().is_file() || metadata.len() == 0 || metadata.len() > BINARY_LIMIT {
            return Err(Failure::Identity);
        }
        let hashed = command(
            SHA256SUM,
            &[outside.as_os_str().to_owned()],
            command_deadline(deadline)?,
        )?;
        require_success(hashed).and_then(|output| {
            let text = exact_text(&output.stdout)?;
            if text.split_ascii_whitespace().next() == Some(expected) {
                Ok(())
            } else {
                Err(Failure::Identity)
            }
        })?;
    }
    Ok(())
}

fn remove_extracts() -> Result<(), Failure> {
    for name in ["host.bin", "supervisor.bin"] {
        let path = Path::new(SLOT).join(name);
        if path.exists() || path.is_symlink() {
            fs::remove_file(path).map_err(|_| Failure::Cleanup)?;
        }
    }
    Ok(())
}

fn verify_absent(container: &str, attempt: &str, deadline: Instant) -> Result<(), Failure> {
    let listed = docker(
        &[
            "ps".into(),
            "--all".into(),
            "--quiet".into(),
            "--no-trunc".into(),
            "--filter".into(),
            format!("id={container}").into(),
        ],
        command_deadline(deadline)?,
    )?;
    require_success(listed).and_then(|output| {
        if output.stdout.is_empty() {
            Ok(())
        } else {
            Err(Failure::Cleanup)
        }
    })?;
    let owned = docker(
        &[
            "ps".into(),
            "--all".into(),
            "--quiet".into(),
            "--no-trunc".into(),
            "--filter".into(),
            format!("label=org.ironleaf.attempt={attempt}").into(),
        ],
        command_deadline(deadline)?,
    )?;
    require_success(owned).and_then(|output| {
        if output.stdout.is_empty() {
            Ok(())
        } else {
            Err(Failure::Cleanup)
        }
    })?;
    let inspected = docker(
        &[
            "container".into(),
            "inspect".into(),
            "--format".into(),
            "{{.Id}}".into(),
            container.into(),
        ],
        command_deadline(deadline)?,
    )?;
    if inspected.status.success()
        || !String::from_utf8_lossy(&inspected.stderr).contains("No such object")
    {
        return Err(Failure::Cleanup);
    }
    Ok(())
}

fn docker(arguments: &[OsString], deadline: Instant) -> Result<Output, Failure> {
    let mut all = vec![
        "--config".into(),
        DOCKER_CONFIG.into(),
        "--host".into(),
        "unix:///var/run/docker.sock".into(),
    ];
    all.extend_from_slice(arguments);
    command(DOCKER, &all, deadline)
}

fn command(program: &str, arguments: &[OsString], deadline: Instant) -> Result<Output, Failure> {
    if Instant::now() >= deadline {
        return Err(Failure::Deadline);
    }
    let mut child = Command::new(program);
    child
        .args(arguments)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("LANG", "C")
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = child.spawn().map_err(|_| Failure::Command)?;
    let stdout = child.stdout.take().ok_or(Failure::Command)?;
    let stderr = child.stderr.take().ok_or(Failure::Command)?;
    let output_reader = thread::Builder::new()
        .name("outer-stdout-drain".into())
        .spawn(move || read_capped(stdout))
        .map_err(|_| {
            let _ = child.kill();
            let _ = child.wait();
            Failure::Command
        })?;
    let error_reader = match thread::Builder::new()
        .name("outer-stderr-drain".into())
        .spawn(move || read_capped(stderr))
    {
        Ok(reader) => reader,
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            let _ = output_reader.join();
            return Err(Failure::Command);
        }
    };
    let status = match wait_until(&mut child, deadline) {
        Ok(status) => status,
        Err(error) => {
            let _ = output_reader.join();
            let _ = error_reader.join();
            return Err(error);
        }
    };
    let stdout = output_reader.join().map_err(|_| Failure::Output)??;
    let stderr = error_reader.join().map_err(|_| Failure::Output)??;
    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

fn wait_until(child: &mut Child, deadline: Instant) -> Result<ExitStatus, Failure> {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => {}
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Failure::Command);
            }
        }
        if Instant::now() >= deadline {
            return terminate_reap(child);
        }
        thread::sleep(POLL);
    }
}

fn terminate_reap(child: &mut Child) -> Result<ExitStatus, Failure> {
    match child.kill() {
        Ok(()) => {
            let _ = child.wait().map_err(|_| Failure::Command)?;
            Err(Failure::Deadline)
        }
        Err(_) => match child.try_wait().map_err(|_| Failure::Command)? {
            Some(_) => Err(Failure::Deadline),
            None => Err(Failure::Command),
        },
    }
}

fn read_capped(mut reader: impl Read) -> Result<Vec<u8>, Failure> {
    let mut output = Vec::new();
    output
        .try_reserve_exact(OUTPUT_LIMIT)
        .map_err(|_| Failure::Output)?;
    let mut exceeded = false;
    let mut buffer = [0_u8; 4096];
    loop {
        let count = reader.read(&mut buffer).map_err(|_| Failure::Output)?;
        if count == 0 {
            break;
        }
        let remaining = OUTPUT_LIMIT.saturating_sub(output.len());
        let retained = remaining.min(count);
        output.extend_from_slice(&buffer[..retained]);
        exceeded |= retained != count;
    }
    if exceeded {
        Err(Failure::Output)
    } else {
        Ok(output)
    }
}

fn require_success(output: Output) -> Result<Output, Failure> {
    if output.status.success() {
        Ok(output)
    } else {
        Err(Failure::Command)
    }
}

fn expect_lines(actual: &[u8], expected: &[&str]) -> Result<(), Failure> {
    let text = core::str::from_utf8(actual).map_err(|_| Failure::Output)?;
    let lines: Vec<_> = text.trim_end_matches('\n').split('\n').collect();
    if lines == expected {
        Ok(())
    } else {
        Err(Failure::Identity)
    }
}

fn exact_text(bytes: &[u8]) -> Result<&str, Failure> {
    core::str::from_utf8(bytes)
        .map(str::trim_end)
        .map_err(|_| Failure::Output)
}

fn parse_container_id(bytes: &[u8]) -> Result<String, Failure> {
    let text = exact_text(bytes)?;
    if valid_hex_64(text) {
        Ok(text.to_owned())
    } else {
        Err(Failure::Identity)
    }
}

fn fresh_nonce() -> Result<String, Failure> {
    let mut nonce = [0_u8; 16];
    getrandom::fill(&mut nonce).map_err(|_| Failure::Environment)?;
    if nonce == [0; 16] {
        return Err(Failure::Environment);
    }
    Ok(hex_bytes(&nonce))
}

fn hex_bytes(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut result = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        result.push(char::from(HEX[usize::from(byte >> 4)]));
        result.push(char::from(HEX[usize::from(byte & 15)]));
    }
    result
}

fn valid_hex_64(value: &str) -> bool {
    valid_lower_hex(value, 64)
}

fn valid_hex_40(value: &str) -> bool {
    valid_lower_hex(value, 40)
}

fn valid_lower_hex(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn valid_uuid(value: &str) -> bool {
    if value.len() != 36 || value == "00000000-0000-0000-0000-000000000000" {
        return false;
    }
    value.bytes().enumerate().all(|(index, byte)| match index {
        8 | 13 | 18 | 23 => byte == b'-',
        _ => byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte),
    })
}
fn valid_epoch(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 20
        && value.bytes().all(|b| b.is_ascii_digit())
        && value
            .parse::<u64>()
            .is_ok_and(|epoch| epoch > 0 && epoch < u64::MAX)
}
fn selected_epoch(policy: Option<&str>, epoch: Option<&str>) -> Result<Option<String>, Failure> {
    match (policy, epoch) {
        (None, None) => Ok(None),
        (Some("alpha30"), Some(value)) if valid_epoch(value) => Ok(Some(value.to_owned())),
        _ => Err(Failure::Arguments),
    }
}

fn command_deadline(whole: Instant) -> Result<Instant, Failure> {
    let command = Instant::now()
        .checked_add(COMMAND_LIMIT)
        .ok_or(Failure::Deadline)?;
    Ok(command.min(whole))
}

fn bounded_file(path: &str, maximum: usize) -> Result<String, Failure> {
    let file = File::open(path).map_err(|_| Failure::Environment)?;
    let mut bytes = Vec::new();
    file.take((maximum + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| Failure::Environment)?;
    if bytes.len() > maximum {
        return Err(Failure::Environment);
    }
    String::from_utf8(bytes).map_err(|_| Failure::Environment)
}

fn require_nonroot_status(status: &str, key: &str) -> Result<(), Failure> {
    let values = status
        .lines()
        .find_map(|line| line.strip_prefix(key))
        .ok_or(Failure::Environment)?;
    let values: Result<Vec<u32>, _> = values.split_whitespace().map(str::parse).collect();
    let values = values.map_err(|_| Failure::Environment)?;
    if values.len() == 4 && values.iter().all(|value| *value != 0) {
        Ok(())
    } else {
        Err(Failure::Environment)
    }
}

fn status_value<'a>(status: &'a str, key: &str) -> Result<&'a str, Failure> {
    status
        .lines()
        .find_map(|line| line.strip_prefix(key))
        .map(str::trim)
        .ok_or(Failure::Environment)
}

fn require_status(status: &str, key: &str, expected: &str) -> Result<(), Failure> {
    if status_value(status, key)? == expected {
        Ok(())
    } else {
        Err(Failure::Environment)
    }
}

fn limit_values<'a>(limits: &'a str, name: &str) -> Result<(&'a str, &'a str), Failure> {
    let line = limits
        .lines()
        .find(|line| line.starts_with(name))
        .ok_or(Failure::Environment)?;
    let tail = line.get(name.len()..).ok_or(Failure::Environment)?;
    let mut values = tail.split_whitespace();
    let soft = values.next().ok_or(Failure::Environment)?;
    let hard = values.next().ok_or(Failure::Environment)?;
    Ok((soft, hard))
}

fn require_limit(limits: &str, name: &str, maximum: u64) -> Result<(), Failure> {
    let (soft, hard) = limit_values(limits, name)?;
    let soft: u64 = soft.parse().map_err(|_| Failure::Environment)?;
    let hard: u64 = hard.parse().map_err(|_| Failure::Environment)?;
    if soft <= maximum && hard <= maximum {
        Ok(())
    } else {
        Err(Failure::Environment)
    }
}

fn require_zero_limit(limits: &str, name: &str) -> Result<(), Failure> {
    let (soft, hard) = limit_values(limits, name)?;
    if soft == "0" && hard == "0" {
        Ok(())
    } else {
        Err(Failure::Environment)
    }
}

fn cgroup_root() -> Result<PathBuf, Failure> {
    let cgroup = bounded_file("/proc/self/cgroup", 4096)?;
    let relative = cgroup
        .lines()
        .find_map(|line| line.strip_prefix("0::/"))
        .ok_or(Failure::Environment)?;
    let relative = Path::new(relative);
    if relative
        .components()
        .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(Failure::Environment);
    }
    Ok(Path::new("/sys/fs/cgroup").join(relative))
}

fn require_cgroup_limit(path: &Path, maximum: u64) -> Result<(), Failure> {
    let text = bounded_file(path.to_str().ok_or(Failure::Environment)?, 64)?;
    let value: u64 = text.trim().parse().map_err(|_| Failure::Environment)?;
    if value > 0 && value <= maximum {
        Ok(())
    } else {
        Err(Failure::Environment)
    }
}

fn require_one_cpu(path: &Path) -> Result<(), Failure> {
    let text = bounded_file(path.to_str().ok_or(Failure::Environment)?, 64)?;
    let mut fields = text.split_whitespace();
    let quota: u64 = fields
        .next()
        .ok_or(Failure::Environment)?
        .parse()
        .map_err(|_| Failure::Environment)?;
    let period: u64 = fields
        .next()
        .ok_or(Failure::Environment)?
        .parse()
        .map_err(|_| Failure::Environment)?;
    if fields.next().is_none() && quota > 0 && period > 0 && quota <= period {
        Ok(())
    } else {
        Err(Failure::Environment)
    }
}

fn verify_private_directory(path: &Path) -> Result<(), Failure> {
    let metadata = fs::symlink_metadata(path).map_err(|_| Failure::Filesystem)?;
    let status = bounded_file("/proc/self/status", 64 * 1024)?;
    let uid = status
        .lines()
        .find_map(|line| line.strip_prefix("Uid:"))
        .and_then(|values| values.split_whitespace().next())
        .and_then(|value| value.parse::<u32>().ok())
        .ok_or(Failure::Environment)?;
    if metadata.file_type().is_dir() && metadata.uid() == uid && metadata.mode() & 0o777 == 0o700 {
        Ok(())
    } else {
        Err(Failure::Filesystem)
    }
}

fn verify_empty_private_directory(path: &Path) -> Result<(), Failure> {
    verify_private_directory(path)?;
    let mut entries = fs::read_dir(path).map_err(|_| Failure::Filesystem)?;
    if entries.next().is_none() {
        Ok(())
    } else {
        Err(Failure::Filesystem)
    }
}

fn write_atomic(directory: &Path, name: &str, bytes: &[u8]) -> Result<(), Failure> {
    let temporary = directory.join(format!(".{name}.new"));
    if temporary.exists() || temporary.is_symlink() {
        return Err(Failure::Filesystem);
    }
    write_new(&temporary, bytes)?;
    fs::rename(&temporary, directory.join(name)).map_err(|_| Failure::Filesystem)?;
    sync_directory(directory)
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), Failure> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|_| Failure::Filesystem)?;
    file.write_all(bytes).map_err(|_| Failure::Filesystem)?;
    file.sync_all().map_err(|_| Failure::Filesystem)
}

fn sync_directory(directory: &Path) -> Result<(), Failure> {
    File::open(directory)
        .and_then(|file| file.sync_all())
        .map_err(|_| Failure::Filesystem)
}

#[cfg(test)]
mod lifecycle_profile_tests {
    use super::*;
    #[test]
    fn selection_and_deadlines_are_bounded_without_extra_terminal_reserve() {
        assert!(matches!(selected_epoch(None, None), Ok(None)));
        assert!(
            matches!(selected_epoch(Some("alpha30"), Some("2")), Ok(Some(value)) if value == "2")
        );
        for (policy, epoch) in [
            (Some("unknown"), Some("2")),
            (None, Some("2")),
            (Some("alpha30"), None),
            (Some("alpha30"), Some("0")),
            (Some("alpha30"), Some("18446744073709551615")),
        ] {
            assert!(selected_epoch(policy, epoch).is_err());
        }
        let config = Config {
            image: String::new(),
            package_commit: String::new(),
            package_tree: String::new(),
            package_provenance_sha256: String::new(),
            host_sha256: String::new(),
            supervisor_sha256: String::new(),
            allowed_uuid: String::new(),
            shared_epoch: Some("2".into()),
        };
        assert_eq!(config.inner_limit(), Duration::from_secs(1835));
        assert_eq!(config.outer_limit(), Duration::from_secs(1845));
        assert_eq!(config.outer_limit() - config.inner_limit(), OUTER_GRACE);
        let diagnostic = Config {
            shared_epoch: None,
            ..config
        };
        assert_eq!(diagnostic.inner_limit(), Duration::from_secs(35));
        assert_eq!(diagnostic.outer_limit(), Duration::from_secs(45));
    }
}
