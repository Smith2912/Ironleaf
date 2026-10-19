"""Finite original synthetic NBT cases; never captured game/reference data."""
from dataclasses import replace
import json
import struct
import unittest

from bounded_nbt import (DecodeRefused, NbtLimits, decode_nbt, unique_field,
                         array_values, typed_json)


def text(raw):
    return len(raw).to_bytes(2, 'big') + raw


def named(tag, name, payload):
    return bytes([tag]) + text(name) + payload


def root(*children):
    return b'\x0a\x00\x00' + b''.join(children) + b'\x00'


class NbtTests(unittest.TestCase):
    def test_all_scalar_types_keep_width_signed_extremes_and_float_bits(self):
        raw = root(named(1, b'b', b'\x80'), named(2, b's', b'\x80\x00'),
                   named(3, b'i', bytes.fromhex('7fffffff')),
                   named(4, b'l', bytes.fromhex('8000000000000000')),
                   named(5, b'f', bytes.fromhex('7fc01234')),
                   named(6, b'd', bytes.fromhex('8000000000000000')),
                   named(8, b't', b'\x00\x04\xc0\x80\xed\xa0'))
        decoded = decode_nbt(raw)
        expected = [(1, -128), (2, -32768), (3, 2147483647), (4, -(1 << 63)),
                    (5, 0x7fc01234), (6, 0x8000000000000000), (8, b'\xc0\x80\xed\xa0')]
        self.assertEqual([(e.value.tag, e.value.value) for e in decoded.value.value], expected)
        tree = typed_json(decoded)
        self.assertEqual(tree['value']['value'][4]['value']['value'], {'bits_hex': '7fc01234'})
        self.assertEqual(tree['value']['value'][5]['value']['value'], {'bits_hex': '8000000000000000'})
        # Invalid text bytes stay intact rather than replaced or silently normalized.
        self.assertEqual(tree['value']['value'][6]['value']['value'], {'bytes_hex': 'c080eda0'})
        self.assertEqual(json.loads(json.dumps(tree)), tree)

    def test_arrays_lists_unknown_fields_and_duplicate_compounds_are_lossless(self):
        raw = root(named(7, b'bytes', struct.pack('>i', 3) + b'\x00\x80\xff'),
                   named(11, b'ints', struct.pack('>iii', 2, -(1 << 31), (1 << 31)-1)),
                   named(12, b'longs', struct.pack('>iqq', 2, -(1 << 63), (1 << 63)-1)),
                   named(9, b'list', b'\x02' + struct.pack('>ihh', 2, -1, 1)),
                   named(10, b'unknown', named(3, b'x', b'\0\0\0\1') + b'\0'),
                   named(1, b'dup', b'\1'), named(1, b'dup', b'\2'))
        value = decode_nbt(raw).value
        for field, expected in [(b'bytes', [0,-128,-1]),
                                (b'ints', [-(1<<31),(1<<31)-1]),
                                (b'longs', [-(1<<63),(1<<63)-1])]:
            self.assertEqual(list(array_values(unique_field(value, field))), expected)
        seq = unique_field(value, b'list', 9).value
        self.assertEqual((seq.element_tag, [v.value for v in seq.items]), (2, [-1,1]))
        self.assertEqual(unique_field(unique_field(value, b'unknown'), b'x', 3).value, 1)
        with self.assertRaises(DecodeRefused): unique_field(value, b'dup')
        with self.assertRaises(DecodeRefused): unique_field(value, b'absent')
        with self.assertRaises(DecodeRefused): unique_field(value, b'bytes', 8)
        self.assertEqual([e.name for e in value.value][-2:], [b'dup', b'dup'])

    def test_every_truncated_prefix_and_trailing_input_refuse(self):
        raw = root(named(9, b'list', b'\x0a\0\0\0\1' + named(8,b'name',text(b'opaque')) + b'\0'))
        decode_nbt(raw)
        for end in range(len(raw)):
            with self.subTest(end=end), self.assertRaises(DecodeRefused): decode_nbt(raw[:end])
        with self.assertRaises(DecodeRefused): decode_nbt(raw + b'\0')
        with self.assertRaises(DecodeRefused): decode_nbt(bytearray(raw))

    def test_invalid_tags_signed_counts_and_early_allocation_bounds_refuse(self):
        cases = [b'\0', b'\1\0\0\1', root(b'\x0d'),
                 root(named(9,b'x',b'\x0d\0\0\0\0')),
                 root(named(9,b'x',b'\0\0\0\0\1')),
                 root(named(9,b'x',b'\1\xff\xff\xff\xff'))]
        for tag in (7,11,12):
            cases += [root(named(tag,b'x',b'\xff\xff\xff\xff')),
                      root(named(tag,b'x',b'\x7f\xff\xff\xff'))]
        for raw in cases:
            with self.subTest(raw=raw[:24]), self.assertRaises(DecodeRefused): decode_nbt(raw)
        self.assertEqual(unique_field(decode_nbt(root(named(9,b'x',b'\0\0\0\0\0'))).value,b'x').value.items, ())

    def test_each_configured_limit_and_hard_depth_are_enforced(self):
        limits = NbtLimits()
        raw = root(named(8,b'x',text(b'abc')))
        for changed in [replace(limits, maximum_bytes=len(raw)-1),
                        replace(limits, maximum_tags=1),
                        replace(limits, maximum_depth=1),
                        replace(limits, maximum_collection_length=0),
                        replace(limits, maximum_string_bytes=2),
                        replace(limits, maximum_depth=65),
                        replace(limits, maximum_tags=True)]:
            with self.subTest(changed=changed), self.assertRaises(DecodeRefused): decode_nbt(raw, changed)
        deep = b'\0'
        for _ in range(64): deep = named(10,b'',deep) + b'\0'
        with self.assertRaises(DecodeRefused): decode_nbt(b'\x0a\0\0' + deep)
        # The list count is checked against the node budget before traversal.
        with self.assertRaises(DecodeRefused):
            decode_nbt(root(named(9,b'x',b'\1\0\x01\0\0')), replace(limits,maximum_tags=8))


if __name__ == '__main__':
    unittest.main()
