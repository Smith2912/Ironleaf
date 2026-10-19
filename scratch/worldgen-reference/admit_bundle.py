#!/usr/bin/env python3
"""Original offline reference custody checks. Does not execute or authorize games."""
import argparse
import hashlib
import importlib.util
import json
from pathlib import Path, PurePosixPath, PureWindowsPath
import sys

# Keep this scratch tool's reused-module reads from writing outside its owned root.
sys.dont_write_bytecode = True
MODULE = Path(__file__).resolve().parents[1] / 'worldgen-parity-plan' / 'compare_fixtures.py'
spec = importlib.util.spec_from_file_location('ironleaf_original_comparator', MODULE)
comparator = importlib.util.module_from_spec(spec)
spec.loader.exec_module(comparator)
Refused = comparator.Refused
require = comparator.require
keys = comparator.keys

MAX_CONTROL_BYTES = 262144
MAX_BUNDLE_BYTES = 134217728
STAGE = 'full-frozen-before-ticks'


def linked(path):
    # Junctions are a Windows concern; Python before 3.12 has no is_junction.
    return path.is_symlink() or getattr(path, 'is_junction', lambda: False)()


def read_json(path):
    with Path(path).open('rb') as stream:
        data = stream.read(MAX_CONTROL_BYTES + 1)
    require(len(data) <= MAX_CONTROL_BYTES, 'control file byte bound')
    try:
        value = json.loads(data, object_pairs_hook=comparator.unique_object,
                           parse_constant=lambda _: (_ for _ in ()).throw(Refused('nonfinite')))
        comparator.bounded_tree(value)
        return value
    except (ValueError, RecursionError, UnicodeError) as error:
        raise Refused('invalid control JSON') from error


def positions(value, label, maximum):
    require(type(value) is list and 0 < len(value) <= maximum, label + ' count')
    require(all(type(p) is list and len(p) == 2 and
                all(type(n) is int and -(2**27) <= n < 2**27 for n in p)
                for p in value), label + ' coordinates')
    require(value == sorted(value) and len({tuple(p) for p in value}) == len(value),
            label + ' canonical order/duplicates')


def validate_scope(scope):
    keys(scope, {'schema', 'approval_reference', 'reference', 'identity', 'vertical',
                 'heightmap_names', 'primary_chunks', 'exported_chunks', 'generation_order',
                 'world_root', 'limits', 'exporter_sha256', 'normalization',
                 'tick_policy'}, 'scope')
    require(scope['schema'] == 'ironleaf-original-reference-scope-v1', 'scope schema')
    require(type(scope['approval_reference']) is str and scope['approval_reference'].strip(),
            'missing external approval reference')
    ref = scope['reference']
    keys(ref, {'version', 'metadata_sha1', 'server_sha1', 'server_sha256', 'server_bytes',
               'java_major'}, 'reference')
    require(ref['version'] == '26.3' and type(ref['java_major']) is int and ref['java_major'] == 25,
            'reference release/runtime')
    for field in ('metadata_sha1', 'server_sha1'):
        require(type(ref[field]) is str and len(ref[field]) == 40 and
                all(c in '0123456789abcdef' for c in ref[field]), field)
    require(comparator.sha(ref['server_sha256']) and type(ref['server_bytes']) is int and
            0 < ref['server_bytes'] <= 100_000_000, 'reference artifact identity')
    require(comparator.sha(scope['exporter_sha256']), 'exporter identity')
    require(scope['normalization'] == 'ironleaf-original-fixture-v1', 'normalization')
    require(scope['tick_policy'] == 'generation-complete-zero-game-ticks', 'tick/freeze policy')
    ident = scope['identity']
    keys(ident, comparator.IDENTITY, 'expected identity')
    require(ident['version'] == ref['version'], 'reference/fixture version')
    # Complete fixture validation below supplies the remaining identity checks.
    positions(scope['primary_chunks'], 'primary', 4)
    positions(scope['exported_chunks'], 'exported', 36)
    exported = {tuple(p) for p in scope['exported_chunks']}
    for x, z in scope['primary_chunks']:
        require(all((x+dx, z+dz) in exported for dx in (-1, 0, 1) for dz in (-1, 0, 1)),
                'missing full primary neighbor coverage')
    order = scope['generation_order']
    require(type(order) is list and
            all(type(p) is list and len(p) == 2 and all(type(n) is int for n in p) for p in order) and
            sorted(order) == scope['exported_chunks'],
            'generation order must list each exported chunk exactly once')
    world = scope['world_root']
    require(type(world) is str and (PurePosixPath(world).is_absolute() or
            PureWindowsPath(world).is_absolute()), 'absolute owned world root')
    limits = scope['limits']
    keys(limits, {'elapsed_seconds', 'heap_mib', 'cpu_count', 'disk_bytes', 'export_bytes'}, 'limits')
    for name, cap in [('elapsed_seconds', 300), ('heap_mib', 2048), ('cpu_count', 2),
                      ('disk_bytes', 536870912), ('export_bytes', MAX_BUNDLE_BYTES)]:
        require(type(limits[name]) is int and 0 < limits[name] <= cap, 'limit ' + name)


