"""Original synthetic custody/coverage tests. No reference output or execution."""
import copy
import hashlib
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest

import admit_bundle as a

spec = importlib.util.spec_from_file_location('synthetic_fixture_factory',
        Path(__file__).resolve().parents[1] / 'worldgen-parity-plan' / 'test_compare_fixtures.py')
factory = importlib.util.module_from_spec(spec)
# The existing synthetic factory imports this name; the original comparator is already loaded.
import sys
sys.modules['compare_fixtures'] = a.comparator
spec.loader.exec_module(factory)


def build(root):
    coords = [[x,z] for x in (-1,0,1) for z in (-1,0,1)]
    fixtures = {}
    for pos in coords:
        value = factory.fixture()
        value['chunk_positions'] = [pos]
        value['chunks'][0]['position'] = pos
        fixtures[tuple(pos)] = value
    for neighbor in fixtures[(0,0)]['chunks'][0]['neighbors']:
        neighbor['semantic_sha256'] = a.semantic_digest(fixtures[tuple(neighbor['offset'])]['chunks'][0])
    sample = fixtures[(0,0)]
    scope = {'schema': 'ironleaf-original-reference-scope-v1',
             'approval_reference': 'SYNTHETIC-ONLY-NO-RUNTIME-AUTHORITY',
             'reference': {'version': '26.3', 'metadata_sha1': 'a'*40, 'server_sha1': 'b'*40,
                           'server_sha256': 'c'*64, 'server_bytes': 100, 'java_major': 25},
             'identity': sample['identity'], 'vertical': sample['vertical'],
             'heightmap_names': sample['heightmap_names'], 'primary_chunks': [[0,0]],
             'exported_chunks': coords, 'generation_order': list(reversed(coords)),
             'world_root': str(root / 'synthetic-world-never-created'),
             'limits': {'elapsed_seconds': 30, 'heap_mib': 256, 'cpu_count': 2, 'disk_bytes': 1048576,
                        'export_bytes': 1048576},
             'exporter_sha256': hashlib.sha256(b'original-inert-test-exporter').hexdigest(),
             'normalization': 'ironleaf-original-fixture-v1',
             'tick_policy': 'generation-complete-zero-game-ticks'}
    def write(name, raw):
        (root/name).write_bytes(raw)
        return {'path': name, 'bytes': len(raw), 'sha256': hashlib.sha256(raw).hexdigest()}
    exporter = write('exporter.txt', b'original-inert-test-exporter')
    entries = []
    for i, (pos, value) in enumerate(fixtures.items()):
        entry = write(f'chunk-{i}.json', json.dumps(value).encode())
        entry['position'] = list(pos)
        entries.append(entry)
    receipt = {'schema': 'ironleaf-original-reference-receipt-v1',
               'scope_sha256': a.comparator.digest(scope),
               'observed_reference': copy.deepcopy(scope['reference']),
               'approval_reference': scope['approval_reference'], 'world_root': scope['world_root'],
               'generation_order': copy.deepcopy(scope['generation_order']),
               'observed_limits': {'elapsed_seconds': 1, 'heap_mib': 1, 'cpu_count': 1, 'disk_bytes': 1,
                                   'export_bytes': sum(e['bytes'] for e in entries) + exporter['bytes']},
               'exporter': exporter, 'fixtures': entries}
    return scope, receipt


