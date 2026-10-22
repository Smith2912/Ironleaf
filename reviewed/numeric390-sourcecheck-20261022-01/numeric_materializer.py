"""Finite classpath adapter; source-only, no process or network operations.

Production paths are fixed. Private core parameters exist only for bounded
synthetic ZIP/filesystem tests; production admission never accepts them.
"""
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import stat
import zipfile

import numeric_config as config


def _rows(stage, rows):
    stage.require(type(rows) is list and 1 <= len(rows) <= 40, "finite_classpath_rows")
    seen = set()
    for index, row in enumerate(rows):
        name = row["source_member"]
        stage.require(type(name) is str and len(name) <= 240
                      and name.startswith(("META-INF/versions/", "META-INF/libraries/"))
                      and "\\" not in name and "\x00" not in name
                      and all(part not in ("", ".", "..") for part in name.split("/"))
                      and not PurePosixPath(name).is_absolute() and name.endswith(".jar")
                      and re.fullmatch(r"[A-Za-z0-9_./+\-]+", name)
                      and name not in seen, "safe_unique_allowlisted_jar_path")
        seen.add(name)
        stage.require(row["output_name"] == f"{index:03d}.jar"
                      and type(row["bytes"]) is int and 0 < row["bytes"] <= 64 * 1048576
                      and type(row["sha256"]) is str
                      and re.fullmatch(r"[0-9a-f]{64}", row["sha256"]), "flat_finite_payload_row")
    stage.require(sum(row["bytes"] for row in rows) <= 112 * 1048576, "finite_payload_total")


def _write_all(stage, fd, data):
    view = memoryview(data)
    while view:
        written = os.write(fd, view)
        stage.require(type(written) is int and 0 < written <= len(view), "classpath_output_progress")
        view = view[written:]


def _file(stage, path, expected, deadline):
    stage.tick(deadline)
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW)
    with os.fdopen(fd, "rb") as source:
        before = os.fstat(source.fileno())
        stage.require(stat.S_ISREG(before.st_mode) and before.st_uid == os.geteuid()
                      and before.st_nlink == 1 and stat.S_IMODE(before.st_mode) == 0o400
                      and before.st_size == expected["bytes"], "ordinary_readonly_classpath_file")
        digest, count = hashlib.sha256(), 0
        while True:
            stage.tick(deadline)
            block = source.read(65536)
            if not block:
                break
            count += len(block)
            stage.require(count <= expected["bytes"], "classpath_read_bound")
            digest.update(block)
        after, leaf = os.fstat(source.fileno()), path.lstat()
        identity = lambda s: (s.st_dev, s.st_ino, s.st_mode, s.st_uid, s.st_gid,
                              s.st_nlink, s.st_size, s.st_mtime_ns, s.st_ctime_ns)
        stage.require(identity(before) == identity(after) == identity(leaf)
                      and count == expected["bytes"] and digest.hexdigest() == expected["sha256"],
                      "classpath_hash_identity_bookends")
        return {"path": str(path), "bytes": count, "sha256": digest.hexdigest(),
                "allocated_bytes": after.st_blocks * 512, "device": after.st_dev, "inode": after.st_ino}


