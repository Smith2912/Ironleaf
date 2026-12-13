"""Read-only 26.3 section 4 probe. Only compare trusted, stopped, default worlds."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import struct
import subprocess
import sys
import tempfile

from bounded_nbt import array_values, decode_nbt, require, unique_field
from capture_nbt import decompress_nbt

# First section, exclusive section limit. Do not truncate air above Nether/End terrain.
DIMENSIONS = {'overworld': (-4, 20), 'the_nether': (0, 16), 'the_end': (0, 16)}
SECTOR = 4096
ZERO = bytes(2048)
CHANNELS = ('state', 'sky_light', 'block_light')


def read_saved_data(path):
    require(path.is_file(), f'missing {path.name}')
    with path.open('rb') as stream:
        raw = stream.read(8 * 1024**2 + 1)
    return decode_nbt(decompress_nbt(raw, 'gzip')).value


def validate_world(root, seed):
    """Check saved identity rather than trusting the directory or command line."""
    level = unique_field(read_saved_data(root / 'level.dat'), b'Data', 10)
    require(unique_field(level, b'DataVersion', 3).value == 5023
            and unique_field(level, b'WasModded', 1).value == 0, 'wrong or modded world')
    packs = unique_field(level, b'DataPacks', 10)
    for parent, field in ((packs, b'Enabled'), (level, b'ServerBrands')):
        seq = unique_field(parent, field, 9).value
        require(seq.element_tag == 8 and [i.value for i in seq.items] == [b'vanilla'],
                'expected only vanilla packs and server brand')
    settings = read_saved_data(root / 'data/minecraft/world_gen_settings.dat')
    require(unique_field(settings, b'DataVersion', 3).value == 5023, 'settings version')
    data = unique_field(settings, b'data', 10)
    require(unique_field(data, b'seed', 4).value == seed, 'wrong seed')
    require(unique_field(data, b'generate_structures', 1).value == 1
            and unique_field(data, b'bonus_chest', 1).value == 0, 'world flags')
    dimensions = unique_field(data, b'dimensions', 10)
    for dimension in DIMENSIONS:
        key = b'minecraft:' + dimension.encode()
        preset = b'minecraft:' + dimension.removeprefix('the_').encode()
        entry = unique_field(dimensions, key, 10)
        generator = unique_field(entry, b'generator', 10)
        require(unique_field(entry, b'type', 8).value == key
                and unique_field(generator, b'type', 8).value == b'minecraft:noise'
                and unique_field(generator, b'settings', 8).value == preset, 'generator preset')
        source = unique_field(generator, b'biome_source', 10)
        kind = unique_field(source, b'type', 8).value
        if dimension == 'the_end':
            require(kind == key, 'End biome source')
        else:
            require(kind == b'minecraft:multi_noise'
                    and unique_field(source, b'preset', 8).value == preset, 'biome preset')
    return unique_field(level, b'Time', 4).value


def region_chunk(path, x, z):
    """Validate the location table, then read only the selected inline frame."""
    require(path.is_file(), f'missing region {path.name}')
    size = path.stat().st_size
    require(2 * SECTOR <= size <= 512 * 1024**2 and size % SECTOR == 0, 'region size')
    with path.open('rb') as stream:
        table = stream.read(SECTOR)
        require(len(table) == SECTOR, 'short location table')
        slot = (x % 32) + 32 * (z % 32)
        spans = []
        selected = None
        for index, (entry,) in enumerate(struct.iter_unpack('>I', table)):
            if not entry:
                continue
            offset, count = entry >> 8, entry & 255
            require(offset >= 2 and count and offset + count <= size // SECTOR,
                    'invalid sector allocation')
            spans.append((offset, offset + count))
            if index == slot:
                selected = (offset, count)
        spans.sort()
        require(all(a[1] <= b[0] for a, b in zip(spans, spans[1:])), 'overlapping sectors')
        require(selected is not None, 'missing chunk slot')
        offset, count = selected
        stream.seek(offset * SECTOR)
        frame = stream.read(count * SECTOR)
    require(len(frame) == count * SECTOR, 'short chunk frame')
    length, codec = struct.unpack_from('>IB', frame)
    require(1 < length <= len(frame) - 4, 'invalid chunk length')
    require(codec in (1, 2, 3), 'unsupported or external region payload')
    return decompress_nbt(frame[5:4 + length], {1: 'gzip', 2: 'zlib', 3: 'raw'}[codec])


def optional(parent, name, tag):
    if any(entry.name == name for entry in parent.value):
        return unique_field(parent, name, tag).value
    return None


def state_key(entry):
    # Homogeneous default-state lists are strings. Mixed lists wrap those
    # same strings in a compound under the empty name.
    if entry.tag == 8:
        name = entry.value
        properties = ()
    elif len(entry.value) == 1 and entry.value[0].name == b'':
        name = unique_field(entry, b'', 8).value
        properties = ()
    else:
        fields = {field.name for field in entry.value}
        require(fields <= {b'id', b'properties'}, 'unsupported palette schema')
        name = unique_field(entry, b'id', 8).value
        properties = optional(entry, b'properties', 10) or ()
    require(re.fullmatch(rb'minecraft:[a-z0-9_]{1,128}', name), 'invalid block identifier')
    pairs = {}
    for prop in properties:
        require(prop.value.tag == 8 and prop.name not in pairs and len(pairs) < 32
                and all(re.fullmatch(rb'[a-z0-9_-]{1,64}', part)
                        for part in (prop.name, prop.value.value)), 'invalid state property')
        pairs[prop.name] = prop.value.value
    return name + b'[' + b','.join(k + b'=' + v for k, v in sorted(pairs.items())) + b']'


def states(container):
    palette = unique_field(container, b'palette', 9).value
    require(palette.element_tag in (8, 10) and 1 <= len(palette.items) <= 4096, 'invalid palette')
    keys = [state_key(item) for item in palette.items]
    require(len(set(keys)) == len(keys), 'duplicate palette state')
    if len(keys) == 1:
        require(optional(container, b'data', 12) is None, 'unexpected singleton data')
        return keys * 4096
    bits = max(4, (len(keys) - 1).bit_length())
    per_word = 64 // bits
    data = unique_field(container, b'data', 12)
    require(len(data.value) == 8 * ((4096 + per_word - 1) // per_word), 'invalid packed length')
    result = []
    for word in array_values(data):
        for shift in range(min(per_word, 4096 - len(result))):
            index = (word >> (shift * bits)) & ((1 << bits) - 1)
            require(index < len(keys), 'invalid palette index')
            result.append(keys[index])
    return result


def nibble(layer, index):
    return (layer[index // 2] >> (4 * (index % 2))) & 15


def reference_cells(raw, dimension, x, z):
    root = decode_nbt(raw).value
    low, high = DIMENSIONS[dimension]
    for key, tag, expected in [(b'DataVersion', 3, 5023), (b'xPos', 3, x), (b'zPos', 3, z),
                               (b'yPos', 3, low), (b'Status', 8, b'minecraft:full'),
                               (b'isLightOn', 1, 1)]:
        require(unique_field(root, key, tag).value == expected, f'wrong {key!r}')
    sections = unique_field(root, b'sections', 9).value
    require(sections.element_tag == 10 and len(sections.items) <= high - low + 2, 'sections')
    by_y = {}
    for section in sections.items:
        y = unique_field(section, b'Y', 1).value
        require(low - 1 <= y <= high and y not in by_y, 'out-of-range or duplicate section')
        sky = optional(section, b'SkyLight', 7)
        block = optional(section, b'BlockLight', 7)
        require(all(a is None or len(a) == 2048 for a in (sky, block)), 'wrong light length')
        require(dimension != 'the_nether' or sky is None or sky == ZERO, 'unexpected skylight')
        by_y[y] = (section, sky, block)
    # Empty light sections above terrain may have no stored sky layer. Only
    # infer direct sunlight in an uninterrupted column of air above all data.
    direct_sky = dimension != 'the_nether'
    layers = {}
    for y in reversed(range(low, high)):
        require(y in by_y, f'missing section {y}')
        section, sky, block = by_y[y]
        keys = states(unique_field(section, b'block_states', 10))
        direct_sky = direct_sky and all(key == b'minecraft:air[]' for key in keys)
        if sky is None and direct_sky:
            sky = b'\xff' * 2048
        layers[y] = (keys, sky or ZERO, block or ZERO)
    for y in range(low, high):
        keys, sky, block = layers[y]
        for i, key in enumerate(keys):
            yield key, nibble(sky, i), nibble(block, i)


def candidate_cells(raw, seed, dimension, x, z):
    low, high = DIMENSIONS[dimension]
    header, separator, data = raw.partition(b'\n\n')
    lines = header.splitlines()
    identity = f'ILWG1 {seed} minecraft:{dimension} {x} {z} {low*16} {(high-low)*16}'
    require(separator and lines and lines[0] == identity.encode(), 'wrong Ironleaf identity')
    require(len(data) == (high - low) * 4096 * 4, 'wrong Ironleaf sample length')
    palette = {}
    for line in lines[1:]:
        number, key = line.split(b' ', 1)
        index = int(number)
        require(0 <= index <= 35722 and index not in palette and key, 'invalid Ironleaf palette')
        palette[index] = key
    for index, sky, block in struct.iter_unpack('>HBB', data):
        require(index in palette and max(sky, block) <= 15, 'invalid Ironleaf cell')
        yield palette[index], sky, block


def compare(reference, candidate, seed, dimension, x, z, relit=None):
    counts = dict.fromkeys(CHANNELS, 0)
    examples = {key: [] for key in CHANNELS}
    low, high = DIMENSIONS[dimension]
    if relit is not None:
        require(len(relit) == (high - low) * 8192, 'invalid relight length')
        for channel in ('relit_sky', 'relit_block'):
            counts[channel] = 0
            examples[channel] = []
    pairs = zip(reference_cells(reference, dimension, x, z),
                candidate_cells(candidate, seed, dimension, x, z), strict=True)
    for i, (saved, generated) in enumerate(pairs):
        if relit is not None:
            saved += saved[1:]
            generated += (relit[i * 2], relit[i * 2 + 1])
        for key, a, b in zip(counts, saved, generated, strict=True):
            if a == b:
                continue
            counts[key] += 1
            if len(examples[key]) < 4:
                pos = [x * 16 + i % 16, low * 16 + i // 256, z * 16 + (i // 16) % 16]
                if key == 'state':
                    a, b = a.decode('ascii'), b.decode('ascii')
                examples[key].append(dict(position=pos, saved=a, ironleaf=b))
    return dict(seed=seed, dimension=dimension, chunk=[x, z], cells=(high-low)*4096,
                nbt_sha256=hashlib.sha256(reference).hexdigest(),
                sample_sha256=hashlib.sha256(candidate).hexdigest(),
                differences=counts, examples=examples)


def run_probe(program, *args, payload=None):
    with tempfile.TemporaryFile() as output:
        subprocess.run([program, *map(str, args)], input=payload,
                       stdout=output, timeout=180, check=True)
        output.seek(0)
        raw = output.read(8 * 1024**2 + 1)
        require(len(raw) <= 8 * 1024**2, 'oversized sample')
        return raw


def registry(program):
    keys = run_probe(program, '--registry').splitlines()
    require(len(keys) == 35723 and len(set(keys)) == len(keys), 'ambiguous state registry')
    return {key: struct.pack('>H', i) for i, key in enumerate(keys)}


def relight(program, ids, folder, dimension, x, z, reference):
    payload = bytearray()
    for nz in range(z-1, z+2):
        for nx in range(x-1, x+2):
            raw = reference if (nx, nz) == (x, z) else region_chunk(
                folder / f'r.{nx//32}.{nz//32}.mca', nx, nz)
            for key, _, _ in reference_cells(raw, dimension, nx, nz):
                if key not in ids:
                    raise ValueError(f'unknown reference state {key!r}')
                payload.extend(ids[key])
    return run_probe(program, '--relight', dimension, x, z, payload=payload)


def batch_args(bounds, serpentine, dimension, x, z):
    if not bounds:
        require(not serpentine, 'serpentine traversal requires a batch')
        return []
    x0, z0, x1, z1 = bounds
    require(all(abs(v) <= 1874990 for v in bounds)
            and x0 <= x <= x1 and z0 <= z <= z1
            and x1 - x0 < 4 and z1 - z0 < 4, 'invalid batch bounds')
    mode = '--serpentine-batch' if dimension in serpentine else '--batch'
    return [mode, *bounds]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--program', type=Path, default=Path('target/debug/examples/worldgen_sample'))
    parser.add_argument('--world', nargs=2, action='append', required=True, metavar=('SEED', 'ROOT'))
    parser.add_argument('--chunk', nargs=2, type=int, default=(0, 0), metavar=('X', 'Z'))
    parser.add_argument('--batch', nargs=4, type=int, metavar=('MIN_X', 'MIN_Z', 'MAX_X', 'MAX_Z'),
                        help='stage a shared rectangle of at most 4x4 chunks before sampling')
    parser.add_argument('--serpentine', nargs='+', choices=DIMENSIONS, default=(),
                        help='reverse alternate Z traversals in the specified dimensions')
    parser.add_argument('--relight', action='store_true',
                        help='also compute light from the saved 3x3 block neighborhood')
    args = parser.parse_args()
    try:
        x, z = args.chunk
        require(max(abs(x), abs(z)) <= 1874990, 'chunk out of bounds')
        batches = {dim: batch_args(args.batch, args.serpentine, dim, x, z) for dim in DIMENSIONS}
        worlds = [(int(seed), Path(root).resolve(strict=True)) for seed, root in args.world]
        require(1 <= len(worlds) <= 4 and len(dict(worlds)) == len(worlds)
                and len({path for _, path in worlds}) == len(worlds), 'use 1-4 distinct seeds and roots')
        program = args.program.resolve(strict=True)
        ids = registry(program) if args.relight else None
        different = False
        for seed, root in worlds:
            require(-(2**63) <= seed < 2**63, 'seed out of bounds')
            game_time = validate_world(root, seed)
            for dimension in DIMENSIONS:
                folder = root / 'dimensions' / 'minecraft' / dimension / 'region'
                reference = region_chunk(folder / f'r.{x//32}.{z//32}.mca', x, z)
                batch = batches[dimension]
                candidate = run_probe(program, seed, dimension, x, z, *batch)
                relit = relight(program, ids, folder, dimension, x, z, reference) if ids else None
                result = compare(reference, candidate, seed, dimension, x, z, relit)
                if args.batch:
                    result['batch'] = args.batch
                    result['order'] = 'serpentine' if dimension in args.serpentine else 'columns'
                result['game_time'] = game_time
                print(json.dumps(result, sort_keys=True), flush=True)
                different |= any(result['differences'].values())
        return int(different)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        print(f'incomplete comparison: {error}', file=sys.stderr)
        return 2


if __name__ == '__main__':
    sys.exit(main())
