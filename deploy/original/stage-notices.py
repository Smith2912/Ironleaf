#!/usr/bin/env python3
"""Copy declared exact-version notices offline; no fetch, execution or clearance."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import tempfile
import tarfile
import tomllib

BUILDER = "sha256:d3ba1ad5d5b5a180ca8428b4fab8543a1b3933b32a8a7ad90a7ebbaf5497203a"
RUNTIME = "sha256:918311b7b6c4c6f68b232ba516584925f6c78ad82b6fd534b98979df6438e483"
COMPONENTS = {"rust-stdlib": BUILDER, "libgcc": BUILDER, "ca-bundle": BUILDER, "base-os": RUNTIME}
NOTICE = re.compile(r"(?:LICENSE|LICENCE|NOTICE|COPYRIGHT|COPYING)(?:[._-].*)?", re.I)
SAFE = re.compile(r"[A-Za-z0-9][A-Za-z0-9._+-]*")
MAX_FILES = 32768
MAX_ARCHIVE_BYTES = 64 * 1024 * 1024
MAX_ARCHIVE_CONTENT_BYTES = 256 * 1024 * 1024
MAX_PACKAGES = 512
MAX_FILE_BYTES = 4 * 1024 * 1024
MAX_TOTAL_BYTES = 64 * 1024 * 1024


def exact_file(root, relative):
    relative = Path(relative)
    if relative.is_absolute() or ".." in relative.parts or any(c in str(relative) for c in "\n\r\\"):
        raise ValueError("relative notice path required")
    path = root / relative
    if path.is_symlink():
        raise ValueError(f"notice symlink refused: {relative}")
    resolved = path.resolve(strict=True)
    if not resolved.is_relative_to(root) or not resolved.is_file():
        raise ValueError("notice escapes declared root")
    if resolved.stat().st_size > MAX_FILE_BYTES:
        raise ValueError("notice exceeds finite file budget")
    return resolved


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def collect(lock, registry, cache, distribution, output):
    registry = registry.resolve(strict=True)
    cache = cache.resolve(strict=True)
    output = output.absolute()
    if output.exists() or output.is_symlink():
        raise ValueError("notice output exists; refuse overwrite")
    if lock.stat().st_size > MAX_FILE_BYTES:
        raise ValueError("lock exceeds finite input budget")
    packages = tomllib.loads(lock.read_text())["package"]
    if len(packages) > MAX_PACKAGES:
        raise ValueError("lock exceeds finite package budget")
    records = []
    copies = []
    errors = []
    for package in packages:
        if "source" not in package:
            continue
        name, version = package["name"], package["version"]
        if package["source"] != "registry+https://github.com/rust-lang/crates.io-index" or not SAFE.fullmatch(name) or not SAFE.fullmatch(version):
            errors.append(f"unsupported package source/name: {name} {version}")
            continue
        root = registry / f"{name}-{version}"
        try:
            if root.is_symlink() or not root.is_dir():
                raise ValueError("exact cached source missing")
            root = root.resolve(strict=True)
            archive = cache / f"{name}-{version}.crate"
            if archive.is_symlink() or not archive.is_file() or archive.stat().st_size > MAX_ARCHIVE_BYTES:
                raise ValueError("finite exact cached .crate archive required")
            if digest(archive) != package.get("checksum"):
                raise ValueError("cached .crate checksum differs from lock")
            archived_hashes = {}
            with tarfile.open(archive) as tar:
                count = 0
                content_bytes = 0
                for member in tar:
                    count += 1
                    content_bytes += member.size
                    if content_bytes > MAX_ARCHIVE_CONTENT_BYTES:
                        raise ValueError("archive exceeds finite content budget")
                    if count > MAX_FILES:
                        raise ValueError("archive exceeds finite inspection budget")
                    relative = Path(member.name)
                    if not relative.parts or relative.is_absolute() or ".." in relative.parts or any(c in member.name for c in "\n\r\\") or relative.parts[0] != f"{name}-{version}":
                        raise ValueError("archive member escapes exact package root")
                    relative = Path(*relative.parts[1:])
                    if relative.as_posix() == "Cargo.toml" or NOTICE.fullmatch(relative.name):
                        if not member.isfile() or member.size > MAX_FILE_BYTES:
                            raise ValueError("archived notice/manifest must be finite regular bytes")
                        stream = tar.extractfile(member)
                        if stream is None:
                            raise ValueError("archived notice missing")
                        archived_hashes[relative.as_posix()] = hashlib.sha256(stream.read()).hexdigest()
            manifest = exact_file(root, "Cargo.toml")
            if archived_hashes.get("Cargo.toml") != digest(manifest):
                raise ValueError("Cargo.toml differs from locked .crate archive")
            metadata = tomllib.loads(manifest.read_text())["package"]
            if metadata.get("name") != name or metadata.get("version") != version:
                raise ValueError("cached Cargo.toml identity mismatch")
            if (not metadata.get("license") and not metadata.get("license-file")) or str(metadata.get("license", "")).lower() in {"unknown", "none", "unlicensed"}:
                raise ValueError("license declaration unknown")
            found = []
            # Source-tree walk is bounded, excludes symlink directories and never copies code.
            visited = 0
            for parent, dirs, files in os.walk(root, followlinks=False):
                dirs[:] = sorted(d for d in dirs if not (Path(parent) / d).is_symlink())
                for filename in sorted(files):
                    visited += 1
                    if visited > MAX_FILES:
                        raise ValueError("package tree exceeds finite inspection budget")
                    if NOTICE.fullmatch(filename):
                        found.append((Path(parent) / filename).relative_to(root).as_posix())
            if metadata.get("license-file"):
                declared = metadata["license-file"]
                if not NOTICE.fullmatch(Path(declared).name):
                    raise ValueError("declared license file is not an allowed notice basename")
                exact_file(root, declared)
                found.append(Path(declared).as_posix())
            found = sorted(set(found))
            if not found or not any(Path(p).name.upper().startswith(("LICENSE", "LICENCE", "COPYING")) for p in found):
                raise ValueError("license text missing; declaration alone is insufficient")
            if set(found) != {p for p in archived_hashes if p != "Cargo.toml"}:
                raise ValueError("cached source notice set differs from locked archive")
            notice_records = []
            for relative in found:
                path = exact_file(root, relative)
                sha = digest(path)
                if archived_hashes.get(relative) != sha:
                    raise ValueError(f"notice checksum missing/mismatched: {relative}")
                destination = f"cargo/{name}-{version}/{relative}"
                copies.append((destination, path))
                notice_records.append({"path": relative, "sha256": sha})
            records.append({"name": name, "version": version, "origin": package["source"],
                            "locked_package_checksum": package["checksum"],
                            "license_declaration": metadata.get("license"),
                            "license_file_declaration": metadata.get("license-file"),
                            "files": notice_records})
        except (OSError, ValueError, KeyError) as error:
            errors.append(f"{name}@{version}: {error}")
    if errors:
        raise ValueError("cargo notice inputs incomplete:\n" + "\n".join(errors))
    if distribution.stat().st_size > MAX_FILE_BYTES:
        raise ValueError("distribution manifest exceeds finite input budget")
    manifest = json.loads(distribution.read_text())
    components = manifest.get("components", [])
    if len(components) != len(COMPONENTS) or {c.get("name") for c in components} != set(COMPONENTS):
        raise ValueError("explicit rust-stdlib/libgcc/ca-bundle/base-os notice components required")
    for component in components:
        name = component["name"]
        if component.get("source_image") != COMPONENTS[name] or not component.get("version") or not component.get("origin", "").startswith("https://"):
            raise ValueError(f"declared version/origin/pinned image missing: {name}")
        if name == "rust-stdlib" and component["version"] != "1.99.0":
            raise ValueError("Rust notice version must match recipe 1.99.0")
        root = Path(component["source_root"]).resolve(strict=True)
        files = component.get("files", [])
        if not files or len(files) > MAX_FILES:
            raise ValueError(f"finite actual notice files required: {name}")
        for file in files:
            relative = file["path"]
            if not NOTICE.fullmatch(Path(relative).name):
                raise ValueError("only declared notice basenames allowed")
            path = exact_file(root, relative)
            if digest(path) != file.get("sha256"):
                raise ValueError(f"declared distribution notice checksum mismatch: {name}")
            copies.append((f"distribution/{name}/{relative}", path))
    if len(copies) > MAX_FILES or sum(path.stat().st_size for _, path in copies) > MAX_TOTAL_BYTES:
        raise ValueError("notice bundle exceeds finite total budget")
    if len({relative for relative, _ in copies}) != len(copies):
        raise ValueError("duplicate notice destination")
    output.parent.mkdir(parents=True, exist_ok=True)
    temporary = Path(tempfile.mkdtemp(prefix=".notice-stage-", dir=output.parent))
    try:
        for relative, path in copies:
            target = temporary / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(path, target)
        inventory = {"cargo_lock_sha256": digest(lock), "packages": records,
                     "distribution_components": components,
                     "scope": "Exact copied bytes; declared origins are not independent distribution or legal clearance."}
        (temporary / "CARGO_LOCK_SHA256").write_text(f"{digest(lock)}  Cargo.lock\n")
        (temporary / "inventory.json").write_text(json.dumps(inventory, indent=2) + "\n")
        hashes = [f"{digest(path)}  {path.relative_to(temporary).as_posix()}\n"
                  for path in sorted(temporary.rglob("*")) if path.is_file()]
        (temporary / "SHA256SUMS").write_text("".join(hashes))
        temporary.chmod(0o755)
        for path in temporary.rglob("*"):
            path.chmod(0o755 if path.is_dir() else 0o644)
        os.rename(temporary, output)
    finally:
        if temporary.exists():
            shutil.rmtree(temporary)
    print(f"staged {len(records)} exact registry packages and {len(components)} declared distribution components")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lock", type=Path, required=True)
    parser.add_argument("--registry-source", type=Path, required=True)
    parser.add_argument("--registry-cache", type=Path, required=True)
    parser.add_argument("--distribution-manifest", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=Path(__file__).parent / "notice-input")
    args = parser.parse_args()
    collect(args.lock, args.registry_source, args.registry_cache, args.distribution_manifest, args.output)


if __name__ == "__main__":
    main()
