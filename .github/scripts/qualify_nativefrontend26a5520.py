#!/usr/bin/env python3
"""LOCAL DRAFT: invoke only through the separately approved one-job workflow."""
import ctypes
import base64
import struct
import zlib
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import selectors
import shutil
import signal
import stat
import subprocess
import sys
import time

COMMIT = "a5f653fa13c06a582c0d083f5269884b4e6d9e2e"
TREE = "476a6038c9e6d2f8e8eedd555f3dc57a49d01857"
MIB = 1024**2
TOTAL, EVIDENCE, FLOOR = 8192*MIB, 32*MIB, 512*MIB
WALL = "diagnostic_connection::railway60_tests::railway_real_sixty_seconds_supported_actions_and_graceful_deadline"
STACK_REGRESSION = 'session_custody::resource_hand_tests::resource_yard_tests::resource_stack_capacity_yard_tests::held_item_placement_yard_tests::unix_offhand_placement_checkpoint_reopen_and_failed_checkpoint_retain_full_owner_and_fence'
FOCUSED_NAMES = (
    'survival_session::controlled_connection_tests::preattachment_arm_loss_disarms_without_freezing',
    'survival_session::controlled_connection_tests::attached_authority_drop_freezes_without_checkpoint',
    'survival_session::controlled_connection_tests::armed_raw_end_cannot_checkpoint_or_release',
    'survival_session::controlled_connection_tests::actual_closed_release_checkpoints_or_preserves_unconfirmed_custody',
    'survival_session::controlled_connection_tests::receiver_loss_after_checkpoint_blocks_reuse',
    'survival_session::controlled_connection_tests::delivered_ticket_loss_blocks_same_resident_reuse',
    'survival_session::controlled_connection_tests::delivery_ticket_cannot_acknowledge_different_resident',
    'survival_session::controlled_connection_tests::typed_release_open_and_retirement_failure_retain_complete_earned_custody_and_prior_result',
    'survival_session::controlled_connection_tests::controlled_checkpoint_reconnect_tests::closed_release_store_refusal_retains_real_writer_marker',
    'survival_session::controlled_connection_tests::controlled_checkpoint_reconnect_tests::m1_connected_cancelled_borrow_checkpoint_reopen',
    'survival_session::controlled_connection_tests::controlled_checkpoint_reconnect_tests::m1_connected_failed_output_checkpoint_reopen',
    'survival_session::controlled_connection_tests::controlled_checkpoint_reconnect_tests::m1_connected_retained_temporary_preserves_uncertainty',
)

SOURCE = BASE = None  # Resolve inside guarded entrypoint, so preflight failures emit a result.
ENV = os.environ.copy()  # Retain platform proxy, CA trust and loader routing.
START = time.monotonic()
events, known, ancestry = [], {}, {}
console_bytes, result_emitted, qualification_passed = 0, False, False
phase = "initialization"
allocation_disappearances = 0
supervisor_identity = None


def error_details(error):
    return {"type": type(error).__name__, "filename": getattr(error, "filename", None),
            "phase": phase, "message": str(error)[:1024]}


def emit_result(result, save=False):
    global result_emitted, qualification_passed
    data = json.dumps(result, separators=(",", ":"))
    if len(data.encode()) >= MIB:
        result = {"status": "FAIL", "failure": result.get("failure"),
                  "summary_failure": "result reserve exceeded", "source": COMMIT,
                  "full_result_sha256": hashlib.sha256(data.encode()).hexdigest()}
        data = json.dumps(result)
    if save:
        try:
            with (BASE / "evidence/result.json").open("x") as handle:
                handle.write(data)
        except BaseException as error:
            result["status"] = "FAIL"; result["receipt_write_failure"] = error_details(error)
            data = json.dumps(result)
    if result["status"] != "PASS":
        print("CONTROLLEDNATIVEFRONTEND26A5520_FAILURE " + json.dumps({"failure": result.get("failure"),
              "receipt_write_failure": result.get("receipt_write_failure"),
              "summary_failure": result.get("summary_failure")}, ensure_ascii=True)[:4096], flush=True)
    print("\nCONTROLLEDNATIVEFRONTEND26A5520_FINAL_RESULT " + data, flush=True); result_emitted = True
    qualification_passed = result["status"] == "PASS"


def require(ok, message):
    if not ok:
        raise RuntimeError(message)


