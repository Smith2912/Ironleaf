"""Source-only finite container provider view; no body reads or admission.

Caller supplies a validated V6 profile/plan and the already bounded, parsed
mountinfo rows. The caller retains the one original collection watchdog, read
ledger and absolute deadline. This module installs no timer and runs no entry.
"""
import hashlib
import json
import os
import re
import stat
import time

SCHEMA = 'ironleaf-container-provider-view-v2'
STDLIB = '/usr/lib/python3.12'
AUXILIARY_SOURCE = '/etc/python3.12/sitecustomize.py'
MAX_ENTRIES = 2048
MAX_BYTES = 1048576
MAX_DEPTH = 16
MAX_MOUNTINFO = 65536


class ViewError(ValueError):
    pass


def _need(ok, reason):
    if not ok:
        raise ViewError(reason)


def _json(value):
    return json.dumps(value, sort_keys=True, separators=(',', ':'),
                      ensure_ascii=True, allow_nan=False).encode('ascii')


def digest(view):
    raw = _json(view)
    _need(len(raw) <= MAX_BYTES, 'view_one_MiB')
    return hashlib.sha256(raw).hexdigest()


def _path(path):
    return (isinstance(path, str) and len(path) <= 512
            and re.fullmatch(r'/[A-Za-z0-9_./+\-]+', path) is not None
            and 1 <= len(path.split('/')[1:]) <= MAX_DEPTH
            and all(v not in ('', '.', '..') for v in path.split('/')[1:]))


def _id(info):
    return [info.st_dev, info.st_ino, info.st_mode, info.st_uid, info.st_gid,
            info.st_nlink, info.st_size, info.st_mtime_ns, info.st_ctime_ns]


def _identity(value, kind, *, root_owned=False):
    _need(isinstance(value, list) and len(value) == 9
          and all(type(v) is int for v in value), 'identity_shape')
    predicate = {'file': stat.S_ISREG, 'directory': stat.S_ISDIR,
                 'link': stat.S_ISLNK}[kind]
    _need(predicate(value[2]) and value[3] >= 0, 'identity_type_owner')
    if root_owned:
        _need(value[3] == 0, 'stdlib_root_owner')
    if kind == 'file':
        _need(value[5] == 1 and value[6] >= 0, 'ordinary_single_link_file')
    if kind != 'link':
        _need(stat.S_IMODE(value[2]) & 0o022 == 0, 'identity_mode')


def _validate(view):
    _need(type(view) is dict and set(view) == {
        'schema', 'source_profile_sha256', 'stdlib_root', 'files', 'directories',
        'links', 'file_bindings', 'python_source_bindings', 'runtime_admitted', 'provenance_attested',
        'reference_attempt_started'}, 'view_fields')
    _need(view['schema'] == SCHEMA and view['stdlib_root'] == STDLIB, 'view_schema_root')
    _need(isinstance(view['source_profile_sha256'], str)
          and re.fullmatch('[0-9a-f]{64}', view['source_profile_sha256']), 'profile_digest')
    for name in ('runtime_admitted', 'provenance_attested', 'reference_attempt_started'):
        _need(view[name] is False, 'view_qualification_flag')
    nodes = {}
    for key, kind in (('files', 'file'), ('directories', 'directory'), ('links', 'link')):
        rows = view[key]
        _need(isinstance(rows, list), 'view_inventory_list')
        for row in rows:
            _need(isinstance(row, list) and len(row) == (3 if kind == 'link' else 2), 'view_row')
            path, ident = row[:2]
            _need(_path(path) and (path == STDLIB or path.startswith(STDLIB + '/'))
                  and path not in nodes, 'view_unique_stdlib_path')
            _identity(ident, kind, root_owned=True)
            if kind == 'link':
                _need(isinstance(row[2], str) and 0 < len(row[2]) <= 512
                      and row[2].isascii() and '\x00' not in row[2], 'view_link_target')
            nodes[path] = (kind, row)
    _need(0 < len(nodes) <= MAX_ENTRIES and nodes.get(STDLIB, (None,))[0] == 'directory',
          'view_complete_root_count')
    for path in nodes:
        if path != STDLIB:
            _need(nodes.get(path.rsplit('/', 1)[0], (None,))[0] == 'directory', 'view_parent')
    bindings = view['file_bindings']
    _need(isinstance(bindings, list) and 0 < len(bindings) < 256, 'view_file_bind_count')
    destinations = set()
    for row in bindings:
        _need(isinstance(row, list) and len(row) == 2 and _path(row[0]), 'view_binding_row')
        destination, ident = row
        _need(destination != STDLIB and not destination.startswith(STDLIB + '/')
              and destination not in destinations, 'view_binding_destination')
        _identity(ident, 'file')
        destinations.add(destination)
    _need('/usr/bin/python3.12' in destinations, 'view_Python_binding')
    sources = view['python_source_bindings']
    _need(type(sources) is list and len(sources) <= 1, 'view_python_source_bindings')
    for row in sources:
        _need(type(row) is list and len(row) == 3 and row[0] == AUXILIARY_SOURCE
              and row[2] == 'python_source', 'view_exact_python_source_role')
        _identity(row[1], 'file', root_owned=True)
        _need([row[0], row[1]] in bindings and 0 <= row[1][6] <= 65536,
              'view_python_source_file_binding')
    _need((AUXILIARY_SOURCE in destinations) == bool(sources), 'view_python_source_role_complete')
    _need(len(nodes) + len(bindings) <= MAX_ENTRIES, 'view_unique_node_cap')
    _need(len(_json(view)) <= MAX_BYTES, 'view_one_MiB')
    return nodes


