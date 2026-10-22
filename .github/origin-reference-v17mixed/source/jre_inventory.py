"""Source-only staged-JRE inventory and strict static dependency classification.

No ELF is executed and no host loader search occurs. The caller owns the
unchanged absolute watchdog, sealed source loading, archive authentication and
mount-list proof. Classification is strict by default. The one optional pinned
launcher context records a vendor bootstrap assumption, not observed load order,
general dlopen support or ABI qualification. No launch environment is changed.
"""
from __future__ import annotations

from contextlib import contextmanager
import hashlib
import json
import math
import os
from pathlib import Path
import re
import stat
import time

from elf_inventory import ElfError, parse_elf_reader, validate_amd64_plt_metadata


MIB = 1024 * 1024
MAX_ENTRIES = 4096
# Retain the existing per-file bound for non-ELF data such as the module image.
# The aggregate allowance is the exact measured payload of the SHA-bound JRE;
# ELF parsing, reads and the physical allocation limit remain separately bounded.
MAX_FILE_BYTES = 188 * MIB
MAX_ELF_BYTES = 64 * MIB
MAX_FILE_PAYLOAD_BYTES = 199841004
MAX_ALLOCATED_BYTES = 192 * MIB
MAX_READ_BYTES = 512 * MIB
MAX_READ_WINDOW = MIB
MAX_MANIFEST_BYTES = MIB
MAX_EDGES = 4096
MAX_PATH_BYTES = 1024
MAX_DEPTH = 64
JRE_NAME = "jdk-25.0.4.1+1-jre"
JRE_ARCHIVE_SHA256 = "1731a34baadec5479258ea0202e4d5d865d2efeee60cb0c7d7eb056fe96ca219"
SCHEMA = "ironleaf-staged-jre-inventory-v3"
# Original finite policy derived from the authenticated JRE metadata observation.
# The matching OpenJDK25u version tag describes full-path/global JVM loading before
# JVM initialization; it does not prove Temurin source/binary equivalence. Every
# row (including jvm.cfg, links and non-ELF files) must match this observed tree.
_BOOTSTRAP_TREE_SHA256 = "b73cecde9e20e638e36a29b4edc48be8338670d51aacf1eac4a972d58d8bb615"
_BOOTSTRAP_FILES = {
    "bin/java": "97f98bc2e9d0c728b5462d702b0fa7387c2db7b458498bf04318aec4d7ba05cd",
    "lib/libjli.so": "54a80595a209e5d6c3aa690d0530bfb5f33b6a6bb73645d60f9fe6e963441f8a",
    "lib/server/libjvm.so": "1c0b634b98bdb6906c295127d6c5c13b8813bfe90dddf31d7c3dd524ca2a7005",
}
_BOOTSTRAP_CONSUMERS = (
    "lib/libawt.so", "lib/libfontmanager.so", "lib/libinstrument.so", "lib/libjava.so",
    "lib/libjdwp.so", "lib/libjimage.so", "lib/libmanagement.so", "lib/libmanagement_ext.so",
    "lib/libnet.so", "lib/libprefs.so", "lib/librmi.so", "lib/libverify.so", "lib/libzip.so",
)
_HEX = re.compile(r"[0-9a-f]{64}\Z")
_NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9._+\-]{0,255}\Z")
_COMPONENT = re.compile(r"[A-Za-z0-9._+\-]+\Z")
_ELF_KEYS = {"elf_class", "machine", "byte_order", "elf_type", "interp", "soname",
             "needed", "rpath", "runpath", "unsupported_dynamic_tags", "amd64_plt"}
_QUALIFICATIONS = {"runtime_admitted": False, "loader_order_qualified": False,
                   "symbol_ABI_qualified": False, "dlopen_qualified": False,
                   "provider_provenance_qualified": False}


class InventoryError(ValueError):
    pass


def _require(condition, reason):
    if not condition:
        raise InventoryError(reason)


def _tick(deadline):
    _require(type(deadline) in (int, float) and math.isfinite(deadline)
             and time.monotonic() < deadline, "common_deadline")


