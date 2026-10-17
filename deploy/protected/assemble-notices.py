#!/usr/bin/env python3
"""Assemble exact Cargo.lock license/notice texts from verified package sources."""
import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import shutil
import subprocess
import tarfile
import tempfile
import tomllib

FALLBACKS = {
    ("jni", "0.22.4"): {
        "repository": "jni-rs",
        "commit": "5ae9458a4ec44c5318f37ddc7569c1d4ae8a69e7",
    },
    ("jni-macros", "0.22.4"): {
        "repository": "jni-rs",
        "commit": "33045a124105c939d1e2cbdcb5a39e5d868ffa03",
    },
    ("jni-sys-macros", "0.4.1"): {
        "repository": "jni-sys",
        "commit": "64d77b7a5f119d7b55b4e2c169a4668067ff59e6",
    },
    ("rustls-platform-verifier-android", "0.2.0"): {
        "repository": "rustls-platform-verifier",
        "commit": "252e25161a91af476cbea620e29d277592d27ec7",
    },
}
REPOSITORIES = {
    "jni-rs": "https://github.com/jni-rs/jni-rs.git",
    "jni-sys": "https://github.com/jni-rs/jni-sys.git",
    "rustls-platform-verifier":
        "https://github.com/rustls/rustls-platform-verifier.git",
}
NOTICE_PREFIXES = (
    "license", "licence", "unlicense", "copying", "notice", "copyright", "authors",
    "third_party",
)


def digest(path: Path) -> str:
    value = hashlib.sha256()
    with path.open("rb") as source:
        while block := source.read(1024 * 1024):
            value.update(block)
    return value.hexdigest()


def git(arguments: list[str], repository: Path, binary: bool = False) -> bytes | str:
    result = subprocess.run(
        ["/usr/bin/git", "-C", str(repository), *arguments],
        check=True,
        capture_output=True,
        timeout=30,
        env={
            "PATH": "/usr/bin:/bin",
            "LANG": "C",
            "LC_ALL": "C",
            "GIT_NO_REPLACE_OBJECTS": "1",
        },
    )
    return result.stdout if binary else result.stdout.decode("utf-8").strip()


def parse_repositories(values: list[str]) -> dict[str, Path]:
    repositories: dict[str, Path] = {}
    for value in values:
        name, separator, path = value.partition("=")
        if not separator or name not in REPOSITORIES or name in repositories:
            raise ValueError("exact name=path official repositories required")
        repository = Path(path).resolve(strict=True)
        if git(["remote", "get-url", "origin"], repository) != REPOSITORIES[name]:
            raise ValueError(f"official repository remote mismatch: {name}")
        repositories[name] = repository
    if set(repositories) != set(REPOSITORIES):
        raise ValueError("all exact official repositories are required")
    return repositories


def notice_files(paths: set[PurePosixPath], license_file: str | None) -> list[PurePosixPath]:
    selected = {path for path in paths
                if (path.name.lower().startswith(NOTICE_PREFIXES)
                    or any(part.lower() in {"license", "licenses"}
                           for part in path.parts[:-1]))}
    if license_file:
        relative = PurePosixPath(license_file)
        if relative.is_absolute() or ".." in relative.parts:
            raise ValueError("package license-file path escape")
        if relative not in paths:
            raise ValueError(f"declared license-file is unavailable: {relative}")
        selected.add(relative)
    return sorted(selected, key=PurePosixPath.as_posix)


def find_unique(root: Path, relative: str) -> Path:
    matches = [candidate / relative for candidate in root.iterdir()
               if (candidate / relative).exists()]
    if len(matches) != 1:
        raise ValueError(f"expected one cached {relative}, found {len(matches)}")
    path = matches[0]
    if path.is_symlink():
        raise ValueError(f"cached input symlink refused: {path}")
    return path


def verified_archive(archive: Path, identity: str) -> tuple[dict[PurePosixPath, bytes], dict]:
    files: dict[PurePosixPath, bytes] = {}
    with tarfile.open(archive, "r:gz") as source:
        for member in source.getmembers():
            path = PurePosixPath(member.name)
            if (path.is_absolute() or not path.parts or path.parts[0] != identity
                    or ".." in path.parts or not member.isfile()):
                raise ValueError(f"crate archive member refused: {member.name}")
            relative = PurePosixPath(*path.parts[1:])
            if not relative.parts or relative in files or member.size > 16 * 1024 * 1024:
                raise ValueError(f"crate archive member identity refused: {member.name}")
            extracted = source.extractfile(member)
            if extracted is None:
                raise ValueError(f"crate archive member unreadable: {member.name}")
            data = extracted.read(16 * 1024 * 1024 + 1)
            if len(data) != member.size or len(data) > 16 * 1024 * 1024:
                raise ValueError(f"crate archive member size refused: {member.name}")
            files[relative] = data
    cargo_bytes = files.get(PurePosixPath("Cargo.toml"))
    if cargo_bytes is None:
        raise ValueError(f"crate archive Cargo.toml unavailable: {identity}")
    cargo = tomllib.loads(cargo_bytes.decode("utf-8"))["package"]
    return files, cargo


