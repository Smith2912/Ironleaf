"""Original in-memory compression/capture adversarial cases; no reference data."""
import copy
from dataclasses import replace
import gzip
import io
import json
from pathlib import Path
import unittest
from unittest.mock import patch
import zlib

import capture_nbt as c


# Physical duplicate names and an unknown nested compound intentionally survive.
SYNTHETIC = bytes.fromhex('0a0000010001780101000178020a00016e050001667fc012340000')


class CaptureTests(unittest.TestCase):
    def test_explicit_raw_gzip_zlib_produce_identical_lossless_trees(self):
        values = []
        for mode, raw in [('raw', SYNTHETIC), ('gzip', gzip.compress(SYNTHETIC, mtime=0)),
                          ('zlib', zlib.compress(SYNTHETIC))]:
            value = c.capture_bytes(raw, mode, 'synthetic:unexecuted')
            values.append(value)
            self.assertEqual(c.decompress_nbt(raw, mode), SYNTHETIC)
            self.assertEqual(value['source']['bytes'], len(raw))
            self.assertEqual(value['decompressed']['bytes'], len(SYNTHETIC))
            self.assertFalse(value['qualification']['fixture_admitted'])
            self.assertTrue(c.verify_capture(value, raw, mode, 'synthetic:unexecuted')['capture_verified'])
        self.assertEqual(values[0]['nbt'], values[1]['nbt'])
        self.assertEqual(values[1]['nbt'], values[2]['nbt'])
        children = values[0]['nbt']['value']['value']
        self.assertEqual(children[0]['name_hex'], children[1]['name_hex'])
        self.assertNotEqual(children[0]['value'], children[1]['value'])
        self.assertEqual(children[2]['value']['value'][0]['value']['value'], {'bits_hex': '7fc01234'})
        self.assertNotEqual(values[0]['source']['sha256'], values[1]['source']['sha256'])
        self.assertEqual(values[0]['decompressed']['sha256'], values[1]['decompressed']['sha256'])

    def test_every_compressed_truncation_trailing_concat_and_wrong_mode_refuse(self):
        for mode, encoder in [('gzip', lambda b: gzip.compress(b, mtime=0)), ('zlib', zlib.compress)]:
            raw = encoder(SYNTHETIC)
            for end in range(len(raw)):
                with self.subTest(mode=mode, end=end), self.assertRaises(c.DecodeRefused):
                    c.capture_bytes(raw[:end], mode, 'synthetic')
            for changed in [raw+b'\0', raw+raw, raw+encoder(b''), raw[:-1]+bytes([raw[-1]^1])]:
                with self.subTest(mode=mode), self.assertRaises(c.DecodeRefused):
                    c.capture_bytes(changed, mode, 'synthetic')
            with self.assertRaises(c.DecodeRefused):
                c.capture_bytes(raw, 'raw', 'synthetic')
        for mode in ['gzip', 'zlib', 'auto', 'deflate', None]:
            with self.subTest(mode=mode), self.assertRaises(c.DecodeRefused):
                c.capture_bytes(SYNTHETIC, mode, 'synthetic')

    def test_bombs_input_and_representation_limits_refuse_without_output(self):
        limits = c.CaptureLimits(nbt=replace(c.NbtLimits(), maximum_bytes=64))
        for mode, raw in [('gzip', gzip.compress(b'0'*65536, mtime=0)),
                          ('zlib', zlib.compress(b'0'*65536))]:
            with self.subTest(mode=mode), self.assertRaises(c.DecodeRefused):
                c.capture_bytes(raw, mode, 'synthetic', limits)
        with self.assertRaises(c.DecodeRefused):
            c.capture_bytes(SYNTHETIC, 'raw', 'synthetic', c.CaptureLimits(maximum_input_bytes=1))
        value = c.capture_bytes(SYNTHETIC, 'raw', 'synthetic')
        encoded = c.encode_capture(value)
        self.assertEqual(c.encode_capture(value, len(encoded)), encoded)
        with self.assertRaises(c.DecodeRefused): c.encode_capture(value, len(encoded)-1)
        with self.assertRaises(c.DecodeRefused): c.encode_capture({'invalid': float('nan')})

    def test_tampered_hashes_types_names_unknown_fields_and_source_bytes_refuse(self):
        original = c.capture_bytes(SYNTHETIC, 'raw', 'synthetic')
        mutations = [lambda v: v['source'].__setitem__('sha256', '0'*64),
                     lambda v: v['decompressed'].__setitem__('bytes', True),
                     lambda v: v['nbt']['value']['value'][0].__setitem__('name_hex', '79'),
                     lambda v: v['nbt']['value']['value'].pop(),
                     lambda v: v.__setitem__('unknown', []),
                     lambda v: v['qualification'].__setitem__('fixture_admitted', True)]
        for index, mutation in enumerate(mutations):
            value = copy.deepcopy(original)
            mutation(value)
            with self.subTest(index=index), self.assertRaises(c.DecodeRefused):
                c.verify_capture(value, SYNTHETIC, 'raw', 'synthetic')
        with self.assertRaises(c.DecodeRefused):
            c.verify_capture(original, SYNTHETIC[:-1]+b'\1', 'raw', 'synthetic')
        with self.assertRaises(c.DecodeRefused):
            c.verify_capture(original, SYNTHETIC, 'raw', 'other-source')

    def test_exclusive_output_and_bounded_single_read_contracts(self):
        # File APIs are mocked, avoiding writes outside new owned scratch files.
        with patch.object(Path, 'open', side_effect=FileExistsError('preserved')) as opened:
            with self.assertRaises(FileExistsError): c.write_exclusive('existing', b'new')
            opened.assert_called_once_with('xb')
        class Retained(io.BytesIO):
            def close(self): pass
        stream = Retained()
        with patch.object(Path, 'open', return_value=stream) as opened:
            c.write_exclusive('new', b'original')
            self.assertEqual(stream.getvalue(), b'original')
            opened.assert_called_once_with('xb')
        with patch.object(Path, 'open', return_value=Retained(b'x'*10)):
            with self.assertRaises(c.DecodeRefused): c.read_bounded('input', 9)
        for raw in [b'{"x":1,"x":2}', b'{"x":NaN}', b'{"x":1.5}', b'{']:
            with patch.object(Path, 'open', return_value=Retained(raw)):
                with self.subTest(raw=raw), self.assertRaises(c.DecodeRefused): c.load_capture('capture')
        encoded = c.encode_capture(c.capture_bytes(SYNTHETIC, 'raw', 'synthetic'))
        with patch.object(Path, 'open', return_value=Retained(encoded)):
            value = c.load_capture('capture')
        self.assertEqual(json.loads(encoded), value)


if __name__ == '__main__':
    unittest.main()
