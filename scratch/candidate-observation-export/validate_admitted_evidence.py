"""Original structural links; supplied generation claims remain unauthenticated."""
import re
import struct

MAX_SNAPSHOT_BYTES = 24 + 131072 * 10
MAX_EVIDENCE_BYTES = 16 * 1024 * 1024
DOMAINS = ('structure_starts', 'structure_references', 'feature_results',
           'block_entities', 'block_ticks', 'fluid_ticks', 'lighting')
OFFSETS = ((-1, -1), (-1, 0), (-1, 1), (0, -1),
           (0, 1), (1, -1), (1, 0), (1, 1))
IDENTITY = {'version', 'protocol', 'data_version', 'seed', 'dimension', 'generator',
            'minimum_y', 'maximum_y', 'settings_sha256', 'registry_sha256',
            'data_packs_sha256', 'generation_flags_hex'}
QUALIFICATIONS = {'source_receipts_authenticated': False, 'semantics_qualified': False,
                  'full_neighbor_closure_qualified': False, 'native_phase_qualified': False,
                  'genuine_vanilla_comparison': False, 'worldgen_parity': False,
                  'downstream_python_identity_validation': 'not-attempted'}


def decode_json(raw, kind):
    """Bound v2 envelopes without widening legacy or ordinary JSON strings.

    Only schema positions carrying complete binary hex have larger scalar
    limits. The outer artifact reader already reserves and verifies raw bytes.
    """
    import json
    require(kind in ('scope', 'evidence', 'requirements') and
            len(raw) <= (MAX_EVIDENCE_BYTES if kind == 'evidence' else 262144),
            'admitted JSON byte/kind bound')

    def unique(pairs):
        result = {}
        for key, value in pairs:
            require(key not in result, 'duplicate object key')
            result[key] = value
        return result

    def invalid(_):
        raise ValueError('floating/nonfinite scalar')

    paths = {
        'scope': {('admitted_identity', 'generation_flags_hex'): 4096},
        'requirements': {('identity', 'generation_flags_hex'): 4096,
                         ('dependencies', '*', 'identity', 'generation_flags_hex'): 4096},
        'evidence': {('snapshot_hex',): MAX_SNAPSHOT_BYTES,
                     ('identity', 'generation_flags_hex'): 4096,
                     ('witness', 'identity', 'generation_flags_hex'): 4096,
                     ('witness', 'dependencies', '*', 'identity', 'generation_flags_hex'): 4096,
                     **{('metadata', name, 'payload_hex'): MAX_EVIDENCE_BYTES // 2
                        for name in DOMAINS}},
    }[kind]
    budget = [2_000_000]

    def tree(value, path=()):
        budget[0] -= 1
        require(budget[0] >= 0 and len(path) <= 20, 'admitted JSON tree bound')
        require(type(value) in (dict, list, str, int, bool, type(None)), 'unsupported scalar')
        if type(value) is dict:
            require(all(type(k) is str and len(k) <= 256 for k in value), 'object key')
            for key, item in value.items():
                tree(item, path + (key,))
        elif type(value) is list:
            for item in value:
                tree(item, path + ('*',))
        elif type(value) is str:
            if path in paths:
                require(hex_word(value, 1, paths[path]), 'admitted hex bound')
            else:
                require(len(value) <= 4096, 'ordinary string bound')

    try:
        value = json.loads(raw, object_pairs_hook=unique,
                           parse_float=invalid, parse_constant=invalid)
        tree(value)
        return value
    except (ValueError, RecursionError, UnicodeError) as error:
        raise ValueError('malformed bounded admitted JSON: ' + str(error)) from None


def require(condition, reason):
    if not condition:
        raise ValueError('admitted evidence: ' + reason)


def keys(value, expected, reason):
    require(type(value) is dict and set(value) == set(expected), reason + ' fields')


def integer(value, low, high):
    return type(value) is int and low <= value <= high


def hex_word(value, minimum, maximum):
    return (type(value) is str and minimum * 2 <= len(value) <= maximum * 2
            and len(value) % 2 == 0 and re.fullmatch('[0-9a-f]*', value) is not None)


