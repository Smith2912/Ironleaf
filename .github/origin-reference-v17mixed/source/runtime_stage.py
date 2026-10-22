"""Original pinned-artifact stager. Source proposal; never launches a JVM.

The capture owner must admit the exact worker, filesystem budget and common
deadline before calling stage(). No installed rejected Java path is inspected.
"""
from __future__ import annotations

from contextlib import contextmanager
import gzip
import hashlib
import math
import os
from pathlib import Path, PurePosixPath
import stat
import signal
import tarfile
import time
import urllib.parse
import urllib.request

MIB = 1024 * 1024
ARCHIVE_CAP = 64 * MIB
RUNTIME_CAP = 192 * MIB
# Exact declared regular payload of the SHA-bound JRE, measured without extraction.
RUNTIME_DATA_CAP = 199841004
TAR_STREAM_CAP = 194 * MIB
MEMBER_CAP = 4096
JRE_NAME = "jdk-25.0.4.1+1-jre"
JRE_URL = ("https://github.com/adoptium/temurin25-binaries/releases/download/"
           "jdk-25.0.4.1%2B1/OpenJDK25U-jre_x64_linux_hotspot_25.0.4.1_1.tar.gz")
JRE_BYTES = 61718288
JRE_SHA256 = "1731a34baadec5479258ea0202e4d5d865d2efeee60cb0c7d7eb056fe96ca219"
JAR_URL = ("https://piston-data.mojang.com/v1/objects/"
           "33680f5f2ac32864d6d7cf5e56a705fdb3e05f4c/server.jar")
JAR_BYTES = 62294556
JAR_SHA256 = "d052f14d7a173734fba553711e5b570162e2f2a313267ee31a21b975a679be64"
JAR_SHA1 = "33680f5f2ac32864d6d7cf5e56a705fdb3e05f4c"


class Refused(RuntimeError):
    pass


def require(condition, reason):
    if not condition:
        raise Refused(reason)


def tick(deadline):
    require(isinstance(deadline, (int, float)) and not isinstance(deadline, bool)
            and math.isfinite(deadline) and time.monotonic() < deadline,
            "finite_common_work_deadline")


@contextmanager
def hard_deadline(deadline):
    tick(deadline)
    remaining = deadline - time.monotonic()
    require(0 < remaining <= 280 and signal.getitimer(signal.ITIMER_REAL) == (0.0, 0.0),
            "inactive_main_thread_watchdog_and_bounded_common_deadline_required")
    previous = signal.getsignal(signal.SIGALRM)

    def expired(signum, frame):
        raise Refused("common_work_deadline_watchdog")

    # signal.signal refuses non-main-thread calls; there is no thread fallback.
    signal.signal(signal.SIGALRM, expired)
    try:
        signal.setitimer(signal.ITIMER_REAL, max(0.000001, deadline - time.monotonic()))
        yield
        tick(deadline)
    finally:
        signal.setitimer(signal.ITIMER_REAL, 0)
        signal.signal(signal.SIGALRM, previous)


