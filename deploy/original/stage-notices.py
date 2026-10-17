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
# Reviewed full MIT grant, not a generic AUTHORS filename allowance.
R_EFI_CHECKSUM = "f8dcc9c7d52a811697d2151c701e0d08956f92b0e24136cf4cf27b57a6a0d9bf"
R_EFI_COMMIT = "7e1b0322d31d625f81a5656096330934f9cd835d"
R_EFI_AUTHORS = "d027e91dbc9cdbb2f1190068e498bd6b61cff022b6a032b191021ba658d96111"


def r_efi_candidate(package):
    return (package["name"], package["version"], package.get("checksum")) == (
        "r-efi", "6.0.0", R_EFI_CHECKSUM)


def bounded_archive_metadata(archive, identity):
    """Read only manifest/VCS metadata; reject duplicates and finite-budget excess."""
    wanted = {"Cargo.toml", ".cargo_vcs_info.json"}
    result = {}
    count = size = 0
    with tarfile.open(archive) as tar:
        for member in tar:
            count += 1
            size += member.size
            if count > MAX_FILES or size > MAX_ARCHIVE_CONTENT_BYTES:
                raise ValueError("archive metadata exceeds finite inspection budget")
            relative = Path(member.name)
            if (not relative.parts or relative.is_absolute() or ".." in relative.parts
                    or any(c in member.name for c in "\n\r\\")
                    or relative.parts[0] != identity):
                raise ValueError("archive member escapes exact package root")
            name = Path(*relative.parts[1:]).as_posix()
            if name in wanted:
                if name in result or not member.isfile() or member.size > MAX_FILE_BYTES:
                    raise ValueError("duplicate/nonregular/oversized archive metadata")
                stream = tar.extractfile(member)
                if stream is None:
                    raise ValueError("archive metadata missing")
                result[name] = stream.read(MAX_FILE_BYTES + 1)
    if set(result) != wanted:
        raise ValueError("exact archived manifest and VCS metadata required")
    return tomllib.loads(result["Cargo.toml"].decode()), json.loads(result[".cargo_vcs_info.json"])


def load_supplemental(manifest, root, lock):
    if manifest is None and root is None:
        return {}, None
    if manifest is None or root is None:
        raise ValueError("supplemental manifest and root must be supplied together")
    if manifest.is_symlink() or not manifest.is_file() or manifest.stat().st_size > MAX_FILE_BYTES:
        raise ValueError("finite regular supplemental manifest required")
    if root.is_symlink() or not root.is_dir():
        raise ValueError("regular supplemental directory required")
    data = json.loads(manifest.read_text())
    if not isinstance(data, dict) or (type(data.get("schema")) is not int or data.get("schema") != 1) or data.get("cargo_lock_sha256") != digest(lock):
        raise ValueError("supplemental schema/lock identity mismatch")
    entries = data.get("packages")
    if not isinstance(entries, list) or len(entries) > MAX_PACKAGES:
        raise ValueError("finite supplemental package list required")
    result = {}
    for entry in entries:
        if not isinstance(entry, dict):
            raise ValueError("supplemental package object required")
        name, version = entry.get("name"), entry.get("version")
        if not isinstance(name, str) or not isinstance(version, str) or not SAFE.fullmatch(name) or not SAFE.fullmatch(version):
            raise ValueError("invalid supplemental package identity")
        if (name, version) in result:
            raise ValueError("duplicate supplemental package")
        result[name, version] = entry
    return result, root.resolve(strict=True)