def make_view(profile, plan):
    """Project already validated host metadata, never inspect a host here."""
    _need(type(profile) is dict and type(plan) is dict, 'profile_plan_types')
    claimed = profile.get('manifest_sha256')
    actual = hashlib.sha256(_json({k: v for k, v in profile.items()
                                  if k != 'manifest_sha256'})).hexdigest()
    _need(claimed == actual and plan.get('profile_sha256') == actual, 'current_profile_plan_binding')
    _need(profile.get('schema') == 'ironleaf-host-python-profile-v6'
          and plan.get('schema') == 'ironleaf-live-provider-mount-plan-v1'
          and plan.get('new_regular_payload_copy_bytes') == 0, 'validated_V6_live_plan')
    for name in ('runtime_admitted', 'provenance_attested', 'reference_attempt_started'):
        _need(profile.get(name) is False and plan.get(name) is False, 'input_qualification_flags')
    view = dict(schema=SCHEMA, source_profile_sha256=actual, stdlib_root=STDLIB,
                files=[], directories=[], links=[], file_bindings=[], python_source_bindings=[],
                runtime_admitted=False, provenance_attested=False, reference_attempt_started=False)
    sources = {}
    for row in profile['files']:
        _need(row['source'] not in sources, 'duplicate_profile_source')
        sources[row['source']] = row
        ids = [row[key] for key in ('identity_before', 'identity_opened',
                                   'identity_fd_after', 'identity_name_after')]
        _need(all(value == ids[0] for value in ids), 'host_file_bookends')
        if row['kind'] in ('stdlib_file', 'stdlib_elf', 'stdlib_relocatable_data'):
            view['files'].append([row['source'], ids[0]])
    for row in profile['stdlib_directories']:
        _need(row['identity_before'] == row['identity_after'] == row['identity_late'],
              'host_directory_bookends')
        view['directories'].append([row['source'], row['identity_before']])
    for row in profile['stdlib_links_metadata_only']:
        _need(row['identity_before'] == row['identity_after'] == row['identity_late'],
              'host_link_bookends')
        view['links'].append([row['source'], row['identity_before'], row['target']])
    _need(isinstance(plan.get('closed_stdlib_aliases'), dict)
          and set(plan['closed_stdlib_aliases']) == {row[0] for row in view['links']},
          'validated_closed_alias_inventory')
    directories = dict(view['directories'])
    root_mounts = 0
    for mount in plan['mounts']:
        _need(mount.get('readonly') is True, 'plan_readonly')
        if mount.get('kind') == 'directory':
            root_mounts += 1
            _need(mount['source'] == mount['destination'] == STDLIB
                  and mount.get('bind_nonrecursive') is True
                  and mount['identity'] == directories.get(STDLIB)
                  and mount.get('complete_tree_profile_sha256') == actual, 'plan_exact_stdlib_root')
        else:
            _need(mount.get('kind') == 'file' and mount['source'] in sources, 'plan_file_source')
            source = sources[mount['source']]
            _need(source['kind'] not in ('stdlib_file', 'stdlib_elf', 'stdlib_relocatable_data')
                  and mount['identity'] == source['identity_before']
                  and mount['destination'] in source['destinations'], 'plan_file_identity_destination')
            view['file_bindings'].append([mount['destination'], mount['identity']])
            if source['kind'] == 'auxiliary_python_source':
                _need(source['source'] == mount['destination'] == AUXILIARY_SOURCE,
                      'plan_exact_python_source_binding')
                view['python_source_bindings'].append([mount['destination'], mount['identity'], 'python_source'])
    _need(root_mounts == 1, 'plan_single_stdlib_root')
    expected_bindings = sorted(
        [destination, row['identity_before']]
        for row in profile['files'] if row['kind'] not in ('stdlib_file', 'stdlib_elf', 'stdlib_relocatable_data')
        for destination in row['destinations'])
    _need(sorted(view['file_bindings']) == expected_bindings, 'complete_native_binding_projection')
    for key in ('files', 'directories', 'links', 'file_bindings', 'python_source_bindings'):
        view[key].sort(key=lambda row: row[0])
    _validate(view)
    # Detach every nested identity from mutable host reports.
    return json.loads(_json(view))


