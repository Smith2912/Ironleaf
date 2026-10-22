"""Original minimal canonical-Docker supervisor. Source-only until ROOT admits it.
Every command is a literal argv on the local socket. No shell, registry pull,
default context, broad prune, or unowned container/volume cleanup is supported.
"""
import hashlib
import json
import os
from pathlib import Path
import selectors
import signal
import stat
import subprocess
import time

from capture_profile import Refused, require

COMMANDS = {("image", "inspect"), ("image", "import"), ("image", "rm"),
            ("volume", "create"), ("volume", "inspect"), ("volume", "rm"),
            ("container", "create"), ("container", "inspect"), ("container", "start"),
            ("container", "update"), ("container", "stop"), ("container", "rm")}
RUN_LOG_CAP = 8 * 1024 * 1024
METADATA_CAP = 2 * 1024 * 1024
TOTAL_SECONDS, WORK_SECONDS = 300, 280

# Fixed read-only program, not a caller-supplied command. Docker's rootfs cp
# cannot see /exports' private tmpfs. Run inside the same still-held container;
# the existing COPIED acknowledgement and final helper-exit fence stay intact.
EXPORT_READER = r'''import os, signal, stat, sys, tarfile, time

PATHS = ('manifest.json', 'raw/server.properties', 'raw/world/level.dat',
         'raw/world/level.dat_old', 'raw/world/data/minecraft/world_gen_settings.dat',
         'raw/world/dimensions/minecraft/overworld/region/r.0.0.mca',
         'raw/console-transcript.jsonl')
MIB = 1048576

def need(ok, reason):
    if not ok:
        raise RuntimeError(reason)

def identity(value):
    return (value.st_dev, value.st_ino, value.st_mode, value.st_uid, value.st_gid,
            value.st_nlink, value.st_size, value.st_mtime_ns, value.st_ctime_ns)

def main():
    need(len(sys.argv) == 2, 'fixed_reader_arguments')
    deadline = float(sys.argv[1])
    def live():
        need(time.monotonic() < deadline, 'fixed_reader_deadline')
    live()
    # Same host/kernel monotonic deadline; host streaming deadline and owned
    # container cleanup remain authoritative even if this process is interrupted.
    signal.setitimer(signal.ITIMER_REAL, deadline - time.monotonic())
    root = None
    try:
        root = os.open('/exports', os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
        initial_root = os.fstat(root)
        need(stat.S_ISDIR(initial_root.st_mode) and initial_root.st_uid == os.geteuid()
             and stat.S_IMODE(initial_root.st_mode) == 0o700, 'private_export_root')
        def opened(name):
            # PATHS is literal. Walk every ancestor without following any link.
            current = os.dup(root)
            try:
                parts = name.split('/')
                for part in parts[:-1]:
                    live()
                    following = os.open(part, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW,
                                        dir_fd=current)
                    os.close(current); current = following
                    info = os.fstat(current)
                    need(stat.S_ISDIR(info.st_mode) and info.st_uid == os.geteuid()
                         and not stat.S_IMODE(info.st_mode) & 0o022,
                         'private_export_ancestor')
                return os.open(parts[-1], os.O_RDONLY | os.O_NOFOLLOW, dir_fd=current)
            finally:
                os.close(current)
        class Sink:
            count = 0
            def write(self, data):
                live()
                need(self.count + len(data) <= 16 * MIB, 'fixed_reader_TAR_cap')
                written = sys.stdout.buffer.write(data)
                need(written == len(data), 'fixed_reader_short_stdout')
                self.count += written
                return written
            def flush(self):
                live(); sys.stdout.buffer.flush()
        sink, logical, raw_total = Sink(), 0, 0
        with tarfile.open(fileobj=sink, mode='w|', format=tarfile.USTAR_FORMAT) as archive:
            for name in PATHS:
                live()
                try:
                    descriptor = opened(name)
                except FileNotFoundError:
                    need(name != 'manifest.json', 'fixed_reader_manifest_missing')
                    continue  # Original partial-evidence verifier checks missing paths.
                with os.fdopen(descriptor, 'rb') as source:
                    before = os.fstat(source.fileno())
                    cap = MIB if name == 'manifest.json' else 12 * MIB
                    need(stat.S_ISREG(before.st_mode) and before.st_uid == os.geteuid()
                         and not stat.S_IMODE(before.st_mode) & 0o022
                         and before.st_nlink == 1 and 0 <= before.st_size <= cap,
                         'fixed_reader_ordinary_bounded_file')
                    logical += before.st_size
                    if name != 'manifest.json':
                        raw_total += before.st_size
                    need(raw_total <= 12 * MIB and logical <= 13 * MIB,
                         'fixed_reader_aggregate_cap')
                    member = tarfile.TarInfo(name)
                    member.size, member.mode = before.st_size, stat.S_IMODE(before.st_mode)
                    member.uid, member.gid, member.mtime = before.st_uid, before.st_gid, 0
                    archive.addfile(member, source)
                    live()
                    need(identity(os.fstat(source.fileno())) == identity(before),
                         'fixed_reader_file_changed')
                    rebound = opened(name)
                    try:
                        need(identity(os.fstat(rebound)) == identity(before),
                             'fixed_reader_file_name_changed')
                    finally:
                        os.close(rebound)
        live()
        need(identity(os.fstat(root)) == identity(initial_root), 'fixed_reader_root_changed')
        rebound = os.open('/exports', os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
        try:
            need(identity(os.fstat(rebound)) == identity(initial_root),
                 'fixed_reader_root_name_changed')
        finally:
            os.close(rebound)
        sink.flush()
    finally:
        if root is not None:
            os.close(root)
        signal.setitimer(signal.ITIMER_REAL, 0)

main()
'''


