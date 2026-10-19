"""Authored synthetic contract regressions, never actual vanilla fixtures."""
from copy import deepcopy
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

import compare_observations as c


def owned_temporary(prefix):
    root = Path(__file__).resolve().parents[3] / 'evidence'
    root.mkdir(exist_ok=True)
    require_root = root.resolve()
    assert require_root.parent == Path(__file__).resolve().parents[3]
    return tempfile.TemporaryDirectory(prefix=prefix, dir=require_root)


def fixtures():
    ident = {'version': '26.3', 'protocol': 777, 'data_version': 5023, 'seed': 0,
             'dimension': 'original:synthetic', 'generator': 'original:test',
             'settings_sha256': 'a'*64, 'packs_sha256': 'b'*64}
    positions = [('biomes', [-1, -4, -1]), ('blocks', [-1, -16, -1]),
                 ('blocks', [0, 0, 0])]
    contract = {'schema': 'ironleaf-partial-domain-v1', 'identity': ident,
                'samples': [{'domain': d, 'coordinate': p} for d, p in positions],
                'phase_relation': 'generation-versus-saved', 'qualification_sha256': 'c'*64}
    reference = {'schema': 'ironleaf-partial-sample-observation-v1', 'identity': ident,
                 'provenance': {'kind': 'synthetic', 'source_sha256': 'd'*64,
                                'receipt_sha256': 'e'*64}, 'phase': 'post-stop-saved-state',
                 'samples': [{'domain': d, 'coordinate': p, 'status': 'qualified',
                              'qualification_sha256': 'f'*64,
                              'value': 'original:biome_a' if d == 'biomes' else
                              {'name': 'original:stone', 'properties': {}}}
                             for d, p in positions]}
    candidate = deepcopy(reference)
    candidate['phase'] = 'generation-snapshot'
    return deepcopy(reference), candidate, deepcopy(contract)


