"""Original networkless receiver for the three separately capped artifact volumes.
Only this entry is used by the candidate stage container. The reviewed v1 HTTP
stager is retained as historical source; its download entry is never called here.
"""
import hashlib
import json
import os
from pathlib import Path
import signal
import stat
import sys
import time

import runtime_stage as checks


def receive(source, path, size, expected_sha256, deadline):
    hashes = (hashlib.sha256(), hashlib.sha1())
    received = 0
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600)
    with os.fdopen(fd, "wb", buffering=0) as output:
        while received < size:
            checks.tick(deadline)
            block = source.read(min(65536, size - received))
            checks.require(block, "artifact_stream_truncated")
            received += len(block)
            checks.require(received <= size and output.write(block) == len(block), "artifact_stream_write")
            for digest in hashes:
                digest.update(block)
        checks.require(hashes[0].hexdigest() == expected_sha256, "artifact_stream_SHA256")
        value = os.fstat(output.fileno())
        checks.require(value.st_size == size and value.st_nlink == 1
                       and value.st_blocks * 512 <= 64 * checks.MIB, "artifact_stream_allocated_cap")
    os.chmod(path, 0o400, follow_symlinks=False)
    return {"bytes": received, "sha256": hashes[0].hexdigest(), "sha1": hashes[1].hexdigest(),
            "device": value.st_dev, "inode": value.st_ino, "allocated_bytes": value.st_blocks * 512}


def private_empty_root(root):
    checks.ordinary_directory(root)
    value = root.lstat()
    checks.require(value.st_uid == os.geteuid() and value.st_mode & 0o777 == 0o700
                   and not any(root.iterdir()), "fresh_private_volume_root")


def receive_artifacts(source, common_work_deadline):
    """Caller owns the absolute watchdog. stdin contains JRE bytes, JAR bytes,
    then exactly one NUL marker; later EXIT is a distinct bounded control frame.
    """
    roots = [Path("/staging") / name for name in ("archive", "runtime", "jar")]
    for root, capacity in zip(roots, (64, 192, 64)):
        checks.tick(common_work_deadline)
        private_empty_root(root)
        filesystem = os.statvfs(root)
        checks.require(filesystem.f_blocks * filesystem.f_frsize == capacity * checks.MIB,
                       "actual_artifact_tmpfs_capacity")
    archive_root, runtime, jar_root = roots
    archive = archive_root / "temurin25-jre.tar.gz"
    archive_identity = receive(source, archive, checks.JRE_BYTES, checks.JRE_SHA256, common_work_deadline)
    expected = checks.scan_archive(archive, archive_identity, common_work_deadline)

    def emit(record):
        path = runtime.joinpath(*record["name"].split("/"))
        if record["kind"] == "directory":
            path.mkdir(mode=0o700)
        elif record["kind"] == "file":
            checks.require(path.parent.is_dir() and not path.parent.is_symlink(), "runtime_parent")
            fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW,
                         0o500 if record["executable"] else 0o400)
            return os.fdopen(fd, "wb", buffering=0)
        return None

    actual = checks.scan_archive(archive, archive_identity, common_work_deadline, emit)
    checks.require(actual == expected, "archive_two_pass_difference")
    for record in expected:
        if record["kind"] == "symlink":
            os.symlink(record["target"], runtime.joinpath(*record["name"].split("/")))
    allocated = checks.physical_tree(runtime, common_work_deadline)
    java = runtime / checks.JRE_NAME / "bin/java"
    checks.ordinary_directory(java.parent)
    checks.require(stat.S_ISREG(java.lstat().st_mode) and java.lstat().st_mode & 0o100,
                   "staged_ordinary_java")
    release = runtime / checks.JRE_NAME / "release"
    checks.require(stat.S_ISREG(release.lstat().st_mode) and release.stat().st_size <= 16384,
                   "runtime_release_metadata")
    release_bytes = release.read_bytes()
    checks.require(b'JAVA_VERSION="25.0.4.1"' in release_bytes, "runtime_release_version")
    jar = jar_root / "server.jar"
    jar_identity = receive(source, jar, checks.JAR_BYTES, checks.JAR_SHA256, common_work_deadline)
    checks.require(jar_identity["sha1"] == checks.JAR_SHA1, "Mojang_SHA1")
    checks.verify_jar(jar, jar_identity, common_work_deadline)
    checks.require(source.read(1) == b"\x00", "artifact_stream_end_marker")
    checks.tick(common_work_deadline)
    return {"schema": "ironleaf-networkless-artifact-stage-v2", "archive": archive_identity,
            "jar": jar_identity, "runtime_allocated_bytes": allocated, "members": expected,
            "release_sha256": hashlib.sha256(release_bytes).hexdigest(),
            "runtime_invoked": False, "ELF_dependency_closure_qualified": False,
            "runtime_admitted": False, "network_used_in_container": False}


def run_stage(common_work_deadline):
    """Only a separately admitted sealed capsule may call this main-thread entry.
    Retains the volume mounts while waiting for the exact host's EXIT frame.
    No child or writer is created after stage_ready; parent proves process exit
    before Java admission in the other container.
    """
    with checks.hard_deadline(common_work_deadline):
        report = receive_artifacts(sys.stdin.buffer, common_work_deadline)
        encoded = json.dumps({"event": "stage_ready", "report": report},
                             sort_keys=True, separators=(",", ":")).encode()
        checks.require(len(encoded) <= 1024 * 1024, "stage_receipt_byte_cap")
        sys.stdout.buffer.write(encoded + b"\n")
        sys.stdout.buffer.flush()
        checks.require(sys.stdin.buffer.read(5) == b"EXIT\n", "stage_exit_frame")
        checks.tick(common_work_deadline)
    return 0
