"""Original miniature synthetic fixtures, never vanilla captures."""
import copy
import json
from pathlib import Path
import tempfile
import unittest
import compare_fixtures as c


def fixture():
    registry = {'states': {'0': 'original:air', '1': 'original:solid'},
                'biomes': {'0': 'original:biome_a', '1': 'original:biome_b'}}
    return {'schema': 'ironleaf-original-fixture-v1',
            'identity': {'version': '26.3', 'protocol': 777, 'data_version': 5023,
                         'seed': 0, 'dimension': 'original:synthetic',
                         'generator': 'original:test', 'settings_sha256': 'a'*64,
                         'registry_sha256': c.digest(registry),
                         'generation_flags': {'structures': True, 'bonus_chest': False,
                                              'feature_flags': [], 'enabled_packs': []}},
            'registry': registry, 'chunk_positions': [[0,0]], 'vertical': [0,4],
            'heightmap_names': ['original:height'],
            'chunks': [{'position': [0,0], 'stage': 'full-frozen-before-ticks',
                        'blocks': [[x,y,z,'0'] for x in range(16) for y in range(4) for z in range(16)],
                        'biomes': [[x,0,z,'0'] for x in range(4) for z in range(4)],
                        'heightmaps': {'original:height': [0]*256},
                        'metadata': {name: [] for name in c.METADATA},
                        'neighbors': [{'offset': [x,z], 'stage': 'full-frozen-before-ticks',
                                       'semantic_sha256': 'b'*64}
                                      for x in (-1,0,1) for z in (-1,0,1) if (x,z) != (0,0)]}]}


class ComparatorTests(unittest.TestCase):
    def test_exact_fixture_claim_is_limited(self):
        result = c.compare(fixture(), fixture())
        self.assertTrue(result['fixture_equal'])
        self.assertIn('no universal', result['claim'])

    def test_every_semantic_domain_is_significant(self):
        original = fixture()
        def block(v): v['chunks'][0]['blocks'][0][3] = '1'
        def biome(v): v['chunks'][0]['biomes'][0][3] = '1'
        def height(v): v['chunks'][0]['heightmaps']['original:height'][0] = 1
        def neighbor(v): v['chunks'][0]['neighbors'][0]['semantic_sha256'] = 'c'*64
        mutations = [block, biome, height, neighbor]
        for name in sorted(c.METADATA):
            mutations.append(lambda v, key=name: v['chunks'][0]['metadata'][key].append({'original': key}))
        mutations += [lambda v: v['identity'].__setitem__('seed', -1),
                      lambda v: v['identity']['generation_flags'].__setitem__('structures', False),
                      lambda v: v['identity'].__setitem__('settings_sha256', 'c'*64)]
        for mutation in mutations:
            actual = copy.deepcopy(original)
            mutation(actual)
            with self.subTest(mutation=mutation):
                result = c.compare(original, actual)
                self.assertFalse(result['fixture_equal'])
                self.assertTrue(result['first_difference'].startswith('$'))

    def test_incomplete_malformed_and_identity_inputs_refuse(self):
        mutations = [lambda v: v['chunks'].clear(),
                     lambda v: v['chunks'][0]['blocks'].pop(),
                     lambda v: v['chunks'][0]['biomes'].pop(),
                     lambda v: v['chunks'][0]['heightmaps']['original:height'].pop(),
                     lambda v: v['chunks'][0]['metadata'].pop('feature_results'),
                     lambda v: v['chunks'][0]['neighbors'].pop(),
                     lambda v: v['identity'].pop('seed'),
                     lambda v: v['identity'].__setitem__('version', 'other'),
                     lambda v: v['identity'].__setitem__('protocol', 776),
                     lambda v: v['identity'].__setitem__('data_version', 5022),
                     lambda v: v['identity'].__setitem__('seed', True),
                     lambda v: v['identity']['generation_flags'].pop('bonus_chest'),
                     lambda v: v['registry']['states'].__setitem__('1', 'original:alias'),
                     lambda v: v['chunks'][0]['blocks'][0].__setitem__(3, 'unknown'),
                     lambda v: v['chunks'][0]['blocks'][0].__setitem__(0, True),
                     lambda v: v['chunks'][0]['blocks'].__setitem__(1, v['chunks'][0]['blocks'][0]),
                     lambda v: v['chunks'][0].__setitem__('stage', 'partial'),
                     lambda v: v.__setitem__('unexpected', []),
                     lambda v: v.__setitem__('vertical', [0,516])]
        for index, mutation in enumerate(mutations):
            value = fixture()
            mutation(value)
            with self.subTest(index=index), self.assertRaises(c.Refused):
                c.compare(fixture(), value)

    def test_load_bounds_and_ambiguous_json_refuse(self):
        with tempfile.TemporaryDirectory(prefix='ironleaf-original-comparator-') as root:
            path = Path(root)/'fixture.json'
            path.write_text(json.dumps(fixture()))
            self.assertTrue(c.compare(c.load(path), fixture())['fixture_equal'])
            for text in ['{"schema":1,"schema":2}', '{', '{"value":NaN}',
                         '{"value":1.5}', '{"value":' + '9'*5000 + '}',
                         '['*30 + '0' + ']'*30]:
                path.write_text(text)
                with self.subTest(text=text[:40]), self.assertRaises(c.Refused):
                    c.load(path)
            # Sparse owned temporary file verifies bounded read without allocating a huge test string.
            with path.open('wb') as stream:
                stream.truncate(c.MAX_BYTES + 1)
            with self.assertRaises(c.Refused):
                c.load(path)

    def test_json_boolean_integer_metadata_drift_is_a_mismatch(self):
        expected = fixture()
        actual = fixture()
        expected['chunks'][0]['metadata']['block_ticks'] = [{'delay': 1}]
        actual['chunks'][0]['metadata']['block_ticks'] = [{'delay': True}]
        # Exercise real JSON decoding as well as nested type-sensitive reporting.
        with tempfile.TemporaryDirectory(prefix='ironleaf-original-typed-drift-') as root:
            paths = [Path(root)/name for name in ('expected.json', 'actual.json')]
            for path, value in zip(paths, (expected, actual)):
                path.write_text(json.dumps(value))
            result = c.compare(*(c.load(path) for path in paths))
        self.assertFalse(result['fixture_equal'])
        self.assertEqual(result['first_difference'], '$.chunks[0].metadata.block_ticks[0].delay')
        self.assertFalse(c.strict_equal([0], [False]))
        self.assertFalse(c.strict_equal({'flag': True}, {'flag': 1}))

    def test_mapping_aliases_refuse_even_when_hash_matches(self):
        value = fixture()
        value['registry']['states']['1'] = 'original:air'
        value['identity']['registry_sha256'] = c.digest(value['registry'])
        with self.assertRaises(c.Refused):
            c.validate(value)


if __name__ == '__main__':
    unittest.main()
