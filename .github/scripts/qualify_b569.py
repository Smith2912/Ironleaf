#!/usr/bin/env python3
"""LOCAL DRAFT: invoke only through the separately approved one-job workflow."""
import ctypes
import hashlib
import json
import os
from pathlib import Path
import re
import selectors
import shutil
import signal
import subprocess
import sys
import time

COMMIT = "b5694281a1e8c7dd65c86ec6367d20a19c72cad3"
TREE = "d56486fd33143d8e339351a59e5a5c606b44b971"
MIB = 1024**2
TOTAL, EVIDENCE, FLOOR = 8192*MIB, 32*MIB, 512*MIB
WALL = "diagnostic_connection::railway60_tests::railway_real_sixty_seconds_supported_actions_and_graceful_deadline"
SOURCE = BASE = None  # Resolve inside guarded entrypoint, so preflight failures emit a result.
ENV = os.environ.copy()  # Retain platform proxy, CA trust and loader routing.
START = time.monotonic()
events, known, ancestry = [], {}, {}
console_bytes, result_emitted = 0, False


def emit_result(result, save=False):
    global result_emitted
    data = json.dumps(result, separators=(",", ":"))
    if len(data.encode()) >= MIB:
        result = {"status": "FAIL", "failure": "result reserve exceeded", "source": COMMIT,
                  "full_result_sha256": hashlib.sha256(data.encode()).hexdigest()}
        data = json.dumps(result)
    if save:
        try:
            with (BASE / "evidence/result.json").open("x") as handle:
                handle.write(data)
        except BaseException as error:
            result["status"] = "FAIL"; result["receipt_write_failure"] = type(error).__name__
            data = json.dumps(result)
    print("\nB569_FINAL_RESULT " + data, flush=True); result_emitted = True
    require(result["status"] == "PASS", "qualification failed; see emitted final result")


def require(ok, message):
    if not ok:
        raise RuntimeError(message)


def allocated(root):
    return sum(p.lstat().st_blocks*512 for p in [root, *root.rglob("*")])


def headroom():
    available = int(next(x.split()[1] for x in Path("/proc/meminfo").read_text().splitlines()
                         if x.startswith("MemAvailable:")))*1024
    # Resolve the actual cgroup; no assumed root-only memory limit.
    relative = next(x.split(":", 2)[2] for x in Path("/proc/self/cgroup").read_text().splitlines()
                    if x.startswith("0::"))
    directory = Path("/sys/fs/cgroup") / relative.lstrip("/")
    while directory.is_relative_to(Path("/sys/fs/cgroup")):
        limit = (directory / "memory.max").read_text().strip()
        if limit != "max":
            available = min(available, int(limit)-int((directory / "memory.current").read_text()))
        if directory == Path("/sys/fs/cgroup"):
            break
        directory = directory.parent
    return available


def processes():
    result = {}
    for path in Path("/proc").glob("[0-9]*/stat"):
        try:
            raw = path.read_text(); tail = raw[raw.rfind(")")+2:].split()
            result[int(path.parent.name)] = (int(tail[1]), int(tail[2]), tail[19], tail[0])
        except (FileNotFoundError, ProcessLookupError):
            pass
    return result


def sample():
    value = {"elapsed": time.monotonic()-START, "headroom": headroom(),
             "free": shutil.disk_usage(BASE).free, "owned_allocated": allocated(BASE),
             "evidence_allocated": allocated(BASE / "evidence")}
    events.append({"sample": value})
    require(value["headroom"] >= 128*MIB, "memory stop floor crossed")
    require(value["free"] >= FLOOR, "free disk stop floor crossed")
    require(value["owned_allocated"] + allocated(SOURCE) <= TOTAL, "8 GiB total exceeded")
    require(value["evidence_allocated"] < EVIDENCE-MIB, "evidence reserve reached")