def _write_members(stage, jar, destination, rows, world, deadline):
    stage.tick(deadline)
    _rows(stage, rows)
    stage.ordinary_directory(world)
    stage.ordinary_directory(jar.parent)
    stage.require(destination.parent == world and destination.name == "classpath", "owned_flat_destination")
    destination.mkdir(mode=0o700)
    stage.ordinary_directory(destination)
    descriptor = os.open(jar, os.O_RDONLY | os.O_NOFOLLOW)
    with os.fdopen(descriptor, "rb") as source:
        before = os.fstat(source.fileno())
        stage.require(stat.S_ISREG(before.st_mode) and before.st_nlink == 1, "ordinary_outer_zip")
        with zipfile.ZipFile(source) as archive:
            names = archive.namelist()
            stage.require(len(names) <= 256, "finite_outer_zip_directory")
            for row in rows:
                stage.tick(deadline)
                stage.require(names.count(row["source_member"]) == 1, "unique_zip_member")
                member = archive.getinfo(row["source_member"])
                kind = stat.S_IFMT(member.external_attr >> 16)
                stage.require(not member.is_dir() and kind in (0, stat.S_IFREG)
                              and not member.flag_bits & 1 and member.file_size == row["bytes"],
                              "ordinary_exact_zip_member")
                target = destination / row["output_name"]
                fd = os.open(target, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o400)
                with os.fdopen(fd, "wb", buffering=0) as sink, archive.open(member) as payload:
                    count, digest = 0, hashlib.sha256()
                    while True:
                        stage.tick(deadline)
                        block = payload.read(65536)
                        if not block:
                            break
                        count += len(block)
                        stage.require(count <= row["bytes"], "declared_zip_payload_bound")
                        _write_all(stage, sink.fileno(), block)
                        digest.update(block)
                    stage.require(count == row["bytes"] and digest.hexdigest() == row["sha256"],
                                  "complete_member_size_hash")
                _file(stage, target, row, deadline)
                stage.require(stage.physical_tree(world, deadline) <= 112 * 1048576,
                              "unchanged112MiB_world_partition")
        after, leaf = os.fstat(source.fileno()), jar.lstat()
        identity = lambda s: (s.st_dev, s.st_ino, s.st_size, s.st_mtime_ns, s.st_ctime_ns)
        stage.require(identity(before) == identity(after) == identity(leaf), "outer_zip_identity_bookends")


def _plan(stage):
    stage.require(hashlib.sha256(config.CLASSPATH_RAW).hexdigest() == config.CLASSPATH_SHA,
                  "exact_numeric_classpath_manifest")
    plan = json.loads(config.CLASSPATH_RAW)
    _rows(stage, plan["entries"])
    stage.require(len(plan["entries"]) == 40
                  and sum(row["bytes"] for row in plan["entries"]) == 69553564,
                  "fixed40_classpath_payload")
    return plan


def materialize(stage, fresh_jar_identity, deadline):
    stage.require(os.name == "posix" and hasattr(os, "O_NOFOLLOW"), "qualified_POSIX_route_only")
    plan = _plan(stage)
    jar, world = Path("/reference-artifact/server.jar"), Path("/world")
    stage.verify_jar(jar, fresh_jar_identity, deadline)
    _write_members(stage, jar, world / "classpath", plan["entries"], world, deadline)
    stage.verify_jar(jar, fresh_jar_identity, deadline)
    return verify(stage, deadline)


def verify(stage, deadline):
    plan = _plan(stage)
    destination = Path("/world/classpath")
    stage.ordinary_directory(destination)
    stage.require({p.name for p in destination.iterdir()} == {r["output_name"] for r in plan["entries"]},
                  "exact40_materialized_files")
    result = [_file(stage, destination / row["output_name"], row, deadline) for row in plan["entries"]]
    stage.require(stage.physical_tree(Path("/world"), deadline) <= 112 * 1048576, "world_allocation_bookend")
    return result

import time,math
MIB=1048576
MEMBER_CAP=4096
RUNTIME_CAP=192*MIB
JAR_BYTES=62294556
JAR_SHA256="d052f14d7a173734fba553711e5b570162e2f2a313267ee31a21b975a679be64"
JAR_SHA1="33680f5f2ac32864d6d7cf5e56a705fdb3e05f4c"
class Refused(RuntimeError):
    pass


def require(condition, reason):
    if not condition:
        raise Refused(reason)


def tick(deadline):
    require(isinstance(deadline, (int, float)) and not isinstance(deadline, bool)
            and math.isfinite(deadline) and time.monotonic() < deadline,
            "finite_common_work_deadline")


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

