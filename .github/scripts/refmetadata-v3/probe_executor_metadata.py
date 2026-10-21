"""Original draft: finite installed-file metadata collection, never a runtime admission.

No subprocess, network, executable launch, archive parsing, container operation,
world, server JAR, generic environment inventory, or filesystem write is used.
Only the final bounded JSON report is written to stdout. DO NOT RUN until admitted.
"""

import hashlib
import json
import os
import re
import signal
import stat
import sys
import time


MAX_ENTRIES = 2048
MAX_DEPTH = 16
MAX_READ = 512 * 1024 * 1024
MAX_REPORT = 1024 * 1024
REPORT_ENVELOPE_RESERVE = 65536
WORK_SECONDS = 58
TOTAL_SECONDS = 60
CHUNK = 1024 * 1024
JDK_PREFIXES = (
    "/usr/lib/jvm/",
    "/opt/hostedtoolcache/Java_Temurin-Hotspot_jdk/",
)
DOCKER_CANDIDATES = ("/usr/bin/docker",)
DOCKER_EXCLUDED_ALIASES = ("/usr/local/bin/docker", "/bin/docker")
OS_CANDIDATES = ("/etc/os-release", "/usr/lib/os-release")
PACKAGE_STATUS = "/var/lib/dpkg/status"
PACKAGE_NAMES = frozenset((
    "docker-ce-cli", "docker-ce", "docker.io", "containerd.io",
    "temurin-25-jdk", "openjdk-25-jdk", "openjdk-25-jdk-headless",
    "openjdk-25-jre-headless",
))
RELEASE_KEYS = frozenset((
    "JAVA_VERSION", "JAVA_RUNTIME_VERSION", "IMPLEMENTOR", "IMPLEMENTOR_VERSION",
    "OS_NAME", "OS_ARCH", "SOURCE",
))
OS_KEYS = frozenset(("ID", "VERSION_ID", "VERSION", "PRETTY_NAME"))
ENV_KEYS = ("JAVA_HOME_25_X64", "ImageOS", "ImageVersion")
SAFE_PATH = re.compile(r"/[A-Za-z0-9_./+\-]{1,511}\Z")


class StopCollection(Exception):
    pass


def report_line(value):
    return (json.dumps(value, sort_keys=True, separators=(",", ":"),
                       ensure_ascii=True) + "\n").encode("ascii")


def bounded_report(report, rows, row_bytes):
    """Measure the actual non-row JSON before committing the report bytes.

    With observations=[], the envelope already includes brackets and newline.
    Replacing [] by N rows adds sum(encoded-row-lengths)+N-1 for N>0,
    at most the row ledger sum(encoded-row-lengths+1). Thus a checked64KiB
    envelope plus the admitted row ledger stays within the unchanged1MiB cap.
    """
    envelope = {**report, "observations": []}
    original_envelope_bytes = len(report_line(envelope))
    omitted = original_envelope_bytes > REPORT_ENVELOPE_RESERVE
    if omitted:
        # Do not truncate values or describe a partial report as successful.
        envelope = {
            "schema": "ironleaf-installed-executor-metadata-v1",
            "status": "incomplete_selected_metadata_envelope_budget",
            "runtime_admitted": False, "provenance_attested": False,
            "reference_attempt_started": False,
            "failure": {"class": "ReportBudget", "reason": "selected_metadata_envelope_exceeds_reserve"},
            "collection_failure": report.get("failure"),
            "selected_metadata_omitted": True,
            "omitted_fields": sorted(key for key in report if key not in (
                "schema", "status", "runtime_admitted", "provenance_attested",
                "reference_attempt_started", "failure", "limits", "observations",
                "entries_debited", "file_body_bytes_read", "elapsed_monotonic_seconds")),
            "measured_original_envelope_bytes": original_envelope_bytes,
            "limits": report["limits"], "entries_debited": report["entries_debited"],
            "file_body_bytes_read": report["file_body_bytes_read"],
            "elapsed_monotonic_seconds": report["elapsed_monotonic_seconds"],
            "row_bytes_debited": row_bytes, "observations": [],
        }
    if (len(report_line(envelope)) > REPORT_ENVELOPE_RESERVE
            or row_bytes > MAX_REPORT - REPORT_ENVELOPE_RESERVE):
        raise SystemExit(124)
    envelope["observations"] = rows
    raw = report_line(envelope)
    if len(raw) > MAX_REPORT:
        raise SystemExit(124)
    return raw, omitted