def _canonical(value):
    encoder = json.JSONEncoder(sort_keys=True, separators=(",", ":"), ensure_ascii=True,
                               allow_nan=False)
    pieces = []
    total = 0
    for piece in encoder.iterencode(value):
        encoded = piece.encode("ascii")
        total += len(encoded)
        _require(total <= MAX_MANIFEST_BYTES, "manifest_byte_cap")
        pieces.append(encoded)
    return b"".join(pieces)


def _path(value, root_ok=True):
    _require(type(value) is str and 0 < len(value) <= MAX_PATH_BYTES,
             "path_byte_bound")
    try:
        _require(len(value.encode("utf-8")) <= MAX_PATH_BYTES, "path_byte_bound")
    except UnicodeEncodeError as error:
        raise InventoryError("path_encoding") from error
    if value == "." and root_ok:
        return value
    parts = value.split("/")
    _require(len(parts) <= MAX_DEPTH and all(part and part not in (".", "..")
             and "\\" not in part and not any(ord(char) < 32 or ord(char) == 127 for char in part)
             for part in parts), "noncanonical_relative_path")
    return value


def _parent(path):
    return path.rpartition("/")[0] or "."


def _join(directory, name):
    return _path(name if directory == "." else directory + "/" + name)


def _normalize(parts, suffix):
    result = list(parts)
    for part in suffix.split("/"):
        _require(bool(part) and bool(_COMPONENT.fullmatch(part)), "unsafe_relative_target")
        if part == "..":
            _require(bool(result), "relative_target_escapes_root")
            result.pop()
        elif part != ".":
            result.append(part)
    return _path("/".join(result) or ".")


def _link_target(path, target):
    _require(type(target) is str and 0 < len(target) <= MAX_PATH_BYTES
             and not target.startswith("/") and "\\" not in target and "\0" not in target,
             "unsafe_symlink_target")
    try:
        _require(len(target.encode("utf-8")) <= MAX_PATH_BYTES, "unsafe_symlink_target")
    except UnicodeEncodeError as error:
        raise InventoryError("symlink_target_encoding") from error
    parent = _parent(path)
    return _normalize([] if parent == "." else parent.split("/"), target)


def _elf_metadata(value, file_bytes):
    _require(type(value) is dict and set(value) == _ELF_KEYS, "ELF_metadata_shape")
    _require(type(value["elf_class"]) is int and value["elf_class"] == 64
             and type(value["machine"]) is int and value["machine"] == 62
             and value["byte_order"] == "little" and type(value["elf_type"]) is int
             and value["elf_type"] in (2, 3), "ELF_metadata_identity")
    _require(value["interp"] in (None, "/lib64/ld-linux-x86-64.so.2")
             and type(value["unsupported_dynamic_tags"]) is list
             and not value["unsupported_dynamic_tags"], "ELF_metadata_loader_mechanism")
    _require(value["soname"] is None or type(value["soname"]) is str
             and bool(_NAME.fullmatch(value["soname"])), "ELF_metadata_SONAME")
    needed = value["needed"]
    _require(type(needed) is list and len(needed) <= 64
             and all(type(name) is str and _NAME.fullmatch(name) for name in needed)
             and len(set(needed)) == len(needed), "ELF_metadata_NEEDED")
    for key in ("rpath", "runpath"):
        paths = value[key]
        _require(type(paths) is list and len(paths) <= 128
                 and all(type(item) is str and 0 < len(item) <= 256 and item.isascii() for item in paths)
                 and sum(len(item) for item in paths) + max(0, len(paths) - 1) <= 256
                 and len(set(paths)) == len(paths), "ELF_metadata_search_paths")
    # Retain the typed structural certificate in the original metadata object.
    # Validate it against this actual file size; it never becomes a graph edge.
    try:
        validate_amd64_plt_metadata(value["amd64_plt"], file_bytes)
    except ElfError as error:
        raise InventoryError("ELF_AMD64_PLT_metadata: " + str(error)) from error