class Log:
    def __init__(self, ordinary_owned_destination):
        self.path = Path(ordinary_owned_destination)
        self.file = self.path.open("xb", buffering=0)
        self.bytes = 0

    def append(self, record):
        encoded = (json.dumps(record, sort_keys=True, separators=(",", ":")) + "\n").encode()
        require(len(encoded) <= METADATA_CAP and self.bytes + len(encoded) <= RUN_LOG_CAP,
                "aggregate_run_log_cap")
        require(self.file.write(encoded) == len(encoded), "run_log_short_write")
        self.bytes += len(encoded)

    def close(self):
        self.file.close()

    def raw_write(self, sink, data):
        require(type(data) is bytes and self.bytes + len(data) <= RUN_LOG_CAP,
                "aggregate_run_log_cap")
        require(sink.write(data) == len(data), "raw_log_short_write")
        self.bytes += len(data)


class Docker:
    def __init__(self, log, started_monotonic, docker_file_proof, empty_config_directory):
        require(os.name == "posix", "Linux_worker_only")
        self.log, self.started = log, started_monotonic
        self.work_end, self.end = self.started + WORK_SECONDS, self.started + TOTAL_SECONDS
        self.executable = Path("/usr/bin/docker")
        self.config = Path(empty_config_directory)
        require(self.config.is_absolute() and self.config.is_dir()
                and not self.config.is_symlink() and not any(self.config.iterdir()),
                "owned_empty_Docker_configuration_required")
        require(self.config.lstat().st_uid == os.geteuid()
                and self.config.lstat().st_mode & 0o777 == 0o700, "private_Docker_configuration")
        self.proof = docker_file_proof
        self.active = []
        self.attachments = []
        self.executable_identity = None
        self._bookend()

    def _bookend(self):
        """The same guarded512MiB ledger supplied the actual raw hash/bookends.
        Recheck ordinary tool identity here without a second uncharged body read.
        Never inspect excluded aliases. Root-owned tool mutation refuses.
        """
        require(self.proof.get("source") == "/usr/bin/docker"
                and self.proof.get("ancestor_checks_pass") is True,
                "canonical_Docker_ancestry_proof")
        require(type(self.proof.get("bytes")) is int and 0 < self.proof["bytes"] <= 64 * 1024 * 1024,
                "canonical_Docker_read_cap")
        fd = os.open(self.executable, os.O_RDONLY | os.O_NOFOLLOW)
        with os.fdopen(fd, "rb", buffering=0) as source:
            before = os.fstat(source.fileno())
            require(stat.S_ISREG(before.st_mode) and before.st_uid == 0
                    and before.st_nlink >= 1 and not before.st_mode & 0o022
                    and before.st_mode & 0o111 and before.st_size == self.proof["bytes"],
                    "canonical_Docker_ordinary_file")
            after = os.fstat(source.fileno())
            leaf = self.executable.lstat()
            identities = [(value.st_dev, value.st_ino, value.st_mode, value.st_uid, value.st_gid,
                           value.st_nlink, value.st_size, value.st_mtime_ns, value.st_ctime_ns)
                          for value in (before, after, leaf)]
            expected = self.proof.get("identity")
            digest = self.proof.get("sha256", "")
            require(type(expected) is list and len(expected) == 9
                    and all(type(value) is int for value in expected)
                    and len(digest) == 64 and all(c in "0123456789abcdef" for c in digest)
                    and all(value == tuple(expected) for value in identities),
                    "canonical_Docker_collector_identity_bookend")
            self.executable_identity = identities[0]

    def final_executable_metadata(self):
        """Selected unchanged root-owned tool metadata, not a new file inventory."""
        require(time.monotonic() < self.end, "final_tool_bookend_deadline")
        value = self.executable.lstat()
        current = (value.st_dev, value.st_ino, value.st_mode, value.st_uid, value.st_gid,
                   value.st_nlink, value.st_size, value.st_mtime_ns, value.st_ctime_ns)
        require(current == self.executable_identity, "canonical_Docker_final_metadata_changed")
        return {"source": str(self.executable), "identity": list(current),
                "initial_sha256": self.proof["sha256"], "body_rehashed_at_end": False}

    def argv(self, arguments):
        require(isinstance(arguments, list), "unsupported_Docker_operation")
        require(all(isinstance(value, str) and "\x00" not in value
                    and len(value.encode()) < 131072 for value in arguments)
                and sum(len(value.encode()) + 1 for value in arguments) <= 262144,
                "bounded_literal_Docker_argv")
        if tuple(arguments[:2]) == ("container", "exec"):
            require(len(arguments) == 10 and len(arguments[2]) == 64
                    and all(c in "0123456789abcdef" for c in arguments[2])
                    and arguments[3:9] == ["/usr/bin/python3.12", "-I", "-S", "-B", "-c", EXPORT_READER],
                    "fixed_readonly_export_exec_only")
            try:
                deadline = float(arguments[9])
            except (TypeError, ValueError):
                require(False, "fixed_export_exec_deadline")
            require(repr(deadline) == arguments[9]
                    and time.monotonic() < deadline <= self.work_end,
                    "fixed_export_exec_deadline")
        else:
            require(tuple(arguments[:2]) in COMMANDS,
                "unsupported_Docker_operation")
        return [str(self.executable), "--host=unix:///var/run/docker.sock",
                "--config=" + str(self.config), *arguments]

    def spawn(self, arguments, *, cleanup=False):
        cutoff = self.end if cleanup else self.work_end
        require(time.monotonic() < cutoff, "Docker_command_deadline")
        command = self.argv(arguments)
        environment = os.environ.copy()
        for key in ("DOCKER_HOST", "DOCKER_CONTEXT", "DOCKER_TLS_VERIFY", "DOCKER_CERT_PATH",
                    "DOCKER_CONFIG", "DOCKER_API_VERSION"):
            environment.pop(key, None)
        process = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                   stderr=subprocess.PIPE, env=environment,
                                   start_new_session=True, bufsize=0)
        require(os.getpgid(process.pid) == process.pid, "owned_Docker_process_group")
        record = {"arguments": arguments, "pid": process.pid, "pgid": process.pid,
                  "started_monotonic": time.monotonic(), "cleanup": cleanup,
                  "stdout_bytes": 0, "stderr_bytes": 0, "reaped": False,
                  "group_absent": False}
        self.active.append((process, record))
        return process, record

    def reap(self, process, record, deadline):
        try:
            process.wait(timeout=max(0.001, deadline - time.monotonic()))
        except subprocess.TimeoutExpired:
            # This PGID was created by start_new_session for this exact owned child.
            os.killpg(record["pgid"], signal.SIGKILL)
            process.wait(timeout=max(0.001, min(1, self.end - time.monotonic())))
            record["forced_owned_group_stop"] = True
        record["exit_code"] = process.returncode
        record["reaped"] = True
        try:
            os.killpg(record["pgid"], 0)
        except ProcessLookupError:
            record["group_absent"] = True
        record["completed_monotonic"] = time.monotonic()
        for stream in (process.stdin, process.stdout, process.stderr):
            if stream is not None:
                stream.close()
        self.log.append(record)
        require(record["group_absent"], "owned_Docker_group_not_absent")
        return process.returncode

    def call(self, arguments, seconds=3, *, input_bytes=b"", cleanup=False,
             response_cap=METADATA_CAP):
        require(isinstance(input_bytes, bytes) and len(input_bytes) <= 262144,
                "bounded_Docker_input")
        require(type(response_cap) is int and 0 < response_cap <= METADATA_CAP,
                "bounded_Docker_response_cap")
        cutoff = self.end if cleanup else self.work_end
        deadline = min(cutoff, time.monotonic() + seconds)
        require(0 < seconds <= 10 and time.monotonic() < deadline, "fixed_Docker_call_budget")
        process, record = self.spawn(arguments, cleanup=cleanup)
        buffers = {"stdout": bytearray(), "stderr": bytearray()}
        selector = selectors.DefaultSelector()
        offset = 0
        error = None
        for name, stream in (("stdout", process.stdout), ("stderr", process.stderr)):
            os.set_blocking(stream.fileno(), False)
            selector.register(stream, selectors.EVENT_READ, name)
        if input_bytes:
            os.set_blocking(process.stdin.fileno(), False)
            selector.register(process.stdin, selectors.EVENT_WRITE, "stdin")
        else:
            process.stdin.close()
        try:
            while selector.get_map():
                require(time.monotonic() < deadline, "Docker_call_deadline")
                for key, events in selector.select(min(0.05, max(0, deadline - time.monotonic()))):
                    if key.data == "stdin":
                        written = os.write(key.fd, input_bytes[offset:offset + 16384])
                        offset += written
                        if offset == len(input_bytes):
                            selector.unregister(key.fileobj)
                            key.fileobj.close()
                    else:
                        target = buffers[key.data]
                        block = os.read(key.fd, min(65536, response_cap - len(target) + 1))
                        if not block:
                            selector.unregister(key.fileobj)
                            continue
                        require(len(target) + len(block) <= response_cap, "Docker_metadata_stream_cap")
                        target.extend(block)
            require(offset == len(input_bytes), "Docker_input_truncated")
        except BaseException as caught:
            error = caught
            if process.poll() is None:
                os.killpg(record["pgid"], signal.SIGKILL)
                record["forced_owned_group_stop"] = True
        finally:
            selector.close()
            for name, value in buffers.items():
                record[name + "_bytes"] = len(value)
                record[name + "_sha256"] = hashlib.sha256(value).hexdigest()
                record[name + "_preview"] = bytes(value[:4096]).decode("utf-8", errors="backslashreplace")
            code = self.reap(process, record, min(self.end, max(deadline, time.monotonic() + 1)))
        if error is not None:
            raise error
        return {"exit_code": code, "stdout": bytes(buffers["stdout"]), "stderr": bytes(buffers["stderr"])}

    def cleanup_children(self):
        """Only registered live sessions; never a global process scan or broad kill."""
        for attachment in self.attachments:
            attachment.seal_failure()
        for process, record in self.active:
            if not record["reaped"]:
                if process.poll() is None:
                    os.killpg(record["pgid"], signal.SIGTERM)
                self.reap(process, record, min(self.end, time.monotonic() + 1))

    def attach(self, container_id, kind):
        require(len(container_id) == 64 and all(c in "0123456789abcdef" for c in container_id)
                and kind in ("stage", "capture"), "fixed_attach_identity")
        process, record = self.spawn(["container", "start", "--attach", "--interactive", container_id])
        attachment = Attachment(self, process, record, kind)
        self.attachments.append(attachment)
        return attachment

    def copy_export(self, container_id, destination, deadline):
        """Read the live private export tmpfs; retain bounded TAR bytes, never extract."""
        require(len(container_id) == 64 and all(c in "0123456789abcdef" for c in container_id),
                "fixed_copy_identity")
        deadline = min(deadline, self.work_end)
        process, record = self.spawn(["container", "exec", container_id,
            "/usr/bin/python3.12", "-I", "-S", "-B", "-c", EXPORT_READER, repr(deadline)])
        process.stdin.close()
        selector = selectors.DefaultSelector()
        digest, total, stderr = hashlib.sha256(), 0, bytearray()
        error = None
        try:
            with Path(destination).open("xb", buffering=0) as sink:
                for name in ("stdout", "stderr"):
                    stream = getattr(process, name)
                    os.set_blocking(stream.fileno(), False)
                    selector.register(stream, selectors.EVENT_READ, name)
                while selector.get_map():
                    require(time.monotonic() < deadline, "export_transfer_deadline")
                    for key, _ in selector.select(min(0.05, max(0, deadline - time.monotonic()))):
                        block = os.read(key.fd, 65536)
                        if not block:
                            selector.unregister(key.fileobj)
                        elif key.data == "stdout":
                            require(total + len(block) <= 16 * 1024 * 1024,
                                    "host_export_TAR_hard_cap")
                            require(sink.write(block) == len(block), "export_short_write")
                            total += len(block)
                            digest.update(block)
                        else:
                            require(len(stderr) + len(block) <= 128 * 1024, "export_stderr_cap")
                            stderr.extend(block)
                require(os.fstat(sink.fileno()).st_blocks * 512 <= 16 * 1024 * 1024,
                        "host_TAR_allocated_cap")
        except BaseException as caught:
            error = caught
            if process.poll() is None:
                os.killpg(record["pgid"], signal.SIGKILL)
                record["forced_owned_group_stop"] = True
        finally:
            selector.close()
            record.update(stdout_bytes=total, stdout_sha256=digest.hexdigest(),
                          stderr_bytes=len(stderr), stderr_sha256=hashlib.sha256(stderr).hexdigest(),
                          stderr_preview=bytes(stderr[:4096]).decode("utf-8", errors="backslashreplace"))
            code = self.reap(process, record, min(self.end, time.monotonic() + 1))
        if error is not None:
            raise error
        require(code == 0 and not stderr and total > 0, "export_transfer_result")
        return {"bytes": total, "sha256": digest.hexdigest()}


