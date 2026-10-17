#!/usr/bin/env python3
"""Compile exact protected artifacts and assemble a no-execution image context."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

PRODUCT_COMMIT = "7af0a06c48bea2d45f46c413cf7577c1d183f882"
MANIFEST = "fc5152cf15b5f27496c8bc27b77351758046b835c301d78f2929d2900be3bb1d"
RPATH = "/opt/ironleaf/native/openssl-3.5.9/lib"
CARGO = "/workspace/tooling/cargo/bin/cargo"
RUSTC = "/workspace/tooling/rustup/toolchains/1.99.0-x86_64-unknown-linux-gnu/bin/rustc"
RUSTDOC = "/workspace/tooling/rustup/toolchains/1.99.0-x86_64-unknown-linux-gnu/bin/rustdoc"
RUSTUP_HOME = "/workspace/tooling/rustup"
CARGO_HOME = "/workspace/tooling/cargo"
GIT = "/usr/bin/git"
READELF = "/usr/bin/readelf"


def clean_environment() -> dict[str, str]:
    return {
        "PATH": "/workspace/tooling/cargo/bin:/usr/bin:/bin",
        "LANG": "C",
        "LC_ALL": "C",
        "CARGO_HOME": CARGO_HOME,
        "RUSTUP_HOME": RUSTUP_HOME,
        "RUSTC": RUSTC,
        "RUSTDOC": RUSTDOC,
    }


def run(arguments: list[str], root: Path, environment: dict[str, str]) -> str:
    result = subprocess.run(arguments, cwd=root, env=environment, check=True,
                            capture_output=True, text=True, timeout=600)
    return result.stdout.strip()


def digest(path: Path) -> str:
    value = hashlib.sha256()
    with path.open("rb") as source:
        while block := source.read(1024 * 1024):
            value.update(block)
    return value.hexdigest()


def regular(path: Path) -> Path:
    if path.is_symlink() or not path.is_file():
        raise ValueError(f"regular file required: {path}")
    return path.resolve(strict=True)


def verify_manifest(root: Path, name: str = "SHA256SUMS") -> None:
    manifest = regular(root / name)
    seen: set[str] = set()
    for line in manifest.read_text().splitlines():
        match = re.fullmatch(r"([0-9a-f]{64})  ([A-Za-z0-9._/+@-]+)", line)
        if not match or match.group(2) in seen:
            raise ValueError(f"malformed digest manifest: {manifest}")
        relative = match.group(2)
        candidate = regular(root / relative)
        if not candidate.is_relative_to(root.resolve(strict=True)):
            raise ValueError("manifest path escape")
        if digest(candidate) != match.group(1):
            raise ValueError(f"digest mismatch: {relative}")
        seen.add(relative)
    if not seen:
        raise ValueError("empty digest manifest")
    paths = list(root.rglob("*"))
    if any(path.is_symlink() for path in paths):
        raise ValueError("manifest input symlink refused")
    actual = {path.relative_to(root).as_posix() for path in paths
              if path.is_file() and path != manifest}
    if actual != seen:
        raise ValueError("manifest file inventory mismatch")


def verify_native_layout(root: Path) -> None:
    expected_config = b"# Deliberately empty: built-in default provider only.\n"
    if regular(root / "openssl.cnf").read_bytes() != expected_config:
        raise ValueError("native OpenSSL configuration mismatch")
    for relative in ["empty-certs", "lib/engines-3", "lib/ossl-modules"]:
        path = root / relative
        if path.is_symlink() or not path.is_dir() or any(path.iterdir()):
            raise ValueError(f"native empty runtime directory mismatch: {relative}")


def verify_elf(path: Path, require_crypto: bool) -> dict[str, object]:
    dynamic = subprocess.run([READELF, "--dynamic", str(path)], check=True,
                             capture_output=True, text=True, timeout=10,
                             env=clean_environment()).stdout
    runpaths = re.findall(r"\((?:RUNPATH|RPATH)\).*\[(.+?)\]", dynamic)
    if runpaths != [RPATH]:
        raise ValueError(f"unexpected runpath for {path.name}: {runpaths}")
    needed = re.findall(r"\(NEEDED\).*\[(.+?)\]", dynamic)
    if ("libcrypto.so.3" in needed) != require_crypto:
        raise ValueError(f"unexpected libcrypto dependency for {path.name}")
    header = subprocess.run([READELF, "--file-header", str(path)], check=True,
                            capture_output=True, text=True, timeout=10,
                            env=clean_environment()).stdout
    if "ELF64" not in header or "Advanced Micro Devices X86-64" not in header:
        raise ValueError(f"unexpected ELF identity for {path.name}")
    return {"sha256": digest(path), "bytes": path.stat().st_size,
            "needed": needed, "runpath": runpaths[0]}


def copy_tree(source: Path, target: Path) -> None:
    if source.is_symlink() or not source.is_dir():
        raise ValueError(f"directory required: {source}")
    if any(path.is_symlink() for path in source.rglob("*")):
        raise ValueError(f"input tree symlink refused: {source}")
    shutil.copytree(source, target, symlinks=False)


def context_manifest(root: Path) -> str:
    rows = []
    manifest = root / "input/legal/CONTEXT_SHA256SUMS"
    for path in sorted(root.rglob("*")):
        if path.is_symlink():
            raise ValueError(f"context symlink refused: {path}")
        if path.is_file() and path != manifest:
            rows.append(f"{digest(path)}  {path.relative_to(root).as_posix()}\n")
    if not rows:
        raise ValueError("empty build context")
    return "".join(rows)


def prepare(args: argparse.Namespace) -> None:
    repository = args.repository.resolve(strict=True)
    base_environment = clean_environment()
    if run([GIT, "status", "--porcelain"], repository, base_environment):
        raise ValueError("repository must be clean")
    commit = run([GIT, "rev-parse", "HEAD"], repository, base_environment)
    tree = run([GIT, "rev-parse", "HEAD^{tree}"], repository, base_environment)
    if commit != args.expected_commit:
        raise ValueError("checkout does not match expected package commit")
    native = args.native.resolve(strict=True)
    notices = args.notices.resolve(strict=True)
    verify_manifest(native)
    verify_native_layout(native)
    verify_manifest(notices)
    lock_sha = digest(repository / "Cargo.lock")
    lock_receipt = regular(notices / "CARGO_LOCK_SHA256").read_text()
    if lock_receipt != f"{lock_sha}  Cargo.lock\n":
        raise ValueError("notice bundle does not bind the exact Cargo.lock")
    for output in [args.context, args.artifacts]:
        if output.exists() or output.is_symlink():
            raise ValueError(f"refuse overwrite: {output}")
    target = repository / "target" / "protected-package"
    if target.exists() or target.is_symlink():
        raise ValueError("fresh protected-package target directory required")
    cargo_environment = clean_environment()
    cargo_environment.update({
        "CARGO_BUILD_JOBS": "2",
        "CARGO_INCREMENTAL": "0",
        "IRONLEAF_OPENSSL_359_PREFIX": str(native),
        "OPENSSL_DIR": str(native),
        "OPENSSL_NO_VENDOR": "1",
        "OPENSSL_LIBS": "crypto",
        "RUSTFLAGS": f"-C link-arg=-Wl,-rpath,{RPATH}",
    })
    run([CARGO, "build", "--release", "--locked", "--offline",
         "--target", "x86_64-unknown-linux-gnu", "--target-dir", str(target),
         "-p", "ironleaf-playtest-host", "--features", "guarded-launch",
         "--bin", "ironleaf-playtest-host", "--bin", "ironleaf-playtest-supervisor"],
        repository, cargo_environment)
    controller_environment = clean_environment()
    controller_environment.update({"CARGO_BUILD_JOBS": "2", "CARGO_INCREMENTAL": "0"})
    run([CARGO, "build", "--release", "--locked", "--offline",
         "--target", "x86_64-unknown-linux-gnu", "--target-dir", str(target),
         "-p", "ironleaf-playtest-host", "--features", "outer-controller",
         "--bin", "ironleaf-playtest-controller"], repository, controller_environment)
    release = target / "x86_64-unknown-linux-gnu" / "release"
    host = regular(release / "ironleaf-playtest-host")
    supervisor = regular(release / "ironleaf-playtest-supervisor")
    controller = regular(release / "ironleaf-playtest-controller")
    binaries = {
        "ironleaf-playtest-host": verify_elf(host, True),
        "ironleaf-playtest-supervisor": verify_elf(supervisor, False),
    }
    controller_dynamic = subprocess.run([READELF, "--dynamic", str(controller)], check=True,
                                        capture_output=True, text=True, timeout=10,
                                        env=clean_environment()).stdout
    if "RUNPATH" in controller_dynamic or "RPATH" in controller_dynamic:
        raise ValueError("outer controller must not carry an image-native runpath")
    controller_record = {"sha256": digest(controller), "bytes": controller.stat().st_size}
    provenance = {
        "schema": 1,
        "package_commit": commit,
        "package_tree": tree,
        "product_commit": PRODUCT_COMMIT,
        "guard_manifest": MANIFEST,
        "cargo_lock_sha256": lock_sha,
        "dockerfile_sha256": digest(repository / "deploy/protected/Dockerfile"),
        "native_manifest_sha256": digest(native / "SHA256SUMS"),
        "notice_manifest_sha256": digest(notices / "SHA256SUMS"),
        "binaries": binaries,
        "outer_controller": controller_record,
        "rustc": run([RUSTC, "--version"], repository, base_environment),
        "cargo": run([CARGO, "--version"], repository, base_environment),
        "executed": "compile-link-and-metadata-only; no test or application execution",
    }
    temporary = Path(tempfile.mkdtemp(prefix=".protected-context-", dir=args.context.parent))
    artifact_temporary = Path(tempfile.mkdtemp(prefix=".protected-artifacts-",
                                               dir=args.artifacts.parent))
    try:
        shutil.copyfile(repository / "deploy/protected/Dockerfile", temporary / "Dockerfile")
        (temporary / "input/bin").mkdir(parents=True)
        shutil.copyfile(host, temporary / "input/bin/ironleaf-playtest-host")
        shutil.copyfile(supervisor, temporary / "input/bin/ironleaf-playtest-supervisor")
        copy_tree(native, temporary / "input/native")
        copy_tree(notices, temporary / "input/notices")
        legal = temporary / "input/legal"
        legal.mkdir()
        for relative in ["LICENSE", "THIRD_PARTY_NOTICES.md",
                         "docs/M81_LOCKED_DEPENDENCY_LICENSES.md", "docs/PROVENANCE.md"]:
            shutil.copyfile(regular(repository / relative), legal / Path(relative).name)
        (legal / "PACKAGE_PROVENANCE.json").write_text(
            json.dumps(provenance, sort_keys=True, indent=2) + "\n")
        world = temporary / "input/world"
        world.mkdir()
        (world / ".ironleaf-placeholder").write_text(
            "obscured by the required bounded tmpfs before startup\n")
        (legal / "CONTEXT_SHA256SUMS").write_text(context_manifest(temporary))
        shutil.copyfile(controller, artifact_temporary / "ironleaf-playtest-controller")
        (artifact_temporary / "PACKAGE_PROVENANCE.json").write_text(
            json.dumps(provenance, sort_keys=True, indent=2) + "\n")
        command = (
            "python3 deploy/protected/build-image.py --context BUILD_INPUT "
            "--docker-config EMPTY_CONFIG --tag ironleaf-protected:unqualified "
            f"--build-arg IRONLEAF_PACKAGE_COMMIT={commit} "
            f"--build-arg IRONLEAF_PACKAGE_TREE={tree}\n"
        )
        (artifact_temporary / "BUILD_COMMAND.txt").write_text(command)
        temporary.rename(args.context)
        artifact_temporary.rename(args.artifacts)
    finally:
        if temporary.exists():
            shutil.rmtree(temporary)
        if artifact_temporary.exists():
            shutil.rmtree(artifact_temporary)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repository", type=Path, required=True)
    parser.add_argument("--expected-commit", required=True)
    parser.add_argument("--native", type=Path, required=True)
    parser.add_argument("--notices", type=Path, required=True)
    parser.add_argument("--context", type=Path, required=True)
    parser.add_argument("--artifacts", type=Path, required=True)
    args = parser.parse_args()
    prepare(args)


if __name__ == "__main__":
    main()