def _validate_rows(rows):
    _require(type(rows) is list and 1 <= len(rows) <= MAX_ENTRIES, "entry_count_bound")
    by_path = {}
    payload = 0
    for row in rows:
        _require(type(row) is dict and "path" in row and "kind" in row, "entry_shape")
        path = _path(row["path"])
        _require(path not in by_path, "duplicate_entry")
        kind = row["kind"]
        if kind == "directory":
            _require(set(row) == {"path", "kind"}, "directory_shape")
        elif kind == "file":
            _require(set(row) == {"path", "kind", "bytes", "sha256", "executable", "elf"}, "file_shape")
            _require(type(row["bytes"]) is int and 0 <= row["bytes"] <= MAX_FILE_BYTES
                     and type(row["sha256"]) is str and _HEX.fullmatch(row["sha256"])
                     and type(row["executable"]) is bool, "file_bounds_or_identity")
            payload += row["bytes"]
            _require(payload <= MAX_FILE_PAYLOAD_BYTES, "file_payload_cap")
            if row["elf"] is not None:
                _require(row["bytes"] <= MAX_ELF_BYTES, "ELF_file_byte_cap")
                _elf_metadata(row["elf"], row["bytes"])
        elif kind == "symlink":
            _require(set(row) == {"path", "kind", "target", "resolved_target"}, "symlink_shape")
            _require(path != "." and _link_target(path, row["target"]) == row["resolved_target"],
                     "symlink_resolution_disagreement")
        else:
            raise InventoryError("unknown_entry_kind")
        by_path[path] = row
    _require(list(by_path) == sorted(by_path) and by_path.get(".", {}).get("kind") == "directory",
             "ordered_entries_and_root_required")
    for path, row in by_path.items():
        if path != ".":
            _require(by_path.get(_parent(path), {}).get("kind") == "directory", "nonordinary_declared_parent")
        if row["kind"] == "symlink":
            _require(by_path.get(row["resolved_target"], {}).get("kind") in ("file", "directory"),
                     "symlink_chain_or_missing_target")
    _canonical(rows)
    return by_path


def _resolve(path, by_path):
    for _ in range(MAX_DEPTH + 1):
        parts = [] if path == "." else path.split("/")
        for index in range(len(parts)):
            prefix = "/".join(parts[:index + 1])
            row = by_path.get(prefix)
            if row is None:
                return None
            if row["kind"] == "symlink":
                rest = parts[index + 1:]
                target = [] if row["resolved_target"] == "." else row["resolved_target"].split("/")
                path = _path("/".join(target + rest) or ".")
                break
            _require(index == len(parts) - 1 or row["kind"] == "directory", "search_parent_not_directory")
        else:
            return path
    raise InventoryError("symlink_resolution_step_cap")


def pinned_bootstrap_context(rows, archive_sha256):
    """Metadata-only policy for this exact vendor tree and fixed Java launcher.

    Upstream version-tag behavior is an explicit trust assumption. This is not a
    runtime observation or proof of generic load order, symbols, ABI or dlopen.
    """
    by_path = _validate_rows(rows)
    _require(type(archive_sha256) is str and archive_sha256 == JRE_ARCHIVE_SHA256,
             "bootstrap_archive_pin")
    _require(len(rows) == 326 and hashlib.sha256(_canonical(rows)).hexdigest()
             == _BOOTSTRAP_TREE_SHA256, "bootstrap_complete_tree_pin")
    for path, digest in _BOOTSTRAP_FILES.items():
        row = by_path.get(path)
        _require(row is not None and row["kind"] == "file" and row["sha256"] == digest
                 and row["elf"] is not None, "bootstrap_file_pin")
    provider = "lib/server/libjvm.so"
    _require([path for path, row in by_path.items() if row["kind"] == "file"
              and row["elf"] is not None and row["elf"]["soname"] == "libjvm.so"]
             == [provider], "bootstrap_unique_provider")
    _require([path for path, row in by_path.items() if row["kind"] == "file"
              and row["elf"] is not None and "libjvm.so" in row["elf"]["needed"]]
             == list(_BOOTSTRAP_CONSUMERS), "bootstrap_exact_consumer_set")
    return {"schema": "ironleaf-pinned-java25-server-bootstrap-v1",
            "archive_sha256": archive_sha256, "tree_metadata_sha256": _BOOTSTRAP_TREE_SHA256,
            "launcher": "bin/java", "launcher_files": dict(_BOOTSTRAP_FILES),
            "provider": provider, "needed": "libjvm.so", "consumers": list(_BOOTSTRAP_CONSUMERS),
            "assumption": "version-tag-launcher-full-path-RTLD_NOW-plus-RTLD_GLOBAL-before-JVMInit",
            "upstream_tag": "openjdk/jdk25u:jdk-25.0.4.1+1",
            "vendor_source_binary_equivalence_proved": False,
            "runtime_load_order_observed": False}