def identity(info):
    return (info.st_dev, info.st_ino, info.st_mode, info.st_uid, info.st_gid,
            info.st_nlink, info.st_size, info.st_mtime_ns, info.st_ctime_ns)


def metadata(info):
    return {"device": info.st_dev, "inode": info.st_ino,
            "mode": format(stat.S_IMODE(info.st_mode), "04o"),
            "uid": info.st_uid, "gid": info.st_gid, "links": info.st_nlink,
            "bytes": info.st_size, "mtime_ns": info.st_mtime_ns,
            "ctime_ns": info.st_ctime_ns}


def bounded_environment():
    """Read only these three named values, never enumerate os.environ."""
    values = {}
    for key in ENV_KEYS:
        value = os.environ.get(key)
        if value is not None and (len(value) > 512 or not value.isascii()
                                  or any(ord(c) < 32 for c in value)):
            raise StopCollection("selected_environment_value_refused")
        values[key] = value
    return values


def inspect_canonical_docker(collector):
    """Inspect only the permitted canonical candidate; policy refusals propagate."""
    candidate = DOCKER_CANDIDATES[0]
    # Empty retained bytes still mean fixed_file completed its ordinary-file hash.
    hashed = collector.fixed_file(candidate, "docker") is not None
    return {"attempted_candidate": candidate,
            "selected_candidate": candidate if hashed else None,
            "status": "HASH_RECORDED" if hashed else "UNAVAILABLE_NO_FALLBACK"}


def path_allowed(path, policy):
    if not isinstance(path, str) or not SAFE_PATH.fullmatch(path):
        return False
    if ".." in path.split("/") or "//" in path or path.endswith("/"):
        return False
    if policy == "jdk":
        return any(path.startswith(prefix) and len(path) > len(prefix)
                   for prefix in JDK_PREFIXES)
    if policy == "docker":
        return path in DOCKER_CANDIDATES
    if policy == "os":
        return path in OS_CANDIDATES
    return policy == "package" and path == PACKAGE_STATUS


