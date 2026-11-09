"""Exact native-domain transport. Production entry binaries are never executed.

Loader diagnostics are separate, PID-bound glibc reports, not /proc attestation.
All children remain inside the outer supervisor's owned session/process group.
"""
import hashlib
import base64
import json
import os
from pathlib import Path
import re
import selectors
import shutil
import stat
import subprocess
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
from focused_adapter import cargo_json, CARGO_REASONS, failure_diagnostics
from log_acceptance import InvalidLog, accept_native_execution, accept_native_list, parse_loader_evidence
from receipt_logic import EXPECTED_SOURCE, EXPECTED_TREE, canonical, unique_pairs

MIB = 1024**2
ARCHIVE_SHA = "603f5602e2eef00d77fbd429d34dcd5822bb301757a1bc9cdb24c670f1eb859a"
CASE_FIELDS = {"domain", "package", "manifest", "artifact_manifest", "feature", "artifact_features", "exe", "case", "source_file", "run_ignored", "evidence_class"}


def emit_raw(stem, channel, raw):
    """Preserve bounded raw evidence in the job log without mixing child syntax."""
    require(len(raw) <= MIB, "raw transport cap")
    count = (len(raw) + 3071) // 3072
    digest = hashlib.sha256(raw).hexdigest()
    print("IRONLEAF_NATIVE_RAW_V1 " + canonical({"stem": stem, "channel": channel, "bytes": len(raw), "sha256": digest, "chunks": count}), flush=True)
    for index in range(count):
        print("IRONLEAF_NATIVE_CHUNK_V1 " + canonical({"stem": stem, "channel": channel, "index": index, "data": base64.b64encode(raw[index*3072:(index+1)*3072]).decode("ascii")}), flush=True)
    print("IRONLEAF_NATIVE_RAW_END_V1 " + canonical({"stem": stem, "channel": channel, "sha256": digest}), flush=True)


def require(value, message):
    if not value:
        raise ValueError(message)


def cases_manifest():
    data = json.loads(Path(__file__).with_name("native_cases.json").read_bytes(), object_pairs_hook=unique_pairs)
    require(data.get("schema") == "ironleaf-native-entry-cases-v1" and data.get("source") == EXPECTED_SOURCE and data.get("tree") == EXPECTED_TREE, "native source binding")
    rows = data.get("cases")
    require(isinstance(rows, list) and len(rows) == 17, "native case census")
    require(len({(r.get("exe"), r.get("case")) for r in rows}) == 17, "duplicate native case")
    counts = {"components": 0, "fixture": 0, "workload": 0}
    for row in rows:
        require(set(row) == CASE_FIELDS and row["domain"] in counts, "native row fields")
        require(re.fullmatch(r"[A-Za-z_][A-Za-z0-9_:]+", row["case"]) and type(row["run_ignored"]) is bool, "native selector grammar")
        component = row["domain"] == "components"
        expected = ("ironleaf-playtest-host", "Cargo.toml", "crates/ironleaf-playtest-host/Cargo.toml", "native-http", ["default", "native-http"]) if component else ("ironleaf-native-offline-candidate", "scratch/native-offline-candidate/Cargo.toml", "scratch/native-offline-candidate/Cargo.toml", "native", ["default", "native"])
        require(tuple(row[k] for k in ("package", "manifest", "artifact_manifest", "feature", "artifact_features")) == expected, "native manifest/feature binding")
        require(row["exe"] == row["package"].replace("-", "_"), "native executable binding")
        require(row["run_ignored"] == (row["domain"] == "workload"), "ignored scope")
        require(row["source_file"].startswith("crates/" if component else "scratch/native-offline-candidate/src/") and ".." not in Path(row["source_file"]).parts, "native source path")
        counts[row["domain"]] += 1
    require(counts == {"components": 15, "fixture": 1, "workload": 1}, "native domain matrix")
    require(next(r for r in rows if r["domain"] == "fixture")["case"] == "ffi::tests::qualified_native_worker_pairs_and_retained_cfb8_fixture", "fixture binding")
    require(next(r for r in rows if r["domain"] == "workload")["case"] == "custody::tests::railway_retained_native_cipher_original_workload", "workload binding")
    entry = data.get("entry")
    require(entry == {"package": "ironleaf-playtest-host", "manifest": "Cargo.toml", "artifact_manifest": "crates/ironleaf-playtest-host/Cargo.toml", "bin": "ironleaf-railway-playtest", "feature": "railway-playtest", "artifact_features": ["default", "native-http", "railway-playtest"], "launch": False}, "entry target or launch scope")
    return data