def classify_dependencies(rows, check_deadline=None, *, bootstrap_context=None):
    """Strict static routes, plus an explicitly requested exact bootstrap policy."""
    _require(check_deadline is None or callable(check_deadline), "deadline_callback_required")
    by_path = _validate_rows(rows)
    if bootstrap_context is not None:
        _require(type(bootstrap_context) is dict and _canonical(bootstrap_context)
                 == _canonical(pinned_bootstrap_context(rows, JRE_ARCHIVE_SHA256)),
                 "bootstrap_context_binding")
    elves = {path: row["elf"] for path, row in by_path.items()
             if row["kind"] == "file" and row["elf"] is not None}
    sonames = {}
    for path, metadata in elves.items():
        if metadata["soname"] is not None:
            sonames.setdefault(metadata["soname"], set()).add(path)
    edges = []
    external = set()
    for consumer, metadata in elves.items():
        if check_deadline:
            check_deadline()
        _require(not (metadata["rpath"] and metadata["runpath"]), "both_RPATH_and_RUNPATH_unsupported")
        search = []
        origin = _parent(consumer)
        for expression in metadata["runpath"] or metadata["rpath"]:
            if expression == "$ORIGIN" or expression.startswith("$ORIGIN/"):
                suffix = expression[len("$ORIGIN"):]
            elif expression == "${ORIGIN}" or expression.startswith("${ORIGIN}/"):
                suffix = expression[len("${ORIGIN}"):]
            else:
                raise InventoryError("non_ORIGIN_search_path")
            expanded = origin if not suffix else _normalize(
                [] if origin == "." else origin.split("/"), suffix[1:])
            directory = _resolve(expanded, by_path)
            _require(directory is not None and by_path[directory]["kind"] == "directory",
                     "search_directory_not_declared_ordinary")
            search.append({"expression": expression, "directory": directory})
        for needed in metadata["needed"]:
            if check_deadline:
                check_deadline()
            _require(len(edges) < MAX_EDGES, "dependency_edge_cap")
            candidates = {}
            for directory in sorted({item["directory"] for item in search}):
                requested = _join(directory, needed)
                provider = _resolve(requested, by_path)
                if provider is not None:
                    _require(provider in elves and elves[provider]["soname"] == needed,
                             "qualified_search_shadow_or_SONAME_mismatch")
                    candidates.setdefault(provider, []).append(requested)
            _require(len(candidates) <= 1, "ambiguous_in_tree_provider")
            provider = next(iter(candidates)) if candidates else None
            bootstrap = (bootstrap_context is not None and consumer in _BOOTSTRAP_CONSUMERS
                         and needed == "libjvm.so")
            if bootstrap:
                _require(provider is None and not candidates, "bootstrap_search_shadow")
                provider = bootstrap_context["provider"]
            _require(provider is not None or needed not in sonames, "in_tree_SONAME_without_qualified_route")
            if provider is None:
                external.add(needed)
            edges.append({"consumer": consumer, "needed": needed, "search": search,
                          "classification": ("jvm-bootstrap" if bootstrap else
                                             "external" if provider is None else "in-tree"),
                          "provider": provider,
                          "requested_path": min(candidates[provider]) if candidates else None})
    graph = {"seeds": sorted(elves), "edges": edges, "external_needed": sorted(external),
             "interpreters": sorted({item["interp"] for item in elves.values() if item["interp"] is not None})}
    if bootstrap_context is not None:
        graph["bootstrap_context"] = json.loads(_canonical(bootstrap_context))
    _canonical(graph)
    return graph


