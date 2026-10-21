#!/usr/bin/env python3
"""LOCAL DRAFT: invoke only through the separately approved one-job workflow."""
import ctypes
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import selectors
import shutil
import signal
import stat
import subprocess
import sys
import time

COMMIT = "85a746079bb33f0bf0469c133ed1103a0b858f7b"
TREE = "071799e4f52d0132b36d39516e16681f4d454330"
MIB = 1024**2
TOTAL, EVIDENCE, FLOOR = 8192*MIB, 32*MIB, 512*MIB
WALL = "diagnostic_connection::railway60_tests::railway_real_sixty_seconds_supported_actions_and_graceful_deadline"
STACK_REGRESSION = 'session_custody::resource_hand_tests::resource_yard_tests::resource_stack_capacity_yard_tests::held_item_placement_yard_tests::unix_offhand_placement_checkpoint_reopen_and_failed_checkpoint_retain_full_owner_and_fence'
SOURCE = BASE = None  # Resolve inside guarded entrypoint, so preflight failures emit a result.
ENV = os.environ.copy()  # Retain platform proxy, CA trust and loader routing.
START = time.monotonic()
events, known, ancestry = [], {}, {}
console_bytes, result_emitted, qualification_passed = 0, False, False
phase = "initialization"
allocation_disappearances = 0
supervisor_identity = None


def error_details(error):
    return {"type": type(error).__name__, "filename": getattr(error, "filename", None),
            "phase": phase, "message": str(error)[:1024]}


def emit_result(result, save=False):
    global result_emitted, qualification_passed
    data = json.dumps(result, separators=(",", ":"))
    if len(data.encode()) >= MIB:
        result = {"status": "FAIL", "failure": result.get("failure"),
                  "summary_failure": "result reserve exceeded", "source": COMMIT,
                  "full_result_sha256": hashlib.sha256(data.encode()).hexdigest()}
        data = json.dumps(result)
    if save:
        try:
            with (BASE / "evidence/result.json").open("x") as handle:
                handle.write(data)
        except BaseException as error:
            result["status"] = "FAIL"; result["receipt_write_failure"] = error_details(error)
            data = json.dumps(result)
    if result["status"] != "PASS":
        print("CONTROLLEDLINT85A74607_FAILURE " + json.dumps({"failure": result.get("failure"),
              "receipt_write_failure": result.get("receipt_write_failure"),
              "summary_failure": result.get("summary_failure")}, ensure_ascii=True)[:4096], flush=True)
    print("\nCONTROLLEDLINT85A74607_FINAL_RESULT " + data, flush=True); result_emitted = True
    qualification_passed = result["status"] == "PASS"


def require(ok, message):
    if not ok:
        raise RuntimeError(message)


def allocated(root):
    global allocation_disappearances
    initial = root.lstat()
    require(stat.S_ISDIR(initial.st_mode), "allocation root is not an ordinary directory")
    total = initial.st_blocks*512

    def vanished(error):
        global allocation_disappearances
        path = Path(error.filename) if error.filename else root
        allowed = False
        if BASE is not None and path.is_relative_to(BASE):
            parts = path.relative_to(BASE).parts
            allowed = len(parts) > 1 and parts[0] in {
                "tmp", "target", "cargo", "rustup", "openssl", "openssl-3.5.9"}
        if not isinstance(error, FileNotFoundError) or path == root or not allowed:
            raise error
        allocation_disappearances += 1  # Deleted transient data occupies no space.

    for directory, dirs, files in os.walk(root, followlinks=False, onerror=vanished):
        for name in (*dirs, *files):
            path = Path(directory) / name
            try:
                total += path.lstat().st_blocks*512
            except FileNotFoundError as error:
                vanished(error)
    final = root.lstat()
    require((initial.st_dev, initial.st_ino, initial.st_mode) ==
            (final.st_dev, final.st_ino, final.st_mode), "allocation root identity changed")
    return total


def cgroup_path(value, mount_field=False):
    if mount_field:
        require(not re.search(r"\\(?![0-7]{3})", value), "malformed mount escape")
        value = re.sub(r"\\([0-7]{3})", lambda match: chr(int(match[1], 8)), value)
    path = PurePosixPath(value)
    require(value.startswith("/") and not value.startswith("//") and str(path) == value and ".." not in path.parts
            and not any(ord(char) < 32 for char in value), "noncanonical cgroup path")
    return path