def relative_file(root, name):
    require(type(name) is str and '\\' not in name and ':' not in name, 'inventory path')
    parts = PurePosixPath(name)
    require(not parts.is_absolute() and parts.parts and
            all(p not in ('.', '..') for p in parts.parts) and str(parts) == name,
            'inventory path traversal/noncanonical')
    path = root
    for part in parts.parts:
        path = path / part
        require(not linked(path), 'linked inventory path')
    require(path.is_file() and path.resolve().is_relative_to(root), 'inventory file/root')
    return path


def hashed_bytes(path, size, expected):
    require(type(size) is int and 0 < size <= comparator.MAX_BYTES, 'artifact byte bound')
    require(comparator.sha(expected), 'artifact SHA-256')
    with path.open('rb') as stream:
        raw = stream.read(size + 1)
    require(len(raw) == size and hashlib.sha256(raw).hexdigest() == expected,
            'artifact size/hash mismatch')
    return raw


def semantic_digest(chunk):
    # Exclude links to avoid circular neighbor digests; all other fields participate.
    return comparator.digest({key: value for key, value in chunk.items() if key != 'neighbors'})


def admit(scope, receipt, root):
    validate_scope(scope)
    keys(receipt, {'schema', 'scope_sha256', 'observed_reference', 'approval_reference',
                   'world_root', 'generation_order', 'observed_limits', 'exporter', 'fixtures'},
         'receipt')
    require(receipt['schema'] == 'ironleaf-original-reference-receipt-v1', 'receipt schema')
    require(receipt['scope_sha256'] == comparator.digest(scope), 'scope digest')
    for actual, expected in [('observed_reference', 'reference'),
                             ('approval_reference', 'approval_reference'),
                             ('world_root', 'world_root'), ('generation_order', 'generation_order')]:
        require(comparator.strict_equal(receipt[actual], scope[expected]), 'receipt ' + actual)
    observed = receipt['observed_limits']
    keys(observed, scope['limits'], 'observed limits')
    require(all(type(observed[k]) is int and 0 <= observed[k] <= scope['limits'][k]
                for k in observed), 'observed resource overrun')
    # These are receipts from a trusted external operator; no caller text proves execution authority.
    root = Path(root)
    require(not linked(root), 'linked bundle root')
    root = root.resolve(strict=True)
    require(root.is_dir(), 'bundle root')
    entries = receipt['fixtures']
    require(type(entries) is list and len(entries) == len(scope['exported_chunks']), 'fixture inventory coverage')
    exporter = receipt['exporter']
    keys(exporter, {'path', 'bytes', 'sha256'}, 'exporter inventory')
    require(exporter['sha256'] == scope['exporter_sha256'], 'exporter pin')
    used = set()
    total = 0
    chunks = {}
    for entry in [exporter] + entries:
        fields = {'path', 'bytes', 'sha256'} | (set() if entry is exporter else {'position'})
        keys(entry, fields, 'artifact inventory')
        path = relative_file(root, entry['path'])
        require(path not in used, 'duplicate inventory path')
        used.add(path)
        require(type(entry['bytes']) is int and entry['bytes'] > 0, 'artifact size')
        total += entry['bytes']
        require(total <= scope['limits']['export_bytes'], 'total export byte bound')
        raw = hashed_bytes(path, entry['bytes'], entry['sha256'])
        if entry is exporter:
            continue  # Never import/execute it.
        try:
            value = json.loads(raw, object_pairs_hook=comparator.unique_object,
                               parse_constant=lambda _: (_ for _ in ()).throw(Refused('nonfinite')))
            comparator.validate(value)
        except (ValueError, UnicodeError, RecursionError) as error:
            raise Refused('invalid fixture') from error
        require(comparator.strict_equal(value['chunk_positions'], [entry['position']]),
                'single chunk inventory position')
        for field in ('identity', 'vertical', 'heightmap_names'):
            require(comparator.strict_equal(value[field], scope[field]), 'unapproved fixture ' + field)
        pos = tuple(entry['position'])
        require(pos not in chunks, 'duplicate fixture chunk')
        chunks[pos] = value['chunks'][0]
    require(sorted([list(pos) for pos in chunks]) == scope['exported_chunks'], 'exported chunk set')
    require(observed['export_bytes'] == total, 'observed export byte accounting')
    links = 0
    for pos in scope['primary_chunks']:
        chunk = chunks[tuple(pos)]
        for neighbor in chunk['neighbors']:
            dx, dz = neighbor['offset']
            other = chunks[(pos[0]+dx, pos[1]+dz)]
            require(neighbor['semantic_sha256'] == semantic_digest(other), 'primary neighbor digest mismatch')
            links += 1
    return {'admitted_primary_chunks': len(scope['primary_chunks']),
            'admitted_exported_chunks': len(chunks), 'verified_primary_neighbor_links': links,
            'hashed_bytes': total, 'claim': 'Custody and declared coverage only; no vanilla execution or parity proven.'}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('scope', type=Path)
    parser.add_argument('receipt', type=Path)
    parser.add_argument('bundle', type=Path)
    args = parser.parse_args()
    try:
        print(json.dumps(admit(read_json(args.scope), read_json(args.receipt), args.bundle), sort_keys=True))
    except (Refused, OSError, TypeError, KeyError, OverflowError) as error:
        print(json.dumps({'refused': str(error)}))
        return 2
    return 0


if __name__ == '__main__':
    sys.exit(main())
