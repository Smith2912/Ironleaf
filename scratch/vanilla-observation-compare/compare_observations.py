#!/usr/bin/env python3
"""Original finite sample diagnostics; provenance and generation parity stay external."""
import argparse
from collections import Counter
import hashlib
import importlib.util
import json
from pathlib import Path
import re
import sys

sys.dont_write_bytecode = True
HELPER = Path(__file__).resolve().parents[1] / 'worldgen-parity-plan' / 'compare_fixtures.py'
if not HELPER.is_file() or HELPER.is_symlink() or HELPER.stat().st_size > 262144:
    raise ValueError('bounded existing original helper required')
with HELPER.open('rb') as helper_stream:
    helper_raw_bytes = helper_stream.read(262145)
helper_bytes = helper_raw_bytes.replace(b'\r\n', b'\n')
if hashlib.sha256(helper_bytes).hexdigest() != '11223c07309db9e41c153b1f29b36181324659d67b15400d3eb5744523b577ee':
    raise ValueError('existing original helper hash mismatch')
spec = importlib.util.spec_from_file_location('original_complete_fixture_helpers', HELPER)
core = importlib.util.module_from_spec(spec)
exec(compile(helper_bytes, str(HELPER), 'exec'), core.__dict__)
Refused, require, keys = core.Refused, core.require, core.keys
MAX_BYTES = 16 * 1024 * 1024
MAX_SAMPLES = 131072
MAX_DETAILS = 128
IDENTITY = {'version', 'protocol', 'data_version', 'seed', 'dimension', 'generator',
            'settings_sha256', 'packs_sha256'}
STATUSES = {'qualified', 'missing', 'unknown', 'excluded', 'decode-failed', 'unmeasured'}
RESOURCE = re.compile(r'[a-z0-9_.-]+:[a-z0-9/._-]+\Z')


def canonical(value):
    return json.dumps(value, sort_keys=True, separators=(',', ':'), ensure_ascii=True)


def text(value):
    return type(value) is str and 0 < len(value) <= 4096


def position(value):
    return (type(value) is list and len(value) == 3 and
            all(type(n) is int and -(2**31) <= n < 2**31 for n in value))


def sample_key(row):
    return row['domain'], *row['coordinate']


def load_json(path):
    with Path(path).open('rb') as stream:
        raw = stream.read(MAX_BYTES + 1)
    require(len(raw) <= MAX_BYTES, 'file byte bound')
    def invalid(_):
        raise Refused('floating/nonfinite scalar')
    try:
        value = json.loads(raw, object_pairs_hook=core.unique_object,
                           parse_float=invalid, parse_constant=invalid)
        core.bounded_tree(value)
        return value
    except (ValueError, RecursionError, UnicodeError) as error:
        raise Refused('malformed JSON: ' + str(error)) from None


def validate_identity(value):
    keys(value, IDENTITY, 'effective identity')
    require(value['version'] == '26.3' and type(value['version']) is str, 'version')
    require(type(value['protocol']) is int and value['protocol'] == 777, 'protocol')
    require(type(value['data_version']) is int and value['data_version'] == 5023, 'data version')
    require(value['seed'] is None or type(value['seed']) is int and
            -(2**63) <= value['seed'] < 2**63, 'signed seed')
    for field in ('dimension', 'generator'):
        require(value[field] is None or type(value[field]) is str and
                RESOURCE.fullmatch(value[field]) is not None, field)
    for field in ('settings_sha256', 'packs_sha256'):
        require(value[field] is None or core.sha(value[field]), field)