def allocated(root):
    global allocation_disappearances
    initial = root.lstat()
    require(stat.S_ISDIR(initial.st_mode), "allocation root is not an ordinary directory")
    total = initial.st_blocks*512

    def vanished(error):
        global allocation_disappearances
        path = Path(error.filename) if error.filename else root
        allowed = False
        if BASE is not None and path.is_relative_to(BASE):
            parts = path.relative_to(BASE).parts
            allowed = len(parts) > 1 and parts[0] in {
                "tmp", "target", "cargo", "rustup", "openssl", "openssl-3.5.9"}
        if not isinstance(error, FileNotFoundError) or path == root or not allowed:
            raise error
        allocation_disappearances += 1  # Deleted transient data occupies no space.

    for directory, dirs, files in os.walk(root, followlinks=False, onerror=vanished):
        for name in (*dirs, *files):
            path = Path(directory) / name
            try:
                total += path.lstat().st_blocks*512
            except FileNotFoundError as error:
                vanished(error)
    final = root.lstat()
    require((initial.st_dev, initial.st_ino, initial.st_mode) ==
            (final.st_dev, final.st_ino, final.st_mode), "allocation root identity changed")
    return total


def cgroup_path(value, mount_field=False):
    if mount_field:
        require(not re.search(r"\\(?![0-7]{3})", value), "malformed mount escape")
        value = re.sub(r"\\([0-7]{3})", lambda match: chr(int(match[1], 8)), value)
    path = PurePosixPath(value)
    require(value.startswith("/") and not value.startswith("//") and str(path) == value and ".." not in path.parts
            and not any(ord(char) < 32 for char in value), "noncanonical cgroup path")
    return path


def memory_headroom_from_text(meminfo, membership, mountinfo, read_text):
    """Pure parser plus injected reads; no assumption that mountpoint is hierarchy root."""
    values = re.findall(r"^MemAvailable:\s+([0-9]+) kB$", meminfo, re.M)
    require(len(values) == 1, "missing or malformed MemAvailable")
    available = int(values[0])*1024
    groups = []
    for line in membership.splitlines():
        fields = line.split(":", 2)
        require(len(fields) == 3 and fields[0].isdigit(), "malformed cgroup membership")
        member = cgroup_path(fields[2])
        if fields[0] == "0":
            require(fields[1] == "", "malformed unified membership")
            groups.append(member)
    require(len(groups) == 1, "missing or ambiguous unified membership")
    member = groups[0]; mounts = []
    for line in mountinfo.splitlines():
        fields = line.split(" - ")
        require(len(fields) == 2, "malformed mountinfo separator")
        left, right = fields[0].split(), fields[1].split()
        require(len(left) >= 6 and len(right) >= 3 and left[0].isdigit() and left[1].isdigit()
                and re.fullmatch(r"[0-9]+:[0-9]+", left[2]), "malformed mountinfo fields")
        if right[0] == "cgroup2":
            root, mountpoint = cgroup_path(left[3], True), cgroup_path(left[4], True)
            if member.is_relative_to(root):
                mounts.append((root, mountpoint))
    require(len(mounts) == 1, "missing or ambiguous cgroup2 mount mapping")
    root, mountpoint = mounts[0]
    require(root == PurePosixPath("/"), "hidden hierarchy ancestors cannot be qualified")
    directory = mountpoint / member.relative_to(root)
    while True:
        maximum_path, current_path = directory / "memory.max", directory / "memory.current"
        missing = []
        counters = []
        for path in (maximum_path, current_path):
            try:
                counters.append(read_text(str(path)).strip())
            except FileNotFoundError as error:
                missing.append(error); counters.append(None)
        if missing:
            # Kernel root lacks these NON-root-only files. Require both absent at the
            # actual '/' hierarchy root and an available memory controller; never
            # waive a nonroot/subtree/partial interface or unreadable controller.
            if not (directory == mountpoint and len(missing) == 2
                    and "memory" in read_text(str(directory / "cgroup.controllers")).split()):
                raise missing[0]
        else:
            require(directory != mountpoint,
                    "visible mount root has nonroot memory counters; hidden ancestors cannot be qualified")
            maximum, current = counters
            require(re.fullmatch(r"[0-9]+", current) and
                    (maximum == "max" or re.fullmatch(r"[0-9]+", maximum)),
                    "malformed cgroup memory counter")
            if maximum != "max":
                available = min(available, int(maximum)-int(current))
        if directory == mountpoint:
            break
        directory = directory.parent
    return available


def headroom():
    return memory_headroom_from_text(Path("/proc/meminfo").read_text(),
                                    Path("/proc/self/cgroup").read_text(),
                                    Path("/proc/self/mountinfo").read_text(),
                                    lambda path: Path(path).read_text())