def _tick(deadline):
    _need(type(deadline) in (int, float) and 0 <= deadline < float('inf')
          and time.monotonic() < deadline, 'original_absolute_deadline')


def _mounts(view, rows):
    # Rows are the original runtime probe's already parsed64KiB mountinfo input.
    _need(isinstance(rows, list) and 0 < len(rows) <= 128
          and len(_json(rows)) <= MAX_MOUNTINFO, 'bounded_reused_mountinfo_rows')
    by_path = {}
    for row in rows:
        _need(type(row) is dict and isinstance(row.get('path'), str)
              and isinstance(row.get('options'), list), 'mount_row')
        path = row['path']
        _need(path not in by_path, 'stacked_mounts')
        _need(not path.startswith(STDLIB + '/'), 'nested_stdlib_mount')
        by_path[path] = row
    expected = [STDLIB, *(row[0] for row in view['file_bindings'])]
    for path in expected:
        options = by_path.get(path, {}).get('options', [])
        _need('ro' in options and 'rw' not in options, 'provider_actual_readonly_mount')


def _safe_directory(fd):
    info = os.fstat(fd)
    _need(stat.S_ISDIR(info.st_mode) and info.st_uid in (0, os.geteuid())
          and stat.S_IMODE(info.st_mode) & 0o022 == 0, 'container_ancestor_policy')


def _open(path, directory, deadline):
    _need(_path(path), 'open_fixed_view_path')
    flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC
    current = os.open('/', flags)
    try:
        _safe_directory(current)
        parts = path.split('/')[1:]
        for part in parts[:-1]:
            _tick(deadline)
            following = os.open(part, flags, dir_fd=current)
            os.close(current)
            current = following
            _safe_directory(current)
        _tick(deadline)
        final_flags = flags if directory else os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC | os.O_NONBLOCK
        return os.open(parts[-1], final_flags, dir_fd=current)
    finally:
        os.close(current)


def _readonly(fd):
    _need(os.fstatvfs(fd).f_flag & os.ST_RDONLY != 0, 'provider_statvfs_readonly')