def no_link_parents(path, root):
    path = Path(os.path.abspath(path)); root = Path(os.path.abspath(root))
    require(path.is_relative_to(root), "path escapes owned root")
    for parent in (path.parent, *path.parent.parents):
        info = os.lstat(parent)
        require(stat.S_ISDIR(info.st_mode) and not stat.S_ISLNK(info.st_mode), "symlink/non-directory ancestor")
    return path


# Static labels only: never derive failure text from a path or provider bytes.
PROVIDER_SEAL_ROLES = {
    "libcrypto_image": (256*MIB, "openssl/lib/libcrypto.so.3"),
    "libssl_image": (256*MIB, "openssl/lib/libssl.so.3"),
    "openssl_header": (MIB, "openssl/include/openssl/opensslv.h"),
    "openssl_archive": (54000000, "openssl-3.5.9.tar.gz"),
    "openssl_makefile": (8*MIB, "openssl-3.5.9/Makefile"),
    "openssl_configdata": (4*MIB, "openssl-3.5.9/configdata.pm"),
    "tool_gcc": (256*MIB, "gcc"),
    "tool_cc": (256*MIB, "cc"),
    "tool_make": (256*MIB, "make"),
}


def check_sealed_file_start(info, maximum, role=None):
    if role is not None:
        require(type(role) is str and role in PROVIDER_SEAL_ROLES,
                "invalid provider seal role")
        require(type(maximum) is int and maximum == PROVIDER_SEAL_ROLES[role][0],
                "invalid provider seal limit")
    predicate = ("nonregular" if not stat.S_ISREG(info.st_mode) else
                 "initial_size_exceeds_limit" if info.st_size > maximum else None)
    if predicate is None:
        return
    if role is None:
        raise ValueError("invalid sealed file")
    kind = next((name for check, name in (
        (stat.S_ISREG, "regular"), (stat.S_ISDIR, "directory"),
        (stat.S_ISFIFO, "fifo"), (stat.S_ISSOCK, "socket"),
        (stat.S_ISCHR, "character"), (stat.S_ISBLK, "block"),
        (stat.S_ISLNK, "symlink")) if check(info.st_mode)), "other")
    # fstat sizes fit signed 64 bits; also bound synthetic/unexpected values.
    size = info.st_size if type(info.st_size) is int and 0 <= info.st_size < 2**64 else None
    message = canonical({"role": role, "predicate": predicate, "kind": kind,
                         "size": size, "limit": maximum,
                         "leaf": PROVIDER_SEAL_ROLES[role][1]})
    require(len(message.encode("ascii")) <= 240, "provider seal diagnostic cap")
    raise ValueError(message)


def snapshot(path, root, maximum=256*MIB, *, role=None):
    path = no_link_parents(path, root)
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    try:
        first = os.fstat(fd)
        check_sealed_file_start(first, maximum, role)
        digest = hashlib.sha256()
        total = 0
        while True:
            chunk = os.read(fd, min(MIB, maximum + 1 - total))
            if not chunk: break
            total += len(chunk); digest.update(chunk)
            require(total <= maximum, "sealed file cap")
        last = os.fstat(fd)
        fields = lambda s: (s.st_dev, s.st_ino, s.st_size, s.st_mtime_ns, s.st_ctime_ns, s.st_mode)
        require(fields(first) == fields(last) and total == first.st_size, "sealed file changed")
        require(fields(os.lstat(path)) == fields(first), "sealed path replacement")
        return {"path": str(path), "dev": first.st_dev, "ino": first.st_ino, "size": total, "mtime_ns": first.st_mtime_ns, "ctime_ns": first.st_ctime_ns, "mode": first.st_mode, "sha256": digest.hexdigest()}
    finally:
        os.close(fd)


