import ctypes
import base64
import struct
import zlib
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
from receipt_logic import canonical, encode_settlement, inventory_digest, unique_pairs
from supervisor_case_gate import phase_bytes, check_mock_evidence

COMMIT = "328f83bb6a2ded4477638228e1ac3bd9b99ca9c1"
TREE = "572379862444ac1bec90e04dbb9d4461d0ba387c"
MIB = 1024**2
TOTAL, EVIDENCE, FLOOR = 8192*MIB, 32*MIB, 512*MIB
SOURCE = BASE = None
ENV = os.environ.copy()
START = time.monotonic()
events, known, ancestry = [], {}, {}
console_bytes, result_emitted, qualification_passed = 0, False, False
phase = "initialization"
allocation_disappearances = 0
supervisor_identity = None
FILES = {'Cargo.lock': 'ce856e9766d02a89686f69f344a851849c4c147884695a77ce3a7c1f99585596', 'crates/ironleaf-host/Cargo.toml': '65d18319bc7ea6b613abfdc9ed90c414f3d10a9c56cb949065b2fe996950a2b1', 'crates/ironleaf-host/src/collect_cursor_tests.rs': 'd4752e50ba348f178e97a1f38299cb48983d528cf9cfd8c29aa8d055e4d80007', 'crates/ironleaf-host/src/configuration_digest_guard_tests.rs': '56ba98ac2451c26bdeb2c146ee10cb149002d844a975e5a8d344da2abe6ba591', 'crates/ironleaf-host/src/diagnostic_connection.rs': '5a18ab9c8808373fef4d6bd9def643705094511885f4a8639a4753a9f9665082', 'crates/ironleaf-host/src/gameplay_slice.rs': '96401111444b7bc19780a146cd5f276e69b60dec4cec9f72b624c3bfcc904ad9', 'crates/ironleaf-host/src/hand_swap_tests.rs': '5a8719af37ce6b6f4e3dc3df22fe6a3ec04994021352c910e6d6b617adfef562', 'crates/ironleaf-host/src/held_item_placement_tests.rs': '63fef13860d060efffb463ed158fe6075dcc204d3b4997ff3171281f084cbc97', 'crates/ironleaf-host/src/railway60_tests.rs': '3bd6fe1ecebab99488189a6a9c4c53a80bc5feb94706cf5167074d192a1f081c', 'crates/ironleaf-host/src/resource_controller_tests.rs': '629b5e57c0e9b5786944082695cd12cc943db7c81996422b846c8d4661a5d87b', 'crates/ironleaf-host/src/resource_delayed_controller_tests.rs': 'b59622f049d0734c8a56b1dc78d93cec81dedb963d7165ecb4f9bf4f24e56342', 'crates/ironleaf-host/src/resource_gameplay.rs': 'c03229073f88ab2799e27c45127fa9a71e5deeaadd29794da21826d7dd62b650', 'crates/ironleaf-host/src/resource_stack_capacity_tests.rs': 'b27238bb802d01164c9cfbb167afe9b281d934a557de9dbc8d130e3dd03ba64c', 'crates/ironleaf-host/src/voluntary_drop.rs': '7ba8fde419695d5b17dd84bd80110fd9e931ccd2f04bfebacffb2103e6d50c4d', 'crates/ironleaf-host/src/voluntary_drop_tests.rs': '4d79c6e703ab6382d27a26eb0becef547917a56f1b683df3399a4549855e717c', 'crates/ironleaf-host/tests/diagnostic_connection.rs': '9827121de8d8b969ccb6742a8e9a0dd613c7ac79aec7e26c9f1fdccfbb9b0a1f', 'crates/ironleaf-integration/src/lib.rs': '64fa57fd82621efce194caef5590b08e2004a7d486e7d8bada1f7a3bd98a9c58', 'crates/ironleaf-integration/src/shared_alpha_owner.rs': '30ab9eeec0a73f42b5c659a831b8925a988861aa2b66eafed8f374c0a9cef7d0', 'crates/ironleaf-integration/src/shared_fresh_initializer.rs': '65533c1d4c793164868faec9051d87918ab1001d395ae56c39098b1029cbb07d', 'crates/ironleaf-integration/src/shared_fresh_yard.rs': '114910ad3ee5b807c6682c8b295b3bd7b280782e1728e8aad860521360d13335', 'crates/ironleaf-integration/tests/shared_fresh_yard.rs': 'b5fc04b0fbbb03ca6bd1b0c58fa036bfe1c57ded793267e7f86f189495d175a9', 'crates/ironleaf-java/Cargo.toml': '027d4643364fa0a20d7baa51988cb706ff9b987b4649b322edb5c6ddb83e4cc6', 'crates/ironleaf-java/src/configuration_digest.rs': '236505442185f16142dc08084677f38411f4f35bb4bb8e361b15f3623f0e939f', 'crates/ironleaf-java/src/configuration_exchange.rs': '7e70dfd5636529d977aaf6dce01dad0400164113ed95e9b240741e328116ff25', 'crates/ironleaf-java/src/lib.rs': '982d6e5ce1fa7e6bb60a1349d4ac9766d5662efe0db5f221d16da04c10b4d26a', 'crates/ironleaf-java/src/shared_fanout.rs': 'f4615726412f02ee641b3d9eb6de56545232cf7f58bc56dab12b710d3468dc79', 'crates/ironleaf-playtest-host/src/controlled_connection_tests.rs': '5dfb62e96cfc9370b59d3b00e44d9dc2ee2901d2d66e751f149a97dfdddec58b', 'crates/ironleaf-playtest-host/src/survival_session.rs': '52f4c6b5ec1fbb33aaa3ce6f64087fe09a8995df3c6135cd15808922d4636f5a', 'crates/ironleaf-storage/src/host.rs': '5a77e1e4a75a994d5c9c0d831fd5361e542d32c38e52955ec256719cee575231', 'crates/ironleaf-storage/src/host/checkpoint_io.rs': '625411ce1f9bb47c0845944c31dad262f2591b8db85a2735092bf2c10d61725a', 'crates/ironleaf-storage/src/host/shared_alpha.rs': 'dcd6b1d769fd466faef5779b138fb4e00eb1e429f8c827df1ba0f3c93ca1af9f', 'crates/ironleaf-storage/tests/shared_alpha_host.rs': '9ce5f0a10c760bbf3c9995a88c3e6c5df36b0c438035e7f3e937892a9f5a63b1'}
TESTS = ("two_actor_cursor_table_and_wear_roundtrip", "custody_tamper_and_cross_type_offsets_refuse", "malformed_truncated_and_wrong_version_refuse", "ground_once_and_owner_associations_are_validated", "late_ground_corruption_and_table_owner_encoding_are_refused", "typed_and_encoded_tamper_refuse_without_cross_type_offsets", "explicit_world_and_profile_binding_is_required_without_mutating_input")
def summarize_libtest(data):
    """Reject every malformed or unsuccessful summary in complete raw output."""
    require(data.endswith(b"\n"), "incomplete libtest output")
    pattern = rb"test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured; (\d+) filtered out; finished in [^\r\n]+"
    lines = [line.rstrip(b"\r") for line in data.splitlines() if line.startswith(b"test result:")]
    require(lines, "no libtest summaries")
    rows = []
    for line in lines:
        match = re.fullmatch(pattern, line)
        require(match is not None, "malformed or unsuccessful libtest summary")
        rows.append(match.groups())
    totals = [sum(int(row[i]) for row in rows) for i in range(5)]
    require(totals[0] > 0 and totals[1] == 0 and totals[4] == 0, "zero tests, failure, or filtered tests")
    return dict(zip(("passed", "failed", "ignored", "measured", "filtered"), totals))

