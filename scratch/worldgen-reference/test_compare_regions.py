"""Synthetic region fixtures and regression checks for the measured chunk outputs."""
import hashlib
import itertools
import json
import os
from pathlib import Path
import struct
import tempfile
import unittest
import zlib

from bounded_nbt import DecodeRefused, decode_nbt
from compare_regions import (DIMENSIONS, SECTOR, batch_args, candidate_cells, compare, reference_cells,
                             region_chunk, registry, run_probe, states)
from test_bounded_nbt import named, root, text


PROGRAM = Path(os.environ.get('WORLDGEN_SAMPLE', 'target/debug/examples/worldgen_sample'))


def entries(name, values):
    return named(9, name, struct.pack('>Bi', 10, len(values)) + b''.join(values))


def palette_entry(key):
    name, properties = key[:-1].split(b'[')
    result = named(8, b'id', text(name))
    if properties:
        props = [named(8, k, text(v)) for k, v in
                 (pair.split(b'=') for pair in reversed(properties.split(b',')))]
        result += named(10, b'properties', b''.join(props) + b'\0')
    return result + b'\0'


def packed(keys, indices):
    result = entries(b'palette', [palette_entry(key) for key in keys])
    if len(keys) > 1:
        bits = max(4, (len(keys) - 1).bit_length())
        step = 64 // bits
        words = [sum(v << (bits * i) for i, v in enumerate(indices[j:j+step]))
                 for j in range(0, len(indices), step)]
        result += named(12, b'data', struct.pack(f'>i{len(words)}Q', len(words), *words))
    return result


def section(y, cells):
    keys, sky, block = zip(*cells)
    palette = {key: i for i, key in enumerate(sorted(set(keys)))}
    data = packed(palette, [palette[key] for key in keys])
    result = named(1, b'Y', struct.pack('b', y)) + named(10, b'block_states', data + b'\0')
    for label, levels in ((b'SkyLight', sky), (b'BlockLight', block)):
        if any(levels):
            payload = bytes(a + 16 * b for a, b in zip(levels[::2], levels[1::2]))
            result += named(7, label, struct.pack('>i', len(payload)) + payload)
    return result + b'\0'


def chunk(dimension, x, z, sections):
    return root(named(3, b'DataVersion', struct.pack('>i', 5023)),
                named(3, b'xPos', struct.pack('>i', x)), named(3, b'zPos', struct.pack('>i', z)),
                named(3, b'yPos', struct.pack('>i', DIMENSIONS[dimension][0])),
                named(8, b'Status', text(b'minecraft:full')), named(1, b'isLightOn', b'\1'),
                entries(b'sections', sections))


def region(raw, x, z):
    payload = b'\2' + zlib.compress(raw)
    length = len(payload)
    count = (length + 4 + SECTOR - 1) // SECTOR
    data = bytearray(SECTOR * (count + 2))
    struct.pack_into('>I', data, 4 * ((x % 32) + 32 * (z % 32)), 512 + count)
    struct.pack_into('>I', data, 8192, length)
    data[8196:8196 + length] = payload
    return data