class _Ledger:
    def __init__(self, deadline):
        self.deadline = deadline
        self.entries = self.file_bytes = self.read_bytes = self.allocated = 0

    def tick(self):
        _tick(self.deadline)

    def read(self, reader, size, offset, length):
        self.tick()
        _require(type(offset) is int and type(length) is int and 0 <= length <= MAX_READ_WINDOW
                 and 0 <= offset <= size and length <= size - offset, "read_window_bound")
        _require(self.read_bytes + length <= MAX_READ_BYTES, "inventory_read_cap")
        value = reader(offset, length)
        _require(type(value) is bytes, "nonbytes_file_read")
        self.read_bytes += len(value)
        _require(len(value) == length, "short_file_read")
        self.tick()
        return value

    def observe(self, value, is_file=False):
        self.tick()
        _require(type(value.st_blocks) is int and value.st_blocks >= 0
                 and type(value.st_size) is int and value.st_size >= 0, "invalid_filesystem_byte_accounting")
        self.entries += 1
        self.allocated += value.st_blocks * 512
        self.file_bytes += value.st_size if is_file else 0
        _require(self.entries <= MAX_ENTRIES and self.allocated <= MAX_ALLOCATED_BYTES
                 and self.file_bytes <= MAX_FILE_PAYLOAD_BYTES, "tree_entry_or_byte_cap")

    def report(self):
        return {"entry_count": self.entries, "file_bytes": self.file_bytes,
                "read_bytes": self.read_bytes, "allocated_bytes": self.allocated}


def _hash_and_elf(reader, size, expected_sha256, ledger, elf_parser):
    ledger.tick()
    _require(type(size) is int and 0 <= size <= MAX_FILE_BYTES, "file_byte_cap")
    digest = hashlib.sha256()
    prefix = b""
    for offset in range(0, size, 65536):
        block = ledger.read(reader, size, offset, min(65536, size - offset))
        if offset == 0:
            prefix = block[:4]
        digest.update(block)
    _require(digest.hexdigest() == expected_sha256, "file_SHA256_mismatch")
    if prefix != b"\x7fELF":
        ledger.tick()
        return None
    # Keep this guard outside the parser: an injected qualified-parser seam
    # must not admit a larger ELF than the unchanged64MiB format-reader cap.
    _require(size <= MAX_ELF_BYTES, "ELF_file_byte_cap")
    metadata = elf_parser(lambda offset, length: ledger.read(reader, size, offset, length), size)
    _elf_metadata(metadata, size)
    ledger.tick()
    return metadata


def _identity(value):
    return tuple(getattr(value, name) for name in (
        "st_dev", "st_ino", "st_mode", "st_uid", "st_gid", "st_nlink", "st_size", "st_mtime_ns", "st_ctime_ns"))


def _directory(value):
    _require(stat.S_ISDIR(value.st_mode) and value.st_uid in (0, os.geteuid())
             and not value.st_mode & 0o7022, "unsafe_directory_identity_or_mode")


def _readonly(fd):
    _require(os.fstatvfs(fd).f_flag & os.ST_RDONLY, "readonly_binding_required")


def _open_root(root, ledger):
    _require(os.name == "posix" and isinstance(root, Path) and root.is_absolute()
             and ".." not in root.parts, "Linux_absolute_root_required")
    flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
    fd = os.open("/", flags)
    chain = []
    try:
        value = os.fstat(fd)
        _directory(value)
        chain.append(_identity(value))
        for component in root.parts[1:]:
            ledger.tick()
            before = os.stat(component, dir_fd=fd, follow_symlinks=False)
            _directory(before)
            child = os.open(component, flags, dir_fd=fd)
            try:
                _require(_identity(before) == _identity(os.fstat(child))
                         == _identity(os.stat(component, dir_fd=fd, follow_symlinks=False)),
                         "ancestor_identity_changed")
            except BaseException:
                os.close(child)
                raise
            os.close(fd)
            fd = child
            chain.append(_identity(before))
        _require(stat.S_IMODE(os.fstat(fd).st_mode) == 0o700, "private_runtime_root_mode")
        return fd, chain
    except BaseException:
        os.close(fd)
        raise