def memory_headroom_from_text(meminfo, membership, mountinfo, read_text):
    """Pure parser plus injected reads; no assumption that mountpoint is hierarchy root."""
    values = re.findall(r"^MemAvailable:\s+([0-9]+) kB$", meminfo, re.M)
    require(len(values) == 1, "missing or malformed MemAvailable")
    available = int(values[0])*1024
    groups = []
    for line in membership.splitlines():
        fields = line.split(":", 2)
        require(len(fields) == 3 and fields[0].isdigit(), "malformed cgroup membership")
        member = cgroup_path(fields[2])
        if fields[0] == "0":
            require(fields[1] == "", "malformed unified membership")
            groups.append(member)
    require(len(groups) == 1, "missing or ambiguous unified membership")
    member = groups[0]; mounts = []
    for line in mountinfo.splitlines():
        fields = line.split(" - ")
        require(len(fields) == 2, "malformed mountinfo separator")
        left, right = fields[0].split(), fields[1].split()
        require(len(left) >= 6 and len(right) >= 3 and left[0].isdigit() and left[1].isdigit()
                and re.fullmatch(r"[0-9]+:[0-9]+", left[2]), "malformed mountinfo fields")
        if right[0] == "cgroup2":
            root, mountpoint = cgroup_path(left[3], True), cgroup_path(left[4], True)
            if member.is_relative_to(root):
                mounts.append((root, mountpoint))
    require(len(mounts) == 1, "missing or ambiguous cgroup2 mount mapping")
    root, mountpoint = mounts[0]
    require(root == PurePosixPath("/"), "hidden hierarchy ancestors cannot be qualified")
    directory = mountpoint / member.relative_to(root)
    while True:
        maximum_path, current_path = directory / "memory.max", directory / "memory.current"
        missing = []
        counters = []
        for path in (maximum_path, current_path):
            try:
                counters.append(read_text(str(path)).strip())
            except FileNotFoundError as error:
                missing.append(error); counters.append(None)
        if missing:
            # Kernel root lacks these NON-root-only files. Require both absent at the
            # actual '/' hierarchy root and an available memory controller; never
            # waive a nonroot/subtree/partial interface or unreadable controller.
            if not (directory == mountpoint and len(missing) == 2
                    and "memory" in read_text(str(directory / "cgroup.controllers")).split()):
                raise missing[0]
        else:
            require(directory != mountpoint,
                    "visible mount root has nonroot memory counters; hidden ancestors cannot be qualified")
            maximum, current = counters
            require(re.fullmatch(r"[0-9]+", current) and
                    (maximum == "max" or re.fullmatch(r"[0-9]+", maximum)),
                    "malformed cgroup memory counter")
            if maximum != "max":
                available = min(available, int(maximum)-int(current))
        if directory == mountpoint:
            break
        directory = directory.parent
    return available


def headroom():
    return memory_headroom_from_text(Path("/proc/meminfo").read_text(),
                                    Path("/proc/self/cgroup").read_text(),
                                    Path("/proc/self/mountinfo").read_text(),
                                    lambda path: Path(path).read_text())


def processes():
    result = {}
    for path in Path("/proc").glob("[0-9]*/stat"):
        try:
            raw = path.read_text(); tail = raw[raw.rfind(")")+2:].split()
            result[int(path.parent.name)] = (int(tail[1]), int(tail[2]), tail[19], tail[0], int(tail[3]))
        except (FileNotFoundError, ProcessLookupError):
            pass
    return result


def sample():
    value = {"elapsed": time.monotonic()-START, "headroom": headroom(),
             "free": shutil.disk_usage(BASE).free, "owned_allocated": allocated(BASE),
             "evidence_allocated": allocated(BASE / "evidence"),
             "transient_files_removed_during_scan": allocation_disappearances}
    events.append({"sample": value})
    require(value["headroom"] >= 128*MIB, "memory stop floor crossed")
    require(value["free"] >= FLOOR, "free disk stop floor crossed")
    require(value["owned_allocated"] + allocated(SOURCE) <= TOTAL, "8 GiB total exceeded")
    require(value["evidence_allocated"] < EVIDENCE-MIB, "evidence reserve reached")