class Collector:
    def __init__(self):
        self.started = time.monotonic()
        self.deadline = self.started + WORK_SECONDS
        self.entries = 0
        self.read_bytes = 0
        self.row_bytes = 0
        self.rows = []
        self.seen_paths = set()
        self.seen_files = {}
        self.owners = frozenset((0, os.geteuid()))
        self.jdk_release = {}
        self.packages = []
        self.os_release = {}
        self.jdk_records = []

    def check(self):
        if time.monotonic() >= self.deadline:
            raise StopCollection("monotonic_work_deadline")

    def add(self, row):
        self.check()
        encoded = json.dumps(row, ensure_ascii=True, sort_keys=True,
                             separators=(",", ":")).encode("ascii")
        # Actual envelope serialization is checked later, with an explicit failure fallback.
        if self.row_bytes + len(encoded) + 1 > MAX_REPORT - REPORT_ENVELOPE_RESERVE:
            raise StopCollection("report_row_budget")
        self.row_bytes += len(encoded) + 1
        self.rows.append(row)

    def entry(self):
        self.check()
        if self.entries >= MAX_ENTRIES:
            raise StopCollection("entry_budget")
        self.entries += 1

    def safe_owner_mode(self, info, is_link=False):
        return (info.st_uid in self.owners
                and (is_link or stat.S_IMODE(info.st_mode) & 0o022 == 0))

    def canonical(self, original, policy):
        """Compute a bounded realpath with explicit symlink/ancestor observations.

        A symlink may redirect only to another allowlisted final path. Never walk
        a link to a new root, and never use shell/PATH discovery. This is not a lock.
        """
        if not path_allowed(original, policy):
            raise StopCollection("path_outside_fixed_policy")
        path = original
        if "/" not in self.seen_paths:
            self.entry()
            self.seen_paths.add("/")
        root_info = os.lstat("/")
        root_ok = stat.S_ISDIR(root_info.st_mode) and self.safe_owner_mode(root_info)
        observations = [{"path": "/", **metadata(root_info),
                         "owner_mode_collection_policy_ok": root_ok}]
        if not root_ok:
            self.add({"kind": "path_resolution_refused", "requested": original,
                      "observations": observations})
            raise StopCollection("root_ancestor_directory_owner_or_mode")
        for _ in range(MAX_DEPTH):
            self.check()
            parts = path.split("/")[1:]
            if len(parts) > MAX_DEPTH:
                raise StopCollection("absolute_path_depth")
            prefix = ""
            restarted = False
            for index, part in enumerate(parts):
                self.check()
                prefix += "/" + part
                if prefix not in self.seen_paths:
                    self.entry()
                    self.seen_paths.add(prefix)
                before = os.lstat(prefix)
                link = stat.S_ISLNK(before.st_mode)
                observed = {"path": prefix, **metadata(before),
                            "owner_mode_collection_policy_ok": self.safe_owner_mode(before, link)}
                if not self.safe_owner_mode(before, link):
                    observations.append(observed)
                    self.add({"kind": "path_resolution_refused", "requested": original,
                              "observations": observations})
                    raise StopCollection("ancestor_owner_or_mode")
                if link:
                    target = os.readlink(prefix)
                    if len(target) > 512 or not target.isascii():
                        raise StopCollection("symlink_target_metadata_bound")
                    observed["symlink_target"] = target
                    observations.append(observed)
                    if identity(before) != identity(os.lstat(prefix)):
                        raise StopCollection("symlink_changed")
                    candidate = os.path.normpath(os.path.join(
                        target if target.startswith("/") else os.path.join(os.path.dirname(prefix), target),
                        *parts[index + 1:]))
                    if not path_allowed(candidate, policy):
                        self.add({"kind": "path_resolution_refused", "requested": original,
                                  "observations": observations})
                        raise StopCollection("symlink_destination_outside_policy")
                    path = candidate
                    restarted = True
                    break
                if index < len(parts) - 1 and not stat.S_ISDIR(before.st_mode):
                    raise StopCollection("non_directory_ancestor")
                observations.append(observed)
            if not restarted:
                self.add({"kind": "bounded_realpath", "requested": original,
                          "canonical": path, "observations": observations})
                return path
        raise StopCollection("symlink_hop_budget")

    def open_canonical(self, path, directory=False):
        """Open from a held root descriptor, refusing every ancestor symlink."""
        self.check()
        parts = path.split("/")[1:]
        if not 1 <= len(parts) <= MAX_DEPTH:
            raise StopCollection("canonical_open_depth")
        dir_flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC
        current = os.open("/", dir_flags)
        try:
            root_info = os.fstat(current)
            if not stat.S_ISDIR(root_info.st_mode) or not self.safe_owner_mode(root_info):
                raise StopCollection("opened_root_directory_owner_or_mode")
            for part in parts[:-1]:
                self.check()
                next_fd = os.open(part, dir_flags, dir_fd=current)
                os.close(current)
                current = next_fd
                if not self.safe_owner_mode(os.fstat(current)):
                    raise StopCollection("opened_ancestor_owner_or_mode")
            flags = dir_flags if directory else os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC | os.O_NONBLOCK
            result = os.open(parts[-1], flags, dir_fd=current)
            return result
        finally:
            os.close(current)

    def regular(self, path, info, retain=0, directory_fd=None, name=None):
        """Hash held ordinary-file bytes once. Never return a binary body."""
        self.check()
        if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1:
            raise StopCollection("ordinary_single_link_file_required")
        if not self.safe_owner_mode(info):
            raise StopCollection("file_owner_or_mode")
        if info.st_size < 0 or info.st_size > MAX_READ - self.read_bytes:
            raise StopCollection("aggregate_read_budget")
        if retain and info.st_size > retain:
            raise StopCollection("selected_metadata_body_bound")
        file_key = (info.st_dev, info.st_ino)
        if file_key in self.seen_files:
            prior = self.seen_files[file_key]
            if identity(info) != prior["identity"]:
                raise StopCollection("duplicate_file_identity_changed")
            return {"sha256": prior["sha256"], "deduplicated": True}, b""
        flags = os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC | os.O_NONBLOCK
        fd = (self.open_canonical(path) if directory_fd is None else
              os.open(name, flags, dir_fd=directory_fd))
        digest, copied, saved = hashlib.sha256(), 0, bytearray()
        try:
            if identity(os.fstat(fd)) != identity(info):
                raise StopCollection("file_open_identity_changed")
            while copied < info.st_size:
                self.check()
                request = min(CHUNK, info.st_size - copied, MAX_READ - self.read_bytes)
                if request <= 0:
                    raise StopCollection("aggregate_read_budget")
                chunk = os.read(fd, request)
                self.read_bytes += len(chunk)
                if not chunk:
                    raise StopCollection("short_file")
                copied += len(chunk)
                digest.update(chunk)
                if retain:
                    if len(saved) + len(chunk) > retain:
                        raise StopCollection("selected_metadata_body_bound")
                    saved.extend(chunk)
            final_name = (os.lstat(path) if directory_fd is None else
                          os.stat(name, dir_fd=directory_fd, follow_symlinks=False))
            if identity(os.fstat(fd)) != identity(info) or identity(final_name) != identity(info):
                raise StopCollection("file_bookend_changed")
        finally:
            os.close(fd)
        value = digest.hexdigest()
        self.seen_files[file_key] = {"identity": identity(info), "sha256": value}
        return {"sha256": value, "hashed_bytes": copied}, bytes(saved)

    def selected_fields(self, data, keys):
        if len(data) > 65536:
            raise StopCollection("release_metadata_capacity")
        values = {}
        for line in data.decode("utf-8", "strict").splitlines():
            if "=" not in line:
                continue
            key, value = line.split("=", 1)
            if key in keys:
                if key in values or len(value) > 1024:
                    raise StopCollection("release_field_refused")
                # Data only: do not evaluate shell escapes or variable substitutions.
                values[key] = value.strip('"')
        return values

    def fixed_file(self, requested, policy, retain=0):
        try:
            canonical = self.canonical(requested, policy)
            info = os.lstat(canonical)
            hashed, data = self.regular(canonical, info, retain)
            self.add({"kind": policy, "requested": requested,
                      "canonical": canonical, **metadata(info), **hashed})
            return data
        except (FileNotFoundError, PermissionError) as error:
            self.add({"kind": policy, "requested": requested,
                      "unavailable": type(error).__name__, "errno": error.errno})
            return None

    def package_metadata(self):
        data = self.fixed_file(PACKAGE_STATUS, "package", 16 * 1024 * 1024)
        if data is None:
            return
        # Only selected package records leave this parser; no complete package inventory.
        for block in data.decode("utf-8", "strict").split("\n\n"):
            self.check()
            fields = {}
            for line in block.splitlines():
                if ": " in line and not line.startswith((" ", "\t")):
                    key, value = line.split(": ", 1)
                    if key in ("Package", "Version", "Architecture", "Status", "Source"):
                        if len(value) > 512:
                            raise StopCollection("package_field_capacity")
                        fields[key] = value
            if fields.get("Package") in PACKAGE_NAMES:
                if len(self.packages) >= len(PACKAGE_NAMES):
                    raise StopCollection("selected_package_record_capacity")
                self.packages.append(fields)

    def jdk(self, requested):
        canonical = self.canonical(requested, "jdk")
        root_fd = self.open_canonical(canonical, directory=True)

        def visit(directory_fd, relative, depth):
            self.check()
            if depth >= MAX_DEPTH:
                raise StopCollection("jdk_relative_depth")
            before = os.fstat(directory_fd)
            if not stat.S_ISDIR(before.st_mode) or not self.safe_owner_mode(before):
                raise StopCollection("jdk_directory_policy")
            with os.scandir(directory_fd) as iterator:
                while True:
                    self.check()
                    if self.entries >= MAX_ENTRIES:
                        raise StopCollection("entry_budget")
                    try:
                        item = next(iterator)
                    except StopIteration:
                        break
                    self.entry()
                    child_relative = relative + "/" + item.name if relative else item.name
                    if len(child_relative) > 512 or not item.name.isascii():
                        raise StopCollection("jdk_name_capacity")
                    info = os.stat(item.name, dir_fd=directory_fd, follow_symlinks=False)
                    row = {"path": child_relative, **metadata(info)}
                    if stat.S_ISDIR(info.st_mode):
                        row["kind"] = "directory"
                        if not self.safe_owner_mode(info):
                            raise StopCollection("jdk_child_directory_policy")
                        child_fd = os.open(item.name, os.O_RDONLY | os.O_DIRECTORY |
                                           os.O_NOFOLLOW | os.O_CLOEXEC, dir_fd=directory_fd)
                        try:
                            if identity(os.fstat(child_fd)) != identity(info):
                                raise StopCollection("jdk_child_directory_changed")
                            visit(child_fd, child_relative, depth + 1)
                        finally:
                            os.close(child_fd)
                    elif stat.S_ISLNK(info.st_mode):
                        target = os.readlink(item.name, dir_fd=directory_fd)
                        if len(target) > 512 or not target.isascii():
                            raise StopCollection("jdk_link_metadata_capacity")
                        row.update({"kind": "symlink_not_followed", "target": target,
                                    "owner_policy_ok": self.safe_owner_mode(info, True)})
                        if identity(info) != identity(os.stat(item.name, dir_fd=directory_fd,
                                                             follow_symlinks=False)):
                            raise StopCollection("jdk_link_changed")
                    elif stat.S_ISREG(info.st_mode):
                        row["kind"] = "ordinary_file"
                        hashed, saved = self.regular(canonical + "/" + child_relative, info,
                                                    65536 if child_relative == "release" else 0,
                                                    directory_fd, item.name)
                        row.update(hashed)
                        if child_relative == "release":
                            self.jdk_release = self.selected_fields(saved, RELEASE_KEYS)
                    else:
                        raise StopCollection("jdk_special_entry")
                    self.jdk_records.append(row)
                    self.add({"section": "jdk", **row})
            if identity(before) != identity(os.fstat(directory_fd)):
                raise StopCollection("jdk_directory_changed")

        try:
            initial_root = os.fstat(root_fd)
            visit(root_fd, "", 0)
            if identity(initial_root) != identity(os.fstat(root_fd)):
                raise StopCollection("jdk_root_changed")
        finally:
            os.close(root_fd)
        rows = sorted(self.jdk_records, key=lambda row: row["path"])
        canonical_json = json.dumps(rows, sort_keys=True, separators=(",", ":")).encode("ascii")
        return {"requested_root": requested, "canonical_root": canonical,
                "entries": len(rows), "manifest_sha256": hashlib.sha256(canonical_json).hexdigest(),
                "recipe": "original-v1 sorted metadata+ordinary-file SHA256; symlink targets recorded, never followed",
                "old_jdk_tree_recipe_equivalence": False,
                "complete_dependency_closure_attested": False}