class Attachment:
    """One owned bidirectional Docker session; all I/O shares the worker clock.
    Artifact stdin is streamed in <=64KiB buffers and never logged as content.
    Stdout contains bounded JSON control frames. Stderr is retained as raw log
    bytes under the same aggregate8MiB run-log slot, not an unbounded pipe.
    """
    def __init__(self, engine, process, record, kind):
        self.engine, self.process, self.record = engine, process, record
        self.selector, self.stdout = selectors.DefaultSelector(), bytearray()
        self.stdout_hash, self.stderr_hash = hashlib.sha256(), hashlib.sha256()
        self.eof, self.input_bytes = set(), 0
        self.stderr = engine.log.path.with_name(kind + "-stderr.bin").open("xb", buffering=0)
        self.finished = False
        for name in ("stdin", "stdout", "stderr"):
            stream = getattr(process, name)
            os.set_blocking(stream.fileno(), False)
            if name != "stdin":
                self.selector.register(stream, selectors.EVENT_READ, name)

    def _pump(self, deadline, pending=None):
        require(not self.finished and time.monotonic() < min(deadline, self.engine.work_end),
                "attachment_deadline")
        if pending is not None:
            try:
                self.selector.get_key(self.process.stdin)
            except KeyError:
                self.selector.register(self.process.stdin, selectors.EVENT_WRITE, "stdin")
        progress = 0
        for key, _ in self.selector.select(min(0.05, max(0, deadline - time.monotonic()))):
            if key.data == "stdin":
                if pending:
                    progress = os.write(key.fd, pending)
                    require(progress > 0, "attachment_input_no_progress")
                    self.input_bytes += progress
                self.selector.unregister(key.fileobj)
            else:
                block = os.read(key.fd, 65536)
                if not block:
                    self.eof.add(key.data)
                    self.selector.unregister(key.fileobj)
                    continue
                self.record[key.data + "_bytes"] += len(block)
                getattr(self, key.data + "_hash").update(block)
                if key.data == "stdout":
                    require(len(self.stdout) + len(block) <= METADATA_CAP,
                            "attachment_control_buffer_cap")
                    self.stdout.extend(block)
                else:
                    self.engine.log.raw_write(self.stderr, block)
        return progress

    def write(self, data, *, deadline=None):
        require(isinstance(data, (bytes, memoryview)) and 0 < len(data) <= 65536,
                "attachment_stream_chunk_cap")
        view = memoryview(data)
        while view:
            count = self._pump(self.engine.work_end if deadline is None else deadline, view)
            view = view[count:]
        return len(data)

    def write_control(self, data, deadline):
        require(type(data) is bytes and 0 < len(data) <= 1024 * 1024,
                "attachment_control_input_bound")
        for offset in range(0, len(data), 65536):
            self.write(data[offset:offset + 65536], deadline=deadline)

    def flush(self):
        # Unbuffered os.write has already sent every accepted byte.
        require(not self.finished, "attachment_closed")

    def event(self, deadline, limit=128 * 1024):
        require(0 < limit <= METADATA_CAP, "event_frame_bound")
        while b"\n" not in self.stdout:
            require("stdout" not in self.eof, "attachment_event_EOF")
            self._pump(deadline)
            require(len(self.stdout) <= limit, "event_frame_overflow")
        frame, _, following = self.stdout.partition(b"\n")
        require(0 < len(frame) <= limit, "event_frame_length")
        self.stdout = bytearray(following)
        value = json.loads(frame)
        require(type(value) is dict and isinstance(value.get("event"), str), "event_frame_schema")
        return value

    def finish(self, deadline):
        require(not self.finished, "attachment_already_finished")
        if not self.process.stdin.closed:
            self.process.stdin.close()
        try:
            while self.selector.get_map():
                self._pump(deadline)
            require(not self.stdout, "unconsumed_control_output")
        finally:
            self.selector.close()
            self.stderr.close()
            self.record.update(stdin_bytes=self.input_bytes,
                               stdout_sha256=self.stdout_hash.hexdigest(),
                               stderr_sha256=self.stderr_hash.hexdigest())
            self.finished = True
            code = self.engine.reap(self.process, self.record, min(self.engine.end, time.monotonic() + 1))
        require(code == 0, "attachment_exit_code")
        return code

    def seal_failure(self):
        """Retain partial stream evidence before registered-child cleanup."""
        if not self.finished:
            self.selector.close()
            self.stderr.close()
            self.record.update(stdin_bytes=self.input_bytes,
                               stdout_sha256=self.stdout_hash.hexdigest(),
                               stderr_sha256=self.stderr_hash.hexdigest(),
                               partial_attachment=True)
            self.finished = True


def one_json(result):
    require(result["exit_code"] == 0 and not result["stderr"], "Docker_metadata_result")
    raw = result["stdout"]
    require(0 < len(raw) <= METADATA_CAP, "Docker_metadata_length")
    return json.loads(raw)