def error_details(error):
    return {"type": type(error).__name__, "filename": getattr(error, "filename", None),
            "phase": phase, "message": str(error)[:1024]}

def emit_result(result, save=False):
    global result_emitted, qualification_passed
    data = canonical(result).encode("ascii")
    saved = False
    if len(data) >= MIB:
        result["status"] = "FAIL"
        result["summary_failure"] = "result reserve exceeded"
        save = False
        data = canonical(result).encode("ascii")
    if save:
        try:
            with (BASE / "evidence/result.json").open("xb") as handle:
                require(handle.write(data) == len(data), "complete receipt write")
                handle.flush(); os.fsync(handle.fileno())
            saved = True
        except BaseException as error:
            result["status"] = "FAIL"
            result["receipt_write_failure"] = error_details(error)
            data = canonical(result).encode("ascii")
    digest = hashlib.sha256(data).hexdigest()
    for line in encode_settlement(result, digest, saved):
        print(line, flush=True)
    result_emitted = True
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

def finalize_io(record, selector, handles, child):
    """Close each reader and log independently; never hide a finalization failure."""
    errors = []
    try:
        selector.close()
    except BaseException as error:
        errors.append(error)
    streams = [] if child is None else [child.stdout, child.stderr]
    for stream in streams:
        if stream is not None:
            try:
                if not stream.closed: stream.close()
            except BaseException as error:
                errors.append(error)
    record["readers_closed"] = len(streams) == 2 and all(s is not None and s.closed for s in streams)
    for handle in handles:
        try:
            handle.close()
        except BaseException as error:
            errors.append(error)
    record["outputs_closed"] = len(handles) == 2 and all(handle.closed for handle in handles)
    for handle in handles:
        try:
            require(handle.closed, "log still open")
            data = Path(handle.name).read_bytes()
            record["logs"][Path(handle.name).name] = {"bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()}
        except BaseException as error:
            errors.append(error)
    if errors:
        record["log_finalization_failure"] = error_details(errors[0])
        return errors[0]
    return None

def run(label, argv, seconds, cwd=None):
    global console_bytes, phase, supervisor_identity
    cwd = SOURCE if cwd is None else cwd
    phase = label + ":resource-admission"
    sample(); require(headroom() >= 512*MIB, "512 MiB admission headroom unavailable")
    known.clear(); ancestry.clear(); beginning = time.monotonic(); last_sample = beginning-2
    supervisor_identity = launch_identity(processes())
    record = {"label": label, "argv": argv, "cwd": str(cwd), "logs": {}, "reader_eof": {"stdout": False, "stderr": False}, "readers_closed": False, "outputs_closed": False}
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
                    record["reader_eof"][name] = True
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
                io_error = finalize_io(record, selector, handles, child)
                record["observed_births"] = known.copy(); record["parent_births"] = ancestry.copy()
                if io_error is not None and pending_error is None:
                    raise io_error
            except BaseException as error:
                record["log_finalization_failure"] = error_details(error)
                if pending_error is None:
                    raise
            finally:
                signal.pthread_sigmask(signal.SIG_SETMASK, previous_mask)
    phase = label + ":post-sample"; sample()
    return None  # case evidence is read as raw bytes only after full closure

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

def sanitize_build_environment(environment):
    """Remove inherited compiler and ring controls without recording values."""
    exact = {"RUSTFLAGS", "RUSTDOCFLAGS", "RUSTC", "RUSTDOC", "RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER", "LD_PRELOAD", "LD_LIBRARY_PATH", "CFLAGS", "CXXFLAGS", "CPPFLAGS", "LDFLAGS", "CPATH", "LIBRARY_PATH", "CC", "CXX", "AR", "RANLIB", "TARGET_CC", "TARGET_CXX", "TARGET_AR", "HOST_CC", "HOST_CXX", "HOST_AR", "CRATE_CC_NO_DEFAULTS", "CC_ENABLE_DEBUG_OUTPUT", "RING_PREGENERATE_ASM"}
    prefixes = ("CARGO_", "RUSTUP_", "CC_", "CXX_", "AR_", "RANLIB_", "CFLAGS_", "CXXFLAGS_", "RING_")
    for key in list(environment):
        if key in exact or key.startswith(prefixes):
            environment.pop(key, None)

def main():
    global SOURCE, BASE, phase
    require(sys.platform == "linux", "Linux required")
    require(all(hasattr(os, n) for n in ("waitid", "WNOWAIT", "pidfd_open")) and hasattr(signal, "pidfd_send_signal"), "Linux pidfd/nonreaping APIs required")
    require(signal.getsignal(signal.SIGCHLD) != signal.SIG_IGN, "child auto-reaping unsupported")
    descriptor = os.pidfd_open(os.getpid(), 0); os.close(descriptor)
    SOURCE = Path(os.environ["SOURCE_DIR"]).resolve(strict=True)
    BASE = Path(os.environ["RUNNER_TEMP"]).resolve(strict=True) / "ironleaf-m2-fresh-cefb0a"
    require(not BASE.exists() and not BASE.is_symlink(), "fresh owned run path required")
    BASE.mkdir(mode=0o700); (BASE / "evidence").mkdir(mode=0o700); (BASE / "tmp").mkdir(mode=0o700)
    with (BASE / "owner.json").open("x") as handle:
        json.dump({"pid": os.getpid(), "source": COMMIT, "started": time.time()}, handle)
    require(ctypes.CDLL(None).prctl(36, 1, 0, 0, 0) == 0, "subreaper unavailable")
    tool = BASE / "rustup/toolchains/1.99.0-x86_64-unknown-linux-gnu/bin"
    # Preserve network/proxy configuration, but reject inherited Rust/Cargo build overrides.
    sanitize_build_environment(ENV)
    ENV.update(RUSTUP_HOME=str(BASE / "rustup"), CARGO_HOME=str(BASE / "cargo"), CARGO_TARGET_DIR=str(BASE / "target"), CARGO_BUILD_JOBS="1", RUST_TEST_THREADS="1", CARGO_INCREMENTAL="0", CARGO_PROFILE_DEV_DEBUG="0", CARGO_PROFILE_TEST_DEBUG="0", PYTHONDONTWRITEBYTECODE="1", RUSTUP_AUTO_INSTALL="0", STORAGE_OWNED=str(BASE), SOURCE_DIR=str(SOURCE), TMPDIR=str(BASE / "tmp"), TMP=str(BASE / "tmp"), TEMP=str(BASE / "tmp"))
    ENV["PATH"] = str(tool)+os.pathsep+ENV["PATH"]
    ENV["RUSTFLAGS"] = "-Dwarnings"
    phase = "source-bookend-before"; before = bookend(); after = None; verified = False; status = "FAIL"; failure = None; secondary_failures = []
    try:
        for path, expected in FILES.items():
            require(hashlib.sha256((SOURCE / path).read_bytes()).hexdigest() == expected, "affected SHA mismatch: " + path)
        run("supervision-models", [sys.executable, "-I", "-S", "-B", "-m", "unittest", "discover", "-v", "-s", str(Path(__file__).resolve().parent), "-p", "test_*_mock.py"], 60, BASE)
        model_records = [event for event in events if event.get("label") == "supervision-models"]
        require(len(model_records) == 1, "ambiguous synthetic phase")
        check_mock_evidence(BASE / "evidence" / "supervision-models.stderr.log", model_records[0])
        launcher = shutil.which("rustup"); require(launcher, "existing rustup launcher required")
        ENV["STORAGE_RUSTUP_LAUNCHER"] = launcher
        run("bootstrap", ["bash", str(Path(__file__).with_name("bootstrap_storage693886.sh"))], 900, BASE)
        ENV["CARGO_NET_OFFLINE"] = "true"
        cargo = str(tool / "cargo"); flags = ["--locked", "--offline", "-j1"]; started = time.monotonic()
        packages = [item for name in ("ironleaf-java", "ironleaf-host", "ironleaf-playtest-host", "ironleaf-integration", "ironleaf-storage") for item in ("-p", name)]
        checks = [
            ("workspace-all-targets", ["test", "--workspace", "--all-targets", *flags]),
            ("workspace-doctests", ["test", "--workspace", "--doc", *flags]),
        ]
        summaries = {}
        for label, args in checks:
            remaining = 1320-(time.monotonic()-started)
            require(remaining > 0, "aggregate deadline exhausted")
            run(label, [cargo, *args], min(1200, remaining))
            records = [event for event in events if event.get("label") == label]
            require(len(records) == 1, "ambiguous test phase")
            raw = phase_bytes(BASE / "evidence" / f"{label}.stdout.log", records[0], label, "stdout")
            summaries[label] = summarize_libtest(raw)
        events.append({"workspace_test_summaries": summaries})
        status = "PASS"
    except BaseException as error:
        failure = error_details(error); raise
    finally:
        try:
            phase = "source-bookend-after"; after = bookend(); require(after == before, "source bookend changed")
            for path, expected in FILES.items():
                require(hashlib.sha256((SOURCE / path).read_bytes()).hexdigest() == expected, "affected SHA drift: " + path)
            verified = True; sample()
        except BaseException as error:
            status = "FAIL"
            if failure is None: failure = error_details(error)
            else: secondary_failures.append(error_details(error))
        finally:
            emit_result({"status": status, "failure": failure, "source": COMMIT, "tree": TREE, "secondary_failures": secondary_failures, "source_blobs": before, "source_before_sha256": inventory_digest(before), "source_after_sha256": inventory_digest(after), "source_before_count": len(before), "source_after_count": len(after) if after is not None else None, "source_bookend_passed": verified, "events": events, "console_raw_bytes": console_bytes, "scope": "328f default workspace all-target and doc tests; ignored tests excluded; check/clippy/fmt and real-client acceptance not established by this run; cooperative trusted ephemeral runner and no concurrent authorized edits; no adversarial fence, independent binary attestation, client, deployment or parity qualification", "limits": "sampled observations; GitHub job VM teardown is final isolation"}, save=True)

if __name__ == "__main__":
    signal.signal(signal.SIGTERM, lambda *_: (_ for _ in ()).throw(RuntimeError("job termination")))
    token = os.urandom(24).hex(); print(f"::stop-commands::{token}", flush=True)
    try:
        main()
        if not qualification_passed: sys.exit(1)
    except BaseException as error:
        if not result_emitted:
            try: emit_result({"status": "FAIL", "failure": error_details(error), "source": COMMIT, "tree": TREE, "events": events, "console_raw_bytes": console_bytes})
            except RuntimeError: pass
        sys.exit(1)
    finally: print(f"\n::{token}::", flush=True)
