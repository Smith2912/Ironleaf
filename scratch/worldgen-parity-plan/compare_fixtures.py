#!/usr/bin/env python3
"""Original bounded fixture equality contract; never a universal parity claim."""
import argparse
import hashlib
import json
from pathlib import Path

MAX_BYTES = 16_777_216
MAX_NODES = 2_000_000
MAX_DEPTH = 20
IDENTITY = {'version', 'protocol', 'data_version', 'seed', 'dimension',
            'generator', 'settings_sha256', 'generation_flags', 'registry_sha256'}
METADATA = {'structure_starts', 'structure_references', 'feature_results',
            'block_entities', 'block_ticks', 'fluid_ticks', 'lighting'}


class Refused(ValueError):
    pass


def require(condition, message):
    if not condition:
        raise Refused(message)


def integer(value):
    return type(value) is int


def keys(value, expected, label):
    require(type(value) is dict and set(value) == set(expected), label + ': fields')


def digest(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(',', ':'),
                                     ensure_ascii=True).encode()).hexdigest()


def sha(value):
    return type(value) is str and len(value) == 64 and all(c in '0123456789abcdef' for c in value)


def bounded_tree(value, depth=0, budget=None):
    if budget is None:
        budget = [MAX_NODES]
    budget[0] -= 1
    require(budget[0] >= 0 and depth <= MAX_DEPTH, 'tree bound')
    require(type(value) in (dict, list, str, int, bool, type(None)), 'unsupported scalar')
    if type(value) is dict:
        require(all(type(k) is str and len(k) <= 256 for k in value), 'object key')
        values = value.values()
    elif type(value) is list:
        values = value
    else:
        require(type(value) is not str or len(value) <= 4096, 'string bound')
        return
    for item in values:
        bounded_tree(item, depth + 1, budget)


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, 'duplicate JSON key')
        result[key] = value
    return result


def load(path):
    # One bounded read, including protection against growth after stat.
    with Path(path).open('rb') as stream:
        data = stream.read(MAX_BYTES + 1)
    require(len(data) <= MAX_BYTES, 'file byte bound')
    try:
        value = json.loads(data, object_pairs_hook=unique_object,
                           parse_constant=lambda _: (_ for _ in ()).throw(Refused('nonfinite')))
        bounded_tree(value)
        validate(value)
    except Refused:
        raise
    except (RecursionError, UnicodeError, ValueError) as error:
        raise Refused('malformed JSON') from error
    return value