def stop(child, group):
    # Only the process group created for this child; no name-based/global kills.
    for sig in (signal.SIGTERM, signal.SIGKILL):
        current = processes()
        members = {pid: row for pid, row in current.items() if row[1] == group}
        require(all(pid not in current or current[pid][2] == birth for pid, birth in known.items()),
                "PID reuse observed; ambiguous stop refused")
        require(all(pid in known and known[pid] == row[2] for pid, row in members.items()),
                "unknown group member; ambiguous stop refused")
        require(all(pid not in current or current[pid][1] == group for pid in known),
                "owned descendant escaped group; ambiguous stop refused")
        if not members:
            break
        os.killpg(group, sig)
        until = time.monotonic()+5
        while time.monotonic() < until:
            child.poll()
            # Subreaper collects orphaned grandchildren only after they exit.
            try:
                while os.waitpid(-group, os.WNOHANG)[0]:
                    pass
            except ChildProcessError:
                pass
            if not any(row[1] == group for row in processes().values()):
                break
            time.sleep(.1)
    child.wait(timeout=1)
    current = processes()
    require(not any(row[1] == group for row in current.values()), "UNCONFIRMED_STOP group remains")
    require(not any(pid in current and current[pid][2] == identity
                    for pid, identity in known.items()), "UNCONFIRMED_STOP descendant remains")


