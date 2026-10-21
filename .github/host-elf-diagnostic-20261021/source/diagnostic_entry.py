"""Explicit metadata-only proposal. SOURCE ONLY pending ROOT review/publication.
One strict initial collection; no Engine, subprocess, network, artifact or JVM.
"""
import time
STARTED = time.monotonic()

import hashlib
import json
import os
from pathlib import Path
import signal
import stat
import sys
import types

SOURCE_ROOT = Path(__file__).absolute().parent
SOFT_END = STARTED + 58
HARD_END = STARTED + 60
CONTROL_READ_CAP = 131072
CONTROL_READ_BYTES = 0
FILES = ('profile_contract.py', 'elf_inventory.py', 'host_python_collector.py', 'diagnostic_entry.py')


def require(ok, reason):
    if not ok:
        raise RuntimeError(reason)


def tick():
    require(time.monotonic() < SOFT_END, 'original_absolute_soft58')


def ident(value):
    return (value.st_dev, value.st_ino, value.st_mode, value.st_uid, value.st_gid,
            value.st_nlink, value.st_size, value.st_mtime_ns, value.st_ctime_ns)


def read_control(name):
    """Only exact owned source controls; safe held ancestors, no source finder."""
    global CONTROL_READ_BYTES
    require(name in (*FILES, 'MANIFEST.json'), 'fixed_control_name')
    tick()
    path = SOURCE_ROOT/name
    parts = path.parts[1:]
    require(1 <= len(parts) <= 16, 'control_path_depth16')
    flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC
    parent = os.open('/', flags)
    fd = None
    try:
        for part in parts[:-1]:
            tick()
            value = os.fstat(parent)
            require(stat.S_ISDIR(value.st_mode) and value.st_uid in (0, os.geteuid())
                    and value.st_mode & 0o022 == 0, 'control_ancestor_owner_mode')
            following = os.open(part, flags, dir_fd=parent)
            os.close(parent); parent = following
        value = os.fstat(parent)
        require(stat.S_ISDIR(value.st_mode) and value.st_uid in (0, os.geteuid())
                and value.st_mode & 0o022 == 0, 'control_parent_owner_mode')
        before = os.stat(parts[-1], dir_fd=parent, follow_symlinks=False)
        require(stat.S_ISREG(before.st_mode) and before.st_nlink == 1
                and before.st_uid in (0, os.geteuid()) and before.st_mode & 0o022 == 0
                and 0 < before.st_size <= 65536, 'bounded_ordinary_control')
        fd = os.open(parts[-1], os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC | os.O_NONBLOCK, dir_fd=parent)
        require(ident(os.fstat(fd)) == ident(before), 'control_open_identity')
        data = bytearray()
        while len(data) < before.st_size:
            tick()
            amount = min(65536, before.st_size-len(data), CONTROL_READ_CAP-CONTROL_READ_BYTES)
            require(amount > 0, 'owned_control_read_cap128KiB')
            block = os.read(fd, amount); CONTROL_READ_BYTES += len(block)
            require(block, 'short_control')
            data.extend(block)
        require(ident(os.fstat(fd)) == ident(before)
                == ident(os.stat(parts[-1], dir_fd=parent, follow_symlinks=False)), 'control_bookend')
        return bytes(data)
    finally:
        if fd is not None: os.close(fd)
        os.close(parent)


