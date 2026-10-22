"""Original contained console supervisor. No launch occurs at import or by default."""
import base64
from datetime import datetime, timezone
import hashlib
import json
import os
import ipaddress
from pathlib import Path
import re
import selectors
import signal
import socket
import stat
import subprocess
import sys
import time

import capture_protocol as contract
import acceptance

WORLD = Path('/world/seed0-origin-001')
INJECTION_KEYS = ('JAVA_TOOL_OPTIONS', 'JDK_JAVA_OPTIONS', '_JAVA_OPTIONS',
                  'CLASSPATH', 'LD_PRELOAD', 'LD_LIBRARY_PATH')
JAR_SHA256 = 'd052f14d7a173734fba553711e5b570162e2f2a313267ee31a21b975a679be64'
JAR_SHA1 = '33680f5f2ac32864d6d7cf5e56a705fdb3e05f4c'
JAR_SIZE = 62294556


def jar_identity(path, deadline):
    fd, info = contract.regular_open(path)
    h1, h2, total = hashlib.sha1(), hashlib.sha256(), 0
    try:
        contract.require(info.st_size == JAR_SIZE, 'jar_size')
        while True:
            contract.require(time.monotonic() < deadline, 'jar_identity_deadline')
            block = os.read(fd, 65536)
            if not block:
                break
            total += len(block); h1.update(block); h2.update(block)
        after = os.fstat(fd)
        contract.require((info.st_dev, info.st_ino, info.st_size, info.st_mtime_ns) ==
                         (after.st_dev, after.st_ino, after.st_size, after.st_mtime_ns), 'jar_identity_changed')
    finally:
        os.close(fd)
    contract.require(total == JAR_SIZE and h1.hexdigest() == JAR_SHA1 and
                     h2.hexdigest() == JAR_SHA256, 'jar_hashes')
    return {'bytes': total, 'sha1': h1.hexdigest(), 'sha256': h2.hexdigest()}


def verify_input_mounts(runtime, readonly_check=None):
    readonly_check = readonly_check or (lambda path: os.statvfs(path).f_flag & os.ST_RDONLY)
    for path in ('/reference-jdk', '/reference-artifact/server.jar'):
        rows = [row for row in runtime['mounts'] if row['path'] == path]
        contract.require(len(rows) == 1 and 'ro' in rows[0]['options'] and
                         'rw' not in rows[0]['options'], 'input_mount_not_read_only')
        contract.require(not any(row['path'].startswith(path + '/') for row in runtime['mounts']),
                         'nested_input_mount')
        contract.require(readonly_check(path), 'input_statvfs_not_read_only')


def process_rows(proc=Path('/proc')):
    """Read only finite private PID namespace metadata; never shell out to ps."""
    rows = []
    for entry in proc.iterdir():
        if not entry.name.isdigit():
            continue
        contract.require(len(rows) < 32, 'process_inventory_bound')
        try:
            text = (entry / 'stat').read_text()
        except FileNotFoundError:
            continue
        contract.require(len(text) <= 8192, 'process_stat_bound')
        end = text.rfind(')')
        contract.require(end > 0, 'process_stat_format')
        fields = text[end + 2:].split()
        contract.require(len(fields) >= 20, 'process_stat_fields')
        rows.append({'pid': int(entry.name), 'state': fields[0], 'ppid': int(fields[1]),
                     'pgrp': int(fields[2]), 'session': int(fields[3]), 'starttime': int(fields[19])})
    return rows


def require_no_other_processes(rows, supervisor_pid):
    other = [row for row in rows if row['pid'] != supervisor_pid]
    contract.require(not other, 'surviving_writer_or_untracked_process')
    return []