@contextmanager
def _root_guard(root, ledger, readonly):
    fd, chain = _open_root(root, ledger)
    try:
        if readonly:
            _readonly(fd)
        yield fd
        final, after_chain = _open_root(root, ledger)
        try:
            _require(chain == after_chain and _identity(os.fstat(fd)) == _identity(os.fstat(final)),
                     "root_or_ancestry_identity_changed")
            if readonly:
                _readonly(fd)
        finally:
            os.close(final)
    finally:
        os.close(fd)


def _scan_tree(root, rows, deadline, readonly, compare_elf, elf_parser):
    by_path = _validate_rows(rows)
    children = {path: [] for path, row in by_path.items() if row["kind"] == "directory"}
    for path in by_path:
        if path != ".":
            children[_parent(path)].append(path.rpartition("/")[2])
    ledger = _Ledger(deadline)
    actual = {}
    identities = {}

    def names_at(fd, path):
        names = []
        with os.scandir(fd) as entries:
            for entry in entries:
                ledger.tick()
                _require(len(names) < MAX_ENTRIES, "directory_entry_cap")
                _path(entry.name, False)
                _require("/" not in entry.name, "directory_entry_name")
                names.append(entry.name)
        _require(sorted(names) == sorted(children[path]), "observed_entry_set_mismatch")
        return sorted(names)

    def walk(fd, path, depth):
        ledger.tick()
        _require(depth <= MAX_DEPTH, "tree_depth_cap")
        before_dir = os.fstat(fd)
        _directory(before_dir)
        _require(stat.S_IMODE(before_dir.st_mode) == 0o700, "runtime_directory_mode")
        if readonly:
            _readonly(fd)
        ledger.observe(before_dir)
        identities[path] = _identity(before_dir)
        names = names_at(fd, path)
        actual[path] = {"path": path, "kind": "directory"}
        for name in sorted(names):
            ledger.tick()
            child_path = _join(path, name)
            expected = by_path[child_path]
            before = os.stat(name, dir_fd=fd, follow_symlinks=False)
            identities[child_path] = _identity(before)
            if expected["kind"] == "symlink":
                _require(stat.S_ISLNK(before.st_mode) and before.st_uid in (0, os.geteuid())
                         and before.st_nlink == 1, "symlink_file_identity")
                target = os.readlink(name, dir_fd=fd)
                _require(target == expected["target"] and _link_target(child_path, target) == expected["resolved_target"]
                         and _identity(before) == _identity(os.stat(name, dir_fd=fd, follow_symlinks=False)),
                         "symlink_identity_or_target_changed")
                ledger.observe(before)
                actual[child_path] = dict(expected)
                continue
            flags = os.O_RDONLY | os.O_NOFOLLOW
            if expected["kind"] == "directory":
                _require(stat.S_ISDIR(before.st_mode), "ordinary_child_directory_required")
                flags |= os.O_DIRECTORY
            else:
                mode = 0o500 if expected["executable"] else 0o400
                _require(stat.S_ISREG(before.st_mode) and before.st_uid in (0, os.geteuid())
                         and before.st_nlink == 1 and stat.S_IMODE(before.st_mode) == mode
                         and before.st_size == expected["bytes"], "ordinary_readonly_file_required")
            child = os.open(name, flags, dir_fd=fd)
            try:
                _require(_identity(before) == _identity(os.fstat(child)), "opened_child_identity_changed")
                if readonly:
                    _readonly(child)
                if expected["kind"] == "directory":
                    walk(child, child_path, depth + 1)
                else:
                    ledger.observe(before, True)
                    metadata = _hash_and_elf(lambda offset, length: os.pread(child, length, offset),
                                             before.st_size, expected["sha256"], ledger, elf_parser)
                    _require(not compare_elf or metadata == expected["elf"], "ELF_manifest_metadata_changed")
                    actual[child_path] = {**expected, "elf": metadata}
                _require(_identity(before) == _identity(os.fstat(child))
                         == _identity(os.stat(name, dir_fd=fd, follow_symlinks=False)), "child_identity_changed")
                if readonly:
                    _readonly(child)
            finally:
                os.close(child)
        _require(_identity(before_dir) == _identity(os.fstat(fd)), "directory_identity_changed")
        if readonly:
            _readonly(fd)

    def recheck(fd, path):
        ledger.tick()
        _require(_identity(os.fstat(fd)) == identities[path], "final_directory_identity_changed")
        if readonly:
            _readonly(fd)
        for name in names_at(fd, path):
            ledger.tick()
            child_path = _join(path, name)
            row = by_path[child_path]
            value = os.stat(name, dir_fd=fd, follow_symlinks=False)
            _require(_identity(value) == identities[child_path], "final_child_identity_changed")
            if row["kind"] == "symlink":
                _require(os.readlink(name, dir_fd=fd) == row["target"], "final_symlink_target_changed")
                continue
            flags = os.O_RDONLY | os.O_NOFOLLOW
            if row["kind"] == "directory":
                flags |= os.O_DIRECTORY
            child = os.open(name, flags, dir_fd=fd)
            try:
                _require(_identity(os.fstat(child)) == identities[child_path], "final_open_identity_changed")
                if readonly:
                    _readonly(child)
                if row["kind"] == "directory":
                    recheck(child, child_path)
                _require(_identity(os.fstat(child)) == identities[child_path]
                         == _identity(os.stat(name, dir_fd=fd, follow_symlinks=False)), "final_named_identity_changed")
            finally:
                os.close(child)
        _require(_identity(os.fstat(fd)) == identities[path], "final_directory_identity_changed")

    try:
        with _root_guard(root, ledger, readonly) as fd:
            walk(fd, ".", 0)
            recheck(fd, ".")
    except OSError as error:
        raise InventoryError("filesystem_operation_refused") from error
    ledger.tick()
    return [actual[path] for path in sorted(actual)], ledger.report()


