"""Call exactly one admitted original worker, then stream bounded evidence only."""
import base64, hashlib, json, os, re, selectors, signal, stat, subprocess, time
from pathlib import Path

CONFIG = {'branch': 'codex/actions-origin-reference-v19tmpfs-renewed-20261022-01', 'scope': '05b14bb9c67c2d68ec97a9e236586dba4f732b865ae1fcef8ef07fc85ebf27fe'}

def require(ok, reason):
    if not ok:
        raise RuntimeError(reason)

def bounded_file(path, cap):
    before = path.lstat()
    require(stat.S_ISREG(before.st_mode) and before.st_nlink == 1 and before.st_uid == os.geteuid()
            and not path.is_symlink() and 0 < before.st_size <= cap, "bounded_owned_evidence_file")
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC)
    with os.fdopen(fd, "rb") as source:
        opened = os.fstat(source.fileno())
        require((opened.st_dev, opened.st_ino) == (before.st_dev, before.st_ino), "opened_evidence_identity")
        data = source.read(cap + 1)
    after = path.lstat()
    identity = lambda v: (v.st_dev, v.st_ino, v.st_size, v.st_mtime_ns, v.st_ctime_ns)
    require(identity(before) == identity(after) and len(data) == before.st_size, "evidence_file_bookends")
    return data

def stream_bytes(data, marker):
    sha = hashlib.sha256(data).hexdigest()
    print(marker + "_BEGIN " + str(len(data)) + " " + sha, flush=True)
    for offset in range(0, len(data), 24576):
        print(base64.b64encode(data[offset:offset + 24576]).decode("ascii"), flush=True)
    print(marker + "_END " + str(len(data)) + " " + sha, flush=True)

def export_transfer(result, code, present):
    transfer = (result.get("controller") or {}).get("export", {}).get("transfer")
    require(not (code == 0 and result.get("passed") is True)
            or (present and type(transfer) is dict), "successful_export_present_and_bound_required")
    return transfer

def stream_file(path, cap, marker, deadline, expected=None):
    # All writer processes have exited before this transfer; no extraction/copy.
    before = path.lstat()
    require(stat.S_ISREG(before.st_mode) and not path.is_symlink() and before.st_nlink == 1
            and before.st_uid == os.geteuid() and 0 <= before.st_size <= cap,
            "bounded_stream_file")
    digest, first = hashlib.sha256(), 0
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC)
    with os.fdopen(fd, "rb") as source:
        require((os.fstat(source.fileno()).st_dev, os.fstat(source.fileno()).st_ino)
                == (before.st_dev, before.st_ino), "opened_stream_identity")
        for block in iter(lambda: source.read(24576), b""):
            first += len(block)
            require(first <= cap and time.monotonic() < deadline, "stream_hash_cap_or_deadline")
            digest.update(block)
    require(first == before.st_size, "first_stream_complete_size")
    sha = digest.hexdigest()
    if expected is not None:
        require(expected == {"bytes": first, "sha256": sha}, "controller_transfer_binding")
    print(marker + "_BEGIN " + str(before.st_size) + " " + sha, flush=True)
    total, second = 0, hashlib.sha256()
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC)
    with os.fdopen(fd, "rb") as source:
        require((os.fstat(source.fileno()).st_dev, os.fstat(source.fileno()).st_ino)
                == (before.st_dev, before.st_ino), "reopened_stream_identity")
        for block in iter(lambda: source.read(24576), b""):
            total += len(block)
            require(total <= cap and time.monotonic() < deadline, "evidence_stream_growth_or_deadline")
            second.update(block)
            print(base64.b64encode(block).decode("ascii"), flush=True)
    after = path.lstat()
    require(total == before.st_size and second.hexdigest() == sha
            and (before.st_dev, before.st_ino, before.st_size, before.st_mtime_ns, before.st_ctime_ns)
            == (after.st_dev, after.st_ino, after.st_size, after.st_mtime_ns, after.st_ctime_ns),
            "complete_stream_bookends")
    print(marker + "_END " + str(total) + " " + sha, flush=True)
    return {"bytes": total, "sha256": sha}