def sealed_loader_bytes(path, base, sealed):
    """Read at most 1 MiB from the same immutable no-follow sealed object."""
    path = no_link_parents(path, base)
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    try:
        fields = lambda s: {"dev": s.st_dev, "ino": s.st_ino, "size": s.st_size,
                            "mtime_ns": s.st_mtime_ns, "ctime_ns": s.st_ctime_ns,
                            "mode": s.st_mode}
        expected = {key: sealed[key] for key in ("dev", "ino", "size", "mtime_ns", "ctime_ns", "mode")}
        first = os.fstat(fd)
        check_sealed_file_start(first, MIB)
        require(fields(first) == expected and str(path) == sealed["path"], "loader sealed identity changed")
        chunks = []; total = 0
        while True:
            chunk = os.read(fd, min(MIB, MIB + 1 - total))
            if not chunk: break
            total += len(chunk)
            require(total <= MIB, "loader sealed read cap")
            chunks.append(chunk)
        raw = b"".join(chunks)
        require(fields(os.fstat(fd)) == expected and total == sealed["size"] and
                hashlib.sha256(raw).hexdigest() == sealed["sha256"], "loader sealed bytes changed")
        require(fields(os.lstat(path)) == expected, "loader sealed path replacement")
        return raw
    finally:
        os.close(fd)


LOADER_REJECT_CODES = {
    "loader stream incomplete/oversize": "stream_framing",
    "loader process identity": "process_identity",
    "unqualified/ambiguous native or transitive image": "image_not_qualified",
    "loader wrong/missing PID": "pid_mismatch",
    "duplicate/aliased loader image": "duplicate_image",
    "duplicate loader init": "duplicate_init",
    "loader wrong test ELF": "test_elf_mismatch",
    "loader wrong executable control": "control_elf_mismatch",
    "unsupported loader trace grammar": "unsupported_grammar",
    "loader map/init/fini or program completion missing": "completion_missing",
    "incomplete declared SSL image": "ssl_incomplete",
}


def emit_loader_context(stem, row, execution, image, provider):
    identity = {key: execution["identity"][key] for key in ("pid", "start", "ppid", "group", "session")}
    require(all(type(v) is int and 0 < v < 2**64 for v in identity.values()), "loader context identity")
    require(row["domain"] in ("fixture", "workload") and
            re.fullmatch(r"[A-Za-z_][A-Za-z0-9_:]+", row["case"]) and
            re.fullmatch(r"(?:fixture|workload)-[0-9]+", stem), "loader context selector")
    snapshot_fields = ("path", "dev", "ino", "size", "mtime_ns", "ctime_ns", "mode", "sha256")
    context = {"stem": stem, "domain": row["domain"], "case": row["case"], "identity": identity,
               "image": {key: image[key] for key in snapshot_fields},
               "provider_sha256": hashlib.sha256(canonical(provider).encode("ascii")).hexdigest(),
               "libraries": {name: {key: provider["libraries"][name][key] for key in ("path", "sha256")}
                             for name in ("libcrypto", "libssl")}}
    value = canonical(context)
    require(len(value.encode("ascii")) <= 4096, "loader context cap")
    print("IRONLEAF_NATIVE_LOADER_CONTEXT_V1 " + value, flush=True)


def retain_loader_evidence(loader_dir, execution, row, image, provider, base, stem):
    pid = execution["identity"]["pid"]
    path = loader_dir / ("trace." + str(pid))
    require({f.name for f in loader_dir.iterdir()} == {path.name}, "unexpected loader stream/PID/alias")
    sealed = snapshot(path, base, MIB)
    require(sealed["mode"] & 0o077 == 0 and sealed["size"] > 0, "loader stream permissions/empty")
    raw = sealed_loader_bytes(path, base, sealed)
    require(snapshot(path, base, MIB) == sealed, "loader diagnostic changed")
    require({f.name for f in loader_dir.iterdir()} == {path.name}, "unexpected loader stream/PID/alias")
    # Transport only: rejected grammar must remain inspectable, never accepted.
    # The parser consumes exactly the bytes whose framing/hash were emitted.
    emit_loader_context(stem, row, execution, image, provider)
    emit_raw(stem, "loader", raw)
    try:
        evidence = parse_loader_evidence(raw, pid, image["path"], provider)
    except InvalidLog as error:
        message = error.args[0] if len(error.args) == 1 and type(error.args[0]) is str else None
        reason = LOADER_REJECT_CODES.get(message, "unknown")
        print("IRONLEAF_NATIVE_LOADER_REJECT_V1 " + canonical({"stem": stem, "reason": reason}), file=sys.stderr, flush=True)
        raise
    require(snapshot(path, base, MIB) == sealed, "loader diagnostic changed")
    return sealed, evidence