def _declared_path(value):
    _require(type(value) is str and 0 < len(value) <= MAX_PATH_BYTES, "declared_path_bound")
    try:
        _require(len(value.encode("utf-8")) <= MAX_PATH_BYTES, "declared_path_bound")
    except UnicodeEncodeError as error:
        raise InventoryError("declared_path_encoding") from error
    _require(value == JRE_NAME or value.startswith(JRE_NAME + "/"), "declared_member_scope")
    return "." if value == JRE_NAME else _path(value[len(JRE_NAME) + 1:], False)


def _declared_rows(members):
    _require(type(members) is list and 1 <= len(members) <= MAX_ENTRIES, "declared_member_bound")
    rows = []
    for member in members:
        _require(type(member) is dict and type(member.get("name")) is str
                 and type(member.get("bytes")) is int and type(member.get("executable")) is bool,
                 "declared_member_shape")
        path = _declared_path(member["name"])
        common = {"name", "kind", "bytes", "executable"}
        row = {"path": path, "kind": member.get("kind")}
        if row["kind"] == "file":
            _require(set(member) == common | {"sha256"}, "declared_file_shape")
            row.update(bytes=member["bytes"], sha256=member["sha256"],
                       executable=member["executable"], elf=None)
        elif row["kind"] == "directory":
            _require(set(member) == common and member["bytes"] == 0, "declared_directory_shape")
        elif row["kind"] == "symlink":
            _require(set(member) == common | {"target", "resolved_target"} and member["bytes"] == 0,
                     "declared_symlink_shape")
            row.update(target=member["target"], resolved_target=_declared_path(member["resolved_target"]))
        else:
            raise InventoryError("declared_unknown_member_kind")
        rows.append(row)
    rows.sort(key=lambda row: row["path"])
    _validate_rows(rows)
    return rows


def _content(manifest):
    return {key: manifest[key] for key in ("schema", "archive_sha256", "entries", "graph", "qualifications")}


def inventory(root, declared_members, archive_sha256, deadline, *, elf_parser=parse_elf_reader):
    """Hash the exact declared writable staging tree; no mutation or invocation."""
    _tick(deadline)
    _require(callable(elf_parser), "qualified_ELF_parser_required")
    _require(archive_sha256 == JRE_ARCHIVE_SHA256, "JRE_archive_pin")
    rows = _declared_rows(declared_members)
    entries, inspection = _scan_tree(root, rows, deadline, False, False, elf_parser)
    context = pinned_bootstrap_context(entries, archive_sha256)
    graph = classify_dependencies(entries, lambda: _tick(deadline), bootstrap_context=context)
    manifest = {"schema": SCHEMA, "archive_sha256": archive_sha256, "entries": entries,
                "graph": graph, "qualifications": dict(_QUALIFICATIONS), "inspection": inspection}
    manifest["manifest_sha256"] = hashlib.sha256(_canonical(_content(manifest))).hexdigest()
    encoded = _canonical(manifest)
    _tick(deadline)
    return json.loads(encoded)