def ordinary_directory(path):
    require(os.name == "posix" and path.is_absolute(), "Linux_absolute_root_required")
    require(".." not in path.parts and "." not in path.parts, "normalized_root_required")
    for component in reversed([path, *path.parents]):
        before = component.lstat()
        require(stat.S_ISDIR(before.st_mode) and not stat.S_ISLNK(before.st_mode),
                "ordinary_directory_ancestry")
        require(before.st_uid in (0, os.geteuid()) and not before.st_mode & 0o022,
                "ancestor_owner_or_mode")
        descriptor = os.open(component, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
        try:
            after = os.fstat(descriptor)
            require((before.st_dev, before.st_ino) == (after.st_dev, after.st_ino),
                    "directory_identity_changed")
        finally:
            os.close(descriptor)


class OfficialRedirects(urllib.request.HTTPRedirectHandler):
    def __init__(self, permit_release_asset):
        super().__init__()
        self.remaining = 2 if permit_release_asset else 0
        self.permit_release_asset = permit_release_asset

    def redirect_request(self, request, response, code, message, headers, new_url):
        target = urllib.parse.urlsplit(new_url)
        require(self.remaining > 0 and self.permit_release_asset
                and target.scheme == "https" and target.hostname == "release-assets.githubusercontent.com"
                and target.port in (None, 443) and not target.username and not target.password,
                "non_official_or_excess_redirect")
        self.remaining -= 1
        return super().redirect_request(request, response, code, message, headers, new_url)


def download_once(url, path, size, expected_sha256, deadline, permit_release_asset=False):
    """One bounded request chain, exclusive local file, no environment proxy/auth."""
    tick(deadline)
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}),
                                        OfficialRedirects(permit_release_asset))
    request = urllib.request.Request(url, headers={"User-Agent": "Ironleaf-reference-stage/1.0",
                                                  "Accept-Encoding": "identity"})
    hashes = (hashlib.sha256(), hashlib.sha1())
    received = 0
    descriptor = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600)
    with os.fdopen(descriptor, "wb", buffering=0) as output:
        with opener.open(request, timeout=min(10, max(0.01, deadline - time.monotonic()))) as response:
            require(response.status == 200, "artifact_HTTP_status")
            require(response.headers.get("Content-Encoding", "identity") == "identity", "encoded_HTTP_body")
            length = response.headers.get("Content-Length")
            require(length is not None and length.isascii() and length.isdecimal()
                    and int(length) == size, "artifact_declared_length")
            while True:
                tick(deadline)
                block = response.read(min(65536, size - received + 1))
                if not block:
                    break
                received += len(block)
                require(received <= size, "artifact_byte_cap")
                require(output.write(block) == len(block), "short_artifact_write")
                for digest in hashes:
                    digest.update(block)
            require(received == size and hashes[0].hexdigest() == expected_sha256,
                    "artifact_exact_identity")
        identity = os.fstat(output.fileno())
        require(identity.st_size == size and identity.st_nlink == 1, "artifact_file_identity")
    return {"bytes": received, "sha256": hashes[0].hexdigest(), "sha1": hashes[1].hexdigest(),
            "device": identity.st_dev, "inode": identity.st_ino,
            "allocated_bytes": identity.st_blocks * 512}


def member_name(text):
    require(isinstance(text, str) and text and len(text.encode("utf-8")) <= 1024,
            "tar_name_bound")
    require(not text.startswith("/") and "\\" not in text and "\x00" not in text,
            "tar_absolute_or_non_posix_name")
    parts = text.rstrip("/").split("/")
    require(parts[0] == JRE_NAME and all(part not in ("", ".", "..") for part in parts),
            "tar_member_scope")
    return "/".join(parts)


@contextmanager
def verified_archive(path, identity, deadline):
    descriptor = os.open(path, os.O_RDONLY | os.O_NOFOLLOW)
    with os.fdopen(descriptor, "rb", buffering=0) as source:
        def verify():
            value = os.fstat(source.fileno())
            current = path.lstat()
            require(stat.S_ISREG(value.st_mode) and value.st_uid == os.geteuid()
                    and value.st_nlink == 1 and value.st_mode & 0o777 == 0o400
                    and value.st_size == JRE_BYTES and value.st_blocks * 512 <= ARCHIVE_CAP
                    and (value.st_dev, value.st_ino) == (identity["device"], identity["inode"])
                    and (current.st_dev, current.st_ino) == (value.st_dev, value.st_ino),
                    "archive_ordinary_identity_bookend")
            source.seek(0)
            digest = hashlib.sha256()
            while True:
                tick(deadline)
                block = source.read(65536)
                if not block:
                    break
                digest.update(block)
            require(digest.hexdigest() == JRE_SHA256, "archive_SHA256_bookend")
            source.seek(0)
        verify()
        try:
            yield source
        finally:
            verify()


def link_target(name, target):
    require(target and len(target.encode("utf-8")) <= 1024 and not target.startswith("/")
            and "\\" not in target and "\x00" not in target, "tar_link_target")
    parts = name.split("/")[:-1]
    for part in target.split("/"):
        if part == "..":
            require(len(parts) > 1, "tar_link_escape")
            parts.pop()
        elif part not in ("", "."):
            parts.append(part)
    require(parts and parts[0] == JRE_NAME, "tar_link_scope")
    return "/".join(parts)