def provider_snapshot(base):
    base = Path(base)
    files = {}
    for name in ("libcrypto", "libssl"):
        real = base / "openssl/lib" / (name + ".so.3")
        value = snapshot(real, base, role={"libcrypto": "libcrypto_image", "libssl": "libssl_image"}[name])
        alias = real.with_name(name + ".so")
        info = os.lstat(alias)
        require(stat.S_ISLNK(info.st_mode) and os.readlink(alias) == real.name, "unqualified library alias")
        value["alias"] = {"path": str(alias), "target": os.readlink(alias), "dev": info.st_dev, "ino": info.st_ino, "mtime_ns": info.st_mtime_ns, "ctime_ns": info.st_ctime_ns}
        files[name] = value
    header = snapshot(base / "openssl/include/openssl/opensslv.h", base, MIB, role="openssl_header")
    require(b"OpenSSL 3.5.9" in Path(header["path"]).read_bytes(), "native header version")
    archive = snapshot(base / "openssl-3.5.9.tar.gz", base, 54000000, role="openssl_archive")
    require(archive["sha256"] == ARCHIVE_SHA, "native archive provenance")
    lineage = {name: snapshot(base / "openssl-3.5.9" / name, base,
                             {"Makefile": 8*MIB, "configdata.pm": 4*MIB}[name],
                             role={"Makefile": "openssl_makefile", "configdata.pm": "openssl_configdata"}[name])
               for name in ("Makefile", "configdata.pm")}
    tools = {}
    for name in ("gcc", "cc", "make"):
        target = shutil.which(name)
        require(target, "native build tool unavailable")
        real = Path(target).resolve(strict=True)
        tools[name] = snapshot(real, real.parent, role={"gcc": "tool_gcc", "cc": "tool_cc", "make": "tool_make"}[name])
    return {"schema": "ironleaf-owned-provider-v1", "archive": archive, "header": header, "libraries": files, "build_lineage": lineage, "available_build_tools": tools, "configure": "linux-x86_64 shared no-afalgeng --libdir=lib", "version_evidence": "header/source lineage, not an independent runtime version call"}


def seal_provider(base):
    value = provider_snapshot(base)
    target = Path(base) / "evidence/native_provider.json"
    with target.open("xb") as stream:
        stream.write((canonical(value) + "\n").encode("ascii"))
    return value


def check_provider(base):
    path = Path(base) / "evidence/native_provider.json"
    snapshot(path, base, MIB)
    value = json.loads(path.read_bytes(), object_pairs_hook=unique_pairs)
    require(value == provider_snapshot(base), "provider/alias/build provenance changed")
    return value


def process_identity(pid):
    fields = Path("/proc", str(pid), "stat").read_text().rsplit(")", 1)[1].split()
    require(len(fields) >= 20, "process identity unavailable")
    return {"pid": pid, "ppid": int(fields[1]), "group": int(fields[2]), "session": int(fields[3]), "start": int(fields[19])}


def capture(argv, env, base, stem, seconds=300, native=False):
    """Small nested pipes; the outer supervisor owns all termination/signaling."""
    base = Path(base); directory = base / "evidence/native"
    directory.mkdir(mode=0o700, exist_ok=True)
    no_link_parents(directory / "unused", base)
    paths = {key: directory / (stem + "." + key + ".log") for key in ("stdout", "stderr")}
    handles = {key: path.open("xb") for key, path in paths.items()}
    def child_limits():
        os.umask(0o077)
        if native:
            import resource
            resource.setrlimit(resource.RLIMIT_FSIZE, (MIB, MIB))
    child = subprocess.Popen(argv, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE, close_fds=True, env=env, preexec_fn=child_limits)
    pidfd = os.pidfd_open(child.pid, 0)
    identity = process_identity(child.pid)
    require(identity["ppid"] == os.getpid() and identity["group"] == os.getpgrp() and identity["session"] == os.getsid(0), "child escaped supervisor domain")
    selector = selectors.DefaultSelector(); eof = {"stdout": False, "stderr": False}; chunks = {"stdout": [], "stderr": []}; sizes = {"stdout": 0, "stderr": 0}
    for key in paths:
        pipe = getattr(child, key); os.set_blocking(pipe.fileno(), False); selector.register(pipe, selectors.EVENT_READ, key)
    deadline = time.monotonic() + seconds
    try:
        while selector.get_map():
            require(time.monotonic() < deadline, "nested capture deadline")
            for ready, _ in selector.select(0.1):
                key = ready.data; data = os.read(ready.fileobj.fileno(), 16384)
                if not data:
                    eof[key] = True; selector.unregister(ready.fileobj); ready.fileobj.close(); continue
                sizes[key] += len(data); require(sizes[key] <= MIB, "nested raw output cap")
                chunks[key].append(data); handles[key].write(data)
        status = None
        while status is None:
            require(time.monotonic() < deadline, "child exit deadline")
            status = os.waitid(os.P_PID, child.pid, os.WEXITED | os.WNOHANG | os.WNOWAIT)
            if status is None: time.sleep(0.01)
        require(process_identity(child.pid) == identity, "child PID/start identity drift")
        rc = status.si_status if status.si_code == os.CLD_EXITED else -status.si_status
        require(child.wait() == rc, "child exit disagreement")
    finally:
        selector.close(); os.close(pidfd)
        for key in handles:
            handles[key].close()
            pipe = getattr(child, key)
            if not pipe.closed: pipe.close()
    result = {"stem": stem, "argv": argv, "identity": identity, "exit": rc, "reader_eof": eof, "logs": {key: snapshot(paths[key], base, MIB) for key in paths}}
    require(all(eof.values()), "nested incomplete EOF")
    for key in paths:
        emit_raw(stem, key, b"".join(chunks[key]))
    if rc:
        failure_diagnostics(b"".join(chunks["stdout"]) + b"".join(chunks["stderr"]), "exit", rc)
        raise ValueError("native-domain child failed")
    return {key: b"".join(value) for key, value in chunks.items()}, result