class BundleTests(unittest.TestCase):
    def test_admits_complete_synthetic_custody_only(self):
        with tempfile.TemporaryDirectory(prefix='ironleaf-original-custody-') as folder:
            scope, receipt = build(Path(folder))
            result = a.admit(scope, receipt, folder)
            self.assertEqual(result['admitted_exported_chunks'], 9)
            self.assertEqual(result['verified_primary_neighbor_links'], 8)
            self.assertIn('no vanilla execution or parity', result['claim'])

    def test_receipt_identity_order_and_limits_refuse(self):
        changes = [lambda r: r.__setitem__('scope_sha256', 'a'*64),
                   lambda r: r['observed_reference'].__setitem__('server_sha256', 'd'*64),
                   lambda r: r.__setitem__('approval_reference', ''),
                   lambda r: r.__setitem__('world_root', 'unowned'),
                   lambda r: r['generation_order'].reverse(),
                   lambda r: r['observed_limits'].__setitem__('elapsed_seconds', 31),
                   lambda r: r['observed_limits'].__setitem__('heap_mib', True),
                   lambda r: r['observed_limits'].__setitem__('export_bytes', 1),
                   lambda r: r['fixtures'].pop(),
                   lambda r: r['fixtures'][4].__setitem__('position', [False, 0]),
                   lambda r: r['exporter'].__setitem__('sha256', 'e'*64)]
        with tempfile.TemporaryDirectory(prefix='ironleaf-original-refusals-') as folder:
            scope, receipt = build(Path(folder))
            for index, change in enumerate(changes):
                changed = copy.deepcopy(receipt)
                change(changed)
                with self.subTest(index=index), self.assertRaises(a.Refused):
                    a.admit(scope, changed, folder)

    def test_missing_neighbor_coverage_and_unbounded_scope_refuse(self):
        changes = [lambda s: s['exported_chunks'].pop(),
                   lambda s: s.__setitem__('generation_order', [[0,0]]),
                   lambda s: s.__setitem__('generation_order', [None, [0,0]]),
                   lambda s: s.__setitem__('approval_reference', ''),
                   lambda s: s.__setitem__('world_root', 'relative'),
                   lambda s: s['limits'].__setitem__('elapsed_seconds', 301),
                   lambda s: s['reference'].__setitem__('java_major', 24)]
        with tempfile.TemporaryDirectory(prefix='ironleaf-original-scope-') as folder:
            scope, receipt = build(Path(folder))
            for index, change in enumerate(changes):
                changed = copy.deepcopy(scope)
                change(changed)
                receipt['scope_sha256'] = a.comparator.digest(changed)
                with self.subTest(index=index), self.assertRaises(a.Refused):
                    a.admit(changed, receipt, folder)

    def test_rehashed_fixture_cannot_change_reviewed_scope_or_neighbor(self):
        def height(v): v['vertical'] = [0,8]
        def seed(v): v['identity']['seed'] = 1
        def interior(v): v['chunks'][0]['blocks'][0][3] = '1'
        for change in (height, seed, interior):
            with tempfile.TemporaryDirectory(prefix='ironleaf-original-rehash-') as folder:
                scope, receipt = build(Path(folder))
                entry = receipt['fixtures'][0]  # Full corner chunk used by primary.
                path = Path(folder) / entry['path']
                value = json.loads(path.read_bytes())
                change(value)
                raw = json.dumps(value).encode()
                path.write_bytes(raw)
                receipt['observed_limits']['export_bytes'] += len(raw) - entry['bytes']
                entry['bytes'] = len(raw)
                entry['sha256'] = hashlib.sha256(raw).hexdigest()
                with self.subTest(change=change), self.assertRaises(a.Refused):
                    a.admit(scope, receipt, folder)

    def test_tampering_traversal_duplicate_and_truncation_refuse(self):
        changes = [lambda r: r['fixtures'][0].__setitem__('path', '../outside.json'),
                   lambda r: r['fixtures'][0].__setitem__('path', 'C:/outside.json'),
                   lambda r: r['fixtures'][0].__setitem__('path', './chunk-0.json'),
                   lambda r: r['fixtures'][0].__setitem__('path', 'chunk-1.json'),
                   lambda r: r['fixtures'][0].__setitem__('sha256', 'f'*64),
                   lambda r: r['fixtures'][0].__setitem__('bytes', 1)]
        with tempfile.TemporaryDirectory(prefix='ironleaf-original-paths-') as folder:
            scope, receipt = build(Path(folder))
            for index, change in enumerate(changes):
                changed = copy.deepcopy(receipt)
                change(changed)
                with self.subTest(index=index), self.assertRaises(a.Refused):
                    a.admit(scope, changed, folder)

    def test_duplicate_control_fields_nonfinite_and_oversize_refuse(self):
        with tempfile.TemporaryDirectory(prefix='ironleaf-original-json-') as folder:
            path = Path(folder)/'control.json'
            for raw in (b'{"x":1,"x":2}', b'{"x":NaN}', b'{"x":1.5}', b'{'):
                path.write_bytes(raw)
                with self.subTest(raw=raw), self.assertRaises(a.Refused):
                    a.read_json(path)
            with path.open('wb') as stream:
                stream.truncate(a.MAX_CONTROL_BYTES + 1)
            with self.assertRaises(a.Refused):
                a.read_json(path)


if __name__ == '__main__':
    unittest.main()