def scan_archive(archive, identity, deadline, emit=None):
    """Two bounded streaming passes; no tarfile extraction or PAX/GNU handlers."""
    records = []
    seen = set()
    data_bytes = stream_bytes = 0
    with verified_archive(archive, identity, deadline) as raw, gzip.GzipFile(fileobj=raw, mode="rb") as stream:
        def read_exact(size):
            nonlocal stream_bytes
            tick(deadline)
            require(0 <= size <= 65536 and stream_bytes + size <= TAR_STREAM_CAP,
                    "decompressed_tar_cap")
            value = stream.read(size)
            require(len(value) == size, "truncated_tar")
            stream_bytes += size
            return value

        while True:
            header = read_exact(512)
            if header == bytes(512):
                require(read_exact(512) == bytes(512), "tar_end_markers")
                while True:
                    tick(deadline)
                    tail = stream.read(65536)
                    stream_bytes += len(tail)
                    require(stream_bytes <= TAR_STREAM_CAP and not any(tail), "tar_trailing_data")
                    if not tail:
                        break
                break
            require(len(records) < MEMBER_CAP, "tar_member_count")
            member = tarfile.TarInfo.frombuf(header, encoding="utf-8", errors="strict")
            name = member_name(member.name)
            require(name not in seen and not member.mode & 0o7000, "duplicate_or_privileged_tar_member")
            seen.add(name)
            require(member.type in (tarfile.REGTYPE, tarfile.AREGTYPE, tarfile.DIRTYPE, tarfile.SYMTYPE),
                    "unsupported_tar_member_type")
            require(member.size >= 0 and (member.isreg() or member.size == 0), "tar_member_size")
            require(not member.isreg() or member.size <= 188 * MIB,
                    "runtime_member_data_cap")
            data_bytes += member.size
            require(data_bytes <= RUNTIME_DATA_CAP, "runtime_declared_data_cap")
            record = {"name": name, "kind": "file" if member.isreg() else "directory" if member.isdir() else "symlink",
                      "bytes": member.size, "executable": bool(member.mode & 0o111)}
            if member.issym():
                record["target"] = member.linkname
                record["resolved_target"] = link_target(name, member.linkname)
            sink = emit(record) if emit is not None else None
            digest = hashlib.sha256()
            try:
                remaining = member.size
                while remaining:
                    block = read_exact(min(65536, remaining))
                    digest.update(block)
                    if sink is not None:
                        require(sink.write(block) == len(block), "short_runtime_write")
                    remaining -= len(block)
                if sink is not None:
                    sink.flush()
                if member.isreg():
                    record["sha256"] = digest.hexdigest()
                padding = (-member.size) % 512
                if padding:
                    require(not any(read_exact(padding)), "tar_nonzero_padding")
            finally:
                if sink is not None:
                    sink.close()
            records.append(record)
    # Bind this measured total only to the original artifact, retaining generic
    # small-archive test seams that deliberately substitute their own pins.
    if (identity.get("bytes"), identity.get("sha256")) == (
            61718288, "1731a34baadec5479258ea0202e4d5d865d2efeee60cb0c7d7eb056fe96ca219"):
        require(data_bytes == RUNTIME_DATA_CAP, "pinned_runtime_declared_total")
    by_name = {record["name"]: record for record in records}
    for record in records:
        for parent in PurePosixPath(record["name"]).parents:
            if str(parent) == ".":
                continue
            require(str(parent) in by_name and by_name[str(parent)]["kind"] == "directory",
                    "tar_missing_or_linked_parent")
        if record["kind"] == "symlink":
            target = by_name.get(record["resolved_target"])
            require(target is not None and target["kind"] in ("file", "directory"),
                    "tar_link_chain_or_absent_target")
    return records


def physical_tree(root, deadline):
    total = count = 0

    def walk_error(error):
        raise Refused("runtime_tree_walk_failed") from error

    for directory, subdirs, files in os.walk(root, followlinks=False, onerror=walk_error):
        tick(deadline)
        for name in [None, *files, *(value for value in subdirs if (Path(directory) / value).is_symlink())]:
            value = (Path(directory) if name is None else Path(directory) / name).lstat()
            require(stat.S_ISREG(value.st_mode) or stat.S_ISDIR(value.st_mode) or stat.S_ISLNK(value.st_mode),
                    "runtime_special_file")
            count += 1
            total += value.st_blocks * 512
            require(count <= MEMBER_CAP + 1 and total <= RUNTIME_CAP, "runtime_allocated_cap")
    return total


