#!/usr/bin/env python3
"""Seal exact reviewed inputs; performs no fixture or target execution."""
import hashlib
import json
import pathlib
import subprocess

ROOT = pathlib.Path(__file__).resolve().parent
PRODUCT = pathlib.Path("/workspace/Ironleaf-f335")
COMMIT = "f335b2ee4cec1d2539a8eb44cd8c65c0d1dcff18"
TREE = "4ceb94a8e7787bd11682206ebc2afef777760647"
IMAGE = "python@sha256:70729b46c69b4f1e97c4822c1af3df53a1476cf5ddc6c087c0c10bc3a5678c2f"
SOURCE_FILES = [
    "CASE_CONTRACTS.json",
    "Cargo.lock",
    "Cargo.toml",
    "cfb8.c",
    "cfb8.py",
    "peer.py",
    "reference.py",
    "run.py",
    "seal.py",
    "server.py",
    "static-audit.py",
    "supervisor.py",
    "worker.py",
    "src/diagnostic.rs",
    "src/main.rs",
    "src/production_replacement_drivers.rs",
]
ARTIFACTS = ["cfb8.so", "qualified-worker"]
EXTERNAL = [
    "/workspace/tooling/openssl-3.5.9/bin/openssl",
    "/workspace/tooling/openssl-3.5.9/lib/libcrypto.so.3",
]


def output(*args: str) -> str:
    return subprocess.run(args, check=True, capture_output=True, text=True).stdout.strip()


def rust_tool_output(command: str) -> str:
    return output(
        "bash",
        "-lc",
        f"source /workspace/tooling/ironleaf-env.sh && {command}",
    )


def entry(path: pathlib.Path) -> dict[str, object]:
    data = path.read_bytes()
    return {"bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()}


assert output("git", "-C", str(PRODUCT), "rev-parse", "HEAD") == COMMIT
assert output("git", "-C", str(PRODUCT), "rev-parse", "HEAD^{tree}") == TREE
assert output("git", "-C", str(PRODUCT), "status", "--porcelain") == ""
for relative in SOURCE_FILES + ARTIFACTS:
    assert (ROOT / relative).is_file(), relative
for absolute in EXTERNAL:
    assert pathlib.Path(absolute).is_file(), absolute

dynamic = output("readelf", "-d", str(ROOT / "qualified-worker"))
header = output("readelf", "-h", str(ROOT / "qualified-worker"))
helper_header = output("readelf", "-h", str(ROOT / "cfb8.so"))
assert "Library runpath: [/workspace/tooling/openssl-3.5.9/lib]" in dynamic
assert "Shared library: [libcrypto.so.3]" in dynamic
assert "BIND_NOW" in dynamic and "Flags: NOW PIE" in dynamic
assert "Advanced Micro Devices X86-64" in header
assert "Position-Independent Executable file" in header
assert "Advanced Micro Devices X86-64" in helper_header
assert "Shared object file" in helper_header

provenance = {
    "schema": 1,
    "target_commit": COMMIT,
    "target_tree": TREE,
    "product_checkout_clean": True,
    "rustc": rust_tool_output("rustc --version --verbose"),
    "cargo": rust_tool_output("cargo --version"),
    "cc": output("cc", "--version").splitlines()[0],
    "build_commands": [
        "cc -shared -fPIC -O2 -Wall -Wextra -Werror -Wl,-z,relro,-z,now -o cfb8.so cfb8.c",
        "IRONLEAF_OPENSSL_359_PREFIX=/workspace/tooling/openssl-3.5.9 CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0 RUSTFLAGS='-C link-arg=-Wl,-rpath,/workspace/tooling/openssl-3.5.9/lib' cargo test --locked --offline --no-run",
        "IRONLEAF_OPENSSL_359_PREFIX=/workspace/tooling/openssl-3.5.9 CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0 RUSTFLAGS='-C link-arg=-Wl,-rpath,/workspace/tooling/openssl-3.5.9/lib' cargo build --release --locked --offline",
    ],
    "worker_elf": {
        "runpath": "/workspace/tooling/openssl-3.5.9/lib",
        "needed": ["libcrypto.so.3", "libgcc_s.so.1", "libc.so.6", "ld-linux-x86-64.so.2"],
        "bind_now": True,
        "pie": True,
    },
    "fixture_runtime_executed": False,
}
(ROOT / "BUILD_PROVENANCE.json").write_text(json.dumps(provenance, indent=2) + "\n")

files: dict[str, dict[str, object]] = {}
for relative in SOURCE_FILES + ["BUILD_PROVENANCE.json"] + ARTIFACTS:
    files[relative] = entry(ROOT / relative)
for absolute in EXTERNAL:
    files[absolute] = entry(pathlib.Path(absolute))
manifest = {
    "schema": 3,
    "complete": True,
    "completeness_scope": "exact four-case source, build, runtime and containment inputs",
    "target_commit": COMMIT,
    "target_tree": TREE,
    "container_image": IMAGE,
    "expected": {"cases": 4, "native_RSA_keys": 4, "fixture_EC_keys": 8},
    "files": files,
    "missing": [],
    "runtime_executed": False,
    "runtime_qualified": False,
}
(ROOT / "REVIEW_INPUTS.json").write_text(json.dumps(manifest, indent=2, sort_keys=True) + "\n")
print(hashlib.sha256((ROOT / "REVIEW_INPUTS.json").read_bytes()).hexdigest())
