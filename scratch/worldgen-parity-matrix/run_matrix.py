#!/usr/bin/env python3
"""Original offline comparison of frozen complete fixture pairs, never origin proof."""
import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import stat
import sys
import types

sys.dont_write_bytecode = True
HELPER = Path(__file__).resolve().parents[1] / 'worldgen-parity-plan' / 'compare_fixtures.py'
HELPER_LF_SHA256 = '11223c07309db9e41c153b1f29b36181324659d67b15400d3eb5744523b577ee'
MAX_CONTROL_BYTES = 262144
MAX_ARTIFACT_BYTES = 16777216
MAX_TOTAL_BYTES = 134217728
MAX_REPORT_BYTES = 4194304
MAX_DETAILS = 128
MAX_CASES = 32
DOMAINS = ('blocks', 'biomes', 'heightmaps', 'metadata', 'neighbor_links')


def regular(path, directory=False):
    info = path.lstat()
    if (stat.S_ISLNK(info.st_mode) or
            getattr(info, 'st_file_attributes', 0) & 0x400 or
            not (stat.S_ISDIR(info.st_mode) if directory else stat.S_ISREG(info.st_mode))):
        raise ValueError('regular unlinked ' + ('directory' if directory else 'file') + ' required')
    return info


helper_error = None
try:
    regular(HELPER)
    with HELPER.open('rb') as helper_stream:
        helper_raw = helper_stream.read(MAX_CONTROL_BYTES + 1)
    helper_lf = helper_raw.replace(b'\r\n', b'\n')
    if len(helper_raw) > MAX_CONTROL_BYTES or hashlib.sha256(helper_lf).hexdigest() != HELPER_LF_SHA256:
        raise ValueError('existing complete validator identity mismatch')
    core = types.ModuleType('original_complete_matrix_helpers')
    core.__file__ = str(HELPER)
    exec(compile(helper_lf, str(HELPER), 'exec'), core.__dict__)
    Refused, require, keys = core.Refused, core.require, core.keys
except (OSError, ValueError) as error:
    # A changed/missing dependency is refusal, never a measured fixture mismatch.
    helper_error = str(error)

    class Refused(ValueError):
        pass


def ready():
    if helper_error is not None:
        raise Refused('complete validator unavailable: ' + helper_error)


def canonical(value):
    return json.dumps(value, sort_keys=True, separators=(',', ':'), ensure_ascii=True)


def decode_json(raw):
    def invalid(_):
        raise Refused('floating/nonfinite scalar')
    try:
        value = json.loads(raw, object_pairs_hook=core.unique_object,
                           parse_float=invalid, parse_constant=invalid)
        core.bounded_tree(value)
        return value
    except (ValueError, RecursionError, UnicodeError) as error:
        raise Refused('malformed bounded JSON: ' + str(error)) from None


def validate_artifact(value, maximum):
    keys(value, {'path', 'bytes', 'sha256'}, 'artifact')
    name = value['path']
    require(type(name) is str and 0 < len(name) <= 240 and
            re.fullmatch(r'[A-Za-z0-9._/-]+', name) is not None, 'artifact relative path')
    parts = PurePosixPath(name).parts
    require(parts and PurePosixPath(name).as_posix() == name and
            not name.startswith('/') and all(p not in ('.', '..') for p in parts),
            'artifact canonical path')
    require(type(value['bytes']) is int and 0 < value['bytes'] <= maximum, 'artifact byte bound')
    require(core.sha(value['sha256']), 'artifact hash')


def validate_manifest(value):
    core.bounded_tree(value)
    keys(value, {'schema', 'cases'}, 'matrix')
    require(value['schema'] == 'ironleaf-worldgen-comparison-matrix-v1', 'matrix schema')
    cases = value['cases']
    require(type(cases) is list and 0 < len(cases) <= MAX_CASES, 'case count')
    names = []
    for row in cases:
        keys(row, {'case_id', 'expected', 'reference', 'candidate',
                   'reference_receipt', 'candidate_receipt'}, 'case')
        name = row['case_id']
        require(type(name) is str and re.fullmatch(r'[a-z0-9][a-z0-9._-]{0,63}', name) is not None,
                'case identifier')
        names.append(name)
        keys(row['expected'], {'identity', 'chunk_positions', 'vertical', 'heightmap_names'}, 'case expected scope')
        for field in ('reference', 'candidate', 'reference_receipt', 'candidate_receipt'):
            validate_artifact(row[field], MAX_CONTROL_BYTES if field.endswith('receipt') else MAX_ARTIFACT_BYTES)
    require(names == sorted(set(names)), 'case order/duplicates')