def verify_jar(path, identity, deadline):
    descriptor = os.open(path, os.O_RDONLY | os.O_NOFOLLOW)
    with os.fdopen(descriptor, "rb", buffering=0) as source:
        before = os.fstat(source.fileno())
        require(stat.S_ISREG(before.st_mode) and before.st_uid == os.geteuid()
                and before.st_nlink == 1 and before.st_mode & 0o777 == 0o400
                and before.st_size == JAR_BYTES and before.st_blocks * 512 <= 64 * MIB
                and (before.st_dev, before.st_ino) == (identity["device"], identity["inode"]),
                "jar_ordinary_identity_bookend")
        hashes = (hashlib.sha256(), hashlib.sha1())
        while True:
            tick(deadline)
            block = source.read(65536)
            if not block:
                break
            for digest in hashes:
                digest.update(block)
        after = os.fstat(source.fileno())
        leaf = path.lstat()
        stable = ("st_dev", "st_ino", "st_mode", "st_uid", "st_gid", "st_nlink",
                  "st_size", "st_mtime_ns", "st_ctime_ns")
        require(all(getattr(before, key) == getattr(after, key) for key in stable)
                and (leaf.st_dev, leaf.st_ino) == (before.st_dev, before.st_ino)
                and hashes[0].hexdigest() == JAR_SHA256 and hashes[1].hexdigest() == JAR_SHA1,
                "jar_final_identity_or_hash_bookend")


def _stage(root: Path, common_work_deadline: float):
    """No CLI/automatic call. Owner supplies an existing empty private root and
    the unchanged outer worker's absolute monotonic work deadline.

    Failures preserve partial owned files. No retry, removal, executable probe,
    package install, image pull or invocation is performed here.
    """
    tick(common_work_deadline)
    ordinary_directory(root)
    require(root.lstat().st_uid == os.geteuid() and root.lstat().st_mode & 0o777 == 0o700,
            "private_owned_staging_root")
    require(not any(root.iterdir()), "fresh_staging_root_required")
    archive = root / "temurin25-jre.tar.gz"
    archive_identity = download_once(JRE_URL, archive, JRE_BYTES, JRE_SHA256,
                                     common_work_deadline, True)
    require(archive_identity["allocated_bytes"] <= ARCHIVE_CAP, "archive_allocated_cap")
    os.chmod(archive, 0o400, follow_symlinks=False)
    expected = scan_archive(archive, archive_identity, common_work_deadline)
    runtime = root / "runtime"
    runtime.mkdir(mode=0o700)

    def emit(record):
        path = runtime.joinpath(*record["name"].split("/"))
        if record["kind"] == "directory":
            path.mkdir(mode=0o700)
        elif record["kind"] == "file":
            require(path.parent.is_dir() and not path.parent.is_symlink(), "runtime_parent")
            fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW,
                         0o500 if record["executable"] else 0o400)
            return os.fdopen(fd, "wb", buffering=0)
        return None

    actual = scan_archive(archive, archive_identity, common_work_deadline, emit)
    require(actual == expected, "archive_two_pass_difference")
    for record in expected:
        if record["kind"] == "symlink":
            path = runtime.joinpath(*record["name"].split("/"))
            os.symlink(record["target"], path)
    allocated = physical_tree(runtime, common_work_deadline)
    ordinary_directory(runtime / JRE_NAME / "bin")
    java = runtime / JRE_NAME / "bin/java"
    require(stat.S_ISREG(java.lstat().st_mode) and java.lstat().st_mode & 0o100,
            "staged_java_ordinary_executable")
    release = runtime / JRE_NAME / "release"
    require(stat.S_ISREG(release.lstat().st_mode) and release.stat().st_size <= 16384,
            "runtime_release_metadata")
    release_bytes = release.read_bytes()
    require(b'JAVA_VERSION="25.0.4.1"' in release_bytes, "runtime_release_version")
    jar = root / "server.jar"
    jar_identity = download_once(JAR_URL, jar, JAR_BYTES, JAR_SHA256, common_work_deadline)
    require(jar_identity["sha1"] == JAR_SHA1 and jar_identity["allocated_bytes"] <= 64 * MIB,
            "Mojang_jar_identity_or_allocated_cap")
    os.chmod(jar, 0o400, follow_symlinks=False)
    verify_jar(jar, jar_identity, common_work_deadline)
    tick(common_work_deadline)
    return {"schema": "ironleaf-pinned-runtime-stage-v1", "archive": archive_identity,
            "jar": jar_identity, "runtime_allocated_bytes": allocated, "members": expected,
            "release_sha256": hashlib.sha256(release_bytes).hexdigest(),
            "installed_rejected_JDK_read": False, "runtime_invoked": False,
            "ELF_dependency_closure_qualified": False, "runtime_admitted": False,
            "common_work_deadline_remaining_seconds": common_work_deadline - time.monotonic()}


def stage(root: Path, common_work_deadline: float):
    """Requires Linux main thread and an inactive SIGALRM timer. No automatic call."""
    with hard_deadline(common_work_deadline):
        return _stage(root, common_work_deadline)