class Observations(unittest.TestCase):
    def test_synthetic_equality_cannot_promote_origin_or_parity(self):
        result = c.compare_observations(*fixtures())
        self.assertEqual(result['counts']['equal'], 3)
        self.assertEqual(result['verdict'], 'equal-at-measured-samples')
        q = result['qualifications']
        self.assertFalse(q['worldgen_parity'])
        self.assertFalse(q['genuine_vanilla_comparison_established_by_tool'])
        self.assertFalse(q['source_receipts_authenticated'])

    def test_exact_property_mismatch_and_native_biome_coordinate(self):
        ref, cand, domain = fixtures()
        cand['samples'][0]['value'] = 'original:biome_b'
        cand['samples'][1]['value']['properties'] = {'axis': 'z'}
        result = c.compare_observations(ref, cand, domain)
        self.assertEqual(result['counts']['different'], 2)
        self.assertEqual(result['different_samples'][0]['coordinate'], [-1, -4, -1])
        self.assertEqual(result['domains']['biomes']['requested'], 1)
        self.assertEqual(result['domains']['blocks']['different'], 1)

    def test_missing_is_not_air_or_equal(self):
        ref, cand, domain = fixtures()
        cand['samples'].pop()
        result = c.compare_observations(ref, cand, domain)
        self.assertEqual(result['counts']['comparable'], 2)
        self.assertEqual(result['counts']['uncomparable'], 1)
        self.assertEqual(result['coverage']['candidate']['not-supplied'], 1)
        self.assertFalse(result['qualifications']['requested_domain_fully_measured'])

    def test_all_unknown_is_inconclusive(self):
        ref, cand, domain = fixtures()
        ref['samples'] = []
        cand['samples'] = []
        result = c.compare_observations(ref, cand, domain)
        self.assertEqual(result['verdict'], 'inconclusive')
        self.assertEqual(result['counts']['uncomparable'], 3)

    def test_statuses_and_reasons_are_retained(self):
        for status in c.STATUSES - {'qualified'}:
            with self.subTest(status=status):
                ref, cand, domain = fixtures()
                row = cand['samples'][0]
                row.pop('value')
                row.pop('qualification_sha256')
                row.update(status=status, reason='singleton/defaults/writer not qualified')
                result = c.compare_observations(ref, cand, domain)
                self.assertEqual(result['coverage']['candidate'][status], 1)
                self.assertEqual(result['uncomparable_samples'][0]['candidate'], row)

    def test_identity_mismatch_and_unknown_are_refused(self):
        for name, value in [('seed', 1), ('dimension', 'original:other'),
                            ('generator', 'original:other'), ('settings_sha256', None),
                            ('packs_sha256', '0'*64), ('protocol', True)]:
            with self.subTest(field=name):
                ref, cand, domain = fixtures()
                cand['identity'][name] = value
                with self.assertRaises(c.Refused):
                    c.compare_observations(ref, cand, domain)

    def test_unresolved_domain_identity_is_refused(self):
        ref, cand, domain = fixtures()
        domain['identity']['settings_sha256'] = None
        with self.assertRaisesRegex(c.Refused, 'unresolved'):
            c.compare_observations(ref, cand, domain)

    def test_phase_mismatch_is_refused(self):
        ref, cand, domain = fixtures()
        cand['phase'] = 'post-stop-saved-state'
        with self.assertRaisesRegex(c.Refused, 'phase contract'):
            c.compare_observations(ref, cand, domain)
        domain['phase_relation'] = 'same-saved-phase'
        self.assertEqual(c.compare_observations(ref, cand, domain)['counts']['equal'], 3)

    def test_duplicate_unsorted_and_out_of_domain_refused(self):
        for mode in ('duplicate', 'unsorted', 'outside'):
            ref, cand, domain = fixtures()
            if mode == 'duplicate':
                cand['samples'].append(deepcopy(cand['samples'][-1]))
            elif mode == 'unsorted':
                cand['samples'].reverse()
            else:
                cand['samples'][-1]['coordinate'] = [1, 1, 1]
            with self.subTest(mode=mode), self.assertRaises(c.Refused):
                c.compare_observations(ref, cand, domain)

    def test_values_for_unknown_or_partial_state_refused(self):
        ref, cand, domain = fixtures()
        cand['samples'][1]['status'] = 'unknown'
        with self.assertRaises(c.Refused):
            c.compare_observations(ref, cand, domain)

    def test_malformed_status_type_refused(self):
        ref, cand, domain = fixtures()
        cand['samples'][0]['status'] = []
        with self.assertRaises(c.Refused):
            c.compare_observations(ref, cand, domain)

    def test_malformed_envelope_and_semantic_types_refused(self):
        for path in [('schema',), ('identity',), ('provenance',), ('phase',),
                     ('samples', 0, 'domain'), ('samples', 0, 'value')]:
            for bad in ([], {}, None, True):
                ref, cand, domain = fixtures()
                target = cand
                for key in path[:-1]:
                    target = target[key]
                target[path[-1]] = bad
                with self.subTest(path=path, bad=bad), self.assertRaises(c.Refused):
                    c.compare_observations(ref, cand, domain)
        ref, cand, domain = fixtures()
        cand['samples'][1]['value'] = {'name': 'original:stone', 'explicit-overrides': {}}
        with self.assertRaises(c.Refused):
            c.compare_observations(ref, cand, domain)

    def test_integer_boolean_and_resource_aliases_refused(self):
        for coord in ([True, 0, 0], [2**31, 0, 0], [0, 0]):
            ref, cand, domain = fixtures()
            cand['samples'][-1]['coordinate'] = coord
            with self.assertRaises(c.Refused):
                c.compare_observations(ref, cand, domain)
        ref, cand, domain = fixtures()
        cand['samples'][0]['value'] = 'Original:BIOME'
        with self.assertRaises(c.Refused):
            c.compare_observations(ref, cand, domain)

    def test_spoofed_genuine_flag_refused_and_kind_cannot_authenticate(self):
        ref, cand, domain = fixtures()
        ref['provenance']['genuine'] = True
        with self.assertRaises(c.Refused):
            c.compare_observations(ref, cand, domain)
        ref['provenance'].pop('genuine')
        ref['provenance']['kind'] = 'saved-vanilla-observation'
        q = c.compare_observations(ref, cand, domain)['qualifications']
        self.assertFalse(q['genuine_vanilla_comparison_established_by_tool'])

    def test_differences_capped_but_count_and_digest_cover_all(self):
        ref, cand, domain = fixtures()
        domain['samples'] = [{'domain': 'blocks', 'coordinate': [i, 0, 0]} for i in range(140)]
        template = ref['samples'][1]
        ref['samples'] = [{**deepcopy(template), 'coordinate': [i, 0, 0]} for i in range(140)]
        cand['samples'] = deepcopy(ref['samples'])
        for row in cand['samples']:
            row['value']['name'] = 'original:different'
        result = c.compare_observations(ref, cand, domain)
        self.assertEqual(result['counts']['different'], 140)
        self.assertEqual(len(result['different_samples']), 128)
        self.assertTrue(result['details_truncated'])
        prior = result['all_differences_sha256']
        cand['samples'][-1]['value']['name'] = 'original:another'
        self.assertNotEqual(c.compare_observations(ref, cand, domain)['all_differences_sha256'], prior)

    def test_duplicate_float_and_oversize_json_refused(self):
        with owned_temporary('ironleaf-partial-tests-') as tmp:
            path = Path(tmp)/'input.json'
            for content in ('{"a":1,"a":2}', '{"a":1.0}', '{"a":NaN}'):
                path.write_text(content)
                with self.assertRaises(c.Refused):
                    c.load_json(path)
            path.write_bytes(b' '*(c.MAX_BYTES+1))
            with self.assertRaisesRegex(c.Refused, 'byte bound'):
                c.load_json(path)

    def test_cli_exclusive_output(self):
        with owned_temporary('ironleaf-partial-cli-') as tmp:
            root = Path(tmp)
            inputs = []
            for name, value in zip(('ref', 'cand', 'domain'), fixtures()):
                path = root/(name+'.json')
                path.write_text(json.dumps(value))
                inputs.append(str(path))
            output = root/'result.json'
            args = [sys.executable, '-B', str(Path(c.__file__)), *inputs, str(output)]
            first = subprocess.run(args, capture_output=True, timeout=10)
            self.assertEqual(first.returncode, 0, first.stderr)
            prior = output.read_bytes()
            second = subprocess.run(args, capture_output=True, timeout=10)
            self.assertEqual(second.returncode, 2)
            self.assertEqual(output.read_bytes(), prior)


if __name__ == '__main__':
    unittest.main()