class RegionTests(unittest.TestCase):
    def test_batch_requests_are_bounded_and_explicit(self):
        bounds = [-1, 0, 0, 1]
        snake = ['overworld']
        self.assertEqual(batch_args(None, [], 'overworld', 0, 0), [])
        self.assertEqual(batch_args(bounds, snake, 'overworld', 0, 0), ['--serpentine-batch', *bounds])
        self.assertEqual(batch_args(bounds, snake, 'the_nether', -1, 1), ['--batch', *bounds])
        for invalid in (None, [-4, 0, 0, 0], [0, 0, 0, 4], [-1, 1, 0, 1], [1, 0, -1, 1]):
            with self.assertRaises(DecodeRefused):
                batch_args(invalid, snake, 'overworld', 0, 0)

    @unittest.skipUnless(PROGRAM.is_file(), 'build worldgen_sample to replay the measured batches')
    def test_measured_batches_still_produce_the_recorded_bytes(self):
        # Only digests are stored. This regression test needs no world files
        # and does not replace comparing new output against the vanilla saves.
        report = Path(__file__).resolve().parents[2] / 'docs' / 'worldgen-26.3-results.jsonl'
        expected = set(itertools.product([12345, -2026], DIMENSIONS, [-1, 0], [0, 1]))
        program = PROGRAM.resolve()
        for line in report.read_text(encoding='utf-8').splitlines():
            row = json.loads(line)
            seed, dim = row['seed'], row['dimension']
            x, z = row['chunk']
            with self.subTest(seed=seed, dimension=dim, x=x, z=z):
                expected.remove((seed, dim, x, z))
                self.assertEqual(row['batch'], [-1, 0, 0, 1])
                self.assertEqual(row['order'], 'serpentine' if dim == 'overworld' else 'columns')
                self.assertFalse(any(row['differences'].values()))
                args = batch_args(row['batch'], ['overworld'], dim, x, z)
                output = run_probe(program, seed, dim, x, z, *args)
                self.assertEqual(hashlib.sha256(output).hexdigest(), row['sample_sha256'])
        self.assertFalse(expected)

    def test_negative_slot_and_invalid_frames(self):
        data = region(b'payload', -1, -33)
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / 'r.-1.-2.mca'
            path.write_bytes(data)
            self.assertEqual(region_chunk(path, -1, -33), b'payload')
            with self.assertRaises(DecodeRefused):
                region_chunk(path, -1, -32)
            for offset, replacement in [(0, data[4092:4096]), (4092, b'\0\0\1\1'),
                                        (4092, b'\0\0\2\2'), (8192, b'\0\0\x10\0'),
                                        (8196, b'\x82'), (8196, b'\4'), (8197, b'\0')]:
                modified = data.copy()
                modified[offset:offset+len(replacement)] = replacement
                path.write_bytes(modified)
                with self.assertRaises(DecodeRefused):
                    region_chunk(path, -1, -33)

    def test_bare_wrapped_and_property_states(self):
        name = b'minecraft:water'
        strings = named(9, b'palette', struct.pack('>Bi', 8, 1) + text(name))
        self.assertEqual(states(decode_nbt(root(strings)).value), [name + b'[]'] * 4096)
        mixed = entries(b'palette', [named(8, b'', text(name)) + b'\0',
                                     palette_entry(name + b'[level=8]')])
        words = struct.pack('>iQ', 256, 16) + bytes(255*8)
        container = decode_nbt(root(mixed, named(12, b'data', words))).value
        self.assertEqual(states(container)[:2], [name + b'[]', name + b'[level=8]'])

    @unittest.skipUnless(PROGRAM.is_file(), 'build worldgen_sample to test lighting')
    def test_relight_uses_adjacent_chunk_blocks(self):
        program = PROGRAM.resolve()
        ids = registry(program)
        cells = 65536
        payload = bytearray(ids[b'minecraft:air[]'] * cells * 9)
        # East neighbor x=0, z=3, y=64 is adjacent to center x=15.
        offset = (5*cells + 64*256 + 3*16) * 2
        payload[offset:offset+2] = ids[b'minecraft:glowstone[]']
        raw = run_probe(program, '--relight', 'the_end', 0, 0, payload=payload)
        self.assertEqual(len(raw), cells*2)
        center = (64*256 + 3*16 + 15) * 2
        self.assertEqual(raw[center:center+2], bytes([15, 14]))

    def test_non_straddling_and_invalid_palette_indices(self):
        keys = [f'minecraft:test_{i}[]'.encode() for i in range(17)]
        indices = [i % 17 for i in range(4096)]
        container = decode_nbt(root(packed(keys, indices))).value
        self.assertEqual(states(container), [keys[i] for i in indices])
        for bad in ([17] * 4096, indices[:-12]):
            with self.assertRaises(DecodeRefused):
                states(decode_nbt(root(packed(keys, bad))).value)

    def test_coordinates_properties_and_both_nibbles(self):
        key = b'minecraft:oak_log[axis=y]'
        cells = [(key, 0, 0)] * 4096
        sections = [section(y, cells) for y in range(-4, 20)]
        cells[0] = (b'minecraft:oak_log[axis=x]', 1, 0)
        cells[1] = (key, 0, 13)
        sections[0] = section(-4, cells)
        raw = chunk('overworld', -1, 2, sections[::-1])
        candidate = (b'ILWG1 -7 minecraft:overworld -1 2 -64 384\n1 ' + key
                     + b'\n\n' + b'\0\1\0\0' * 98304)
        report = compare(raw, candidate, -7, 'overworld', -1, 2)
        self.assertEqual(report['differences'], {'state': 1, 'sky_light': 1, 'block_light': 1})
        self.assertEqual(report['examples']['sky_light'][0]['position'], [-16, -64, 32])
        self.assertEqual(report['examples']['block_light'][0],
                         dict(position=[-15, -64, 32], saved=13, ironleaf=0))
        with self.assertRaises(DecodeRefused):
            compare(raw, candidate[:-1], -7, 'overworld', -1, 2)
        with self.assertRaises(DecodeRefused):
            compare(raw, candidate, 42, 'overworld', -1, 2)

    def test_rejects_partial_and_wrong_identity(self):
        sections = [section(y, [(b'minecraft:air[]', 0, 0)] * 4096) for y in range(16)]
        valid = chunk('the_end', 0, 0, sections)
        for bad in (chunk('the_end', 0, 1, sections), chunk('the_end', 0, 0, sections[1:]),
                    chunk('the_end', 0, 0, sections[:-1] + sections[:1]),
                    valid.replace(b'isLightOn\1', b'isLightOn\0'),
                    valid.replace(b'full', b'init'), valid.replace(b'\x13\x9f', b'\x13\x9e')):
            with self.assertRaises(DecodeRefused):
                list(reference_cells(bad, 'the_end', 0, 0))

    @unittest.skipUnless(PROGRAM.is_file(),
                         'build worldgen_sample to exercise Ironleaf')
    def test_ironleaf_round_trip_is_synthetic(self):
        program = PROGRAM.resolve()
        for seed in (12345, -2026):
            for dim, (low, high) in DIMENSIONS.items():
                with self.subTest(seed=seed, dimension=dim):
                    candidate = run_probe(program, seed, dim, 0, 0)
                    cells = iter(candidate_cells(candidate, seed, dim, 0, 0))
                    sections = [section(y, [next(cells) for _ in range(4096)])
                                for y in range(low, high)]
                    raw = chunk(dim, 0, 0, sections)
                    with tempfile.TemporaryDirectory() as folder:
                        path = Path(folder) / 'r.0.0.mca'
                        path.write_bytes(region(raw, 0, 0))
                        report = compare(region_chunk(path, 0, 0), candidate, seed, dim, 0, 0)
                    self.assertEqual(report['cells'], (high - low) * 4096)
                    self.assertFalse(any(report['differences'].values()))