def processes():
    result = {}
    for path in Path("/proc").glob("[0-9]*/stat"):
        try:
            raw = path.read_text(); tail = raw[raw.rfind(")")+2:].split()
            result[int(path.parent.name)] = (int(tail[1]), int(tail[2]), tail[19], tail[0], int(tail[3]))
        except (FileNotFoundError, ProcessLookupError):
            pass
    return result


def sample():
    value = {"elapsed": time.monotonic()-START, "headroom": headroom(),
             "free": shutil.disk_usage(BASE).free, "owned_allocated": allocated(BASE),
             "evidence_allocated": allocated(BASE / "evidence"),
             "transient_files_removed_during_scan": allocation_disappearances}
    events.append({"sample": value})
    require(value["headroom"] >= 128*MIB, "memory stop floor crossed")
    require(value["free"] >= FLOOR, "free disk stop floor crossed")
    require(value["owned_allocated"] + allocated(SOURCE) <= TOTAL, "8 GiB total exceeded")
    require(value["evidence_allocated"] < EVIDENCE-MIB, "evidence reserve reached")


def peek_exit(child):
    # WNOWAIT preserves the zombie leader/PID until scoped teardown is complete.
    require(child.returncode is None, "leader was reaped before scoped teardown")
    value = os.waitid(os.P_PID, child.pid, os.WEXITED | os.WNOHANG | os.WNOWAIT)
    if value is None:
        return None
    require(value.si_pid == child.pid and value.si_code in
            (os.CLD_EXITED, os.CLD_KILLED, os.CLD_DUMPED), "unexpected child wait state")
    return value.si_status if value.si_code == os.CLD_EXITED else -value.si_status


def owned_snapshot(current, group):
    require(supervisor_identity is not None and supervisor_identity[0] in current
            and current[supervisor_identity[0]][2] == supervisor_identity[1],
            "supervisor identity changed; no signaling permitted")
    leader = current.get(group)
    require(leader is not None and leader[2] == known.get(group) and leader[4] == group,
            "unreaped session leader identity unavailable; no signaling permitted")
    # setsid creates an exclusive session; retaining its leader reserves its ID.
    # A missed short-lived parent does not make its same-session child foreign.
    for pid, row in current.items():
        if row[4] == group or row[0] == supervisor_identity[0]:
            known[pid] = row[2]
            ancestry[pid] = [row[0], current[row[0]][2] if row[0] in current else None]
    for _ in range(len(current)):
        added = {pid: row for pid, row in current.items()
                 if known.get(pid) != row[2] and row[0] in current
                 and known.get(row[0]) == current[row[0]][2]}
        if not added:
            break
        for pid, row in added.items():
            known[pid] = row[2]; ancestry[pid] = [row[0], known[row[0]]]
    return {pid: row for pid, row in current.items() if known.get(pid) == row[2]}


def launch_identity(current):
    parent = os.getpid()
    require(parent in current and not any(row[0] == parent for row in current.values()),
            "supervisor has preexisting children; launch refused")
    # Single synchronous launcher + PR_SET_CHILD_SUBREAPER: any later direct
    # child is this launch or its kernel-adopted descendant, including new SIDs.
    return (parent, current[parent][2])


def signal_identity(pid, birth, sig):
    try:
        descriptor = os.pidfd_open(pid, 0)
    except ProcessLookupError:
        return
    try:
        actual = processes().get(pid)
        if actual is not None and actual[2] == birth:
            try:
                signal.pidfd_send_signal(descriptor, sig)
            except ProcessLookupError:
                pass  # The pinned process exited; a reused numeric PID is never signaled.
    finally:
        os.close(descriptor)


def stop(child, group):
    require(child.returncode is None, "session leader already reaped; stop unconfirmed")
    for sig in (signal.SIGTERM, signal.SIGKILL):
        until = time.monotonic()+5; sent = set()
        while time.monotonic() < until:
            members = owned_snapshot(processes(), group)
            running = {pid: row for pid, row in members.items() if row[3] != "Z"}
            if not running:
                break
            for pid, row in running.items():
                identity = (pid, row[2])
                if identity not in sent:
                    signal_identity(pid, row[2], sig); sent.add(identity)
            time.sleep(.1)
    members = owned_snapshot(processes(), group)
    require(not any(row[3] != "Z" for row in members.values()), "UNCONFIRMED_STOP live descendant")
    # Reap adopted zombies individually while preserving the reserved session ID.
    for pid, row in members.items():
        if pid != group and row[0] == os.getpid():
            os.waitpid(pid, os.WNOHANG)
    members = owned_snapshot(processes(), group)
    require(set(members) == {group}, "UNCONFIRMED_STOP descendant remains")
    child.wait(timeout=1)
    current = processes()
    require(not any(pid in current and current[pid][2] == birth for pid, birth in known.items()),
            "UNCONFIRMED_STOP original identity remains")