def whole_writer_proof(child, rows=process_rows, waitpid=os.waitpid, supervisor_pid=None):
    """A reaped leader is insufficient: no other process, including orphan/zombie, may remain."""
    supervisor_pid = os.getpid() if supervisor_pid is None else supervisor_pid
    contract.require(child.poll() == 0, 'jvm_not_cleanly_exited')
    for _ in range(32):
        try:
            pid, status = waitpid(-1, os.WNOHANG)
        except ChildProcessError:
            break
        contract.require(pid != 0, 'writer_child_still_running')
        contract.require(os.waitstatus_to_exitcode(status) == 0, 'adopted_writer_unclean_exit')
    else:
        raise contract.Refusal('reap_count_bound')
    # PID1 in a private PID namespace adopts all orphan writers; all other PIDs
    # must be gone, even if a descendant changed session/process group.
    require_no_other_processes(rows(), supervisor_pid)
    require_no_other_processes(rows(), supervisor_pid)
    return {'jvm_exit_code': 0, 'other_processes': [], 'all_children_reaped': True}


class Transcript:
    def __init__(self, path, stderr=None, clock=time.monotonic):
        self.handle = open(path, 'xb', buffering=0)
        self.stderr = sys.stderr.buffer if stderr is None else stderr
        self.used, self.clock, self.started, self.sequence = 0, clock, clock(), 0
        self.failed = False

    @staticmethod
    def write_complete(sink, data, label):
        view = memoryview(data)
        for _ in range(64):
            if not view:
                return
            written = sink.write(view)
            contract.require(type(written) is int and 0 < written <= len(view),
                             'transcript_' + label + '_invalid_write_progress')
            view = view[written:]
        contract.require(not view, 'transcript_' + label + '_write_call_bound')

    def record(self, kind, data):
        contract.require(not self.failed, 'transcript_previously_failed')
        contract.require(kind in ('command', 'output'), 'transcript_kind')
        frame = (json.dumps({'elapsed_seconds': self.clock() - self.started, 'kind': kind,
                            'utc': datetime.now(timezone.utc).isoformat(), 'sequence': self.sequence,
                            'bytes_base64': base64.b64encode(data).decode()}, separators=(',', ':')) + '\n').encode()
        contract.require(self.used + len(frame) <= contract.TRANSCRIPT_CAP, 'transcript_overflow_no_truncation')
        try:
            self.write_complete(self.handle, frame, 'file')
            self.write_complete(self.stderr, frame, 'stderr')
            self.stderr.flush()
        except Exception:
            self.failed = True
            raise
        self.used += len(frame)
        self.sequence += 1

    def close(self):
        self.handle.close()


def parse_owned_java_stat(raw, pid, parent, birth=None):
    """Finite selected proc metadata; no CPU rate or worldgen-progress claim."""
    contract.require(type(raw) is bytes and 0 < len(raw) <= 8192, 'java_stat_bound')
    text = raw.decode('ascii', errors='strict')
    opening, closing = text.find('('), text.rfind(')')
    contract.require(0 < opening < closing and text[:opening].strip() == str(pid), 'java_stat_pid')
    fields = text[closing + 2:].split()
    contract.require(len(fields) >= 20 and fields[0] in ('R', 'S', 'D', 'T', 't', 'Z', 'X', 'I'),
                     'java_stat_fields')
    values = [int(fields[index]) for index in (1, 2, 3, 11, 12, 19)]
    ppid, pgrp, session, user, system, start = values
    contract.require(ppid == parent and pgrp == pid and session == pid and start > 0
                     and 0 <= user < 2**64 and 0 <= system < 2**64, 'java_stat_owned_identity')
    contract.require(birth is None or start == birth, 'java_stat_birth_changed')
    return dict(pid=pid, starttime=start, state=fields[0], user_ticks=user, system_ticks=system)


def read_owned_java_stat(pid, parent, birth):
    contract.require(type(pid) is int and 1 < pid < 2**31, 'java_stat_pid_bound')
    fd, _ = contract.regular_open(Path('/proc') / str(pid) / 'stat')
    try:
        raw = os.read(fd, 8193)  # One overflow-detecting read, never an unbounded read_text.
    finally:
        os.close(fd)
    return parse_owned_java_stat(raw, pid, parent, birth)