def peek_exit(child):
    # WNOWAIT preserves the zombie leader/PID until scoped teardown is complete.
    require(child.returncode is None, "leader was reaped before scoped teardown")
    value = os.waitid(os.P_PID, child.pid, os.WEXITED | os.WNOHANG | os.WNOWAIT)
    if value is None:
        return None
    require(value.si_pid == child.pid and value.si_code in
            (os.CLD_EXITED, os.CLD_KILLED, os.CLD_DUMPED), "unexpected child wait state")
    return value.si_status if value.si_code == os.CLD_EXITED else -value.si_status


def owned_snapshot(current, group):
    require(supervisor_identity is not None and supervisor_identity[0] in current
            and current[supervisor_identity[0]][2] == supervisor_identity[1],
            "supervisor identity changed; no signaling permitted")
    leader = current.get(group)
    require(leader is not None and leader[2] == known.get(group) and leader[4] == group,
            "unreaped session leader identity unavailable; no signaling permitted")
    # setsid creates an exclusive session; retaining its leader reserves its ID.
    # A missed short-lived parent does not make its same-session child foreign.
    for pid, row in current.items():
        if row[4] == group or row[0] == supervisor_identity[0]:
            known[pid] = row[2]
            ancestry[pid] = [row[0], current[row[0]][2] if row[0] in current else None]
    for _ in range(len(current)):
        added = {pid: row for pid, row in current.items()
                 if known.get(pid) != row[2] and row[0] in current
                 and known.get(row[0]) == current[row[0]][2]}
        if not added:
            break
        for pid, row in added.items():
            known[pid] = row[2]; ancestry[pid] = [row[0], known[row[0]]]
    return {pid: row for pid, row in current.items() if known.get(pid) == row[2]}


def launch_identity(current):
    parent = os.getpid()
    require(parent in current and not any(row[0] == parent for row in current.values()),
            "supervisor has preexisting children; launch refused")
    # Single synchronous launcher + PR_SET_CHILD_SUBREAPER: any later direct
    # child is this launch or its kernel-adopted descendant, including new SIDs.
    return (parent, current[parent][2])


def signal_identity(pid, birth, sig):
    try:
        descriptor = os.pidfd_open(pid, 0)
    except ProcessLookupError:
        return
    try:
        actual = processes().get(pid)
        if actual is not None and actual[2] == birth:
            try:
                signal.pidfd_send_signal(descriptor, sig)
            except ProcessLookupError:
                pass  # The pinned process exited; a reused numeric PID is never signaled.
    finally:
        os.close(descriptor)


def stop(child, group):
    require(child.returncode is None, "session leader already reaped; stop unconfirmed")
    for sig in (signal.SIGTERM, signal.SIGKILL):
        until = time.monotonic()+5; sent = set()
        while time.monotonic() < until:
            members = owned_snapshot(processes(), group)
            running = {pid: row for pid, row in members.items() if row[3] != "Z"}
            if not running:
                break
            for pid, row in running.items():
                identity = (pid, row[2])
                if identity not in sent:
                    signal_identity(pid, row[2], sig); sent.add(identity)
            time.sleep(.1)
    members = owned_snapshot(processes(), group)
    require(not any(row[3] != "Z" for row in members.values()), "UNCONFIRMED_STOP live descendant")
    # Reap adopted zombies individually while preserving the reserved session ID.
    for pid, row in members.items():
        if pid != group and row[0] == os.getpid():
            os.waitpid(pid, os.WNOHANG)
    members = owned_snapshot(processes(), group)
    require(set(members) == {group}, "UNCONFIRMED_STOP descendant remains")
    child.wait(timeout=1)
    current = processes()
    require(not any(pid in current and current[pid][2] == birth for pid, birth in known.items()),
            "UNCONFIRMED_STOP original identity remains")


