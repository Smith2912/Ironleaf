"""Original finite console and export contracts; importing performs no runtime work."""
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import stat
import tarfile
import time

MIB = 1024 * 1024
EXPORT_CAP = 128 * MIB
RAW_CAP = 120 * MIB
METADATA_CAP = MIB
TRANSCRIPT_CAP = 6 * MIB
FILE_COUNT = 4096
COMMANDS = ('help', 'time query gametime', 'forceload add 0 0',
            'forceload query 0 0', 'time query gametime', 'save-all flush',
            'time query gametime', 'stop')
REQUESTED = {'level-name': 'world', 'level-seed': '0', 'level-type': 'minecraft:normal',
             'generator-settings': '{}', 'online-mode': 'true', 'server-ip': '127.0.0.1',
             'server-port': '25565', 'max-players': '1', 'enable-query': 'false',
             'enable-rcon': 'false'}
JAVA = ('/reference-jdk/bin/java', '-Xint', '-XX:+UseSerialGC',
        '-XX:ActiveProcessorCount=2', '-XX:-UsePerfData', '-Djava.io.tmpdir=/tmp', '-Xms64m', '-Xmx1536m',
        '-jar', '/reference-artifact/server.jar', '--nogui')


class Refusal(Exception):
    pass


def require(value, reason):
    if not value:
        raise Refusal(reason)


def safe_name(name):
    require(isinstance(name, str) and 0 < len(name) <= 240, 'path_length')
    require(not name.startswith('/') and '\\' not in name and '\x00' not in name, 'unsafe_path')
    require(all(part not in ('', '.', '..') for part in name.split('/')), 'path_traversal')
    require(re.fullmatch(r'[A-Za-z0-9_./-]+', name) is not None, 'path_characters')
    return name


def message(line):
    # Release-specific semantics remain conservative: unfamiliar output refuses.
    require(len(line.encode()) <= 16384, 'console_line_bound')
    match = re.fullmatch(r'\[[^\]\r\n]{1,100}\] \[Server thread/INFO\]: (.*)', line)
    return match[1] if match else None


def fatal_output(line):
    """Finite retained26.3 fatal server events, separate from command replies."""
    require(len(line.encode()) <= 16384, 'console_line_bound')
    record = re.fullmatch(r'\[[^\]\r\n]{1,100}\] \[(ServerMain|Server thread)/(INFO|WARN|ERROR|FATAL)\]: (.*)', line)
    if record is None:
        return False
    thread, severity, text = record.groups()
    if thread == 'ServerMain':
        if severity in ('ERROR', 'FATAL'):
            return text in ('Failed to start the minecraft server',
                'Failed to load world data. World files may be corrupted. Shutting down.')
        return severity == 'WARN' and text == ("Failed to load datapacks, can't proceed with server load. "
            'You can either fix your datapacks or reset to vanilla with --safeMode')
    return (severity == 'ERROR' and text == 'Encountered an unexpected exception'
            or severity == 'WARN' and text == '**** FAILED TO BIND TO PORT!')


def semantic(command, line):
    """The issued command's retained26.3 console reply grammar, not log keywords."""
    text = message(line)
    if text is None or not text.startswith('System chat: ') or command not in COMMANDS:
        return None
    text = text[len('System chat: '):]
    common_failure = text in ('Unknown or incomplete command. See below for error',
        'Incorrect argument for command',
        'An unexpected error occurred while trying to execute that command')
    failures = {
        'help': ('Unknown command or insufficient permissions',),
        'forceload add 0 0': ('No chunks were marked for force loading', 'That position is out of this world!'),
        'forceload query 0 0': ('Chunk at [0, 0] in minecraft:overworld is not marked for force loading',
                               'That position is out of this world!'),
        'save-all flush': ('Unable to save the game (is there enough disk space?)',),
    }
    require(not common_failure and text not in failures.get(command, ()), 'console_semantic_error')
    if command == 'help' and re.fullmatch(r'/help(?: \[<command>\])?', text):
        return {'help_observed': text}
    if command == 'time query gametime':
        found = re.fullmatch(r'The game time is ([0-9]{1,19}) tick\(s\)', text)
        if found:
            require(int(found[1]) < 2**63, 'gametime_bound')
            return {'gametime_observed': int(found[1])}
    expected = {
        'forceload add 0 0': 'Marked chunk [0, 0] in minecraft:overworld to be force loaded',
        'forceload query 0 0': 'Chunk at [0, 0] in minecraft:overworld is marked for force loading',
        'save-all flush': 'Saved the game',
        'stop': 'Stopping the server',
    }
    return {'response_observed': text} if expected.get(command) == text else None