class StartupDiagnostics:
    """At most two owned-child SIGQUIT requests; auxiliary data never earns readiness."""
    def __init__(self, child, started, deadline, sink, parent,
                 reader=read_owned_java_stat, send_signal=os.kill, clock=time.monotonic):
        self.child, self.started, self.deadline, self.sink = child, started, deadline, sink
        self.parent, self.reader, self.send_signal = parent, reader, send_signal
        self.clock = clock
        self.index, self.birth, self.birth_error = 0, None, None
        try:
            contract.require(child.poll() is None, 'java_diagnostic_child_exited')
            self.birth = reader(child.pid, parent, None)['starttime']
        except Exception as error:
            self.birth_error = type(error).__name__

    def maybe(self, ready, now):
        # Three CPU samples; the90-second action validates identity for its
        # signal but does not add a fourth CPU sample.
        points = (60, 85, 90, 110)
        if ready or self.index == len(points) or now < self.started + points[self.index]:
            return
        point = points[self.index]
        self.index += 1  # Consume before any effect; no retry on an unavailable sample.
        record = dict(startup_diagnostics='owned-java-snapshot', scheduled_elapsed_seconds=point,
                      elapsed_seconds=now - self.started, monotonic=now, sigquit_requested=False)
        try:
            contract.require(now < self.deadline and self.clock() < self.deadline, 'java_diagnostic_deadline')
            contract.require(self.birth is not None and self.birth_error is None, 'java_diagnostic_birth_unavailable')
            contract.require(self.child.poll() is None, 'java_diagnostic_child_exited')
            sample = self.reader(self.child.pid, self.parent, self.birth)
            contract.require(sample['pid'] == self.child.pid and sample['starttime'] == self.birth,
                             'java_diagnostic_identity_changed')
            contract.require(sample['state'] not in ('Z', 'X'), 'java_diagnostic_child_exited')
            # poll before the selected read keeps an unreaped owned PID from being
            # reused between identity validation and this single signal request.
            contract.require(self.clock() < self.deadline, 'java_diagnostic_deadline')
            record.update(status='observed', sampled_monotonic=self.clock())
            if point in (60, 85, 110):
                record['sample'] = sample
            else:
                record['identity'] = dict(pid=sample['pid'], starttime=sample['starttime'])
            if point in (90, 110):
                requested_at = self.clock()
                contract.require(requested_at < self.deadline, 'java_diagnostic_deadline')
                self.send_signal(self.child.pid, signal.SIGQUIT)
                record.update(sigquit_requested=True, requested_monotonic=requested_at)
        except Exception as error:
            record.update(status='unavailable', error=type(error).__name__)
        data = (json.dumps(record, sort_keys=True, separators=(',', ':'), allow_nan=False) + '\n').encode()
        contract.require(len(data) <= 2048, 'java_diagnostic_record_bound')
        Transcript.write_complete(self.sink, data, 'startup_diagnostic')
        self.sink.flush()


def is_startup_done_hint(line):
    # Retained26.3 formats level preparation with Locale.ROOT %.3fs.
    # This permits the first command; it never supplies command-response credit.
    text = contract.message(line)
    return text is not None and re.fullmatch(r'Done \([0-9]+\.[0-9]{3}s\)! For help, type "help"', text) is not None