def artifact_from_cargo(raw, source, base, row, entry=False):
    found = []; finished = 0
    for line in raw.splitlines():
        obj = cargo_json(line)
        require(obj and obj.get("reason") in CARGO_REASONS, "Cargo artifact envelope")
        if obj["reason"] == "build-finished":
            require(obj.get("success") is True, "Cargo build not successful"); finished += 1
        if obj["reason"] == "compiler-message":
            require(obj.get("message", {}).get("level") != "error", "Cargo diagnostic error")
        if obj["reason"] != "compiler-artifact" or not obj.get("executable"): continue
        expected_name = row["bin"] if entry else row["exe"]
        if obj.get("target", {}).get("name") != expected_name: continue
        require(obj.get("manifest_path") == str(Path(source) / row["artifact_manifest"]), "artifact manifest")
        require(obj["target"].get("kind") == (["bin"] if entry else ["lib"]), "artifact target kind")
        require(sorted(obj.get("features", [])) == row["artifact_features"], "artifact feature set")
        require(obj.get("profile", {}).get("test") is (not entry), "artifact test profile")
        path = Path(obj["executable"])
        expected_parent = Path(base) / "target" / ("release" if entry else "debug/deps")
        require(path.parent == expected_parent and (path.name == expected_name if entry else re.fullmatch(re.escape(expected_name) + r"-[0-9a-f]+", path.name)), "artifact path")
        image = snapshot(path, base)
        with path.open("rb") as stream: header = stream.read(20)
        require(header[:6] == b"\x7fELF\x02\x01" and header[18:20] == b"\x3e\x00", "not x86_64 little-endian ELF")
        found.append(image)
    require(finished == 1 and len(found) == 1, "missing/duplicate exact Cargo artifact")
    return found[0]


def build_test(cargo, row, source, base, stem, env):
    argv = [cargo, "test", "--manifest-path", str(source / row["manifest"]), "-p", row["package"], "--lib", "--features", row["feature"], "--locked", "--offline", "-j1", "--no-run", "--message-format=json"]
    raw, record = capture(argv, env, base, stem)
    return artifact_from_cargo(raw["stdout"], source, base, row), record


def inspect_elf(image, base, stem, env):
    tool = shutil.which("readelf"); require(tool, "readelf unavailable; no install fallback")
    raw, record = capture([tool, "--wide", "--file-header", "--program-headers", "--dynamic", image["path"]], env, base, stem)
    text = raw["stdout"].decode("ascii", "strict")
    require("ELF64" in text and "X86-64" in text and re.findall(r"Requesting program interpreter: ([^\]]+)\]", text) == ["/lib64/ld-linux-x86-64.so.2"], "ELF metadata/interpreter scope")
    require(snapshot(image["path"], base) == image, "ELF changed during inspection")
    return {"needed": re.findall(r"\(NEEDED\).*\[([^\]]+)\]", text), "raw": record}