def verify_view(view, expected_digest, deadline, mount_rows):
    """Verify actual finite namespace metadata; no payload hash or Java action.

    deadline is the caller's unchanged collection cutoff, never a new duration.
    mount_rows must be parsed from the caller's single bounded mountinfo read.
    Returned counts describe repeated observations of already qualified nodes,
    not a fresh discovery allowance or provenance/runtime attestation.
    """
    _tick(deadline)
    _need(digest(view) == expected_digest, 'source_bound_view_digest')
    nodes = _validate(view)
    _mounts(view, mount_rows)
    seen = set()
    root_fd = _open(STDLIB, True, deadline)

    def leaf(fd, name, path):
        _tick(deadline)
        _need(path in nodes and path not in seen, 'unexpected_or_duplicate_stdlib_entry')
        kind, row = nodes[path]
        before = os.stat(name, dir_fd=fd, follow_symlinks=False)
        _need(_id(before) == row[1], 'container_leaf_identity')
        seen.add(path)
        if kind == 'directory':
            child = os.open(name, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC, dir_fd=fd)
            try:
                walk(child, path)
            finally:
                os.close(child)
        elif kind == 'file':
            child = os.open(name, os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC | os.O_NONBLOCK, dir_fd=fd)
            try:
                _need(_id(os.fstat(child)) == row[1], 'container_open_file_identity')
                _readonly(child)
                _need(_id(os.fstat(child)) == row[1], 'container_final_file_identity')
            finally:
                os.close(child)
        else:
            _need(os.readlink(name, dir_fd=fd) == row[2], 'container_symlink_target')
        _need(_id(os.stat(name, dir_fd=fd, follow_symlinks=False)) == row[1], 'container_leaf_bookend')

    def walk(fd, path):
        _tick(deadline)
        _need(_id(os.fstat(fd)) == nodes[path][1][1], 'container_directory_identity')
        _readonly(fd)
        with os.scandir(fd) as entries:
            for entry in entries:
                _tick(deadline)
                _need(len(seen) < MAX_ENTRIES and _path(path + '/' + entry.name), 'container_entry_depth_cap')
                leaf(fd, entry.name, path + '/' + entry.name)
        _need(_id(os.fstat(fd)) == nodes[path][1][1], 'container_directory_bookend')

    try:
        seen.add(STDLIB)
        walk(root_fd, STDLIB)
        _need(seen == set(nodes), 'missing_stdlib_entries')
        # Recheck every qualified leaf after the full walk, without following links.
        for path, (kind, row) in nodes.items():
            _tick(deadline)
            if path == STDLIB:
                _need(_id(os.fstat(root_fd)) == row[1], 'container_root_late_identity')
                continue
            parent, name = path.rsplit('/', 1)
            fd = _open(parent, True, deadline)
            try:
                _need(_id(os.fstat(fd)) == nodes[parent][1][1], 'container_parent_late_identity')
                _need(_id(os.stat(name, dir_fd=fd, follow_symlinks=False)) == row[1], 'container_late_identity')
                if kind == 'link':
                    _need(os.readlink(name, dir_fd=fd) == row[2]
                          and _id(os.stat(name, dir_fd=fd, follow_symlinks=False)) == row[1], 'container_late_link_target')
            finally:
                os.close(fd)
        _need(_id(os.lstat(STDLIB)) == nodes[STDLIB][1][1], 'container_root_name_bookend')
    finally:
        os.close(root_fd)
    for path, expected in view['file_bindings']:
        _tick(deadline)
        fd = _open(path, False, deadline)
        try:
            _need(_id(os.fstat(fd)) == expected == _id(os.lstat(path)), 'container_file_binding_identity')
            _readonly(fd)
            _need(_id(os.fstat(fd)) == expected == _id(os.lstat(path)), 'container_file_binding_bookend')
        finally:
            os.close(fd)
    _tick(deadline)
    return dict(schema=SCHEMA, view_sha256=expected_digest,
                source_profile_sha256=view['source_profile_sha256'],
                stdlib_nodes_rechecked=len(nodes), file_bindings_rechecked=len(view['file_bindings']),
                python_source_bindings_rechecked=len(view['python_source_bindings']), source_safety_attested=False,
                complete_membership_and_metadata=True, readonly_namespace=True,
                payload_body_bytes_read=0, runtime_admitted=False,
                provenance_attested=False, reference_attempt_started=False)
