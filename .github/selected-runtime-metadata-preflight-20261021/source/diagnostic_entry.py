"""Explicit metadata-only proposal. SOURCE ONLY pending ROOT review/publication.
One selected collection and pure alias-plan diagnostic; no Engine, subprocess, network or JVM.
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


# Exact future helper import union from frozen worker manifest 6c1b4243; no imports executed here.
FUTURE_REQUIRED_IMPORTS = ['ast', 'base64', 'contextlib', 'dataclasses', 'datetime', 'errno', 'gzip', 'hashlib', 'ipaddress', 'json', 'math', 'os', 'pathlib', 're', 'resource', 'selectors', 'signal', 'socket', 'stat', 'struct', 'subprocess', 'sys', 'tarfile', 'time', 'types', 'urllib.parse', 'urllib.request', 'zlib']
FUTURE_WORKER_MANIFEST_SHA256 = '6c1b42430a2d734809d867f772917290c5dd4a60dd504c102fa8bb152196d9da'
FUTURE_WORKER_SHA256 = '5df09c6453532638288a2a4e98762d4adc2f923671a8dcc83ae6bd569f546f3d'


def inspect_selected(collector, contract, spec, result):
    """One strict selected collection, then one pure plan; never follow a refusal."""
    collector.inspect_docker_tool()  # File identity/hash only, never the Docker CLI.
    profile = collector.inspect_python(spec)
    result.update(profile_sha256=profile['manifest_sha256'],
        spec_sha256=profile['spec_sha256'],
        counts=dict(files=len(profile['files']), ELF_objects=len(profile['elf_objects']),
            stdlib_links=len(profile['stdlib_links_metadata_only']),
            stdlib_directories=len(profile['stdlib_directories']),
            relocatable_DATA=len(profile['relocatable_data_certificates'])),
        collection_complete=True, phase='pure_live_mount_plan')
    tick()
    plan = contract.live_mount_plan(profile, spec, provider_bind_budget=256)
    tick()
    result.update(status='SELECTED_METADATA_PLAN_PASSED_RUNTIME_UNVERIFIED',
        alias_plan_passed=True, provider_bind_count=plan['provider_bind_count'],
        provider_mountpoint_node_count=plan['provider_mountpoint_node_count'],
        phase='selected_metadata_complete')


def record_failure(result, failure):
    reason = str(failure)
    result.update(status='SELECTED_METADATA_REFUSED', alias_plan_passed=False,
        failure=dict(type=type(failure).__name__, reason=reason[:4096],
            reason_characters_omitted=max(0, len(reason)-4096)))


def static_groups():
    # These labels preserve all 12 combined checklist groups; none asserts live qualification.
    return [dict(group=name, status=status) for name, status in (
        ('Source and control transport', 'THIS_PACKET_SOURCE_PINS_ONLY'),
        ('Actual selected Python files and links', 'SEE_CURRENT_SELECTED_METADATA_OUTCOME'),
        ('Executable versus DATA and ELF tags', 'SOURCE_MODELS_PASS_ACTUAL_PROFILE_NOT_EXPORTED'),
        ('Aggregate alias diagnostics', 'EIGHT_PRIOR_SYNTHETIC_MODELS_PASS_CURRENT_OUTCOME_BOUNDED'),
        ('Pinned Java archive extraction links and classification', 'UNVERIFIED'),
        ('Java ELF dependencies and helper APIs', 'UNVERIFIED'),
        ('Docker command paths and effective read-only mounts', 'FILE_ONLY_NOT_EXECUTED_OR_MOUNTED'),
        ('Temporary quota cgroup and launch prerequisites', 'UNVERIFIED'),
        ('World settings and console sequence', 'UNVERIFIED_NO_JVM'),
        ('SavedData and exact six-file export', 'UNVERIFIED_NO_JVM'),
        ('Export cleanup and transport readback', 'CURRENT_JOB_READBACK_REQUIRED_NO_CAPTURE_EXPORT'),
        ('Original diagnostic comparison', 'UNRUN_NO_GENUINE_FIXTURE'))]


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
    result = dict(schema='ironleaf-selected-runtime-metadata-preflight-result-v1', mode='metadata-only',
                  runtime_admitted=False, provenance_attested=False, reference_attempt_started=False,
                  controller_constructed=False, publication_or_runtime_authority=False,
                  source_controls_verified=False, collection_complete=False, alias_plan_passed=False,
                  phase='source_controls', whole_runtime_readiness='NOT_READY_FOR_CAPTURE',
                  started_monotonic=STARTED, soft_absolute=SOFT_END, hard_absolute=HARD_END,
                  limits=dict(provider_body_read_bytes=536870912, provider_entries=2048,
                      depth=16, control_source_bytes=131072, stdout_JSON_bytes=65536),
                  Docker_CLI_executed=False, vendor_staging_started=False, JVM_started=False,
                  genuine_comparisons=0, static_preflight_groups=static_groups(),
                  future_worker_manifest_sha256=FUTURE_WORKER_MANIFEST_SHA256,
                  future_worker_sha256=FUTURE_WORKER_SHA256)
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
            started_monotonic=STARTED,
            relocatable_parser=sys.modules['elf_inventory'].parse_relocatable_data_reader)
        collector.deadline = min(collector.deadline, SOFT_END)
        collector.hard_deadline = min(collector.hard_deadline, HARD_END)
        spec = contract.make_spec(rows['diagnostic_entry.py']['sha256'], FUTURE_REQUIRED_IMPORTS)
        result['phase'] = 'selected_collection'
        inspect_selected(collector, contract, spec, result)
    except Exception as failure:
        record_failure(result, failure)
    finally:
        # Failure context is already captured while the original file FD is held.
        # Never reopen/retry the rejected file from this entry.
        result['source_identity_basis'] = 'Initial same-held-FD fullSHA and identitybookends; exactbytescompiled'
        result['second_source_body_pass'] = False  # Preserve the original128KiB control read cap.
        result['control_source_bytes_read'] = CONTROL_READ_BYTES
        result['elapsed_seconds'] = time.monotonic()-STARTED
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
    return 2 if result['status'] == 'SELECTED_METADATA_REFUSED' else 0


if __name__ == '__main__':
    raise SystemExit(run())