def validate(value):
    bounded_tree(value)
    keys(value, {'schema', 'identity', 'registry', 'chunk_positions', 'vertical',
                 'heightmap_names', 'chunks'}, 'root')
    require(value['schema'] == 'ironleaf-original-fixture-v1', 'schema')
    ident = value['identity']
    keys(ident, IDENTITY, 'identity')
    require(ident['version'] == '26.3' and type(ident['version']) is str, 'version')
    require(integer(ident['protocol']) and ident['protocol'] == 777, 'protocol')
    require(integer(ident['data_version']) and ident['data_version'] == 5023, 'data version')
    require(integer(ident['seed']) and -(2**63) <= ident['seed'] < 2**63, 'seed')
    require(all(type(ident[k]) is str and ident[k] for k in ('dimension', 'generator')), 'generator identity')
    require(sha(ident['settings_sha256']) and sha(ident['registry_sha256']), 'identity hash')
    flags = ident['generation_flags']
    keys(flags, {'structures', 'bonus_chest', 'feature_flags', 'enabled_packs'}, 'generation flags')
    require(type(flags['structures']) is bool and type(flags['bonus_chest']) is bool, 'boolean generation flags')
    for name in ('feature_flags', 'enabled_packs'):
        seq = flags[name]
        require(type(seq) is list and len(seq) <= 64 and all(type(s) is str and s for s in seq), name)
        require(seq == sorted(set(seq)), name + ' canonical order')
    registry = value['registry']
    keys(registry, {'states', 'biomes'}, 'registry')
    for name in ('states', 'biomes'):
        mapping = registry[name]
        require(type(mapping) is dict and 0 < len(mapping) <= 4096, 'mapping bound')
        # Canonical semantic names/properties supplied by reviewed exporter, never numeric aliasing.
        require(all(type(k) is str and k and type(v) is str and v for k, v in mapping.items()), 'registry values')
        require(len(set(mapping.values())) == len(mapping), 'registry aliases')
    require(digest(registry) == ident['registry_sha256'], 'registry manifest hash')
    vertical = value['vertical']
    require(type(vertical) is list and len(vertical) == 2 and all(integer(n) for n in vertical), 'vertical')
    lo, hi = vertical
    require(-2048 <= lo < hi <= 2048 and hi-lo <= 512 and lo % 4 == hi % 4 == 0, 'vertical bound/alignment')
    positions = value['chunk_positions']
    require(type(positions) is list and 0 < len(positions) <= 4, 'chunk count')
    require(all(type(p) is list and len(p) == 2 and all(integer(n) and -(2**27) <= n < 2**27 for n in p) for p in positions), 'chunk positions')
    require(positions == sorted(positions) and len({tuple(p) for p in positions}) == len(positions), 'chunk positions order/duplicates')
    names = value['heightmap_names']
    require(type(names) is list and 0 < len(names) <= 8 and all(type(n) is str and n for n in names), 'heightmap names')
    require(names == sorted(set(names)), 'heightmap name order')
    chunks = value['chunks']
    require(type(chunks) is list and len(chunks) == len(positions), 'missing/truncated chunks')
    require([c.get('position') if type(c) is dict else None for c in chunks] == positions, 'chunk positions mismatch')
    for chunk in chunks:
        keys(chunk, {'position', 'stage', 'blocks', 'biomes', 'heightmaps', 'metadata', 'neighbors'}, 'chunk')
        require(chunk['stage'] == 'full-frozen-before-ticks', 'generation stage')
        for field, width, yrange, registry_key in [('blocks', 16, range(lo, hi), 'states'), ('biomes', 4, range(lo//4, hi//4), 'biomes')]:
            records = chunk[field]
            count = width*width*len(yrange)
            require(type(records) is list and len(records) == count, field + ' completeness')
            seen = set()
            for row in records:
                require(type(row) is list and len(row) == 4, field + ' record')
                x, y, z, state = row
                require(all(integer(n) for n in (x,y,z)) and 0 <= x < width and y in yrange and 0 <= z < width, field + ' coordinate')
                require(type(state) is str and state in registry[registry_key], field + ' unknown identity')
                require((x,y,z) not in seen, field + ' duplicate coordinate')
                seen.add((x,y,z))
            require(records == sorted(records), field + ' canonical order')
        heights = chunk['heightmaps']
        keys(heights, names, 'heightmaps')
        for heights_row in heights.values():
            require(type(heights_row) is list and len(heights_row) == 256 and all(integer(n) and lo <= n <= hi for n in heights_row), 'heightmap completeness/value')
        keys(chunk['metadata'], METADATA, 'generated metadata')
        require(all(type(v) is list and len(v) <= 1024 for v in chunk['metadata'].values()), 'metadata list bounds')
        neighbors = chunk['neighbors']
        require(type(neighbors) is list and len(neighbors) == 8, 'neighbor completeness')
        expected = [[x,z] for x in (-1,0,1) for z in (-1,0,1) if (x,z) != (0,0)]
        for neighbor, offset in zip(neighbors, expected):
            keys(neighbor, {'offset', 'stage', 'semantic_sha256'}, 'neighbor')
            require(type(neighbor['offset']) is list and all(integer(n) for n in neighbor['offset']) and neighbor['offset'] == offset and neighbor['stage'] == chunk['stage'] and sha(neighbor['semantic_sha256']), 'neighbor identity')


def strict_equal(left, right):
    if type(left) is not type(right):
        return False
    if type(left) is dict:
        return set(left) == set(right) and all(strict_equal(left[k], right[k]) for k in left)
    if type(left) is list:
        return len(left) == len(right) and all(strict_equal(a, b) for a, b in zip(left, right))
    return left == right


def compare(expected, actual):
    validate(expected)
    validate(actual)
    # Canonical lists and exact dictionaries make every admitted semantic field significant.
    if strict_equal(expected, actual):
        return {'fixture_equal': True, 'claim': 'Exact equality of admitted fixture only; no universal generation parity.'}
    def first(a, b, path='$'):
        if type(a) is not type(b):
            return path
        if type(a) is dict:
            if set(a) != set(b):
                return path
            for key in sorted(a):
                if not strict_equal(a[key], b[key]):
                    return first(a[key], b[key], path + '.' + key)
        elif type(a) is list:
            if len(a) != len(b):
                return path + '.length'
            for index, (left,right) in enumerate(zip(a,b)):
                if not strict_equal(left, right):
                    return first(left, right, path + '[' + str(index) + ']')
        return path
    return {'fixture_equal': False, 'first_difference': first(expected, actual),
            'claim': 'Fixture mismatch; generation parity not established.'}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('expected')
    parser.add_argument('actual')
    args = parser.parse_args()
    try:
        result = compare(load(args.expected), load(args.actual))
    except (OSError, Refused) as error:
        print(json.dumps({'refused': str(error), 'fixture_equal': False}))
        return 2
    print(json.dumps(result))
    return 0 if result['fixture_equal'] else 1


if __name__ == '__main__':
    raise SystemExit(main())