def identity(value):
    keys(value, IDENTITY, 'identity')
    require(value['version'] == '26.3' and type(value['version']) is str, 'version')
    require(type(value['protocol']) is int and value['protocol'] == 777, 'protocol')
    require(type(value['data_version']) is int and value['data_version'] == 5023, 'data version')
    require(integer(value['seed'], -(2**63), 2**63 - 1), 'seed')
    require(value['dimension'] == 'minecraft:overworld' and
            value['generator'] == 'minecraft:noise', 'supported declaration')
    require(type(value['minimum_y']) is int and type(value['maximum_y']) is int and
            (value['minimum_y'], value['maximum_y']) == (-64, 320), 'vertical declaration')
    for name in ('settings_sha256', 'registry_sha256', 'data_packs_sha256'):
        require(hex_word(value[name], 32, 32), name)
    require(hex_word(value['generation_flags_hex'], 1, 4096), 'complete flags')


def position(value):
    require(type(value) is list and len(value) == 2 and
            all(integer(v, -(2**31), 2**31 - 1) for v in value), 'position')
    require(all(-(2**31) <= v * 16 <= v * 16 + 15 < 2**31 for v in value),
            'global coordinate overflow')


def declaration(value, expected_identity, expected_position, dependencies=False):
    expected = {'position', 'identity', 'stage', 'revision', 'receipt_sha256'}
    keys(value, expected | ({'dependencies'} if dependencies else set()), 'witness')
    identity(value['identity'])
    position(value['position'])
    require(value['identity'] == expected_identity and
            value['position'] == expected_position, 'witness identity/position')
    require(value['stage'] == 'full-frozen-before-ticks', 'witness stage')
    require(integer(value['revision'], 0, 2**64 - 1), 'witness revision')
    require(hex_word(value['receipt_sha256'], 32, 32), 'witness receipt')


def dependency_list(values, expected_identity, center):
    require(type(values) is list and len(values) == 8, 'complete dependency inventory')
    for item, (dx, dz) in zip(values, OFFSETS):
        declaration(item, expected_identity, [center[0] + dx, center[1] + dz])


def snapshot_view(snapshot, view, center):
    require(type(snapshot) is bytes and 24 <= len(snapshot) <= MAX_SNAPSHOT_BYTES,
            'snapshot bytes')
    magic, version, flags, cx, cz, default, count = struct.unpack_from('>4sHHiiII', snapshot)
    require(magic == b'ILCS' and version == 1 and flags == 0, 'snapshot header')
    require(count <= 131072 and len(snapshot) == 24 + count * 10, 'snapshot length/count')
    keys(view, {'schema', 'position', 'default_state', 'entries'}, 'numeric view')
    position(view['position'])
    require(view['schema'] == 'ironleaf-candidate-snapshot-view-v1' and
            view['position'] == [cx, cz] == center, 'view position/schema')
    require(integer(view['default_state'], 0, 2**32 - 1) and
            view['default_state'] == default, 'view default')
    entries = view['entries']
    require(type(entries) is list and len(entries) == count, 'view entry inventory')
    previous = None
    for index, row in enumerate(entries):
        x, y, z, state = struct.unpack_from('>BiBI', snapshot, 24 + index * 10)
        coordinate = (x, y, z)
        require(x < 16 and z < 16 and -64 <= y < 320 and state != default and
                (previous is None or previous < coordinate), 'canonical snapshot entry')
        require(type(row) is list and len(row) == 4 and
                all(type(word) is int for word in row) and row == [x, y, z, state],
                'actual snapshot/view byte linkage')
        previous = coordinate


