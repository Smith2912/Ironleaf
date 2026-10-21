#!/usr/bin/env python3
"""Original snapshot-view adapter; supplied qualifications are never authentication."""
import argparse
import hashlib
import json
from pathlib import Path
import sys
import types

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[1]
MAX_BYTES = 16 * 1024 * 1024


class Refused(ValueError):
    pass


def load_original(relative, expected):
    path = ROOT / relative
    if not path.is_file() or path.is_symlink():
        raise Refused('regular original helper required')
    with path.open('rb') as stream:
        raw = stream.read(262145)
    source = raw.replace(b'\r\n', b'\n')
    if len(raw) > 262144 or hashlib.sha256(source).hexdigest() != expected:
        raise Refused('original helper identity mismatch')
    module = types.ModuleType('original_candidate_' + path.stem)
    module.__file__ = str(path)
    exec(compile(source, str(path), 'exec'), module.__dict__)
    return module


initialization_error = None
try:
    matrix = load_original('worldgen-parity-matrix/run_matrix.py',
                           '4fb84a42f2f92181099f0a817b4bfc8e61e8e838723ee46160c50703cbdb6751')
    partial = load_original('vanilla-observation-compare/compare_observations.py',
                            'e49e8a7561cc9d0f73a0d870a66bb012e168e1472a61f287f073f6abd7589002')
    admitted = load_original('candidate-observation-export/validate_admitted_evidence.py',
                             'a5e21affe3c016791ab919927afed81bc0672ec23ec5ba32735b59889aa32038')
    matrix.ready()
except (OSError, ValueError) as error:
    initialization_error = str(error)


def require(condition, message):
    if not condition:
        raise Refused(message)


def keys(value, expected, label):
    require(type(value) is dict and set(value) == set(expected), label + ' fields')


def integer(value, low, high):
    return type(value) is int and low <= value <= high


def bounded_encode(value, maximum):
    output = bytearray()
    encoder = json.JSONEncoder(sort_keys=True, separators=(',', ':'), ensure_ascii=True)
    for piece in encoder.iterencode(value):
        encoded = piece.encode('ascii')
        require(len(output) + len(encoded) + 1 <= maximum, 'serialized output byte bound')
        output.extend(encoded)
    output.append(10)
    return bytes(output)


def validate_view(value):
    keys(value, {'schema', 'position', 'default_state', 'entries'}, 'numeric snapshot view')
    require(value['schema'] == 'ironleaf-candidate-snapshot-view-v1', 'snapshot view schema')
    position = value['position']
    require(type(position) is list and len(position) == 2 and
            all(integer(v, -(2**31), 2**31 - 1) for v in position), 'snapshot chunk position')
    require(integer(value['default_state'], 0, 2**32 - 1), 'snapshot default state')
    entries = value['entries']
    require(type(entries) is list and len(entries) <= 131072, 'snapshot entry bound')
    previous = None
    for row in entries:
        require(type(row) is list and len(row) == 4 and
                integer(row[0], 0, 15) and integer(row[1], -(2**31), 2**31 - 1) and
                integer(row[2], 0, 15) and integer(row[3], 0, 2**32 - 1), 'snapshot entry')
        coordinate = tuple(row[:3])
        require(previous is None or previous < coordinate, 'snapshot order/duplicate')
        require(row[3] != value['default_state'], 'redundant default entry')
        previous = coordinate


def validate_mapping(value, identity):
    keys(value, {'schema', 'identity_sha256', 'qualification_sha256', 'states'}, 'semantic mapping')
    require(value['schema'] == 'ironleaf-candidate-state-mapping-v1', 'mapping schema')
    require(value['identity_sha256'] == matrix.core.digest(identity), 'mapping effective identity')
    require(matrix.core.sha(value['qualification_sha256']), 'mapping qualification')
    require(type(value['states']) is list and 0 < len(value['states']) <= 4096, 'mapping bound')
    mapping, previous, names = {}, -1, set()
    for row in value['states']:
        keys(row, {'state', 'name', 'properties'}, 'state mapping')
        state = row['state']
        require(integer(state, 0, 2**32 - 1) and state > previous, 'mapping order/duplicate')
        require(type(row['name']) is str and partial.RESOURCE.fullmatch(row['name']) is not None,
                'mapping semantic identifier')
        properties = row['properties']
        require(type(properties) is dict and len(properties) <= 64 and
                all(partial.text(k) and partial.text(v) for k, v in properties.items()), 'complete mapped properties')
        semantic = {'name': row['name'], 'properties': properties}
        canonical = matrix.canonical(semantic)
        require(canonical not in names, 'semantic mapping alias')
        names.add(canonical)
        mapping[state] = semantic
        previous = state
    return mapping