def verify_supplemental(package, archive, entry, root):
    identity = f'{package["name"]}-{package["version"]}'
    if (entry.get("name"), entry.get("version"), entry.get("archive_sha256")) != (
            package["name"], package["version"], package["checksum"]):
        raise ValueError("supplemental locked package identity mismatch")
    if archive.is_symlink() or not archive.is_file() or archive.stat().st_size > MAX_ARCHIVE_BYTES or digest(archive) != package["checksum"]:
        raise ValueError("supplemental archive checksum/regular-file mismatch")
    metadata, vcs = bounded_archive_metadata(archive, identity)
    metadata = metadata["package"]
    if not isinstance(metadata, dict):
        raise ValueError("archived package object required")
    if not isinstance(vcs, dict) or not isinstance(vcs.get("git"), dict):
        raise ValueError("archived VCS object required")
    commit = vcs["git"].get("sha1")
    repository = metadata.get("repository")
    path_in_vcs = vcs.get("path_in_vcs")
    if (not isinstance(commit, str) or not re.fullmatch(r"[0-9a-f]{40}", commit)
            or vcs["git"].get("dirty", False) is not False
            or not isinstance(repository, str)
            or not re.fullmatch(r"https://github\.com/[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+", repository)
            or not isinstance(path_in_vcs, str)):
        raise ValueError("exact clean GitHub VCS identity required")
    package_path = Path(path_in_vcs)
    if package_path.is_absolute() or ".." in package_path.parts or "\\" in path_in_vcs or any(ord(c) < 32 or ord(c) == 127 for c in path_in_vcs):
        raise ValueError("relative VCS package path required")
    fields = ("name", "version", "repository", "commit", "path_in_vcs", "license_declaration")
    actual = (metadata.get("name"), metadata.get("version"), repository, commit, path_in_vcs, metadata.get("license"))
    if tuple(entry.get(field) for field in fields) != actual:
        raise ValueError("supplemental archived metadata identity mismatch")
    files = entry.get("files")
    if not isinstance(files, list) or not files or len(files) > MAX_FILES:
        raise ValueError("finite nonempty supplemental notice list required")
    ancestors = {package_path, *package_path.parents}
    copies, records, seen = [], [], set()
    total = 0
    for file in files:
        if not isinstance(file, dict) or not isinstance(file.get("upstream_path"), str):
            raise ValueError("supplemental notice object/path required")
        upstream = file["upstream_path"]
        relative = Path(upstream)
        if (relative.is_absolute() or ".." in relative.parts or "\\" in upstream or any(ord(c) < 32 or ord(c) == 127 for c in upstream)
                or relative.as_posix() != upstream or relative.parent not in ancestors
                or not NOTICE.fullmatch(relative.name) or upstream in seen):
            raise ValueError("duplicate/unsupported upstream notice path")
        seen.add(upstream)
        local = f"{identity}/{upstream}"
        if file.get("path") != local or file.get("url") != f"{repository}/blob/{commit}/{upstream}" or file.get("retrieval") != "authorized GitHub read-only connector":
            raise ValueError("supplemental path/URL/retrieval declaration mismatch")
        # Explicit paths also refuse internal symlink ancestors, not only escapes.
        cursor = root
        for part in Path(local).parts:
            cursor /= part
            if cursor.is_symlink():
                raise ValueError("supplemental symlink component refused")
        path = exact_file(root, local)
        raw = path.read_bytes()
        total += len(raw)
        if total > MAX_TOTAL_BYTES:
            raise ValueError("supplemental notices exceed finite total budget")
        blob = hashlib.sha1(b"blob " + str(len(raw)).encode() + b"\0" + raw).hexdigest()
        if (file.get("sha256"), file.get("blob_sha1"), file.get("bytes")) != (
                hashlib.sha256(raw).hexdigest(), blob, len(raw)) or type(file.get("bytes")) is not int:
            raise ValueError("supplemental notice byte identity mismatch")
        copies.append((f"supplemental/{local}", path))
        records.append(dict(file))
    if not any(Path(p).name.upper().startswith(("LICENSE", "LICENCE", "COPYING")) for p in seen):
        raise ValueError("supplemental license text required")
    return copies, records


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