class JreTreeVerifier:
    """Content-equivalent re-rooting, with actual read-only checks each pass.

    Caller mount-list proof must also exclude hidden/nested writable mounts. This
    class independently checks ST_RDONLY on every observed file/directory FD.
    Device/inode/owner/timestamps are bookended within each pass, not equated across
    namespaces. The content digest excludes those identities, location, allocation
    and read counters. No provider or runtime qualification follows.
    """
    def __init__(self, manifest, *, elf_parser=parse_elf_reader):
        _require(callable(elf_parser), "qualified_ELF_parser_required")
        _require(type(manifest) is dict and set(manifest) == {"schema", "archive_sha256", "entries",
                 "graph", "qualifications", "inspection", "manifest_sha256"}, "manifest_shape")
        _require(manifest["schema"] == SCHEMA and manifest["archive_sha256"] == JRE_ARCHIVE_SHA256
                 and type(manifest["qualifications"]) is dict
                 and set(manifest["qualifications"]) == set(_QUALIFICATIONS)
                 and all(value is False for value in manifest["qualifications"].values()),
                 "manifest_identity_or_qualification")
        _validate_rows(manifest["entries"])
        _require(type(manifest["graph"]) is dict, "manifest_graph_shape")
        _require(manifest["graph"] == classify_dependencies(manifest["entries"],
                 bootstrap_context=manifest["graph"].get("bootstrap_context")), "manifest_graph_disagreement")
        inspection = manifest["inspection"]
        _require(type(inspection) is dict and set(inspection) == {"entry_count", "file_bytes", "read_bytes", "allocated_bytes"}
                 and all(type(value) is int and value >= 0 for value in inspection.values()), "inspection_shape")
        _require(inspection["entry_count"] == len(manifest["entries"]) <= MAX_ENTRIES
                 and inspection["file_bytes"] == sum(row["bytes"] for row in manifest["entries"] if row["kind"] == "file")
                 <= MAX_FILE_PAYLOAD_BYTES and inspection["file_bytes"] <= inspection["read_bytes"] <= MAX_READ_BYTES
                 and inspection["allocated_bytes"] <= MAX_ALLOCATED_BYTES, "inspection_bound")
        expected = hashlib.sha256(_canonical(_content(manifest))).hexdigest()
        _require(type(manifest["manifest_sha256"]) is str and manifest["manifest_sha256"] == expected,
                 "manifest_SHA256_mismatch")
        _canonical(manifest)
        self._content = json.loads(_canonical(_content(manifest)))
        self._manifest_sha256 = expected
        self._elf_parser = elf_parser
        self.last_inspection = None

    @property
    def manifest_sha256(self):
        return self._manifest_sha256

    def verified(self, root, deadline):
        self.last_inspection = None
        _tick(deadline)
        rows, inspection = _scan_tree(root, self._content["entries"], deadline, True, True, self._elf_parser)
        graph = classify_dependencies(rows, lambda: _tick(deadline),
                                      bootstrap_context=self._content["graph"].get("bootstrap_context"))
        content = {**self._content, "entries": rows, "graph": graph}
        _require(hashlib.sha256(_canonical(content)).hexdigest() == self.manifest_sha256, "bound_tree_content_changed")
        _tick(deadline)
        self.last_inspection = dict(inspection)
        return self.manifest_sha256


def native_seed_context(manifest):
    """Exact **keywords for host make_spec; metadata binding, not attestation."""
    verifier = JreTreeVerifier(manifest)
    return {"native_seed_sonames": list(verifier._content["graph"]["external_needed"]),
            "jre_archive_sha256": verifier._content["archive_sha256"],
            "jre_elf_manifest_sha256": verifier.manifest_sha256}