def run(label, argv, seconds, cwd=None):
    global console_bytes, phase, supervisor_identity
    cwd = SOURCE if cwd is None else cwd
    phase = label + ":resource-admission"
    sample(); require(headroom() >= 512*MIB, "512 MiB admission headroom unavailable")
    known.clear(); ancestry.clear(); beginning = time.monotonic(); last_sample = beginning-2
    supervisor_identity = launch_identity(processes())
    record = {"label": label, "argv": argv, "cwd": str(cwd), "logs": {}}
    events.append(record)
    previous_mask = signal.pthread_sigmask(signal.SIG_BLOCK, {signal.SIGTERM, signal.SIGINT})
    child = None; selector = selectors.DefaultSelector(); handles = []
    try:
        child = subprocess.Popen(argv, cwd=cwd, env=ENV, start_new_session=True,
                                 preexec_fn=lambda: signal.pthread_sigmask(signal.SIG_SETMASK, previous_mask),
                                 stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        group = child.pid; record["pid"] = group; record["group"] = group
        initial = processes(); leader = initial.get(group)
        require(leader and leader[0] == os.getpid() and leader[1] == group and leader[4] == group,
                "leader identity unavailable; no signaling permitted")
        known[group] = leader[2]; ancestry[group] = [os.getpid(), initial[os.getpid()][2]]
        record["leader_birth"] = leader[2]
        record["supervisor_identity"] = supervisor_identity
        signal.pthread_sigmask(signal.SIG_SETMASK, previous_mask)
        phase = label + ":running"
        for name, stream in (("stdout", child.stdout), ("stderr", child.stderr)):
            path = BASE / "evidence" / f"{label}.{name}.log"
            handle = path.open("xb"); handles.append(handle)
            selector.register(stream, selectors.EVENT_READ, (handle, hashlib.sha256(), name))
        record["ownership_basis"] = "unreaped exclusive session leader; pidfd signaling; observed escaped ancestry"
        while selector.get_map() or peek_exit(child) is None:
            now = time.monotonic()
            require(now-beginning < seconds, f"{label} deadline exceeded")
            owned_snapshot(processes(), group)
            if now-last_sample >= 2:
                sample(); last_sample = now
            for key, _ in selector.select(.2):
                chunk = os.read(key.fileobj.fileno(), 65536)
                handle, digest, name = key.data
                if not chunk:
                    record["logs"][name] = {"bytes": handle.tell(), "sha256": digest.hexdigest()}
                    selector.unregister(key.fileobj); key.fileobj.close(); continue
                require(allocated(BASE / "evidence")+len(chunk) < EVIDENCE-MIB,
                        "log cap reached; incomplete log is failure")
                require(console_bytes+len(chunk) <= 30*MIB, "console raw-log cap reached; incomplete is failure")
                handle.write(chunk); handle.flush(); digest.update(chunk)
                sink = sys.stdout.buffer if name == "stdout" else sys.stderr.buffer
                sink.write(chunk); sink.flush(); console_bytes += len(chunk)
        record["exit"] = peek_exit(child)
        require(record["exit"] == 0, f"{label} failed")
    finally:
        primary_error = sys.exc_info()[1]
        if primary_error is not None:
            record["primary_failure"] = error_details(primary_error)
        signal.pthread_sigmask(signal.SIG_BLOCK, {signal.SIGTERM, signal.SIGINT})
        try:
            if child is not None:
                stop(child, child.pid); record["stop_confirmed"] = True
        except BaseException as error:
            record["stop_failure"] = error_details(error)
            if primary_error is None:
                raise
        finally:
            pending_error = sys.exc_info()[1] or primary_error
            try:
                record["elapsed"] = time.monotonic()-beginning
                selector.close()
                for handle in handles:
                    handle.close()
                    data = Path(handle.name).read_bytes()
                    record["logs"][Path(handle.name).name] = {
                        "bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()}
                record["observed_births"] = known.copy(); record["parent_births"] = ancestry.copy()
            except BaseException as error:
                record["log_finalization_failure"] = error_details(error)
                if pending_error is None:
                    raise
            finally:
                signal.pthread_sigmask(signal.SIG_SETMASK, previous_mask)
    phase = label + ":post-sample"; sample()
    return (BASE / "evidence" / f"{label}.stdout.log").read_text(errors="replace")


def inspect_native_doc_diagnostics(output, expected_names):
    """Require actual per-example compiler errors, not only compile_fail status."""
    require(len(output.encode()) <= 512 * 1024, "native doctest diagnostic output exceeds bound")
    clean = re.sub(r"\x1b\[[0-?]*[ -/]*[@-~]", "", output).replace("\r\n", "\n")
    require(len(expected_names) == 4 and len(set(expected_names)) == 4, "exact four doctest identities required")
    base_names = [name.removesuffix(" - compile fail") for name in expected_names]
    require(all(a != b for a, b in zip(base_names, expected_names)), "doctest mode suffix missing")
    sections = list(re.finditer(r"(?m)^---- (?P<name>[^\n]+) stdout ----[ \t]*$", clean))
    require(len(sections) == 4 and {m.group("name") for m in sections} == set(base_names),
            "four exact rustdoc captured diagnostic sections required")
    primary_pattern = r"(?m)^error(?:\[(E[0-9]{4})\])?:[ \t]*([^\n]*)$"
    require(not re.search(primary_pattern, clean[:sections[0].start()]), "compiler error outside named doctest evidence")
    checks = []
    for index, section in enumerate(sections):
        name = section.group("name")
        ordinal = base_names.index(name)
        end = sections[index + 1].start() if index + 1 < len(sections) else len(clean)
        body = clean[section.end():end]
        errors = re.findall(primary_pattern, body)
        errors = [(code, message) for code, message in errors
                  if not (not code and re.fullmatch(r"aborting due to [1-9][0-9]* previous errors?(?:; [^\n]*)?", message))]
        require(errors, "captured doctest lacks actual primary compiler error: " + name)
        # A different code/message is a failed gate even if rustdoc calls it ok.
        # Thus E0432/E0433/E0463 and missing type/value/import failures cannot pass.
        for code, message in errors:
            if ordinal == 0:
                valid = code == "E0599" and re.search(
                    r"no method named `clone`.*DeclaredAdmission", message)
            elif ordinal == 1:
                valid = ((not code and re.search(
                    r"cannot construct `[^`]*DeclaredAdmission` with struct literal syntax due to private fields", message))
                    or (code == "E0451" and "DeclaredAdmission" in message
                        and "private" in message and re.search(r"`(?:owner|declared)`", message)))
            elif ordinal == 2:
                valid = code == "E0616" and re.search(
                    r"field `owner` of struct `[^`]*DeclaredAdmission` is private", message)
            else:
                valid = ((code == "E0515" and re.search(
                    r"cannot return (?:value|reference) referencing (?:local variable|function parameter|local data) `local`", message))
                    or (code == "E0597" and "`local` does not live long enough" in message))
            require(valid, "unrelated or missing intended compiler diagnostic in " + name + ": " + (code or "uncoded"))
        if ordinal == 3:
            require("run_controlled_session" in body and "local" in body,
                    "lifetime refusal must reference actual local admission call")
        checks.append({"test": name,
                       "intended_class": ["nonclone", "private-construction", "private-owner", "local-owner-lifetime"][ordinal],
                       "actual_primary_codes": [code or "uncoded-private-construction" for code, _ in errors],
                       "diagnostic_sha256": hashlib.sha256(body.encode()).hexdigest()})
    return {"native_api_actual_diagnostic_checks": checks}




def inspect_release_branding(binary, source, deadline):
    """Bounded static asset decode and streaming ELF inspection; never execute it."""
    def live():
        require(time.monotonic() < deadline, "release inspection deadline exhausted")
    live()
    asset = source / "crates/ironleaf-playtest-host/assets/ironleaf-status-icon.base64"
    png_path = asset.with_suffix(".png")
    for path, size in ((asset, 8478), (png_path, 6340)):
        mode = path.lstat().st_mode
        require(stat.S_ISREG(mode) and path.stat().st_size == size, "logo source kind/size mismatch")
    literal = asset.read_bytes()
    require(hashlib.sha256(literal).hexdigest() == "3e49ef6052462b458c4976e66ca18f6c64614b99d60bf6aab30e738b7fbc5979", "logo literal mismatch")
    require(literal.startswith(b"data:image/png;base64,"), "logo MIME prefix mismatch")
    png = base64.b64decode(literal[len(b"data:image/png;base64,"):], validate=True)
    require(len(png) == 6340 and png == png_path.read_bytes(), "logo decoded source mismatch")
    png_hash = hashlib.sha256(png).hexdigest()
    require(png_hash == "dfc67bc0701a742554e7201cc4331bb28108b7b829206eaa882671073696109e", "logo PNG identity mismatch")
    require(png[:8] == b"\x89PNG\r\n\x1a\n", "logo PNG signature mismatch")
    position, types, idat = 8, [], bytearray()
    while position < len(png):
        live()
        require(position + 12 <= len(png), "truncated PNG chunk")
        size = int.from_bytes(png[position:position+4], "big")
        kind = png[position+4:position+8]
        end = position + 12 + size
        require(end <= len(png), "PNG chunk size overflow")
        data = png[position+8:position+8+size]
        crc = int.from_bytes(png[position+8+size:end], "big")
        require(zlib.crc32(kind + data) & 0xffffffff == crc, "PNG chunk CRC mismatch")
        types.append(kind)
        if kind == b"IHDR":
            require(len(types) == 1 and size == 13 and
                    struct.unpack(">IIBBBBB", data) == (64, 64, 8, 6, 0, 0, 0), "PNG IHDR mismatch")
        if kind == b"IDAT":
            idat.extend(data)
        if kind == b"IEND":
            require(size == 0 and end == len(png), "PNG IEND/trailing bytes mismatch")
        position = end
    require(types.count(b"IHDR") == 1 and types[-1] == b"IEND" and
            types.count(b"IEND") == 1 and b"IDAT" in types, "PNG required chunks missing")
    # Exact bounded RGBA rows, including all filter reconstruction. No image output.
    decoder = zlib.decompressobj()
    filtered = decoder.decompress(bytes(idat), 64 * (1 + 64 * 4) + 1)
    require(len(filtered) == 64 * 257 and decoder.eof and not decoder.unused_data
            and not decoder.unconsumed_tail, "PNG deflate size/end mismatch")
    previous = bytearray(256)
    for y in range(64):
        live()
        filter_type = filtered[y * 257]
        require(filter_type <= 4, "PNG row filter invalid")
        row = bytearray(filtered[y * 257 + 1:(y + 1) * 257])
        for x in range(256):
            left = row[x - 4] if x >= 4 else 0
            up = previous[x]
            corner = previous[x - 4] if x >= 4 else 0
            if filter_type == 0:
                predictor = 0
            elif filter_type == 1:
                predictor = left
            elif filter_type == 2:
                predictor = up
            elif filter_type == 3:
                predictor = (left + up) // 2
            else:
                estimate = left + up - corner
                a, b, c = abs(estimate - left), abs(estimate - up), abs(estimate - corner)
                predictor = left if a <= b and a <= c else (up if b <= c else corner)
            row[x] = (row[x] + predictor) & 255
        previous = row
    initial = binary.lstat()
    require(stat.S_ISREG(initial.st_mode) and 20 <= initial.st_size <= 512 * MIB,
            "release ELF kind/size outside inspection bound")
    digest, overlap, present, total = hashlib.sha256(), b"", False, 0
    with binary.open("rb") as handle:
        opened = os.fstat(handle.fileno())
        require((opened.st_dev, opened.st_ino, opened.st_size, opened.st_mtime_ns) ==
                (initial.st_dev, initial.st_ino, initial.st_size, initial.st_mtime_ns), "release changed before inspection")
        header = handle.read(20)
        require(header[:6] == b"\x7fELF\x02\x01" and header[18:20] == b"\x3e\x00", "release is not x86_64 ELF")
        handle.seek(0)
        while True:
            live()
            chunk = handle.read(MIB)
            if not chunk:
                break
            total += len(chunk)
            require(total <= initial.st_size, "release grew during inspection")
            digest.update(chunk)
            window = overlap + chunk
            present = present or literal in window
            overlap = window[-(len(literal) - 1):]
        final = os.fstat(handle.fileno())
    require((final.st_dev, final.st_ino, final.st_size, final.st_mtime_ns) ==
            (initial.st_dev, initial.st_ino, initial.st_size, initial.st_mtime_ns)
            and total == initial.st_size, "release changed during inspection")
    require(present, "release ELF does not embed exact full logo literal")
    live()
    return {"marker": "EXACT_RELEASE_ELF_LOGO_PRESENT", "release_inspect_only_sha256": digest.hexdigest(),
            "png_sha256": png_hash, "literal_sha256": hashlib.sha256(literal).hexdigest(),
            "dimensions": [64, 64], "literal_present": True}




def bookend():
    def git(*args):
        return subprocess.check_output(["git", "--no-optional-locks", "-c", "core.fsmonitor=false",
                                        "-c", "core.hooksPath=/dev/null", *args], cwd=SOURCE, timeout=10)
    require(git("rev-parse", "HEAD").decode().strip() == COMMIT, "source commit mismatch")
    require(git("rev-parse", "HEAD^{tree}").decode().strip() == TREE, "source tree mismatch")
    require(not git("status", "--porcelain=v1", "--untracked-files=all"), "source dirty")
    rows = git("ls-tree", "-rz", "HEAD").split(b"\0"); blobs = {}
    for row in filter(None, rows):
        metadata, name = row.split(b"\t", 1); mode, kind, oid = metadata.split()
        path = SOURCE / os.fsdecode(name)
        require(mode in (b"100644", b"100755") and kind == b"blob" and not path.is_symlink(),
                "unsupported source file kind")
        data = path.read_bytes()
        actual = hashlib.sha1(b"blob "+str(len(data)).encode()+b"\0"+data).hexdigest()
        require(actual == oid.decode(), "working source blob mismatch")
        blobs[os.fsdecode(name)] = actual
    return blobs


def main():
    global SOURCE, BASE, phase
    require(sys.platform == "linux", "Linux required")
    require(all(hasattr(os, name) for name in ("waitid", "WNOWAIT", "pidfd_open"))
            and hasattr(signal, "pidfd_send_signal"), "Linux nonreaping wait/pidfd APIs required")
    require(signal.getsignal(signal.SIGCHLD) != signal.SIG_IGN, "child auto-reaping is unsupported")
    descriptor = os.pidfd_open(os.getpid(), 0)
    os.close(descriptor)  # Capability admission only; never signal the supervisor.
    SOURCE = Path(os.environ["SOURCE_DIR"]).resolve(strict=True)
    BASE = Path(os.environ["RUNNER_TEMP"]).resolve(strict=True) / "ironleaf-controlled-nativefrontend26a5520"
    require(not BASE.exists() and not BASE.is_symlink(), "owned run path already exists; no overwrite/retry")
    BASE.mkdir(mode=0o700); (BASE / "evidence").mkdir(mode=0o700); (BASE / "tmp").mkdir(mode=0o700)
    with (BASE / "owner.json").open("x") as handle:
        json.dump({"pid": os.getpid(), "source": COMMIT, "started": time.time()}, handle)
    require(ctypes.CDLL(None).prctl(36, 1, 0, 0, 0) == 0, "subreaper unavailable")
    prefix = BASE / "openssl"; tool = BASE / "rustup/toolchains/1.99.0-x86_64-unknown-linux-gnu/bin"
    ENV.update(RUSTUP_HOME=str(BASE / "rustup"), CARGO_HOME=str(BASE / "cargo"),
               CARGO_TARGET_DIR=str(BASE / "target"), OPENSSL_DIR=str(prefix), OPENSSL_LIB_DIR=str(prefix / "lib"),
               OPENSSL_INCLUDE_DIR=str(prefix / "include"), IRONLEAF_OPENSSL_359_PREFIX=str(prefix),
               OPENSSL_NO_VENDOR="1", CARGO_BUILD_JOBS="1", RUST_TEST_THREADS="1", CARGO_INCREMENTAL="0",
               CARGO_PROFILE_DEV_DEBUG="0", CARGO_PROFILE_TEST_DEBUG="0", PYTHONDONTWRITEBYTECODE="1",
               RUSTUP_AUTO_INSTALL="0", CONTROLLEDNATIVEFRONTEND26A5520_OWNED=str(BASE), SOURCE_DIR=str(SOURCE),
               TMPDIR=str(BASE / "tmp"), TMP=str(BASE / "tmp"), TEMP=str(BASE / "tmp"))
    ENV["PATH"] = str(tool)+os.pathsep+ENV["PATH"]
    ENV["RUSTFLAGS"] = ENV.get("RUSTFLAGS", "")+f" -C link-arg=-Wl,-rpath,{prefix}/lib -Dwarnings"
    ENV["LD_LIBRARY_PATH"] = str(prefix / "lib")+os.pathsep+ENV.get("LD_LIBRARY_PATH", "")
    events.append({"controlled_env": {key: value for key, value in ENV.items()
                                      if key not in ("PATH", "RUSTFLAGS", "LD_LIBRARY_PATH")
                                      and (key not in os.environ or value != os.environ[key])},
                   "inherited_env_names": sorted(os.environ)})
    phase = "source-bookend-before"
    before = bookend(); status = "FAIL"; failure = None; secondary_failures = []
    try:
        run("supervision-models", [sys.executable, "-m", "unittest", "discover", "-s", str(Path(__file__).resolve().parent), "-p", "test_*_mock.py"], 60, BASE)
        launcher = shutil.which("rustup"); require(launcher, "existing rustup launcher required")
        ENV["CONTROLLEDNATIVEFRONTEND26A5520_RUSTUP_LAUNCHER"] = launcher
        run("bootstrap", ["bash", str(Path(__file__).with_name("bootstrap_nativefrontend26a5520.sh"))], 900, BASE)
        provenance = BASE / "evidence/openssl-runtime.json"
        require(provenance.stat().st_size < 65536, "native receipt too large")
        events.append({"native_provenance": json.loads(provenance.read_text())})
        ENV["CARGO_NET_OFFLINE"] = "true"
        cargo = str(tool / "cargo"); flags = ["--locked", "--offline", "-j1"]
        started = time.monotonic()
        feature_set = "railway-playtest,dev-host,guarded-launch,outer-controller"
        checks = [
            ("native-check", ["check", "-p", "ironleaf-playtest-host", "--all-targets", "--features", feature_set, *flags]),
            ("native-provider", ["test", "--manifest-path", "scratch/native-offline-candidate/Cargo.toml", "--features", "native", *flags]),
            ("resident-integration", ["test", "-p", "ironleaf-playtest-host", "--test", "survival_session", *flags]),
            ("host-docs", ["test", "-p", "ironleaf-host", "--doc", *flags]),
            *((f"focused-session-{i}", ["test", "-p", "ironleaf-playtest-host", "--lib", "--features", feature_set, name, *flags, "--", "--exact", "--test-threads=1"]) for i, name in enumerate(FOCUSED_NAMES, 1)),
            ("clippy-native", ["clippy", "--workspace", "--all-targets", "--features", "ironleaf-playtest-host/railway-playtest,ironleaf-playtest-host/dev-host,ironleaf-playtest-host/guarded-launch,ironleaf-playtest-host/outer-controller", *flags, "--", "-D", "warnings"]),
            ("format", ["fmt", "--all", "--", "--check"]),
        ]
        for label, args in checks:
            remaining = 1320-(time.monotonic()-started)
            require(remaining > 0, "aggregate check deadline exhausted")
            output = run(label, [cargo, *args], min(1200, remaining))
            if label.startswith("focused-session-"):
                name = FOCUSED_NAMES[int(label.rsplit("-", 1)[1]) - 1]
                require(output.count(f"test {name} ... ok") == 1, "exact focused test did not pass once: " + name)
                require(re.search(r"test result: ok\. 1 passed; 0 failed; 0 ignored;", output), "focused test result not confirmed")
            if label == "resident-integration":
                require("test acquired_recipe_and_real_platform_checkpoint_resume ... ok" in output and re.search(r"test result: ok\. [1-9][0-9]* passed; 0 failed;", output), "resident platform integration did not pass")
            if label == "host-docs":
                require(re.search(r"test result: ok\. [1-9][0-9]* passed; 0 failed;", output), "host proof doctests did not pass")
            if label == "native-provider":
                require(re.search(r"test result: ok\. [1-9][0-9]* passed; 0 failed;", output) and
                        "qualified_native_worker_pairs_and_retained_cfb8_fixture ... ok" in output,
                        "native gate did not execute the original native fixture")
        status = "PASS"
    except BaseException as error:
        failure = error_details(error)
        raise
    finally:
        try:
            phase = "source-bookend-after"
            require(bookend() == before, "source bookend changed"); sample()
        except BaseException as error:
            status = "FAIL"
            if failure is None:
                failure = error_details(error)
            else:
                secondary_failures.append(error_details(error))
        finally:
            emit_result({"status": status, "failure": failure, "source": COMMIT, "tree": TREE,
                         "secondary_failures": secondary_failures,
                         "source_blobs": before, "events": events, "console_raw_bytes": console_bytes,
                         "scope": "Exact alpha eb5ece44 Linux focused feature/source checks only; native binding factory remains Refused; no full release/client/deployment/parity qualification",
                         "limits": "sampled observations; GitHub whole-job VM teardown is final isolation"}, save=True)


if __name__ == "__main__":
    signal.signal(signal.SIGTERM, lambda *_: (_ for _ in ()).throw(RuntimeError("job termination")))
    token = os.urandom(24).hex()
    print(f"::stop-commands::{token}", flush=True)
    try:
        main()
        if not qualification_passed:
            sys.exit(1)
    except BaseException as error:
        if not result_emitted:
            try:
                emit_result({"status": "FAIL", "failure": error_details(error), "source": COMMIT,
                             "tree": TREE, "events": events, "console_raw_bytes": console_bytes})
            except RuntimeError:
                pass
        sys.exit(1)
    finally:
        print(f"\n::{token}::", flush=True)