class FrozenBundle:
    """Read only explicitly listed regular files and compare the same hashed bytes."""
    def __init__(self, root):
        self.root = Path(os.path.abspath(root))
        # Reject linked ancestors too: resolving first would hide a junction.
        for path in reversed([self.root, *self.root.parents]):
            regular(path, directory=True)
        self.total = 0
        self.records = {}

    def read(self, artifact):
        name = artifact['path']
        previous = self.records.get(name)
        if previous is not None:
            require(previous == artifact, 'conflicting artifact declarations')
        path = self.root
        for part in PurePosixPath(name).parts[:-1]:
            path = path / part
            regular(path, directory=True)
        path = path / PurePosixPath(name).name
        info = regular(path)
        require(info.st_size == artifact['bytes'], 'artifact size mismatch: ' + name)
        # Charge every read, including reused pairs, to bound total work/memory.
        require(self.total + artifact['bytes'] <= MAX_TOTAL_BYTES, 'matrix total byte bound')
        with path.open('rb') as stream:
            raw = stream.read(artifact['bytes'] + 1)
        require(len(raw) == artifact['bytes'] and hashlib.sha256(raw).hexdigest() == artifact['sha256'],
                'artifact content mismatch: ' + name)
        self.total += len(raw)
        self.records[name] = artifact.copy()
        return raw


def empty_counts():
    return {name: {'compared': 0, 'different': 0} for name in DOMAINS}


def validate_output(path):
    name = Path(path).name
    require(re.fullmatch(r'[A-Za-z0-9_.-]+', name) is not None and
            name not in ('.', '..') and not name.endswith('.'), 'plain output filename required')
    stem = name.split('.')[0].upper()
    require(stem not in {'CON', 'PRN', 'AUX', 'NUL',
                         *('COM' + str(i) for i in range(1, 10)),
                         *('LPT' + str(i) for i in range(1, 10))}, 'reserved output filename')
    parent = Path(os.path.abspath(path)).parent
    for ancestor in reversed([parent, *parent.parents]):
        regular(ancestor, directory=True)


def leaves(left, right, path):
    """Typed recursive differences; added/removed list entries are one structural event."""
    if type(left) is not type(right):
        yield path, {'kind': 'type-or-value', 'reference': left, 'candidate': right}
    elif type(left) is dict:
        for key in sorted(set(left) | set(right)):
            child = path + [key]
            if key not in left:
                yield child, {'kind': 'candidate-only', 'candidate': right[key]}
            elif key not in right:
                yield child, {'kind': 'reference-only', 'reference': left[key]}
            else:
                yield from leaves(left[key], right[key], child)
    elif type(left) is list:
        for index in range(max(len(left), len(right))):
            child = path + [index]
            if index >= len(left):
                yield child, {'kind': 'candidate-only', 'candidate': right[index]}
            elif index >= len(right):
                yield child, {'kind': 'reference-only', 'reference': left[index]}
            else:
                yield from leaves(left[index], right[index], child)
    elif left != right:
        yield path, {'kind': 'type-or-value', 'reference': left, 'candidate': right}


def compare_case(row, reference, candidate):
    for value in (reference, candidate):
        core.validate(value)
        for field, expected in row['expected'].items():
            require(core.strict_equal(value[field], expected), 'frozen expected scope mismatch: ' + field)
    result = core.compare(reference, candidate)
    counts = empty_counts()
    details = []
    mismatches = hashlib.sha256()

    def different(domain, location, difference):
        counts[domain]['different'] += 1
        detail = {'domain': domain, 'location': location, **difference}
        encoded = canonical(detail).encode('ascii') + b'\n'
        mismatches.update(encoded)
        if len(details) < MAX_DETAILS:
            # Bound report growth independently of source metadata size.
            preview = detail if len(encoded) <= 2048 else {
                'domain': domain, 'location': location, 'kind': difference['kind'],
                'detail_sha256': hashlib.sha256(encoded).hexdigest(), 'preview_omitted': True}
            details.append(preview)

    for ref_chunk, got_chunk in zip(reference['chunks'], candidate['chunks']):
        position = ref_chunk['position']
        for domain in ('blocks', 'biomes'):
            for left, right in zip(ref_chunk[domain], got_chunk[domain]):
                counts[domain]['compared'] += 1
                # Validator guarantees complete ordered unique coordinate coverage.
                if left[3] != right[3]:
                    different(domain, {'chunk': position, 'local': left[:3]},
                              {'kind': 'type-or-value', 'reference': left[3], 'candidate': right[3]})
        for name in reference['heightmap_names']:
            for index, (left, right) in enumerate(zip(ref_chunk['heightmaps'][name], got_chunk['heightmaps'][name])):
                counts['heightmaps']['compared'] += 1
                if left != right:
                    different('heightmaps', {'chunk': position, 'name': name, 'index': index},
                              {'kind': 'type-or-value', 'reference': left, 'candidate': right})
        # Metadata compared is the number of whole named domains. Differences are
        # typed leaf/structural events, not invented counts of generation features.
        for name in sorted(core.METADATA):
            counts['metadata']['compared'] += 1
            for path, difference in leaves(ref_chunk['metadata'][name], got_chunk['metadata'][name], [name]):
                different('metadata', {'chunk': position, 'path': path}, difference)
        for left, right in zip(ref_chunk['neighbors'], got_chunk['neighbors']):
            counts['neighbor_links']['compared'] += 1
            if not core.strict_equal(left, right):
                different('neighbor_links', {'chunk': position, 'offset': left['offset']},
                          {'kind': 'type-or-value', 'reference': left, 'candidate': right})
    measured_equal = all(v['different'] == 0 for v in counts.values())
    require(measured_equal == result['fixture_equal'], 'unaccounted complete fixture difference')
    return {'case_id': row['case_id'], 'fixture_equal': result['fixture_equal'],
            'first_difference': result.get('first_difference'), 'expected': row['expected'],
            'inputs': {key: row[key].copy() for key in
                       ('reference', 'candidate', 'reference_receipt', 'candidate_receipt')},
            'counts': counts, 'different_samples': details,
            'all_differences_sha256': mismatches.hexdigest(),
            'details_truncated': sum(v['different'] for v in counts.values()) > len(details)}