def run(label, argv, seconds, cwd=None):
    global console_bytes
    cwd = SOURCE if cwd is None else cwd
    sample(); require(headroom() >= 512*MIB, "512 MiB admission headroom unavailable")
    known.clear(); ancestry.clear(); beginning = time.monotonic(); last_sample = beginning-2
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
        require(leader and leader[0] == os.getpid() and leader[1] == group,
                "leader identity unavailable; no signaling permitted")
        known[group] = leader[2]; ancestry[group] = [os.getpid(), initial[os.getpid()][2]]
        record["leader_birth"] = leader[2]
        signal.pthread_sigmask(signal.SIG_SETMASK, previous_mask)
        for name, stream in (("stdout", child.stdout), ("stderr", child.stderr)):
            path = BASE / "evidence" / f"{label}.{name}.log"
            handle = path.open("xb"); handles.append(handle)
            selector.register(stream, selectors.EVENT_READ, (handle, hashlib.sha256(), name))
        while selector.get_map() or child.poll() is None:
            now = time.monotonic()
            require(now-beginning < seconds, f"{label} deadline exceeded")
            current = processes()
            require(all(pid not in current or current[pid][2] == birth for pid, birth in known.items()),
                    "observed PID identity changed")
            for _ in range(len(current)):
                added = {pid: row for pid, row in current.items() if pid not in known
                         and row[0] in known and row[0] in current
                         and current[row[0]][2] == known[row[0]]}
                if not added:
                    break
                for pid, row in added.items():
                    known[pid] = row[2]; ancestry[pid] = [row[0], known[row[0]]]
            require(all(pid in known for pid, row in current.items() if row[1] == group),
                    "unknown group member has no validated parent ancestry")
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
        record["exit"] = child.wait(); require(record["exit"] == 0, f"{label} failed")
    finally:
        signal.pthread_sigmask(signal.SIG_BLOCK, {signal.SIGTERM, signal.SIGINT})
        try:
            if child is not None:
                stop(child, child.pid); record["stop_confirmed"] = True
        finally:
            record["elapsed"] = time.monotonic()-beginning
            selector.close()
            for handle in handles:
                handle.close()
                data = Path(handle.name).read_bytes()
                record["logs"][Path(handle.name).name] = {
                    "bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()}
            record["observed_births"] = known.copy(); record["parent_births"] = ancestry.copy()
            signal.pthread_sigmask(signal.SIG_SETMASK, previous_mask)
    sample()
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
    global SOURCE, BASE
    require(sys.platform == "linux", "Linux required")
    SOURCE = Path(os.environ["SOURCE_DIR"]).resolve(strict=True)
    BASE = Path(os.environ["RUNNER_TEMP"]).resolve(strict=True) / "ironleaf-b569"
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
               RUSTUP_AUTO_INSTALL="0", B569_OWNED=str(BASE), SOURCE_DIR=str(SOURCE),
               TMPDIR=str(BASE / "tmp"), TMP=str(BASE / "tmp"), TEMP=str(BASE / "tmp"))
    ENV["PATH"] = str(tool)+os.pathsep+ENV["PATH"]
    ENV["RUSTFLAGS"] = ENV.get("RUSTFLAGS", "")+f" -C link-arg=-Wl,-rpath,{prefix}/lib"
    ENV["LD_LIBRARY_PATH"] = str(prefix / "lib")+os.pathsep+ENV.get("LD_LIBRARY_PATH", "")
    events.append({"controlled_env": {key: value for key, value in ENV.items()
                                      if key not in ("PATH", "RUSTFLAGS", "LD_LIBRARY_PATH")
                                      and (key not in os.environ or value != os.environ[key])},
                   "inherited_env_names": sorted(os.environ)})
    before = bookend(); status = "FAIL"; failure = None
    try:
        launcher = shutil.which("rustup"); require(launcher, "existing rustup launcher required")
        ENV["B569_RUSTUP_LAUNCHER"] = launcher
        run("bootstrap", ["bash", str(Path(__file__).with_name("bootstrap_b569.sh"))], 900, BASE)
        provenance = BASE / "evidence/openssl-runtime.json"
        require(provenance.stat().st_size < 65536, "native receipt too large")
        events.append({"native_provenance": json.loads(provenance.read_text())})
        ENV["CARGO_NET_OFFLINE"] = "true"
        cargo = str(tool / "cargo"); flags = ["--locked", "--offline", "-j1"]
        started = time.monotonic()
        checks = [
            ("native-provider", ["test", "--manifest-path", "scratch/native-offline-candidate/Cargo.toml", "--features", "native", *flags]),
            ("workspace", ["test", "--workspace", "--no-fail-fast", *flags]),
            ("railway", ["test", "-p", "ironleaf-playtest-host", "--features", "railway-playtest", *flags]),
            ("devlib", ["test", "-p", "ironleaf-playtest-host", "--lib", "--features", "dev-host", *flags]),
            ("clippy-default", ["clippy", "--workspace", "--all-targets", *flags, "--", "-D", "warnings"]),
            ("clippy-native", ["clippy", "--workspace", "--all-targets", "--features", "ironleaf-playtest-host/railway-playtest,ironleaf-playtest-host/dev-host", *flags, "--", "-D", "warnings"]),
            ("release-railway", ["build", "--release", "--target", "x86_64-unknown-linux-gnu", "-p", "ironleaf-playtest-host", "--features", "railway-playtest", "--bin", "ironleaf-railway-playtest", *flags]),
            ("export-example", ["test", "-p", "ironleaf-world", "--example", "export_snapshot_observation", *flags]),
            ("wall60", ["test", "-p", "ironleaf-host", WALL, *flags, "--", "--ignored", "--exact"])]
        for label, args in checks:
            remaining = 1685.9167-(time.monotonic()-started)
            require(remaining > 0, "aggregate check deadline exhausted")
            output = run(label, [cargo, *args], min(120 if label == "wall60" else 1200, remaining))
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
        failure = repr(error)
        raise
    finally:
        try:
            require(bookend() == before, "source bookend changed"); sample()
        except BaseException as error:
            status = "FAIL"; failure = repr(error)
            raise
        finally:
            emit_result({"status": status, "failure": failure, "source": COMMIT, "tree": TREE,
                         "source_blobs": before, "events": events, "console_raw_bytes": console_bytes,
                         "prior_three": "RETAINED ORIGINAL-HOST PASS; not repeated here",
                         "limits": "sampled observations; GitHub whole-job VM teardown is final isolation"}, save=True)


if __name__ == "__main__":
    signal.signal(signal.SIGTERM, lambda *_: (_ for _ in ()).throw(RuntimeError("job termination")))
    token = os.urandom(24).hex()
    print(f"::stop-commands::{token}", flush=True)
    try:
        main()
    except BaseException as error:
        if not result_emitted:
            try:
                emit_result({"status": "FAIL", "failure": repr(error), "source": COMMIT,
                             "tree": TREE, "events": events, "console_raw_bytes": console_bytes})
            except RuntimeError:
                pass
        sys.exit(1)
    finally:
        print(f"\n::{token}::", flush=True)