def assemble(args: argparse.Namespace) -> None:
    repository = args.repository.resolve(strict=True)
    cargo_home = args.cargo_home.resolve(strict=True)
    output = args.output
    if output.exists() or output.is_symlink():
        raise ValueError("refuse notice output overwrite")
    repositories = parse_repositories(args.official_repository)
    lock_path = repository / "Cargo.lock"
    lock_sha256 = digest(lock_path)
    packages = [package for package in tomllib.loads(lock_path.read_text())["package"]
                if package.get("source", "").startswith("registry+")]
    identities = [(package["name"], package["version"]) for package in packages]
    if len(identities) != len(set(identities)):
        raise ValueError("duplicate registry package identity")
    temporary = Path(tempfile.mkdtemp(prefix=".locked-notices-", dir=output.parent))
    records = []
    try:
        for package in sorted(packages, key=lambda item: (item["name"], item["version"])):
            name = package["name"]
            version = package["version"]
            identity = f"{name}-{version}"
            archive = find_unique(cargo_home / "registry/cache", f"{identity}.crate")
            if not archive.is_file() or digest(archive) != package["checksum"]:
                raise ValueError(f"Cargo.lock archive checksum mismatch: {identity}")
            archive_files, cargo = verified_archive(archive, identity)
            declared_license = cargo.get("license")
            declared_license_file = cargo.get("license-file")
            if not declared_license and not declared_license_file:
                raise ValueError(f"missing license declaration: {identity}")
            files = notice_files(set(archive_files), declared_license_file)
            vcs_bytes = archive_files.get(PurePosixPath(".cargo_vcs_info.json"))
            vcs = json.loads(vcs_bytes.decode("utf-8")) if vcs_bytes else None
            copied = []
            destination = temporary / "crates" / identity
            if files:
                for relative in files:
                    target = destination / "crate" / relative
                    target.parent.mkdir(parents=True, exist_ok=True)
                    target.write_bytes(archive_files[relative])
                    copied.append({
                        "bundle_path": target.relative_to(temporary).as_posix(),
                        "origin": "verified-crate-archive",
                        "source_path": relative.as_posix(),
                        "sha256": digest(target),
                    })
            else:
                fallback = FALLBACKS.get((name, version))
                if fallback is None or vcs is None:
                    raise ValueError(f"unresolved license evidence gap: {identity}")
                commit = fallback["commit"]
                if vcs.get("git", {}).get("sha1") != commit:
                    raise ValueError(f"fallback commit does not match crate VCS: {identity}")
                official = repositories[fallback["repository"]]
                if git(["rev-parse", f"{commit}^{{commit}}"], official) != commit:
                    raise ValueError(f"official fallback commit unavailable: {identity}")
                entries = git(["ls-tree", commit], official).splitlines()
                parsed = []
                for entry in entries:
                    match = re.fullmatch(
                        r"(100644|100755) blob [0-9a-f]{40}\t([^\n]+)", entry)
                    if match and Path(match.group(2)).name.lower().startswith(NOTICE_PREFIXES):
                        parsed.append(match.group(2))
                names = sorted(parsed)
                if not names:
                    raise ValueError(f"official fallback has no notice text: {identity}")
                for item in names:
                    if "/" in item or not re.fullmatch(r"[A-Za-z0-9._+-]+", item):
                        raise ValueError("fallback notice path refused")
                    target = destination / "official-workspace" / item
                    target.parent.mkdir(parents=True, exist_ok=True)
                    target.write_bytes(git(["show", f"{commit}:{item}"], official, binary=True))
                    copied.append({
                        "bundle_path": target.relative_to(temporary).as_posix(),
                        "origin": REPOSITORIES[fallback["repository"]],
                        "source_commit": commit,
                        "source_path": item,
                        "sha256": digest(target),
                    })
            records.append({
                "name": name,
                "version": version,
                "registry": package["source"],
                "crate_sha256": package["checksum"],
                "declared_license": declared_license,
                "declared_license_file": declared_license_file,
                "crate_vcs": vcs,
                "notice_files": copied,
            })
        index = {
            "schema": 1,
            "cargo_lock_sha256": lock_sha256,
            "registry_package_count": len(records),
            "packages": records,
            "scope": "exact locked registry package license and notice texts",
        }
        (temporary / "NOTICE_INDEX.json").write_text(
            json.dumps(index, sort_keys=True, indent=2) + "\n")
        (temporary / "CARGO_LOCK_SHA256").write_text(f"{lock_sha256}  Cargo.lock\n")
        rows = []
        for path in sorted(temporary.rglob("*")):
            if path.is_symlink():
                raise ValueError("notice bundle symlink refused")
            if path.is_file() and path.name != "SHA256SUMS":
                rows.append(f"{digest(path)}  {path.relative_to(temporary).as_posix()}\n")
        (temporary / "SHA256SUMS").write_text("".join(rows))
        temporary.chmod(0o755)
        for path in temporary.rglob("*"):
            path.chmod(0o755 if path.is_dir() else 0o644)
        temporary.rename(output)
    finally:
        if temporary.exists():
            shutil.rmtree(temporary)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repository", type=Path, required=True)
    parser.add_argument("--cargo-home", type=Path, required=True)
    parser.add_argument("--official-repository", action="append", default=[])
    parser.add_argument("--output", type=Path, required=True)
    assemble(parser.parse_args())


if __name__ == "__main__":
    main()