def supervise_java(root, deadline, popen=subprocess.Popen, clock=time.monotonic,
                   rows=process_rows, writer_proof=whole_writer_proof, stderr=None):
    """Core for a future independently admitted world; tests replace all child execution."""
    contract.require(Path(root) == WORLD, 'fixed_world_path_required')
    contract.require(clock() < deadline, 'writer_deadline_before_transcript')
    require_no_other_processes(rows(), os.getpid())
    started = clock()
    contract.require(started < deadline, 'writer_deadline_before_transcript')
    # Share one absolute startup budget, retaining seven command windows and
    # five seconds for shutdown inside the existing Java deadline.
    contract.require(deadline - started >= 175, 'writer_startup_headroom')
    readiness_end = min(started + 125, deadline - 75)
    transcript = Transcript(Path(root) / 'console-transcript.jsonl', stderr, clock)
    child, selector = None, selectors.DefaultSelector()
    evidence, buffer = contract.ConsoleEvidence(), bytearray()
    command_end, startup_complete = None, False
    try:
        contract.require(clock() < deadline, 'writer_deadline_before_launch')
        child = popen(list(contract.JAVA), cwd=str(root), stdin=subprocess.PIPE,
                      stdout=subprocess.PIPE, stderr=subprocess.STDOUT, start_new_session=True)
        diagnostics = StartupDiagnostics(child, started, readiness_end, transcript.stderr, os.getpid(), clock=clock)
        selector.register(child.stdout, selectors.EVENT_READ)
        # Nonblocking stdin avoids a console write stalling the deadline loop.
        os.set_blocking(child.stdin.fileno(), False)
        while selector.get_map():
            now = clock()
            contract.require(now < deadline, 'writer_deadline')
            contract.require(evidence.ready or now < readiness_end, 'server_readiness_deadline')
            contract.require(command_end is None or now < command_end, 'console_response_deadline')
            diagnostics.maybe(evidence.ready, now)
            if (evidence.ready or (evidence.index == 0 and startup_complete)) and evidence.pending is None and evidence.index < len(contract.COMMANDS):
                command = evidence.send()
                payload = (command + '\n').encode('ascii')
                transcript.record('command', payload)
                contract.require(os.write(child.stdin.fileno(), payload) == len(payload), 'console_write_incomplete')
                command_end = min(deadline, readiness_end if command == 'help' else now + 10)
            for key, _ in selector.select(min(.05, max(0, deadline - clock()))):
                data = os.read(key.fileobj.fileno(), 4096)
                if not data:
                    selector.unregister(key.fileobj)
                    continue
                transcript.record('output', data)
                buffer.extend(data)
                contract.require(len(buffer) <= 32768, 'console_unterminated_line_bound')
                while b'\n' in buffer:
                    line, _, remaining = buffer.partition(b'\n')
                    buffer = bytearray(remaining)
                    decoded = line.rstrip(b'\r').decode('utf-8', errors='strict')
                    accepted = evidence.observe(decoded)  # Fatal checks precede startup gating.
                    if evidence.index == 0 and evidence.pending is None and is_startup_done_hint(decoded):
                        startup_complete = True
                    if accepted:
                        command_end = None
                        if evidence.index == len(contract.COMMANDS):
                            child.stdin.close()
            if child.poll() is not None and not selector.get_map():
                break
        contract.require(not buffer, 'unterminated_final_console_line')
        evidence.complete()
        child.wait(timeout=max(.001, min(5, deadline - clock())))
        proof = writer_proof(child)
        return {'writer_proof': proof, 'console_responses': evidence.responses,
                'transcript_bytes': transcript.used, 'zero_tick_claim': False}
    finally:
        selector.close()
        if child is not None:
            # Only the new owned group; unknown escaped descendants are left for
            # exact-container cleanup and never qualify for raw capture.
            if child.poll() is None:
                try:
                    owned = next(row for row in rows() if row['pid'] == child.pid)
                    contract.require(owned['pgrp'] == child.pid and owned['session'] == child.pid,
                                     'owned_java_group_not_confirmed')
                    os.killpg(child.pid, signal.SIGKILL)
                    child.wait(timeout=max(.001, min(1, deadline - clock())))
                except (StopIteration, ProcessLookupError):
                    pass
            for handle in (child.stdin, child.stdout):
                if handle is not None and not handle.closed:
                    handle.close()
        transcript.close()


def event(kind, **data):
    encoded = (json.dumps({'event': kind, **data}, separators=(',', ':')) + '\n').encode()
    contract.require(len(encoded) <= 128 * 1024, 'event_bound')
    sys.stdout.buffer.write(encoded); sys.stdout.buffer.flush()