def validate_link(evidence, snapshot, view, requirements, expected_identity,
                  effective_identity, vertical):
    """Validate complete declarations and bytes; never grant provenance or parity."""
    identity(expected_identity)
    reduced = {name: expected_identity[name] for name in
               ('version', 'protocol', 'data_version', 'seed', 'dimension', 'generator',
                'settings_sha256')}
    reduced['packs_sha256'] = expected_identity['data_packs_sha256']
    require(reduced == effective_identity and vertical == [-64, 320],
            'scope effective identity/vertical')
    keys(requirements, {'schema', 'identity', 'position', 'heightmap_names', 'revision',
                        'receipt_sha256', 'dependencies'}, 'requirements')
    require(requirements['schema'] == 'ironleaf-admitted-snapshot-requirements-v1',
            'requirements schema')
    identity(requirements['identity'])
    require(requirements['identity'] == expected_identity, 'required complete identity')
    center = requirements['position']
    position(center)
    dependency_list(requirements['dependencies'], expected_identity, center)
    expected_witness = {name: requirements[name] for name in
                        ('position', 'identity', 'revision', 'receipt_sha256', 'dependencies')}
    expected_witness['stage'] = 'full-frozen-before-ticks'
    declaration(expected_witness, expected_identity, center, dependencies=True)
    keys(evidence, {'schema', 'projection', 'identity', 'position', 'vertical', 'snapshot_hex',
                    'biomes', 'heightmaps', 'metadata', 'witness', 'qualifications'}, 'evidence')
    require(evidence['schema'] == 'ironleaf-admitted-snapshot-evidence-v1' and
            evidence['projection'] == 'original-ilcs-block-projection-v1', 'evidence schema')
    identity(evidence['identity'])
    position(evidence['position'])
    require(evidence['identity'] == expected_identity and evidence['position'] == center and
            evidence['vertical'] == [-64, 320] and
            all(type(v) is int for v in evidence['vertical']), 'evidence identity/vertical')
    require(hex_word(evidence['snapshot_hex'], 24, MAX_SNAPSHOT_BYTES) and
            evidence['snapshot_hex'] == snapshot.hex(), 'complete encoded snapshot evidence')
    snapshot_view(snapshot, view, center)
    biomes = evidence['biomes']
    keys(biomes, {'layout', 'ids'}, 'biomes')
    require(biomes['layout'] == 'x-z-y-global-quart' and type(biomes['ids']) is list and
            len(biomes['ids']) == 1536 and
            all(integer(v, 0, 2**32 - 1) for v in biomes['ids']), 'complete opaque biome cells')
    maps, names = evidence['heightmaps'], requirements['heightmap_names']
    require(type(names) is list and 0 < len(names) <= 8 and
            all(type(n) is str and 0 < len(n.encode('utf-8')) <= 64 and
                not any(ord(c) < 32 or 127 <= ord(c) <= 159 for c in n) for n in names),
            'heightmap names')
    require(names == sorted(set(names)) and type(maps) is list and len(maps) == len(names),
            'heightmap inventory')
    for item, name in zip(maps, names):
        keys(item, {'name', 'columns'}, 'heightmap')
        require(item['name'] == name and type(item['columns']) is list and
                len(item['columns']) == 256 and
                all(integer(v, -64, 320) for v in item['columns']), 'complete heightmap columns')
    keys(evidence['metadata'], DOMAINS, 'metadata')
    for name, payload in evidence['metadata'].items():
        require(type(payload) is dict, 'metadata payload')
        if payload.get('status') == 'known-empty':
            keys(payload, {'status'}, 'known-empty metadata')
            require(name != 'lighting', 'lighting cannot be known-empty')
        else:
            keys(payload, {'status', 'payload_hex'}, 'opaque metadata')
            require(payload['status'] == 'opaque-bytes' and
                    hex_word(payload['payload_hex'], 1, MAX_EVIDENCE_BYTES // 2),
                    'complete opaque metadata bytes')
    declaration(evidence['witness'], expected_identity, center, dependencies=True)
    dependency_list(evidence['witness']['dependencies'], expected_identity, center)
    require(evidence['witness'] == expected_witness, 'exact expected witness/dependencies')
    keys(evidence['qualifications'], QUALIFICATIONS, 'qualifications')
    require(all(type(evidence['qualifications'][name]) is type(value) and
                evidence['qualifications'][name] == value
                for name, value in QUALIFICATIONS.items()), 'no qualification upgrade')
    return {'snapshot_view_link_validated': True, 'admitted_envelope_link_validated': True,
            'source_authenticated': False, 'semantics_qualified': False, 'worldgen_parity': False}