def run_matrix(manifest, bundle_root):
    ready()
    validate_manifest(manifest)
    try:
        bundle = FrozenBundle(bundle_root)
        results = []
        totals = empty_counts()
        matrix_hash = hashlib.sha256()
        for row in manifest['cases']:
            # Receipts are retained opaque. Their existence/hash is not authentication.
            bundle.read(row['reference_receipt'])
            bundle.read(row['candidate_receipt'])
            reference = decode_json(bundle.read(row['reference']))
            candidate = decode_json(bundle.read(row['candidate']))
            result = compare_case(row, reference, candidate)
            results.append(result)
            matrix_hash.update((canonical({'case_id': row['case_id'],
                                          'all_differences_sha256': result['all_differences_sha256']}) + '\n').encode('ascii'))
            for domain in DOMAINS:
                for count in ('compared', 'different'):
                    totals[domain][count] += result['counts'][domain][count]
    except (OSError, ValueError) as error:
        raise Refused(str(error)) from None
    equal_count = sum(row['fixture_equal'] for row in results)
    report = {'schema': 'ironleaf-worldgen-comparison-matrix-report-v1',
              'manifest_sha256': core.digest(manifest),
              'implementation_sha256': hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
              'helper_raw_sha256': hashlib.sha256(helper_raw).hexdigest(),
              'helper_lf_sha256': HELPER_LF_SHA256, 'admitted_bytes': bundle.total,
              'case_count': len(results), 'equal_case_count': equal_count,
              'different_case_count': len(results) - equal_count,
              'matrix_equal': equal_count == len(results), 'counts': totals, 'cases': results,
              'all_case_differences_sha256': matrix_hash.hexdigest(),
              'qualifications': {
                  'source_receipts_authenticated': False,
                  'semantic_qualification_receipts_authenticated': False,
                  'generation_attribution': 'external-evidence-required',
                  'neighbor_link_hashes_prove_exported_neighbors': False,
                  'genuine_vanilla_comparison_established_by_tool': False,
                  'universal_worldgen_parity': False}}
    require(len((canonical(report) + '\n').encode('ascii')) <= MAX_REPORT_BYTES, 'report byte bound')
    return report


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('manifest')
    parser.add_argument('bundle_root')
    parser.add_argument('report')
    args = parser.parse_args(argv)
    try:
        ready()
        path = Path(args.manifest)
        regular(path)
        with path.open('rb') as stream:
            raw = stream.read(MAX_CONTROL_BYTES + 1)
        require(len(raw) <= MAX_CONTROL_BYTES, 'manifest byte bound')
        manifest = decode_json(raw)
        report = run_matrix(manifest, args.bundle_root)
        report['manifest_raw_sha256'] = hashlib.sha256(raw).hexdigest()
        encoded = (canonical(report) + '\n').encode('ascii')
        require(len(encoded) <= MAX_REPORT_BYTES, 'report byte bound')
        validate_output(args.report)
        with Path(args.report).open('xb') as stream:
            require(stream.write(encoded) == len(encoded), 'partial report write')
        return 0 if report['matrix_equal'] else 1
    except (OSError, ValueError) as error:
        print(json.dumps({'refused': str(error), 'matrix_equal': False}), file=sys.stderr)
        return 2


if __name__ == '__main__':
    raise SystemExit(main())