def hard_deadline(_number, _frame):
    # No retry or late report on alarm: a partial/missing JSON line is failure.
    os._exit(124)


def main():
    started = time.monotonic()
    if sys.platform != "linux" or len(sys.argv) != 1:
        raise SystemExit(2)
    signal.signal(signal.SIGALRM, hard_deadline)
    signal.setitimer(signal.ITIMER_REAL, TOTAL_SECONDS)
    collector = Collector()
    report = {"schema": "ironleaf-installed-executor-metadata-v1",
              "status": "incomplete", "runtime_admitted": False,
              "provenance_attested": False, "reference_attempt_started": False,
              "docker_scope": {
                  "canonical_candidate": DOCKER_CANDIDATES[0],
                  "excluded_aliases": [{"candidate": path, "status": "NOT_INSPECTED"}
                                       for path in DOCKER_EXCLUDED_ALIASES],
                  "fallback_allowed": False, "all_aliases_inspected": False},
              "limits": {"entries": MAX_ENTRIES, "depth": MAX_DEPTH,
                         "aggregate_file_body_read_bytes": MAX_READ,
                         "JSON_stdout_bytes": MAX_REPORT, "monotonic_seconds": TOTAL_SECONDS},
              "collection_policy": "Allow file-owner root or current effective UID and reject group/other writable files/directories; this collection filter is not a runtime trust approval.",
              "symlink_policy": "Bounded allowlisted canonicalization for fixed roots/candidates; no following of JDK descendant links.",
              "known_limits": ["Selected metadata is not provider/vendor attestation.",
                               "File/directory bookends are finite observations, not a host write lock.",
                               "JDK descendant symlinks and external native dependency closure remain unqualified.",
                               "Manifest recipe differs from historical jdk_tree.py; do not compare hashes as equivalent."]}
    exit_code = 2
    try:
        selected = bounded_environment()
        report["selected_environment"] = selected
        report["process_identity"] = {"uid": os.geteuid(), "gid": os.getegid()}
        report["publisher_image_version_matches_selected_environment"] = selected["ImageVersion"] == "20261018.339.1"
        report["docker_selection"] = inspect_canonical_docker(collector)
        for candidate in OS_CANDIDATES:
            data = collector.fixed_file(candidate, "os", 65536)
            if data:
                collector.os_release = collector.selected_fields(data, OS_KEYS)
        collector.package_metadata()
        home = selected["JAVA_HOME_25_X64"]
        if home is None:
            raise StopCollection("specific_jdk25_environment_missing")
        report["jdk"] = collector.jdk(home)
        java_hashed = any(row.get("path") == "bin/java" and "sha256" in row
                          for row in collector.jdk_records)
        docker_hashed = any(row.get("kind") == "docker" and "sha256" in row
                            for row in collector.rows)
        version = collector.jdk_release.get("JAVA_VERSION", "")
        report["required_metadata_present"] = bool(java_hashed and docker_hashed
                                                     and re.match(r"25(?:[.+\-]|$)", version))
        report["status"] = ("collected_not_runtime_qualified" if report["required_metadata_present"]
                            else "incomplete_required_metadata")
        exit_code = 0 if report["required_metadata_present"] else 2
    except (StopCollection, OSError, UnicodeError, ValueError) as error:
        report["failure"] = {"class": type(error).__name__,
                             "reason": str(error)[:256] if isinstance(error, StopCollection) else "fixed_input_read_failed",
                             "errno": getattr(error, "errno", None)}
    report.update({"jdk_release_selected_fields": collector.jdk_release,
                   "os_release_selected_fields": collector.os_release,
                   "selected_package_metadata": collector.packages,
                   "observations": collector.rows,
                   "entries_debited": collector.entries,
                   "file_body_bytes_read": collector.read_bytes,
                   "elapsed_monotonic_seconds": time.monotonic() - started})
    raw, selected_metadata_omitted = bounded_report(report, collector.rows, collector.row_bytes)
    if selected_metadata_omitted:
        exit_code = 2
    if len(raw) > MAX_REPORT or time.monotonic() - started >= TOTAL_SECONDS:
        raise SystemExit(124)
    # The same60s alarm remains armed during output; truncation is never success.
    sys.stdout.buffer.write(raw)
    sys.stdout.buffer.flush()
    signal.setitimer(signal.ITIMER_REAL, 0)
    return exit_code


if __name__ == "__main__":
    raise SystemExit(main())