def await_copy_ack(expected, deadline, stream=None, clock=time.monotonic):
    stream = sys.stdin.buffer if stream is None else stream
    selector = selectors.DefaultSelector()
    selector.register(stream, selectors.EVENT_READ)
    data = bytearray()
    try:
        while clock() < deadline:
            for key, _ in selector.select(min(.1, max(0, deadline - clock()))):
                piece = os.read(key.fileobj.fileno(), 256)
                contract.require(piece, 'ack_eof')
                data.extend(piece)
                contract.require(len(data) <= 256, 'ack_overflow')
                if b'\n' in data:
                    contract.require(bytes(data) == ('COPIED ' + expected + '\n').encode(), 'ack_identity')
                    return
        raise contract.Refusal('copy_ack_deadline')
    finally:
        selector.close()


def provision_world(consent, expected_scope, expected_digest, writer=None):
    """Validate before the first mutation; tests replace the writer completely."""
    acceptance.validate_optional(consent, expected_scope, expected_digest)
    properties = ''.join(key + '=' + value + '\n' for key, value in contract.REQUESTED.items()).encode('ascii')
    payloads = {'server.properties': properties, 'eula.txt': acceptance.ACCEPTED_EULA_BYTES}
    if writer is not None:
        return writer(WORLD, payloads)
    parent = os.open('/world', os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    descriptor = None
    try:
        info = os.fstat(parent)
        contract.require(info.st_uid == 1000 and stat.S_IMODE(info.st_mode) == 0o700,
                         'world_parent_custody')
        os.mkdir(WORLD.name, 0o700, dir_fd=parent)  # Exclusive; never reuse a world.
        descriptor = os.open(WORLD.name, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=parent)
        for name, data in payloads.items():
            fd = os.open(name, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600, dir_fd=descriptor)
            try:
                view = memoryview(data)
                while view:
                    written = os.write(fd, view)
                    contract.require(written > 0, 'provision_write_no_progress')
                    view = view[written:]
                os.fsync(fd)
            finally:
                os.close(fd)
    finally:
        if descriptor is not None:
            os.close(descriptor)
        os.close(parent)


def verify_localhost_binding(hostname=None, hosts_text=None):
    """Bounded local metadata only; no DNS query, socket connection or mutation."""
    hostname = socket.gethostname() if hostname is None else hostname
    contract.require(hostname == 'localhost', 'isolated_hostname_not_localhost')
    if hosts_text is None:
        with open('/etc/hosts', 'rb') as source:
            data = source.read(8193)
        contract.require(len(data) <= 8192, 'local_hosts_bound')
        hosts_text = data.decode('ascii')
    contract.require(isinstance(hosts_text, str) and len(hosts_text.encode()) <= 8192,
                     'local_hosts_bound')
    found = False
    for line in hosts_text.splitlines():
        fields = line.split('#', 1)[0].split()
        if len(fields) < 2 or hostname not in fields[1:]:
            continue
        try:
            loopback = ipaddress.ip_address(fields[0]).is_loopback
        except ValueError:
            loopback = False
        contract.require(loopback, 'localhost_non_loopback_mapping')
        found = True
    contract.require(found, 'localhost_mapping_missing')



def emit_runtime_diagnostics(probe, phase):
    """Stderr transcript only; do not change the stdout control-event protocol."""
    try:
        contract.require(phase in ("admission", "terminal_failure"), "diagnostic_phase")
        data = (json.dumps({"runtime_diagnostics": phase,
                            "values": probe.cgroup_diagnostics()},
                           separators=(",", ":"), ensure_ascii=True) + "\n").encode("ascii")
        contract.require(len(data) <= 4096, "diagnostic_transcript_bound")
        sys.stderr.buffer.write(data)
        sys.stderr.buffer.flush()
        return True
    except Exception:
        # A failed diagnostic cannot replace the original strict refusal.
        return False


def observe_prepared_world(probe, tree, work_seconds, consent, expected_scope, expected_digest):
    """Conditional future path; no current consent is supplied or inferred."""
    contract.require(0 < work_seconds <= 270, 'inner_remaining_work_bound')
    started = time.monotonic()
    end = started + work_seconds
    contract.require(os.getpid() == 1, 'supervisor_not_private_pid_one')
    contract.require(all(key in os.environ and os.environ[key] == '' for key in INJECTION_KEYS), 'java_injection_environment')
    runtime = probe.inspect_runtime()
    probe._diagnostics_namespace_admitted = True
    emit_runtime_diagnostics(probe, "admission")
    verify_input_mounts(runtime)
    verify_localhost_binding()
    before = tree.verified(Path('/reference-jdk'), min(end, time.monotonic() + 5))
    jar = jar_identity('/reference-artifact/server.jar', min(end, time.monotonic() + 5))
    provision_world(consent, expected_scope, expected_digest)
    contract.require(stat.S_ISDIR(WORLD.lstat().st_mode), 'prepared_world_missing')
    acceptance.validate_optional(consent, expected_scope, expected_digest)
    observation = supervise_java(WORLD, min(end - 55, started + 220))
    after = tree.verified(Path('/reference-jdk'), min(end, time.monotonic() + 5))
    jar_after = jar_identity('/reference-artifact/server.jar', min(end, time.monotonic() + 5))
    exported = contract.raw_capture(WORLD, '/exports', observation['writer_proof'], min(end - 25, time.monotonic() + 20))
    event('exports_ready', **exported, console_responses=observation['console_responses'],
          writer_proof=observation['writer_proof'], jdk_before=before, jdk_after=after,
          jar_before=jar, jar_after=jar_after, network_namespace=runtime['namespaces']['net'],
          cgroup=runtime['cgroup_configured_enforcement'])
    # Keep supervisor and tmpfs alive, with no JVM/writers, while host copies.
    await_copy_ack(exported['manifest_sha256'], end)
    event('finished', manifest_sha256=exported['manifest_sha256'])
    return 0


def read_admission(scope, receipt_digest, stream=None, clock=time.monotonic):
    stream = sys.stdin.buffer if stream is None else stream
    selector = selectors.DefaultSelector(); selector.register(stream, selectors.EVENT_READ)
    buffer, end = bytearray(), clock() + 10
    try:
        while clock() < end:
            for key, _ in selector.select(.05):
                data = os.read(key.fileobj.fileno(), 4096)
                contract.require(data, 'admission_eof')
                buffer.extend(data)
                contract.require(len(buffer) <= 4608, 'admission_frame_bound')
                if b'\n' not in buffer:
                    continue
                contract.require(buffer.endswith(b'\n') and buffer.count(b'\n') == 1 and
                                 buffer.startswith(b'ADMIT '), 'admission_frame')
                value = json.loads(buffer[6:-1])
                contract.require(set(value) == {'receipt', 'remaining_work_seconds'}, 'admission_fields')
                remaining = value['remaining_work_seconds']
                contract.require(type(remaining) is int and 45 <= remaining <= 270, 'admission_work_budget')
                consent = acceptance.decode(json.dumps(value['receipt'], separators=(',', ':')).encode())
                consent.validate(scope, receipt_digest)
                return consent, remaining
        raise contract.Refusal('admission_deadline')
    finally:
        selector.close()


def main(probe, tree, expected_scope=None, expected_digest=None):
    if expected_scope is None or expected_digest is None:
        event('refused', reason='EXPLICIT_PINNED_EULA_ACCEPTANCE_AND_RUN_CONSENT_REQUIRED_NO_JVM_LAUNCH')
        return 78
    try:
        consent, remaining = read_admission(expected_scope, expected_digest)
        return observe_prepared_world(probe, tree, remaining, consent, expected_scope, expected_digest)
    except Exception as error:
        if getattr(probe, '_diagnostics_namespace_admitted', False):
            emit_runtime_diagnostics(probe, 'terminal_failure')
        event('refused', reason=type(error).__name__ + ':' + str(error)[:256])
        return 78