def validate_contract(value):
    core.bounded_tree(value)
    keys(value, {'schema', 'identity', 'samples', 'phase_relation', 'qualification_sha256'}, 'contract')
    require(value['schema'] == 'ironleaf-partial-domain-v1', 'domain schema')
    validate_identity(value['identity'])
    require(all(v is not None for v in value['identity'].values()), 'unresolved contract identity')
    require(core.sha(value['qualification_sha256']), 'domain qualification receipt hash')
    require(value['phase_relation'] in ('same-saved-phase', 'generation-versus-saved'), 'phase relation')
    seq = value['samples']
    require(type(seq) is list and 0 < len(seq) <= MAX_SAMPLES, 'requested sample bound')
    for row in seq:
        keys(row, {'domain', 'coordinate'}, 'domain sample')
        require(row['domain'] in ('blocks', 'biomes') and position(row['coordinate']), 'sample coordinates')
    identifiers = [sample_key(row) for row in seq]
    require(identifiers == sorted(set(identifiers)), 'domain order/duplicates')


def validate_observation(value):
    core.bounded_tree(value)
    keys(value, {'schema', 'identity', 'provenance', 'phase', 'samples'}, 'observation')
    require(value['schema'] == 'ironleaf-partial-sample-observation-v1', 'observation schema')
    validate_identity(value['identity'])
    provenance = value['provenance']
    keys(provenance, {'kind', 'source_sha256', 'receipt_sha256'}, 'provenance')
    require(provenance['kind'] in ('synthetic', 'original-generation', 'saved-vanilla-observation'), 'source kind')
    require(core.sha(provenance['source_sha256']) and core.sha(provenance['receipt_sha256']), 'source/receipt hash')
    require(value['phase'] in ('generation-snapshot', 'post-stop-saved-state'), 'observation phase')
    require(provenance['kind'] != 'saved-vanilla-observation' or
            value['phase'] == 'post-stop-saved-state', 'saved vanilla phase')
    require(provenance['kind'] != 'original-generation' or
            value['phase'] == 'generation-snapshot', 'original generation phase')
    seq = value['samples']
    require(type(seq) is list and len(seq) <= MAX_SAMPLES, 'observed sample bound')
    for row in seq:
        require(type(row) is dict and type(row.get('status')) is str and
                row['status'] in STATUSES, 'sample status')
        fields = {'domain', 'coordinate', 'status', 'qualification_sha256', 'value'} if row['status'] == 'qualified' else {'domain', 'coordinate', 'status', 'reason'}
        keys(row, fields, 'observation sample')
        require(row['domain'] in ('blocks', 'biomes') and position(row['coordinate']), 'sample coordinates')
        if row['status'] != 'qualified':
            require(text(row['reason']), 'unqualified sample reason')
            continue
        require(core.sha(row['qualification_sha256']), 'sample qualification receipt hash')
        state = row['value']
        if row['domain'] == 'biomes':
            require(type(state) is str and RESOURCE.fullmatch(state) is not None, 'semantic biome identifier')
        else:
            keys(state, {'name', 'properties'}, 'complete semantic block state')
            require(type(state['name']) is str and RESOURCE.fullmatch(state['name']) is not None, 'block identifier')
            props = state['properties']
            require(type(props) is dict and len(props) <= 64 and
                    all(text(k) and text(v) for k, v in props.items()), 'complete state properties')
    identifiers = [sample_key(row) for row in seq]
    require(identifiers == sorted(set(identifiers)), 'observation order/duplicates')