def collect(lock, registry, cache, distribution, output, supplemental_manifest=None, supplemental_root=None):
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
    supplements, supplemental_root = load_supplemental(supplemental_manifest, supplemental_root, lock)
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
                    if relative.as_posix() == "Cargo.toml" or NOTICE.fullmatch(relative.name) or (r_efi_candidate(package) and relative.as_posix() == "AUTHORS"):
                        if not member.isfile() or member.size > MAX_FILE_BYTES:
                            raise ValueError("archived notice/manifest must be finite regular bytes")
                        stream = tar.extractfile(member)
                        if stream is None:
                            raise ValueError("archived notice missing")
                        if relative.as_posix() in archived_hashes:
                            raise ValueError("duplicate archived notice/manifest")
                        archived_hashes[relative.as_posix()] = hashlib.sha256(stream.read()).hexdigest()
            manifest = exact_file(root, "Cargo.toml")
            if archived_hashes.get("Cargo.toml") != digest(manifest):
                raise ValueError("Cargo.toml differs from locked .crate archive")
            metadata = tomllib.loads(manifest.read_text())["package"]
            if metadata.get("name") != name or metadata.get("version") != version:
                raise ValueError("cached Cargo.toml identity mismatch")
            if (not metadata.get("license") and not metadata.get("license-file")) or str(metadata.get("license", "")).lower() in {"unknown", "none", "unlicensed"}:
                raise ValueError("license declaration unknown")
            authors_license = False
            if r_efi_candidate(package):
                _, vcs = bounded_archive_metadata(archive, f"{name}-{version}")
                if (vcs != {"git": {"sha1": R_EFI_COMMIT}, "path_in_vcs": ""}
                        or metadata.get("repository") != "https://github.com/r-efi/r-efi"
                        or metadata.get("license") != "MIT OR Apache-2.0 OR LGPL-2.1-or-later"
                        or archived_hashes.get("AUTHORS") != R_EFI_AUTHORS):
                    raise ValueError("reviewed r-efi AUTHORS identity mismatch")
                authors_license = True
            found = []
            # Source-tree walk is bounded, excludes symlink directories and never copies code.
            visited = 0
            for parent, dirs, files in os.walk(root, followlinks=False):
                dirs[:] = sorted(d for d in dirs if not (Path(parent) / d).is_symlink())
                for filename in sorted(files):
                    visited += 1
                    if visited > MAX_FILES:
                        raise ValueError("package tree exceeds finite inspection budget")
                    if NOTICE.fullmatch(filename) or (authors_license and Path(parent) == root and filename == "AUTHORS"):
                        found.append((Path(parent) / filename).relative_to(root).as_posix())
            if metadata.get("license-file"):
                declared = metadata["license-file"]
                if not NOTICE.fullmatch(Path(declared).name):
                    raise ValueError("declared license file is not an allowed notice basename")
                exact_file(root, declared)
                found.append(Path(declared).as_posix())
            found = sorted(set(found))
            if set(found) != {p for p in archived_hashes if p != "Cargo.toml"}:
                raise ValueError("cached source notice set differs from locked archive")
            supplemental_records = []
            if not any(Path(p).name.upper().startswith(("LICENSE", "LICENCE", "COPYING")) for p in found) and not authors_license:
                entry = supplements.pop((name, version), None)
                if entry is None:
                    raise ValueError("license text missing; declaration alone is insufficient")
                extra_copies, supplemental_records = verify_supplemental(package, archive, entry, supplemental_root)
                copies.extend(extra_copies)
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
                            "files": notice_records, "supplemental_files": supplemental_records})
        except (OSError, ValueError, KeyError, TypeError, tarfile.TarError) as error:
            errors.append(f"{name}@{version}: {error}")
    if supplements:
        errors.append("unused supplemental package entries")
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
                     "supplemental_manifest_sha256": digest(supplemental_manifest) if supplemental_manifest else None,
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
    parser.add_argument("--supplemental-manifest", type=Path)
    parser.add_argument("--supplemental-root", type=Path)
    args = parser.parse_args()
    collect(args.lock, args.registry_source, args.registry_cache, args.distribution_manifest, args.output,
            args.supplemental_manifest, args.supplemental_root)


if __name__ == "__main__":
    main()
