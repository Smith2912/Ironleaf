#!/usr/bin/env python3
"""Verify an exact private context and build its image without application execution."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import stat
import subprocess

PRODUCT_COMMIT = "7af0a06c48bea2d45f46c413cf7577c1d183f882"
MANIFEST = "fc5152cf15b5f27496c8bc27b77351758046b835c301d78f2929d2900be3bb1d"


def digest(path: Path) -> str:
    value = hashlib.sha256()
    with path.open("rb") as source:
        while block := source.read(1024 * 1024):
            value.update(block)
    return value.hexdigest()


def verify_context(root: Path) -> dict[str, object]:
    manifest = root / "input/legal/CONTEXT_SHA256SUMS"
    provenance_path = root / "input/legal/PACKAGE_PROVENANCE.json"
    if manifest.is_symlink() or provenance_path.is_symlink():
        raise ValueError("context identity symlink refused")
    declared: set[str] = set()
    for line in manifest.read_text().splitlines():
        match = re.fullmatch(r"([0-9a-f]{64})  ([A-Za-z0-9._/+@-]+)", line)
        if not match or match.group(2) in declared:
            raise ValueError("malformed context manifest")
        relative = match.group(2)
        candidate = root / relative
        if candidate.is_symlink():
            raise ValueError("context path symlink refused")
        path = candidate.resolve(strict=True)
        if not path.is_relative_to(root) or not path.is_file():
            raise ValueError("context path refused")
        if digest(path) != match.group(1):
            raise ValueError(f"context digest mismatch: {relative}")
        declared.add(relative)
    paths = list(root.rglob("*"))
    if any(path.is_symlink() for path in paths):
        raise ValueError("context symlink refused")
    actual = {path.relative_to(root).as_posix() for path in paths
              if path.is_file() and path != manifest}
    if declared != actual:
        raise ValueError("context file inventory mismatch")
    provenance = json.loads(provenance_path.read_text())
    if (provenance.get("schema") != 1
            or provenance.get("product_commit") != PRODUCT_COMMIT
            or provenance.get("guard_manifest") != MANIFEST
            or provenance.get("dockerfile_sha256") != digest(root / "Dockerfile")):
        raise ValueError("package provenance identity mismatch")
    for key in ["package_commit", "package_tree"]:
        if not re.fullmatch(r"[0-9a-f]{40}", provenance.get(key, "")):
            raise ValueError(f"invalid package provenance {key}")
    return provenance


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--context", type=Path, required=True)
    parser.add_argument("--docker", type=Path, default=Path("/usr/bin/docker"))
    parser.add_argument("--docker-config", type=Path, required=True)
    parser.add_argument("--tag", required=True)
    parser.add_argument("--build-arg", action="append", default=[])
    args = parser.parse_args()
    context = args.context.resolve(strict=True)
    if args.docker.is_symlink():
        raise ValueError("Docker client symlink refused")
    docker = args.docker.resolve(strict=True)
    mode = docker.stat().st_mode
    if not stat.S_ISREG(mode) or stat.S_IMODE(mode) & 0o022:
        raise ValueError("regular nonwritable Docker client required")
    config = args.docker_config.resolve(strict=True)
    if not config.is_dir() or any(config.iterdir()):
        raise ValueError("empty Docker config directory required")
    provenance = verify_context(context)
    provenance_sha256 = digest(context / "input/legal/PACKAGE_PROVENANCE.json")
    expected = {
        f"IRONLEAF_PACKAGE_COMMIT={provenance['package_commit']}",
        f"IRONLEAF_PACKAGE_TREE={provenance['package_tree']}",
    }
    if set(args.build_arg) != expected or len(args.build_arg) != 2:
        raise ValueError("exact package build arguments required")
    if not re.fullmatch(r"[a-z0-9][a-z0-9._/-]{0,127}:[a-z0-9][a-z0-9._-]{0,127}", args.tag):
        raise ValueError("bounded local image tag required")
    command = [
        str(docker), "--config", str(config),
        "--host", "unix:///var/run/docker.sock", "build",
        "--network=none", "--pull=false", "--no-cache",
    ]
    for value in sorted(args.build_arg):
        command.extend(["--build-arg", value])
    command.extend(["--build-arg",
                    f"IRONLEAF_PACKAGE_PROVENANCE_SHA256={provenance_sha256}"])
    command.extend(["--tag", args.tag, "."])
    subprocess.run(command, cwd=context, check=True, timeout=600,
                   env={"PATH": "/usr/bin:/bin", "LANG": "C"})


if __name__ == "__main__":
    main()