def run_domain(cargo, domain, source, base):
    manifest = cases_manifest(); rows = [r for r in manifest["cases"] if r["domain"] == domain]
    require(rows, "empty native domain")
    env = dict(os.environ)
    for key in ("LD_DEBUG", "LD_DEBUG_OUTPUT", "LD_AUDIT", "LD_PRELOAD"): env.pop(key, None)
    image, build = build_test(cargo, rows[0], source, base, domain + "-build", env)
    elf = inspect_elf(image, base, domain + "-elf", env)
    provider = check_provider(base)
    actual = domain != "components"
    if actual: require("libcrypto.so.3" in elf["needed"], "crypto test not linked to declared soname")
    outputs = []
    for index, row in enumerate(rows):
        stem = domain + "-" + str(index)
        raw, listed = capture([image["path"], row["case"], "--exact", "--list"], env, base, stem + "-list", 30)
        accept_native_list(raw["stdout"], row["case"])
        child_env = dict(env); loader_dir = None
        if actual:
            loader_dir = base / "evidence" / ("loader-" + domain)
            loader_dir.mkdir(mode=0o700)
            child_env.update(LD_DEBUG="files,libs", LD_DEBUG_OUTPUT=str(loader_dir / "trace"))
        argv = [image["path"], row["case"], "--exact", "--test-threads=1"]
        if row["run_ignored"]: argv.append("--ignored")
        raw, execution = capture(argv, child_env, base, stem + "-run", 150, native=actual)
        accept_native_execution(raw["stdout"], row["case"])
        require(snapshot(image["path"], base) == image and check_provider(base) == provider, "native image/provider bookend")
        result = {"domain": domain, "case": row["case"], "evidence_class": row["evidence_class"], "image": image, "execution": execution, "discovery": listed, "run_ignored": row["run_ignored"], "passed": 1}
        if actual:
            sealed, evidence = retain_loader_evidence(loader_dir, execution, row, image, provider, base, stem)
            result["loader"] = {"stream_stem": stem, "raw": sealed, "evidence": evidence, "classification": "PID-bound glibc-loader-reported map/init at sealed qualified path; not /proc/continuous mapping"}
        outputs.append(result)
        print("IRONLEAF_NATIVE_CASE_V1 " + canonical(result), flush=True)
    print("IRONLEAF_NATIVE_DOMAIN_V1 " + canonical({"domain": domain, "source": EXPECTED_SOURCE, "tree": EXPECTED_TREE, "passed": len(outputs), "provider_sha256": hashlib.sha256(canonical(provider).encode()).hexdigest(), "test_elf_sha256": image["sha256"], "build": build}), flush=True)


def build_entry(cargo, source, base):
    row = cases_manifest()["entry"]
    argv = [cargo, "build", "--manifest-path", str(source / row["manifest"]), "-p", row["package"], "--bin", row["bin"], "--features", row["feature"], "--release", "--locked", "--offline", "-j1", "--message-format=json"]
    raw, record = capture(argv, dict(os.environ), base, "entry-build")
    image = artifact_from_cargo(raw["stdout"], source, base, row, entry=True)
    elf = inspect_elf(image, base, "entry-elf", dict(os.environ))
    check_provider(base)
    print("IRONLEAF_NATIVE_ENTRY_V1 " + canonical({"source": EXPECTED_SOURCE, "tree": EXPECTED_TREE, "image": image, "elf": elf, "build": record, "launched": False}), flush=True)


def main():
    require(len(sys.argv) == 3 and sys.argv[2] in ("components", "fixture", "workload", "entry"), "native adapter invocation")
    source = Path(os.environ["SOURCE_DIR"]); base = Path(os.environ["STORAGE_OWNED"])
    require(source.is_absolute() and base.is_absolute(), "absolute owned roots required")
    cargo = Path(sys.argv[1]); require(cargo == base / "rustup/toolchains/1.99.0-x86_64-unknown-linux-gnu/bin/cargo", "pinned Cargo path")
    if sys.argv[2] == "entry": build_entry(str(cargo), source, base)
    else: run_domain(str(cargo), sys.argv[2], source, base)


if __name__ == "__main__":
    try: main()
    except BaseException as error:
        print("IRONLEAF_NATIVE_FAILURE_V1 " + canonical({"class": type(error).__name__}), file=sys.stderr, flush=True)
        raise SystemExit(1)