def run(label, argv, seconds, cwd=None):
    global console_bytes, phase, supervisor_identity
    cwd = SOURCE if cwd is None else cwd
    phase = label + ":resource-admission"
    sample(); require(headroom() >= 512*MIB, "512 MiB admission headroom unavailable")
    known.clear(); ancestry.clear(); beginning = time.monotonic(); last_sample = beginning-2
    supervisor_identity = launch_identity(processes())
    record = {"label": label, "argv": argv, "cwd": str(cwd), "logs": {}}
    events.append(record)
    previous_mask = signal.pthread_sigmask(signal.SIG_BLOCK, {signal.SIGTERM, signal.SIGINT})
    child = None; selector = selectors.DefaultSelector(); handles = []
    try:
        child = subprocess.Popen(argv, cwd=cwd, env=ENV, start_new_session=True,
                                 preexec_fn=lambda: signal.pthread_sigmask(signal.SIG_SETMASK, previous_mask),
                                 stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        group = child.pid; record["pid"] = group; record["group"] = group
        initial = processes(); leader = initial.get(group)
        require(leader and leader[0] == os.getpid() and leader[1] == group and leader[4] == group,
                "leader identity unavailable; no signaling permitted")
        known[group] = leader[2]; ancestry[group] = [os.getpid(), initial[os.getpid()][2]]
        record["leader_birth"] = leader[2]
        record["supervisor_identity"] = supervisor_identity
        signal.pthread_sigmask(signal.SIG_SETMASK, previous_mask)
        phase = label + ":running"
        for name, stream in (("stdout", child.stdout), ("stderr", child.stderr)):
            path = BASE / "evidence" / f"{label}.{name}.log"
            handle = path.open("xb"); handles.append(handle)
            selector.register(stream, selectors.EVENT_READ, (handle, hashlib.sha256(), name))
        record["ownership_basis"] = "unreaped exclusive session leader; pidfd signaling; observed escaped ancestry"
        while selector.get_map() or peek_exit(child) is None:
            now = time.monotonic()
            require(now-beginning < seconds, f"{label} deadline exceeded")
            owned_snapshot(processes(), group)
            if now-last_sample >= 2:
                sample(); last_sample = now
            for key, _ in selector.select(.2):
                chunk = os.read(key.fileobj.fileno(), 65536)
                handle, digest, name = key.data
                if not chunk:
                    record["logs"][name] = {"bytes": handle.tell(), "sha256": digest.hexdigest()}
                    selector.unregister(key.fileobj); key.fileobj.close(); continue
                require(allocated(BASE / "evidence")+len(chunk) < EVIDENCE-MIB,
                        "log cap reached; incomplete log is failure")
                require(console_bytes+len(chunk) <= 30*MIB, "console raw-log cap reached; incomplete is failure")
                handle.write(chunk); handle.flush(); digest.update(chunk)
                sink = sys.stdout.buffer if name == "stdout" else sys.stderr.buffer
                sink.write(chunk); sink.flush(); console_bytes += len(chunk)
        record["exit"] = peek_exit(child)
        require(record["exit"] == 0, f"{label} failed")
    finally:
        primary_error = sys.exc_info()[1]
        if primary_error is not None:
            record["primary_failure"] = error_details(primary_error)
        signal.pthread_sigmask(signal.SIG_BLOCK, {signal.SIGTERM, signal.SIGINT})
        try:
            if child is not None:
                stop(child, child.pid); record["stop_confirmed"] = True
        except BaseException as error:
            record["stop_failure"] = error_details(error)
            if primary_error is None:
                raise
        finally:
            pending_error = sys.exc_info()[1] or primary_error
            try:
                record["elapsed"] = time.monotonic()-beginning
                selector.close()
                for handle in handles:
                    handle.close()
                    data = Path(handle.name).read_bytes()
                    record["logs"][Path(handle.name).name] = {
                        "bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()}
                record["observed_births"] = known.copy(); record["parent_births"] = ancestry.copy()
            except BaseException as error:
                record["log_finalization_failure"] = error_details(error)
                if pending_error is None:
                    raise
            finally:
                signal.pthread_sigmask(signal.SIG_SETMASK, previous_mask)
    phase = label + ":post-sample"; sample()
    return (BASE / "evidence" / f"{label}.stdout.log").read_text(errors="replace")


def bookend():
    def git(*args):
        return subprocess.check_output(["git", "--no-optional-locks", "-c", "core.fsmonitor=false",
                                        "-c", "core.hooksPath=/dev/null", *args], cwd=SOURCE, timeout=10)
    require(git("rev-parse", "HEAD").decode().strip() == COMMIT, "source commit mismatch")
    require(git("rev-parse", "HEAD^{tree}").decode().strip() == TREE, "source tree mismatch")
    require(not git("status", "--porcelain=v1", "--untracked-files=all"), "source dirty")
    rows = git("ls-tree", "-rz", "HEAD").split(b"\0"); blobs = {}
    for row in filter(None, rows):
        metadata, name = row.split(b"\t", 1); mode, kind, oid = metadata.split()
        path = SOURCE / os.fsdecode(name)
        require(mode in (b"100644", b"100755") and kind == b"blob" and not path.is_symlink(),
                "unsupported source file kind")
        data = path.read_bytes()
        actual = hashlib.sha1(b"blob "+str(len(data)).encode()+b"\0"+data).hexdigest()
        require(actual == oid.decode(), "working source blob mismatch")
        blobs[os.fsdecode(name)] = actual
    return blobs


def main():
    global SOURCE, BASE, phase
    require(sys.platform == "linux", "Linux required")
    require(all(hasattr(os, name) for name in ("waitid", "WNOWAIT", "pidfd_open"))
            and hasattr(signal, "pidfd_send_signal"), "Linux nonreaping wait/pidfd APIs required")
    require(signal.getsignal(signal.SIGCHLD) != signal.SIG_IGN, "child auto-reaping is unsupported")
    descriptor = os.pidfd_open(os.getpid(), 0)
    os.close(descriptor)  # Capability admission only; never signal the supervisor.
    SOURCE = Path(os.environ["SOURCE_DIR"]).resolve(strict=True)
    BASE = Path(os.environ["RUNNER_TEMP"]).resolve(strict=True) / "ironleaf-controlled-lint85a74607"
    require(not BASE.exists() and not BASE.is_symlink(), "owned run path already exists; no overwrite/retry")
    BASE.mkdir(mode=0o700); (BASE / "evidence").mkdir(mode=0o700); (BASE / "tmp").mkdir(mode=0o700)
    with (BASE / "owner.json").open("x") as handle:
        json.dump({"pid": os.getpid(), "source": COMMIT, "started": time.time()}, handle)
    require(ctypes.CDLL(None).prctl(36, 1, 0, 0, 0) == 0, "subreaper unavailable")
    prefix = BASE / "openssl"; tool = BASE / "rustup/toolchains/1.99.0-x86_64-unknown-linux-gnu/bin"
    ENV.update(RUSTUP_HOME=str(BASE / "rustup"), CARGO_HOME=str(BASE / "cargo"),
               CARGO_TARGET_DIR=str(BASE / "target"), OPENSSL_DIR=str(prefix), OPENSSL_LIB_DIR=str(prefix / "lib"),
               OPENSSL_INCLUDE_DIR=str(prefix / "include"), IRONLEAF_OPENSSL_359_PREFIX=str(prefix),
               OPENSSL_NO_VENDOR="1", CARGO_BUILD_JOBS="1", RUST_TEST_THREADS="1", CARGO_INCREMENTAL="0",
               CARGO_PROFILE_DEV_DEBUG="0", CARGO_PROFILE_TEST_DEBUG="0", PYTHONDONTWRITEBYTECODE="1",
               RUSTUP_AUTO_INSTALL="0", CONTROLLEDLINT85A74607_OWNED=str(BASE), SOURCE_DIR=str(SOURCE),
               TMPDIR=str(BASE / "tmp"), TMP=str(BASE / "tmp"), TEMP=str(BASE / "tmp"))
    ENV["PATH"] = str(tool)+os.pathsep+ENV["PATH"]
    ENV["RUSTFLAGS"] = ENV.get("RUSTFLAGS", "")+f" -C link-arg=-Wl,-rpath,{prefix}/lib -Dwarnings"
    ENV["LD_LIBRARY_PATH"] = str(prefix / "lib")+os.pathsep+ENV.get("LD_LIBRARY_PATH", "")
    events.append({"controlled_env": {key: value for key, value in ENV.items()
                                      if key not in ("PATH", "RUSTFLAGS", "LD_LIBRARY_PATH")
                                      and (key not in os.environ or value != os.environ[key])},
                   "inherited_env_names": sorted(os.environ)})
    phase = "source-bookend-before"
    before = bookend(); status = "FAIL"; failure = None; secondary_failures = []
    try:
        run("supervision-models", [sys.executable, "-m", "unittest", "discover", "-s", str(Path(__file__).resolve().parent), "-p", "test_*_mock.py"], 60, BASE)
        launcher = shutil.which("rustup"); require(launcher, "existing rustup launcher required")
        ENV["CONTROLLEDLINT85A74607_RUSTUP_LAUNCHER"] = launcher
        run("bootstrap", ["bash", str(Path(__file__).with_name("bootstrap_lint85a74607.sh"))], 900, BASE)
        provenance = BASE / "evidence/openssl-runtime.json"
        require(provenance.stat().st_size < 65536, "native receipt too large")
        events.append({"native_provenance": json.loads(provenance.read_text())})
        ENV["CARGO_NET_OFFLINE"] = "true"
        cargo = str(tool / "cargo"); flags = ["--locked", "--offline", "-j1"]
        started = time.monotonic()
        feature_set = "railway-playtest,dev-host,guarded-launch,outer-controller"
        checks = [
            ("native-check", ["check", "-p", "ironleaf-playtest-host", "--all-targets", "--features", feature_set, *flags]),
            ("native-provider", ["test", "--manifest-path", "scratch/native-offline-candidate/Cargo.toml", "--features", "native", *flags]),
            ("unix-stack-regression", ["test", "-p", "ironleaf-playtest-host", "--lib", STACK_REGRESSION, *flags, "--", "--exact", "--test-threads=1"]),
            ("workspace", ["test", "--workspace", "--no-fail-fast", *flags]),
            ("native-session", ["test", "-p", "ironleaf-playtest-host", "--lib", "--features", feature_set, *flags, "--", "--test-threads=1"]),
            ("unix-custody", ["test", "--release", "-p", "ironleaf-playtest-host", "--test", "survival_session", *flags, "--", "--test-threads=1"]),
            ("flow-optimized", ["test", "--release", "-p", "ironleaf-playtest-host", "--lib", "survival_session::controlled_connection_tests", *flags, "--", "--test-threads=1"]),
            ("motion-optimized", ["test", "--release", "-p", "ironleaf-host", "--test", "controlled_menu_connection", *flags, "--", "--test-threads=1"]),
            ("resume-optimized", ["test", "--release", "-p", "ironleaf-playtest-host", "--test", "controlled_menu_resume", *flags, "--", "--test-threads=1"]),
            ("clippy-default", ["clippy", "--workspace", "--all-targets", *flags, "--", "-D", "warnings"]),
            ("clippy-native", ["clippy", "--workspace", "--all-targets", "--features", "ironleaf-playtest-host/railway-playtest,ironleaf-playtest-host/dev-host,ironleaf-playtest-host/guarded-launch,ironleaf-playtest-host/outer-controller", *flags, "--", "-D", "warnings"]),
            ("release-railway", ["build", "--release", "--target", "x86_64-unknown-linux-gnu", "-p", "ironleaf-playtest-host", "--features", "railway-playtest", "--bin", "ironleaf-railway-playtest", *flags]),
            ("format", ["fmt", "--all", "--", "--check"]),
            ("wall60", ["test", "-p", "ironleaf-host", "--lib", WALL, *flags, "--", "--ignored", "--exact", "--test-threads=1"])]
        required_names = {
            "unix-stack-regression": [STACK_REGRESSION],
            "workspace": [STACK_REGRESSION, "gameplay_slice::history_storage_tests::replay_owner_bounds_by_value_layout_and_reserves_fallibly_before_use", "session_custody::tests::injected_replay_allocation_projection_error_retains_resumed_owner_and_writer_fence", "survival_session::controlled_connection_tests::framed_full_sixteen_entry_pipeline_preserves_one_earned_item_and_refuses_seventeenth"],
            "native-session": ["survival_session::saved_stamp_tests::actual_confirmed_then_control_only_dirty_drop_retains_writer_marker", "session_pipeline::tests::first_failure_survives_owner_drop_and_preserves_closed_categories", "session_pipeline::tests::acknowledged_prefix_retains_only_bounded_coalesced_tail"],
            "unix-custody": ["actual_confirmed_load_failures_retain_receipted_data_and_never_fallback", "actual_newer_target_refuses_without_adopting_its_generation", "acquired_recipe_and_real_platform_checkpoint_resume"],
            "flow-optimized": ["survival_session::controlled_connection_tests::" + name for name in (
                "framed_early_finish_without_delayed_policy_consumes_one_receipt_and_keeps_next_sequence_usable",
                "framed_empty_inventory_earns_both_pickaxes_builds_and_reconnects_same_resident",
                "framed_eof_retains_table_and_cursor_then_recovery_only_withdraws_before_close",
                "framed_partial_output_failure_keeps_committed_ground_item_for_reconnect_pickup",
                "framed_refusal_replay_and_future_state_resync_without_model_mutation",
                "internal_delayed_harvest_tick_failure_keeps_pending_attempt_and_clock",
                "resident_borrow_rejects_wrong_identity_and_freeze_without_extracting_owner",
                "source_frozen_and_internal_preparation_faults_after_request_publish_nothing",
                "framed_full_sixteen_entry_pipeline_preserves_one_earned_item_and_refuses_seventeenth")],
            "resume-optimized": ["closed_connection_revokes_old_request_without_resetting_full_inventory_cursor_or_inputs"],
        }
        for label, args in checks:
            remaining = 1320-(time.monotonic()-started)
            require(remaining > 0, "aggregate check deadline exhausted")
            output = run(label, [cargo, *args], min(120 if label == "wall60" else 1200, remaining))
            for name in required_names.get(label, []):
                require(f"test {name} ... ok" in output, "required named test did not execute: " + name)
            if label in ("workspace", "native-session", "unix-custody"):
                require(re.search(r"test result: ok\. [1-9][0-9]* passed; 0 failed;", output), "nonzero test suite missing")
            if label in ("flow-optimized", "motion-optimized", "resume-optimized"):
                count = {"flow-optimized": 9, "motion-optimized": 3, "resume-optimized": 1}[label]
                require(f"test result: ok. {count} passed; 0 failed; 0 ignored;" in output, "exact focused test result missing")
            if label == "unix-stack-regression":
                require("test result: ok. 1 passed; 0 failed; 0 ignored;" in output, "original unchanged Unix regression did not execute exactly once")
            if label == "wall60":
                require(f"test {WALL} ... ok" in output and
                        re.search(r"test result: ok\. 1 passed; 0 failed; 0 ignored;", output), "wall60 did not pass exactly one named test")
            if label == "native-provider":
                require(re.search(r"test result: ok\. [1-9][0-9]* passed; 0 failed;", output) and
                        "qualified_native_worker_pairs_and_retained_cfb8_fixture ... ok" in output,
                        "native gate did not execute the original native fixture")
        binary = BASE / "target/x86_64-unknown-linux-gnu/release/ironleaf-railway-playtest"
        with binary.open("rb") as handle:
            header = handle.read(20)
        require(header[:6] == b"\x7fELF\x02\x01" and header[18:20] == b"\x3e\x00", "release is not x86_64 ELF")
        events.append({"release_inspect_only_sha256": hashlib.sha256(binary.read_bytes()).hexdigest()})
        status = "PASS"
    except BaseException as error:
        failure = error_details(error)
        raise
    finally:
        try:
            phase = "source-bookend-after"
            require(bookend() == before, "source bookend changed"); sample()
        except BaseException as error:
            status = "FAIL"
            if failure is None:
                failure = error_details(error)
            else:
                secondary_failures.append(error_details(error))
        finally:
            emit_result({"status": status, "failure": failure, "source": COMMIT, "tree": TREE,
                         "secondary_failures": secondary_failures,
                         "source_blobs": before, "events": events, "console_raw_bytes": console_bytes,
                         "scope": "Exact lint85a74607 Linux feature/custody qualification only; native binding factory remains Refused; no client/deployment/parity acceptance",
                         "limits": "sampled observations; GitHub whole-job VM teardown is final isolation"}, save=True)


if __name__ == "__main__":
    signal.signal(signal.SIGTERM, lambda *_: (_ for _ in ()).throw(RuntimeError("job termination")))
    token = os.urandom(24).hex()
    print(f"::stop-commands::{token}", flush=True)
    try:
        main()
        if not qualification_passed:
            sys.exit(1)
    except BaseException as error:
        if not result_emitted:
            try:
                emit_result({"status": "FAIL", "failure": error_details(error), "source": COMMIT,
                             "tree": TREE, "events": events, "console_raw_bytes": console_bytes})
            except RuntimeError:
                pass
        sys.exit(1)
    finally:
        print(f"\n::{token}::", flush=True)