def run():
    require(os.name == 'posix' and sys.flags.isolated and sys.flags.no_site
            and sys.flags.dont_write_bytecode and os.geteuid() != 0, 'explicit_nonroot_Linux_isolated_route')
    require(len(sys.argv) == 3 and sys.argv[1] == '--metadata-only'
            and len(sys.argv[2]) == 64 and all(c in '0123456789abcdef' for c in sys.argv[2]),
            'ROOT_reviewed_manifest_SHA_argument_required')
    require(signal.getitimer(signal.ITIMER_REAL) == (0.0, 0.0), 'single_initial_watchdog')
    previous = signal.getsignal(signal.SIGALRM)
    def expire(signum, frame):
        raise RuntimeError('original_absolute_hard60')
    signal.signal(signal.SIGALRM, expire)
    require(time.monotonic() < HARD_END, 'remaining_original_hard60')
    signal.setitimer(signal.ITIMER_REAL, HARD_END-time.monotonic())
    collector = None
    result = dict(schema='ironleaf-host-provider-diagnostic-result-v1', mode='metadata-only',
                  runtime_admitted=False, provenance_attested=False, reference_attempt_started=False,
                  controller_constructed=False, publication_or_runtime_authority=False,
                  source_controls_verified=False)
    try:
        raw = read_control('MANIFEST.json')
        require(hashlib.sha256(raw).hexdigest() == sys.argv[2], 'exact_ROOT_reviewed_source_manifest')
        result['source_manifest_sha256'] = hashlib.sha256(raw).hexdigest()
        manifest = json.loads(raw)
        require(manifest.get('schema') == 'ironleaf-host-provider-diagnostic-source-v1', 'diagnostic_source_schema')
        rows = {row['path']:row for row in manifest['files']}
        for name in FILES:
            data = read_control(name)
            require(name in rows and len(data) == rows[name]['bytes']
                    and hashlib.sha256(data).hexdigest() == rows[name]['sha256'], 'exact_owned_source_pin')
            if name == 'diagnostic_entry.py': continue
            module_name = name[:-3]
            require(module_name not in sys.modules, 'pinned_own_module_collision')
            module = types.ModuleType(module_name)
            module.__file__ = str(SOURCE_ROOT/name)
            sys.modules[module_name] = module
            exec(compile(data, module.__file__, 'exec'), module.__dict__)
        result['source_controls_verified'] = True
        contract = sys.modules['profile_contract']
        producer = sys.modules['host_python_collector']
        collector = producer.HostPythonCollector(sys.modules['elf_inventory'].parse_elf_reader,
                                                 started_monotonic=STARTED)
        collector.deadline = min(collector.deadline, SOFT_END)
        collector.hard_deadline = min(collector.hard_deadline, HARD_END)
        collector.inspect_docker_tool()  # Exact canonical file hash only; never execute it.
        spec = contract.make_spec(rows['diagnostic_entry.py']['sha256'],
            ['hashlib','json','os','pathlib','signal','stat','sys','time','types'])
        profile = collector.inspect_python(spec)  # Exactly one strict original collection.
        result.update(status='COMPLETE_NO_FAILURE_OBSERVED', profile_sha256=profile['manifest_sha256'],
                      declared_file_count=len(profile['files']))
    except Exception as failure:
        result.update(status='COLLECTION_REFUSED', failure=dict(type=type(failure).__name__, reason=str(failure)[:512]))
    finally:
        # Failure context is already captured while the original file FD is held.
        # Never reopen/retry the rejected file from this entry.
        result['source_identity_basis'] = 'Initial same-held-FD fullSHA and identitybookends; exactbytescompiled'
        result['second_source_body_pass'] = False  # Preserve the original128KiB control read cap.
        result['control_source_bytes_read'] = CONTROL_READ_BYTES
        if collector is not None:
            result['failure_context'] = collector._diagnostic_failure_context
            result['collector'] = dict(entries=collector.entries, body_read_bytes=collector.read_bytes,
                elapsed_seconds=time.monotonic()-STARTED, terminal_failed=collector._failed,
                soft_absolute=collector.deadline, hard_absolute=collector.hard_deadline)
        signal.setitimer(signal.ITIMER_REAL, 0)
        signal.signal(signal.SIGALRM, previous)
    data = json.dumps(result, sort_keys=True, separators=(',', ':'), allow_nan=False).encode()+b'\n'
    require(len(data) <= 65536, 'bounded_diagnostic_JSON64KiB')
    require(sys.stdout.buffer.write(data) == len(data), 'diagnostic_stdout_short_write')
    sys.stdout.buffer.flush()
    return 2 if result['status'] == 'COLLECTION_REFUSED' else 0


if __name__ == '__main__':
    raise SystemExit(run())
