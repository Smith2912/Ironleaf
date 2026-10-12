#!/usr/bin/env python3
"""Inventory committed lockfiles without Cargo, package execution or network I/O."""

import argparse
import hashlib
import json
from pathlib import Path
import re
import sys
import tomllib

MAX_LOCK_BYTES = 8 * 1024 * 1024
MAX_PACKAGES = 10_000


def read_lock(path: Path, label: str, scope: str) -> dict:
    if path.is_symlink() or not path.is_file():
        raise ValueError(f"{label}: expected a regular non-symlink lockfile")
    with path.open("rb") as stream:
        data = stream.read(MAX_LOCK_BYTES + 1)
    if len(data) > MAX_LOCK_BYTES:
        raise ValueError(f"{label}: lockfile exceeds byte limit")
    lock = tomllib.loads(data.decode("utf-8"))
    if lock.get("version") != 4:
        raise ValueError(f"{label}: expected lock format 4")
    packages = lock.get("package")
    if not isinstance(packages, list) or len(packages) > MAX_PACKAGES:
        raise ValueError(f"{label}: invalid or excessive package list")
    records = []
    identities = set()
    for package in packages:
        if not isinstance(package, dict):
            raise ValueError(f"{label}: invalid package")
        name, version = package.get("name"), package.get("version")
        source, checksum = package.get("source"), package.get("checksum")
        if not all(isinstance(value, str) and value for value in (name, version)):
            raise ValueError(f"{label}: missing package name/version")
        if source is not None and not isinstance(source, str):
            raise ValueError(f"{label}: invalid source")
        if source is None:
            kind = "local"
        elif source.startswith("registry+"):
            kind = "registry"
        elif source.startswith("git+"):
            kind = "git"
        else:
            raise ValueError(f"{label}: unsupported source")
        if checksum is not None and (
            not isinstance(checksum, str)
            or re.fullmatch(r"[0-9a-f]{64}", checksum) is None
        ):
            raise ValueError(f"{label}: invalid checksum")
        if kind == "registry" and checksum is None:
            raise ValueError(f"{label}: registry checksum missing")
        identity = (name, version, source)
        if identity in identities:
            raise ValueError(f"{label}: duplicate package identity")
        identities.add(identity)
        dependencies = package.get("dependencies", [])
        if not isinstance(dependencies, list) or not all(
            isinstance(value, str) for value in dependencies
        ):
            raise ValueError(f"{label}: invalid dependencies")
        records.append({
            "name": name,
            "version": version,
            "source": source,
            "source_kind": kind,
            "checksum": checksum,
            "dependencies": sorted(dependencies),
            "license": None,
            "license_status": "unknown: package license metadata not verified",
        })
    records.sort(key=lambda item: (item["name"], item["version"], item["source"] or ""))
    return {
        "path": label,
        "scope": scope,
        "sha256": hashlib.sha256(data).hexdigest(),
        "package_count": len(records),
        "counts_by_source": {
            kind: sum(item["source_kind"] == kind for item in records)
            for kind in ("local", "registry", "git")
        },
        "pumpkin_named_package_count": sum(
            "pumpkin" in item["name"].lower() for item in records
        ),
        "packages": records,
    }


def inventory(root: Path) -> dict:
    root = root.resolve(strict=True)
    paths = [(root / "Cargo.lock", "root-workspace")]
    scratch = root / "scratch"
    if scratch.is_symlink():
        raise ValueError("scratch: symlink directory is not supported")
    if scratch.exists():
        for directory in sorted(scratch.iterdir()):
            if directory.is_symlink():
                raise ValueError("scratch: symlink child is not supported")
            if directory.is_dir() and (directory / "Cargo.lock").exists():
                paths.append((directory / "Cargo.lock", "standalone-scratch"))
    return {
        "schema_version": 1,
        "input_selection": "Cargo.lock and scratch/*/Cargo.lock only",
        "interpretation": (
            "Static lock identities, not selected-feature build or runtime evidence. "
            "License fields are unknown; no package metadata is read. "
            "Native libraries, providers, OS and toolchain are not inventoried. "
            "Pumpkin name matching is not an authorship or legal-clearance test."
        ),
        "locks": [
            read_lock(path, path.relative_to(root).as_posix(), scope)
            for path, scope in paths
        ],
    }


def render(root: Path) -> str:
    return json.dumps(inventory(root), indent=2, ensure_ascii=True) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[2])
    parser.add_argument("--check", type=Path, help="compare an existing inventory exactly")
    args = parser.parse_args()
    try:
        output = render(args.root)
        if args.check is not None:
            if args.check.read_bytes() != output.encode("utf-8"):
                print("dependency inventory differs", file=sys.stderr)
                return 1
        else:
            sys.stdout.write(output)
    except (OSError, ValueError) as error:
        print(f"dependency inventory rejected: {error}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