def main():
    require(os.name == "posix" and os.geteuid() != 0, "nonroot_Linux_worker_host")
    run = os.environ.get("GITHUB_RUN_ID", "")
    require(re.fullmatch(r"[1-9][0-9]{0,19}", run) and os.environ.get("GITHUB_RUN_ATTEMPT") == "1"
            and os.environ.get("GITHUB_REPOSITORY") == "Smith2912/Ironleaf"
            and os.environ.get("GITHUB_REF_NAME") == CONFIG["branch"],
            "one_run_attempt")
    root = Path.home() / ("ironleaf-origin-reference-" + run + "-1")
    require(hashlib.sha256(bounded_file(root / "SOURCE_MANIFEST.json", 65536)).hexdigest() == CONFIG["scope"],
            "exact_source_scope_before_entry")
    command = ["/usr/bin/python3.12", "-I", "-S", "-B", str(root / "run_worker.py"),
               "--execute-approved-origin", str(root / "SOURCE_MANIFEST.json"), str(root / "ROOT_RUN_ADMISSION.json")]
    # The reviewed worker owns its original300s watchdog and20s cleanup reserve.
    child = subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                             stderr=subprocess.PIPE, start_new_session=True, bufsize=0)
    selector = selectors.DefaultSelector()
    buffers = {"stdout": bytearray(), "stderr": bytearray()}
    for name in buffers:
        pipe = getattr(child, name)
        os.set_blocking(pipe.fileno(), False)
        selector.register(pipe, selectors.EVENT_READ, name)
    end = time.monotonic() + 305
    try:
        while selector.get_map():
            require(time.monotonic() < end, "outer_worker_stop_deadline")
            for key, _ in selector.select(.05):
                block = os.read(key.fd, 65536)
                if not block:
                    selector.unregister(key.fileobj)
                else:
                    target = buffers[key.data]
                    require(len(target) + len(block) <= 262144, "worker_host_output_cap")
                    target.extend(block)
        code = child.wait(timeout=max(.01, end - time.monotonic()))
    finally:
        selector.close()
        if child.poll() is None:
            os.killpg(child.pid, signal.SIGTERM)
            try:
                child.wait(timeout=2)
            except subprocess.TimeoutExpired:
                os.killpg(child.pid, signal.SIGKILL)
                child.wait(timeout=2)
        for pipe in (child.stdout, child.stderr):
            pipe.close()
    for name, data in buffers.items():
        stream_bytes(bytes(data), "IRONLEAF_HOST_" + name.upper() + "_V1")
    results = sorted(root.glob("run-*/worker-result.json"))
    require(len(results) == 1, "one_actual_worker_result_required")
    path = results[0]
    require(re.fullmatch(r"run-[0-9a-f]{32}", path.parent.name) is not None
            and path.parent.parent == root and not path.parent.is_symlink(), "owned_result_root")
    raw = bounded_file(path, 131072)
    result = json.loads(raw)
    require(result.get("source_scope") == CONFIG["scope"], "result_source_scope")
    print("IRONLEAF_REFERENCE_CONTEXT " + json.dumps({"run": run, "head": os.environ.get("GITHUB_SHA"), "source": CONFIG["scope"],
        "worker_exit": code, "worker_passed": result.get("passed"), "genuine_comparisons": 0}), flush=True)
    # Return actual diagnostic/control records, not only their result summaries.
    # Existing remote slots remain8MiB aggregate logs and<=1MiB per control record.
    transport_end = time.monotonic() + 30
    stream_file(path, 131072, "IRONLEAF_REFERENCE_RESULT_V1", transport_end)
    diagnostics = [("events.jsonl", "EVENTS"), ("stage-stderr.bin", "STAGE_STDERR"),
                   ("capture-stderr.bin", "CAPTURE_STDERR")]
    diagnostic_bytes = sum((path.parent / name).lstat().st_size for name, _ in diagnostics
                           if (path.parent / name).exists())
    require(diagnostic_bytes <= 8388608, "existing_aggregate_run_log_slot")
    records = diagnostics + [("staged-artifacts.json", "STAGED_ARTIFACTS"),
        ("host-provider.json", "HOST_PROVIDER"), ("host-provider-mount-plan.json", "HOST_PROVIDER_MOUNT_PLAN"),
        ("run-consent-binding.json", "RUN_CONSENT_BINDING"),
        ("post-bind-provider-bookend.json", "POST_BIND_PROVIDER_BOOKEND")]
    for name, marker in records:
        record = path.parent / name
        if record.exists():
            stream_file(record, 8388608 if (name, marker) in diagnostics else 1048576,
                        "IRONLEAF_REFERENCE_" + marker + "_V1", transport_end)
    export = path.parent / "origin-export.tar"
    transfer = export_transfer(result, code, export.exists())
    if export.exists():
        stream_file(export, 16777216, "IRONLEAF_REFERENCE_TAR_V1", transport_end, transfer)
    require(code == 0 and result.get("passed") is True, "original_worker_not_successful")
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