class ConsoleEvidence:
    """One outstanding fixed command; retain actual success text and tick observations."""
    def __init__(self):
        self.index, self.pending = 0, None
        self.responses = []
        self.ready = False
        self.startup_log_hint = False
        self.phase = 'startup'

    def observe(self, line):
        require(not fatal_output(line), 'console_fatal_server_error')
        text = message(line)
        if text is not None:
            if re.fullmatch(r'Done \([0-9.]+s\)! For help, type "help"', text):
                self.startup_log_hint = True
        if self.pending is None:
            return False
        found = semantic(self.pending, line)
        if found is None:
            require(not any(semantic(command, line) is not None for command in set(COMMANDS)
                            if command != self.pending), 'console_response_out_of_order')
            return False
        if self.pending == 'help':
            self.ready = True  # Actual read-only command response; Done is only a hint.
        ticks = [row['gametime_observed'] for row in self.responses if 'gametime_observed' in row]
        if 'gametime_observed' in found and ticks:
            require(found['gametime_observed'] >= ticks[-1], 'gametime_went_backwards')
        self.responses.append({'command': self.pending, **found})
        self.index += 1
        self.pending = None
        self.phase = 'complete' if self.index == len(COMMANDS) else 'ready'
        return True

    def send(self):
        require((self.ready or self.index == 0) and self.pending is None and self.index < len(COMMANDS), 'console_command_order')
        self.pending = COMMANDS[self.index]
        self.phase = 'awaiting-help' if self.index == 0 else 'awaiting-command'
        return self.pending

    def complete(self):
        require(self.index == len(COMMANDS) and self.pending is None and self.phase == 'complete',
                'incomplete_console_evidence')


def regular_open(path):
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW)
    info = os.fstat(fd)
    if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1:
        os.close(fd)
        raise Refusal('not_single_link_regular_file')
    return fd, info


def stable_copy(source, destination, available, deadline):
    fd, before = regular_open(source)
    try:
        require(before.st_size <= available, 'raw_capture_capacity')
        target = os.open(destination, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600)
        total, digest = 0, hashlib.sha256()
        try:
            while True:
                require(time.monotonic() < deadline, 'capture_deadline')
                piece = os.read(fd, min(65536, available - total + 1))
                if not piece:
                    break
                require(total + len(piece) <= available, 'raw_capture_capacity')
                view = memoryview(piece)
                while view:
                    written = os.write(target, view)
                    require(written > 0, 'copy_no_progress')
                    view = view[written:]
                total += len(piece)
                digest.update(piece)
            after = os.fstat(fd)
            require((before.st_dev, before.st_ino, before.st_size, before.st_mtime_ns) ==
                    (after.st_dev, after.st_ino, after.st_size, after.st_mtime_ns) and
                    total == before.st_size, 'source_changed_during_capture')
            os.fsync(target)
        finally:
            os.close(target)
    finally:
        os.close(fd)
    return {'bytes': total, 'sha256': digest.hexdigest()}