def export_observation(manifest, bundle_root):
    try:
        return _export_observation(manifest, bundle_root)
    except (OSError, ValueError) as error:
        raise Refused(str(error)) from None


def _export_observation(manifest, bundle_root):
    require(initialization_error is None, 'original helper unavailable: ' + str(initialization_error))
    matrix.core.bounded_tree(manifest)
    keys(manifest, {'schema', 'domain', 'scope', 'mapping', 'snapshots'}, 'export manifest')
    require(manifest['schema'] in ('ironleaf-candidate-observation-export-v1',
                                   'ironleaf-candidate-observation-export-v2'), 'export manifest schema')
    linked = manifest['schema'] == 'ironleaf-candidate-observation-export-v2'
    bundle = matrix.FrozenBundle(bundle_root)

    def artifact(record, maximum, decode=True, admitted_kind=None):
        matrix.validate_artifact(record, maximum)
        raw = bundle.read(record)
        if admitted_kind is not None:
            return admitted.decode_json(raw, admitted_kind)
        return matrix.decode_json(raw) if decode else raw

    domain = artifact(manifest['domain'], MAX_BYTES)
    partial.validate_contract(domain)
    require(domain['phase_relation'] == 'generation-versus-saved', 'candidate generation phase required')
    scope = artifact(manifest['scope'], 262144, admitted_kind='scope' if linked else None)
    scope_fields = {'schema', 'identity', 'vertical', 'snapshot_semantics',
                    'qualification_sha256', 'provenance'}
    keys(scope, scope_fields | ({'admitted_identity'} if linked else set()), 'candidate scope')
    require(scope['schema'] == ('ironleaf-candidate-snapshot-scope-v2' if linked else
                               'ironleaf-candidate-snapshot-scope-v1'), 'candidate scope schema')
    require(matrix.core.strict_equal(scope['identity'], domain['identity']), 'candidate effective identity')
    vertical = scope['vertical']
    require(type(vertical) is list and len(vertical) == 2 and
            all(integer(v, -(2**31), 2**31 - 1) for v in vertical) and
            0 < vertical[1] - vertical[0] <= 512, 'observed vertical scope')
    require(scope['snapshot_semantics'] == 'original-ilcs-sparse-default-within-vertical-v1', 'explicit snapshot semantics')
    require(matrix.core.sha(scope['qualification_sha256']), 'snapshot semantics qualification')
    provenance = scope['provenance']
    keys(provenance, {'kind', 'source_sha256', 'receipt_sha256'}, 'candidate provenance')
    require(provenance['kind'] == 'original-generation' and
            matrix.core.sha(provenance['source_sha256']) and matrix.core.sha(provenance['receipt_sha256']),
            'candidate generation provenance')
    mapping_value = artifact(manifest['mapping'], 262144)
    mapping = validate_mapping(mapping_value, scope['identity'])
    rows = manifest['snapshots']
    require(type(rows) is list and 0 < len(rows) <= 36, 'snapshot inventory bound')
    positions, views, used_states, links = [], {}, set(), []
    for row in rows:
        row_fields = {'position', 'snapshot', 'view', 'exporter_receipt'}
        keys(row, row_fields | ({'admitted_evidence', 'admission_requirements'} if linked else set()),
             'snapshot inventory row')
        view = artifact(row['view'], MAX_BYTES)
        validate_view(view)
        require(matrix.core.strict_equal(row['position'], view['position']), 'declared snapshot position')
        position = tuple(view['position'])
        positions.append(position)
        source = artifact(row['snapshot'], 24 + 131072 * 10, decode=False)
        require(source.startswith(b'ILCS'), 'original snapshot source marker')
        artifact(row['exporter_receipt'], 262144, decode=False)
        if linked:
            evidence = artifact(row['admitted_evidence'], MAX_BYTES, admitted_kind='evidence')
            requirements = artifact(row['admission_requirements'], 262144,
                                    admitted_kind='requirements')
            link = admitted.validate_link(evidence, source, view, requirements,
                                          scope['admitted_identity'], scope['identity'], vertical)
            links.append({'position': list(position), 'evidence': row['admitted_evidence'],
                          'requirements': row['admission_requirements'], **link})
        used_states.add(view['default_state'])
        entries = {tuple(item[:3]): item[3] for item in view['entries']}
        used_states.update(entries.values())
        views[position] = (view['default_state'], entries)
    require(positions == sorted(set(positions)), 'snapshot inventory order/duplicate')
    require(used_states <= set(mapping), 'incomplete semantic mapping for supplied snapshots')
    samples = []
    for row in domain['samples']:
        sample = {'domain': row['domain'], 'coordinate': row['coordinate']}
        x, y, z = row['coordinate']
        if row['domain'] == 'biomes':
            sample.update(status='unmeasured', reason='original snapshot carries no generation biome field')
        elif not vertical[0] <= y < vertical[1]:
            sample.update(status='excluded', reason='outside frozen observed vertical scope')
        elif (x // 16, z // 16) not in views:
            sample.update(status='missing', reason='no supplied snapshot for requested chunk')
        else:
            default, entries = views[(x // 16, z // 16)]
            state = entries.get((x % 16, y, z % 16), default)
            sample.update(status='qualified', value=mapping[state],
                          qualification_sha256=mapping_value['qualification_sha256'])
        samples.append(sample)
    observation = {'schema': 'ironleaf-partial-sample-observation-v1',
                   'identity': scope['identity'], 'provenance': provenance,
                   'phase': 'generation-snapshot', 'samples': samples}
    partial.validate_observation(observation)
    encoded = bounded_encode(observation, MAX_BYTES)
    receipt = {'schema': 'ironleaf-candidate-observation-export-receipt-v1',
               'manifest_sha256': matrix.core.digest(manifest),
               'implementation_sha256': hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
               'observation_sha256': hashlib.sha256(encoded).hexdigest(),
               'snapshot_semantics_qualification_sha256': scope['qualification_sha256'],
               'mapping_qualification_sha256': mapping_value['qualification_sha256'],
               'inputs': [bundle.records[name] for name in sorted(bundle.records)],
               'admitted_bytes': bundle.total, 'observed_vertical': vertical,
               'supplied_chunks': [list(position) for position in positions],
               'sample_statuses': {status: sum(row['status'] == status for row in samples)
                                   for status in ('qualified', 'unmeasured', 'excluded', 'missing')},
               'qualifications': {'source_receipts_authenticated': False,
                                  'raw_snapshot_to_view_link_authenticated': False,
                                  'semantic_defaults_independently_resolved_by_tool': False,
                                  'generation_attribution': 'external-evidence-required',
                                  'genuine_vanilla_comparison_established_by_tool': False,
                                  'worldgen_parity': False}}
    if linked:
        receipt['schema'] = 'ironleaf-candidate-observation-export-receipt-v2'
        receipt['structural_links'] = links
        receipt['qualifications']['raw_snapshot_to_view_link_validated'] = True
        receipt['qualifications']['admitted_envelope_link_validated'] = True
    bounded_encode(receipt, 262144)
    return observation, receipt


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('manifest')
    parser.add_argument('bundle_root')
    parser.add_argument('observation')
    parser.add_argument('receipt')
    args = parser.parse_args(argv)
    try:
        require(initialization_error is None, 'original helper unavailable: ' + str(initialization_error))
        matrix.regular(Path(args.manifest))
        with Path(args.manifest).open('rb') as stream:
            raw = stream.read(262145)
        require(len(raw) <= 262144, 'manifest byte bound')
        manifest = matrix.decode_json(raw)
        observation, receipt = export_observation(manifest, args.bundle_root)
        receipt['manifest_raw_sha256'] = hashlib.sha256(raw).hexdigest()
        encoded = [bounded_encode(observation, MAX_BYTES), bounded_encode(receipt, 262144)]
        for path in (args.observation, args.receipt):
            matrix.validate_output(path)
            require(not Path(path).exists(), 'exclusive new output pair required')
        require(Path(args.observation).absolute() != Path(args.receipt).absolute(), 'distinct output paths required')
        # Open both exclusively before writing either. A failed write retains an
        # incomplete pair for diagnosis; a receipt is only valid with its exact hash.
        with Path(args.observation).open('xb') as first:
            with Path(args.receipt).open('xb') as second:
                require(first.write(encoded[0]) == len(encoded[0]), 'partial observation write')
                require(second.write(encoded[1]) == len(encoded[1]), 'partial receipt write')
        return 0
    except (OSError, ValueError) as error:
        print(json.dumps({'refused': str(error), 'worldgen_parity': False}), file=sys.stderr)
        return 2


if __name__ == '__main__':
    raise SystemExit(main())
