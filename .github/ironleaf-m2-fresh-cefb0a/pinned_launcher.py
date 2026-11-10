"""Draft pre-import file verification; external launcher pin still required."""
import sys

# sys is a built-in module. Refuse before loading other modules when invoked as
# a script without isolated startup, disabled site, and no bytecode writes.
if __name__ == "__main__" and not (sys.flags.isolated and sys.flags.no_site and sys.dont_write_bytecode):
    raise SystemExit("requires independently pinned Python with -I -S -B")

import hashlib
import os
from pathlib import Path
import re
import runpy
import stat

MANIFEST_SHA256 = 'a91ae46962513d79d741f3dc73cb017caeed806fb30d2d042c194c840626cc78'
FILES = frozenset(['FiniteStaticObserver.java', 'ORIGIN_REVIEW.md', 'README.md', 'batch_adapter.py', 'batch_gate.py', 'batches.json', 'bootstrap_openssl359.sh', 'bootstrap_storage693886.sh', 'cargo_adapter.py', 'focused_adapter.py', 'focused_cases.json', 'focused_gate.py', 'focused_host_storage_cases.json', 'focused_storage_cases.json', 'java_syntax.py', 'log_acceptance.py', 'native_adapter.py', 'native_cases.json', 'qualify_nativefrontend26a5520.py', 'receipt_logic.py', 'required_tests.json', 'source_inventory.json', 'supervisor_case_gate.py', 'test_batch_adapter_mock.py', 'test_batch_gate_mock.py', 'test_bhc_control_mock.py', 'test_build_env_mock.py', 'test_focused_gate_mock.py', 'test_headroom_mock.py', 'test_integrated_run_mock.py', 'test_isolated_focused_mock.py', 'test_java_syntax_mock.py', 'test_launcher_mock.py', 'test_log_draft_mock.py', 'test_native_cases_mock.py', 'test_posix_owned_run_mock.py', 'test_smoke_gate_mock.py', 'test_storage_settlement_mock.py', 'test_supervision_mock.py'])


def read_regular(path, limit):
    if not hasattr(os, "O_NOFOLLOW") or not hasattr(os, "O_NONBLOCK"):
        raise ValueError("required no-follow and nonblocking open unavailable")
    flags = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK
    fd = os.open(path, flags)
    try:
        info = os.fstat(fd)
        if not stat.S_ISREG(info.st_mode) or info.st_size > limit:
            raise ValueError("invalid file type or size")
        with os.fdopen(fd, "rb", closefd=False) as stream:
            data = stream.read(limit + 1)
        if len(data) != info.st_size or len(data) > limit:
            raise ValueError("file length changed or exceeds limit")
        return data
    finally:
        os.close(fd)


def verify_bundle(root, expected_digest, expected_files):
    root = Path(os.path.abspath(root))
    for parent in (root, *root.parents):
        info = os.lstat(parent)
        if not stat.S_ISDIR(info.st_mode) or stat.S_ISLNK(info.st_mode):
            raise ValueError("untrusted ancestor")
    actual = {item.name for item in os.scandir(root)}
    allowed = set(expected_files) | {"BUNDLE_SHA256.txt"}
    if "pinned_launcher.py" in actual:
        allowed.add("pinned_launcher.py")
    if actual != allowed:
        raise ValueError("unexpected bundle entry")
    manifest = read_regular(root / "BUNDLE_SHA256.txt", 32768)
    if hashlib.sha256(manifest).hexdigest() != expected_digest:
        raise ValueError("manifest hash mismatch")
    entries = {}
    for row in manifest.splitlines():
        match = re.fullmatch(rb"([0-9a-f]{64})  ([A-Za-z0-9_.-]+)", row)
        if not match:
            raise ValueError("invalid manifest line")
        digest, name = (part.decode("ascii") for part in match.groups())
        if name in entries or name in (".", ".."):
            raise ValueError("duplicate or invalid name")
        entries[name] = digest
    if set(entries) != set(expected_files):
        raise ValueError("bundle inventory mismatch")
    for name, digest in entries.items():
        if hashlib.sha256(read_regular(root / name, 2 * 1024 * 1024)).hexdigest() != digest:
            raise ValueError("bundle file hash mismatch: " + name)


def main():
    root = Path(os.path.abspath(__file__)).parent
    verify_bundle(root, MANIFEST_SHA256, FILES)
    sys.path.insert(0, str(root))
    runpy.run_path(str(root / "qualify_nativefrontend26a5520.py"), run_name="__main__")


if __name__ == "__main__":
    main()