def raw_capture(root, exports, writer_proof, deadline, requested=None):
    """Call only after the JVM and every other writer process have disappeared."""
    require(writer_proof == {'jvm_exit_code': 0, 'other_processes': [], 'all_children_reaped': True},
            'whole_writer_quiescence_required')
    root, exports = Path(root), Path(exports)
    require(stat.S_ISDIR(root.lstat().st_mode) and stat.S_ISDIR(exports.lstat().st_mode), 'capture_root_link')
    require(next(exports.iterdir(), None) is None, 'export_collision')
    inventory, stack = [], [(root, '')]
    while stack:
        parent, prefix = stack.pop()
        require(time.monotonic() < deadline, 'inventory_deadline')
        entries = []
        for entry in parent.iterdir():
            require(time.monotonic() < deadline, 'inventory_listing_deadline')
            require(len(entries) < FILE_COUNT, 'directory_entry_count')
            entries.append(entry)
        for entry in sorted(entries):
            name = safe_name(prefix + entry.name)
            require(name.count('/') < 16, 'tree_depth')
            info = entry.lstat()
            require(len(inventory) < FILE_COUNT, 'inventory_count')
            if stat.S_ISDIR(info.st_mode):
                inventory.append({'path': name, 'kind': 'directory'})
                stack.append((entry, name + '/'))
            else:
                require(stat.S_ISREG(info.st_mode) and info.st_nlink == 1, 'unexpected_world_file_type')
                inventory.append({'path': name, 'kind': 'ordinary', 'bytes': info.st_size})
    selected = ('server.properties', 'world/level.dat', 'world/level.dat_old',
                'world/region/r.0.0.mca', 'console-transcript.jsonl')
    available_names = {row['path'] for row in inventory if row['kind'] == 'ordinary'}
    output, total = {}, 0
    (exports / 'raw').mkdir(mode=0o700)
    for name in selected:
        if name not in available_names:
            continue
        destination = exports / 'raw' / name
        destination.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
        row = stable_copy(root / name, destination, RAW_CAP - total, deadline)
        output['raw/' + name] = row
        total += row['bytes']
    manifest = {'schema': 'ironleaf-origin-partial-raw-v1', 'writer_proof': writer_proof,
                'requested_chunks': [[0, 0]], 'actual_chunk_coverage': 'unknown; raw region presence is not chunk decoding',
                'generation_identity': 'unestablished by archive provenance or raw capture',
                'zero_tick_claim': False, 'requested_properties': requested or REQUESTED,
                'accepted_settings': 'unknown; command successes apply only to recorded commands',
                'effective_settings': 'unknown; retained properties/level.dat require later analysis',
                'raw_files': output, 'missing_raw_paths': [x for x in selected if x not in available_names],
                'world_tree_inventory': inventory, 'logical_export_bytes': total}
    data = (json.dumps(manifest, sort_keys=True, separators=(',', ':')) + '\n').encode()
    require(len(data) <= METADATA_CAP and total + len(data) <= RAW_CAP + METADATA_CAP, 'manifest_capacity')
    with (exports / 'manifest.json').open('xb') as out:
        out.write(data)
    return {'manifest_sha256': hashlib.sha256(data).hexdigest(), 'raw_files': len(output),
            'missing_raw_paths': manifest['missing_raw_paths'], 'logical_export_bytes': total + len(data)}


def verify_tar(path, expected_manifest_sha256, deadline):
    """Inspect only the future docker-cp export TAR, never extract paths to the host."""
    require(Path(path).stat().st_size <= EXPORT_CAP, 'host_tar_capacity')
    digests, manifest = {}, None
    with tarfile.open(path, mode='r|') as archive:
        count = 0
        for member in archive:
            require(time.monotonic() < deadline, 'tar_validation_deadline')
            count += 1
            require(count <= FILE_COUNT, 'tar_member_count')
            name = member.name
            while name.startswith('./'):
                name = name[2:]
            if member.isdir() and name in ('', '.', 'exports'):
                continue
            if name.startswith('exports/'):
                name = name[len('exports/'):]
            name = safe_name(name.rstrip('/') if member.isdir() else name)
            require(not member.issym() and not member.islnk() and not member.issparse(), 'unsafe_tar_member')
            if member.isdir():
                require(name == 'raw' or name.startswith('raw/'), 'unexpected_tar_directory')
                continue
            require(member.isfile() and name not in digests, 'tar_type_or_duplicate')
            require(name == 'manifest.json' or name.startswith('raw/'), 'unexpected_tar_file')
            require(0 <= member.size <= RAW_CAP, 'tar_file_size')
            stream = archive.extractfile(member)  # Bytes only; no extraction to filesystem paths.
            require(stream is not None, 'tar_missing_file_stream')
            digest, total, metadata = hashlib.sha256(), 0, bytearray()
            while True:
                require(time.monotonic() < deadline, 'tar_read_deadline')
                piece = stream.read(65536)
                if not piece:
                    break
                total += len(piece); digest.update(piece)
                if name == 'manifest.json':
                    require(total <= METADATA_CAP, 'tar_manifest_bound')
                    metadata.extend(piece)
            require(total == member.size, 'tar_short_file')
            digests[name] = {'bytes': total, 'sha256': digest.hexdigest()}
            if name == 'manifest.json':
                require(digest.hexdigest() == expected_manifest_sha256, 'manifest_transfer_identity')
                manifest = json.loads(metadata)
    require(manifest is not None and manifest['schema'] == 'ironleaf-origin-partial-raw-v1', 'manifest_missing')
    actual = {key: value for key, value in digests.items() if key != 'manifest.json'}
    require(actual == manifest['raw_files'], 'tar_inventory_mismatch')
    require(sum(row['bytes'] for row in actual.values()) <= RAW_CAP, 'tar_aggregate_raw_capacity')
    return {'tar_regular_files': len(digests), 'manifest_sha256': expected_manifest_sha256,
            'missing_raw_paths': manifest['missing_raw_paths'], 'actual_chunk_coverage': manifest['actual_chunk_coverage']}