def compare_observations(reference, candidate, domain_contract):
    """Receipt hashes are caller assertions, never authentication or default resolution."""
    validate_contract(domain_contract)
    for value in (reference, candidate):
        validate_observation(value)
        require(value['identity'] == domain_contract['identity'], 'effective identity mismatch/unresolved')
    relation = domain_contract['phase_relation']
    expected = ('generation-snapshot', 'post-stop-saved-state')
    phases = (candidate['phase'], reference['phase'])
    require((relation == 'generation-versus-saved' and phases == expected) or
            (relation == 'same-saved-phase' and phases == (expected[1], expected[1])), 'phase contract mismatch')
    requested = {sample_key(row) for row in domain_contract['samples']}
    sides = [{sample_key(row): row for row in value['samples']} for value in (reference, candidate)]
    require(all(set(side) <= requested for side in sides), 'out-of-domain sample')
    counts = {name: Counter() for name in ('reference', 'candidate')}
    domains = {name: {'requested': 0, 'comparable': 0, 'equal': 0, 'different': 0,
                      'uncomparable': 0} for name in ('blocks', 'biomes')}
    differences, unavailable = [], []
    mismatch_hash = hashlib.sha256()
    for key in sorted(requested):
        domain, x, y, z = key
        stats = domains[domain]
        stats['requested'] += 1
        rows = [side.get(key) for side in sides]
        statuses = [row['status'] if row else 'not-supplied' for row in rows]
        for name, status in zip(counts, statuses):
            counts[name][status] += 1
        if statuses != ['qualified', 'qualified']:
            stats['uncomparable'] += 1
            if len(unavailable) < MAX_DETAILS:
                unavailable.append({'domain': domain, 'coordinate': [x, y, z],
                                    'reference': rows[0], 'candidate': rows[1]})
            continue
        stats['comparable'] += 1
        if canonical(rows[0]['value']) == canonical(rows[1]['value']):
            stats['equal'] += 1
        else:
            stats['different'] += 1
            detail = {'domain': domain, 'coordinate': [x, y, z],
                      'reference': rows[0]['value'], 'candidate': rows[1]['value']}
            mismatch_hash.update((canonical(detail) + '\n').encode('ascii'))
            if len(differences) < MAX_DETAILS:
                differences.append(detail)
    totals = {field: sum(s[field] for s in domains.values()) for field in next(iter(domains.values()))}
    verdict = ('inconclusive' if totals['comparable'] == 0 else
               'different-at-measured-samples' if totals['different'] else 'equal-at-measured-samples')
    return {'schema': 'ironleaf-partial-observation-comparison-v1',
            'implementation_sha256': hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
            'original_helper_raw_sha256': hashlib.sha256(helper_raw_bytes).hexdigest(),
            'original_helper_lf_sha256': hashlib.sha256(helper_bytes).hexdigest(),
            'contract_sha256': core.digest(domain_contract),
            'observation_sha256': [core.digest(v) for v in (reference, candidate)],
            'identity': domain_contract['identity'], 'phase_relation': relation,
            'verdict': verdict, 'counts': totals, 'domains': domains,
            'coverage': {k: dict(v) for k, v in counts.items()},
            'different_samples': differences, 'uncomparable_samples': unavailable,
            'all_differences_sha256': mismatch_hash.hexdigest(),
            'detail_limit': MAX_DETAILS,
            'details_truncated': totals['different'] > len(differences) or totals['uncomparable'] > len(unavailable),
            'qualifications': {'provenance_kinds': [v['provenance']['kind'] for v in (reference, candidate)],
                               'source_receipts_authenticated': False,
                               'semantic_qualification_receipts_authenticated': False,
                               'requested_domain_fully_measured': totals['uncomparable'] == 0,
                               'generation_attribution': 'unqualified',
                               'genuine_vanilla_comparison_established_by_tool': False,
                               'worldgen_parity': False},
            'unmeasured_generation_domains': ['noise', 'surfaces', 'caves', 'aquifers',
                                               'structures', 'features', 'neighbor-generation-order']}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('reference', type=Path)
    parser.add_argument('candidate', type=Path)
    parser.add_argument('domain_contract', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    try:
        result = compare_observations(load_json(args.reference), load_json(args.candidate),
                                      load_json(args.domain_contract))
        encoded = (canonical(result) + '\n').encode('ascii')
        require(len(encoded) <= MAX_BYTES, 'output byte bound')
        with args.output.open('xb') as stream:
            require(stream.write(encoded) == len(encoded), 'partial output write')
        print(canonical({'verdict': result['verdict'], 'counts': result['counts'],
                         'worldgen_parity': False, 'output_sha256': hashlib.sha256(encoded).hexdigest()}))
    except (Refused, OSError) as error:
        print(canonical({'refused': str(error), 'worldgen_parity': False}), file=sys.stderr)
        return 2
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
