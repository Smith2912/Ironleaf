"""Original offline matrix tests using fictional miniature fixtures only.

These tests establish bounded admission and comparison accounting. They never
capture or execute a game/reference and establish no vanilla or universal parity.
Metadata's compared denominator is seven named domains per chunk; its different
count is recursive typed leaf/structural events, so it may exceed that denominator.
"""
import contextlib
import copy
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

PLAN = Path(__file__).resolve().parents[1] / 'worldgen-parity-plan'
sys.path.insert(0, str(PLAN))
from test_compare_fixtures import fixture as miniature_fixture
import run_matrix as matrix


def encoded(value):
    return json.dumps(value, sort_keys=True, separators=(',', ':'),
                      ensure_ascii=True).encode('utf-8')


def fictional_fixture(seed=0, dimension='original:fictional_a', positions=None):
    value = miniature_fixture()
    value['identity']['seed'] = seed
    value['identity']['dimension'] = dimension
    value['chunk_positions'] = copy.deepcopy(positions or [[0, 0]])
    template = value['chunks'][0]
    value['chunks'] = []
    for position in value['chunk_positions']:
        chunk = copy.deepcopy(template)
        chunk['position'] = list(position)
        value['chunks'].append(chunk)
    return value


def expected_scope(value):
    return copy.deepcopy({key: value[key] for key in
                          ('identity', 'chunk_positions', 'vertical', 'heightmap_names')})


def counts(blocks, biomes, heightmaps, metadata, neighbors,
           block_diffs=0, biome_diffs=0, height_diffs=0, metadata_diffs=0,
           neighbor_diffs=0):
    return {
        'blocks': {'compared': blocks, 'different': block_diffs},
        'biomes': {'compared': biomes, 'different': biome_diffs},
        'heightmaps': {'compared': heightmaps, 'different': height_diffs},
        'metadata': {'compared': metadata, 'different': metadata_diffs},
        'neighbor_links': {'compared': neighbors, 'different': neighbor_diffs},
    }


class MatrixContractTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix='ironleaf-original-matrix-')
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.bundle = self.root / 'bundle'
        self.bundle.mkdir()

    def artifact(self, path, data):
        target = self.bundle / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
        return {'path': path, 'bytes': len(data),
                'sha256': hashlib.sha256(data).hexdigest()}

    def case(self, case_id='case_a', reference=None, candidate=None):
        reference = fictional_fixture() if reference is None else reference
        candidate = copy.deepcopy(reference) if candidate is None else candidate
        # Receipts are deliberately arbitrary bytes: hash binding is not authentication.
        receipt = b'Original fictional receipt. No provenance authentication.\x00\xff'
        return {
            'case_id': case_id,
            'expected': expected_scope(reference),
            'reference': self.artifact(case_id + '/reference.json', encoded(reference)),
            'candidate': self.artifact(case_id + '/candidate.json', encoded(candidate)),
            'reference_receipt': self.artifact(case_id + '/reference.receipt', receipt),
            'candidate_receipt': self.artifact(case_id + '/candidate.receipt', receipt),
        }

    @staticmethod
    def manifest(*cases):
        return {'schema': 'ironleaf-worldgen-comparison-matrix-v1', 'cases': list(cases)}

    def replace_fixture(self, case, side, value):
        case[side] = self.artifact(case[side]['path'], encoded(value))

    def assert_refused(self, manifest):
        with self.assertRaises(matrix.Refused):
            matrix.run_matrix(manifest, self.bundle)

    def cli(self, manifest_path, report_path):
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            return matrix.main([str(manifest_path), str(self.bundle), str(report_path)])

    def test_equal_matrix_aggregates_negative_adjacent_chunks_and_distinct_identities(self):
        adjacent = fictional_fixture(-17, 'original:fictional_a', [[-1, 0], [0, 0]])
        distant = fictional_fixture(987654321, 'original:fictional_b', [[-3, -2]])
        report = matrix.run_matrix(self.manifest(self.case('a_adjacent', adjacent),
                                                self.case('b_distant', distant)), self.bundle)
        self.assertEqual(report['schema'], 'ironleaf-worldgen-comparison-matrix-report-v1')
        self.assertEqual([case['case_id'] for case in report['cases']], ['a_adjacent', 'b_distant'])
        self.assertEqual(report['counts'], counts(3072, 48, 768, 21, 24))
        self.assertEqual(report['cases'][0]['counts'], counts(2048, 32, 512, 14, 16))
        self.assertEqual(report['cases'][1]['counts'], counts(1024, 16, 256, 7, 8))
        self.assertEqual((report['case_count'], report['equal_case_count'],
                          report['different_case_count']), (2, 2, 0))
        self.assertIs(report['matrix_equal'], True)
        self.assertIs(report['qualifications']['genuine_vanilla_comparison_established_by_tool'], False)
        self.assertIs(report['qualifications']['universal_worldgen_parity'], False)

    def test_literal_sample_differences_and_typed_metadata_are_counted(self):
        reference = fictional_fixture(-17, positions=[[-1, 0], [0, 0]])
        reference['chunks'][0]['metadata']['block_ticks'] = [{'delay': 1}]
        candidate = copy.deepcopy(reference)
        for chunk, index in ((0, 0), (0, 8), (1, 1023)):
            candidate['chunks'][chunk]['blocks'][index][3] = '1'
        for chunk, index in ((0, 0), (1, 15)):
            candidate['chunks'][chunk]['biomes'][index][3] = '1'
        for chunk, index in ((0, 0), (0, 12), (1, 1), (1, 255)):
            candidate['chunks'][chunk]['heightmaps']['original:height'][index] = 1
        candidate['chunks'][0]['metadata']['block_ticks'][0]['delay'] = True
        candidate['chunks'][0]['neighbors'][0]['semantic_sha256'] = 'c' * 64
        candidate['chunks'][1]['neighbors'][7]['semantic_sha256'] = 'd' * 64
        case = self.case(reference=reference, candidate=candidate)
        report = matrix.run_matrix(self.manifest(case), self.bundle)
        expected = counts(2048, 32, 512, 14, 16, 3, 2, 4, 1, 2)
        self.assertEqual(report['counts'], expected)
        self.assertEqual(report['cases'][0]['counts'], expected)
        self.assertIs(report['cases'][0]['fixture_equal'], False)
        self.assertEqual(report['cases'][0]['first_difference'], '$.chunks[0].biomes[0][3]')
        self.assertEqual(len(report['cases'][0]['different_samples']), 12)
        self.assertEqual((report['equal_case_count'], report['different_case_count']), (0, 1))
        self.assertIs(report['matrix_equal'], False)

    def test_recursive_metadata_counts_leaf_and_missing_subtree_events(self):
        reference = fictional_fixture()
        candidate = copy.deepcopy(reference)
        reference['chunks'][0]['metadata']['block_entities'] = [{
            'stable': None, 'nested': {'a': 1, 'b': 2}, 'ordered': [1, 2],
            'removed': {'one': 1, 'two': 2}}]
        candidate['chunks'][0]['metadata']['block_entities'] = [{
            'stable': None, 'nested': {'a': True, 'c': 2}, 'ordered': [1],
            'added': {'one': 1, 'two': 2}}]
        reference['chunks'][0]['metadata']['block_ticks'] = [1]
        candidate['chunks'][0]['metadata']['block_ticks'] = [True, 2]
        report = matrix.run_matrix(self.manifest(self.case(reference=reference, candidate=candidate)),
                                   self.bundle)
        # Six entity events plus two tick events, with seven named metadata domains.
        self.assertEqual(report['counts'], counts(1024, 16, 256, 7, 8, metadata_diffs=8))
        self.assertEqual(len(report['cases'][0]['different_samples']), 8)

    def test_detail_cap_keeps_hash_sensitive_to_unshown_mismatches(self):
        reference = fictional_fixture()
        candidate = copy.deepcopy(reference)
        for row in candidate['chunks'][0]['blocks'][:129]:
            row[3] = '1'
        case = self.case(reference=reference, candidate=candidate)
        before = matrix.run_matrix(self.manifest(case), self.bundle)['cases'][0]
        candidate['chunks'][0]['blocks'][129][3] = '1'
        self.replace_fixture(case, 'candidate', candidate)
        after = matrix.run_matrix(self.manifest(case), self.bundle)['cases'][0]
        self.assertEqual(before['counts']['blocks'], {'compared': 1024, 'different': 129})
        self.assertEqual(after['counts']['blocks'], {'compared': 1024, 'different': 130})
        self.assertEqual(len(before['different_samples']), 128)
        self.assertEqual(before['different_samples'], after['different_samples'])
        self.assertRegex(before['all_differences_sha256'], r'^[0-9a-f]{64}$')
        self.assertNotEqual(before['all_differences_sha256'], after['all_differences_sha256'])

    def test_exact_manifest_case_and_expected_fields_refuse_unknown_or_missing_keys(self):
        baseline = self.manifest(self.case())
        for location in ((), ('cases', 0), ('cases', 0, 'expected')):
            for operation in ('extra', 'missing'):
                value = copy.deepcopy(baseline)
                target = value
                for key in location:
                    target = target[key]
                if operation == 'extra':
                    target['unexpected'] = None
                else:
                    target.pop(next(iter(target)))
                with self.subTest(location=location, operation=operation):
                    self.assert_refused(value)

    def test_case_identifiers_order_uniqueness_and_bound_are_enforced(self):
        case = self.case()
        for case_id in ('', 'A', 'a/b', 'é', '.a', 'a' * 65, True, 1):
            value = copy.deepcopy(case)
            value['case_id'] = case_id
            with self.subTest(case_id=case_id):
                self.assert_refused(self.manifest(value))
        for values in ([], [case, copy.deepcopy(case)],
                       [dict(case, case_id='z'), dict(case, case_id='a')],
                       [dict(case, case_id='case_%02d' % index) for index in range(33)]):
            with self.subTest(case_count=len(values)):
                self.assert_refused(self.manifest(*values))

    def test_expected_identity_must_match_both_complete_fixtures(self):
        for side in ('reference', 'candidate'):
            for key, value in (('seed', -1), ('dimension', 'original:other_dimension'),
                               ('settings_sha256', 'e' * 64)):
                case = self.case()
                changed = fictional_fixture()
                changed['identity'][key] = value
                self.replace_fixture(case, side, changed)
                with self.subTest(side=side, key=key):
                    self.assert_refused(self.manifest(case))
        case = self.case()
        case['expected']['identity']['seed'] = False
        self.assert_refused(self.manifest(case))

    def test_expected_full_scope_must_match_each_side_exactly(self):
        for side in ('reference', 'candidate'):
            for key in ('chunk_positions', 'vertical', 'heightmap_names'):
                case = self.case()
                if key == 'chunk_positions':
                    value = fictional_fixture(positions=[[-1, 0], [0, 0]])
                elif key == 'heightmap_names':
                    value = fictional_fixture()
                    value['heightmap_names'] = ['original:height', 'original:other']
                    value['chunks'][0]['heightmaps']['original:other'] = [0] * 256
                else:
                    value = fictional_fixture()
                    value['vertical'] = [0, 8]
                    value['chunks'][0]['blocks'] = [[x, y, z, '0']
                        for x in range(16) for y in range(8) for z in range(16)]
                    value['chunks'][0]['biomes'] = [[x, y, z, '0']
                        for x in range(4) for y in range(2) for z in range(4)]
                self.replace_fixture(case, side, value)
                with self.subTest(side=side, scope=key):
                    self.assert_refused(self.manifest(case))

    def test_missing_samples_chunks_metadata_and_invalid_fixture_json_refuse(self):
        mutations = [lambda value: value['chunks'].clear(),
                     lambda value: value['chunks'][0]['blocks'].pop(),
                     lambda value: value['chunks'][0]['biomes'].pop(),
                     lambda value: value['chunks'][0]['heightmaps']['original:height'].pop(),
                     lambda value: value['chunks'][0]['metadata'].pop('lighting'),
                     lambda value: value['chunks'][0]['neighbors'].pop(),
                     lambda value: value['chunks'][0]['blocks'][0].__setitem__(0, False),
                     lambda value: value['chunks'][0]['blocks'][0].__setitem__(3, 'unknown'),
                     lambda value: value['chunks'][0].__setitem__('stage', 'partial')]
        for index, mutation in enumerate(mutations):
            case = self.case()
            value = fictional_fixture()
            mutation(value)
            self.replace_fixture(case, 'candidate', value)
            with self.subTest(mutation=index):
                self.assert_refused(self.manifest(case))
        for data in (b'{', b'{"schema":1,"schema":2}', b'{"value":NaN}',
                     b'{"value":1.5}', b'\xff', b'{"value":' + b'9' * 5000 + b'}'):
            case = self.case()
            case['candidate'] = self.artifact(case['candidate']['path'], data)
            with self.subTest(raw=data[:30]):
                self.assert_refused(self.manifest(case))

    def test_every_fixture_and_receipt_is_bound_to_frozen_raw_bytes(self):
        for field in ('reference', 'candidate', 'reference_receipt', 'candidate_receipt'):
            for mutation in ('changed', 'truncated', 'missing'):
                case = self.case()
                path = self.bundle / case[field]['path']
                data = path.read_bytes()
                if mutation == 'changed':
                    path.write_bytes(bytes([data[0] ^ 1]) + data[1:])
                elif mutation == 'truncated':
                    path.write_bytes(data[:-1])
                else:
                    path.unlink()
                with self.subTest(field=field, mutation=mutation):
                    self.assert_refused(self.manifest(case))

    def test_artifact_field_types_hash_form_and_byte_limits_refuse(self):
        changes = [('bytes', True), ('bytes', 0), ('bytes', -1), ('bytes', 1.0),
                   ('bytes', 16 * 1024 * 1024 + 1), ('sha256', 'A' * 64),
                   ('sha256', 'a' * 63), ('sha256', 'g' * 64), ('path', True)]
        for key, value in changes:
            case = self.case()
            case['reference'][key] = value
            with self.subTest(key=key, value=value):
                self.assert_refused(self.manifest(case))
        case = self.case()
        case['reference_receipt']['bytes'] = 256 * 1024 + 1
        self.assert_refused(self.manifest(case))
        for operation in ('extra', 'missing'):
            case = self.case()
            if operation == 'extra':
                case['reference']['unexpected'] = None
            else:
                case['reference'].pop('sha256')
            self.assert_refused(self.manifest(case))

    def test_aggregate_admitted_byte_limit_has_inclusive_boundary(self):
        self.assertEqual(matrix.MAX_TOTAL_BYTES, 128 * 1024 * 1024)
        manifest = self.manifest(self.case('case_a'), self.case('case_b'))
        admitted = sum(case[field]['bytes'] for case in manifest['cases']
                       for field in ('reference', 'candidate', 'reference_receipt', 'candidate_receipt'))
        # Exercise the same admission rule with small owned files and restore the production bound.
        with patch.object(matrix, 'MAX_TOTAL_BYTES', admitted):
            self.assertIs(matrix.run_matrix(manifest, self.bundle)['matrix_equal'], True)
        with patch.object(matrix, 'MAX_TOTAL_BYTES', admitted - 1):
            self.assert_refused(manifest)
        self.assertEqual(matrix.MAX_TOTAL_BYTES, 128 * 1024 * 1024)

    def test_noncanonical_and_escaping_paths_refuse(self):
        case = self.case()
        original = case['reference']['path']
        (self.bundle / 'unused').mkdir()
        outside = self.root / 'outside.json'
        outside.write_bytes((self.bundle / original).read_bytes())
        paths = ['./' + original, 'unused/../' + original,
                 original.replace('/', '//'), original.replace('/', '\\'),
                 '../outside.json', str(outside), '/absolute.json',
                 'C:/absolute.json', '//server/share/file.json', original + '/',
                 original + '\x00', '']
        for path in paths:
            changed = copy.deepcopy(case)
            changed['reference']['path'] = path
            with self.subTest(path=path):
                self.assert_refused(self.manifest(changed))

    def test_symlink_and_windows_junction_artifacts_refuse(self):
        case = self.case()
        original = self.bundle / case['reference']['path']
        link = self.bundle / 'linked.json'
        tested = False
        try:
            link.symlink_to(original)
        except (OSError, NotImplementedError):
            pass
        else:
            changed = copy.deepcopy(case)
            changed['reference']['path'] = 'linked.json'
            self.assert_refused(self.manifest(changed))
            tested = True
        if os.name == 'nt':
            junction = self.bundle / 'junction'
            result = subprocess.run(['cmd.exe', '/d', '/c', 'mklink', '/J',
                                     str(junction), str(original.parent)],
                                    capture_output=True, timeout=10, check=False)
            if result.returncode == 0:
                try:
                    changed = copy.deepcopy(case)
                    changed['reference']['path'] = 'junction/reference.json'
                    self.assert_refused(self.manifest(changed))
                    tested = True
                finally:
                    # Remove only the known junction entry, never traverse its target.
                    junction.rmdir()
        if not tested:
            self.skipTest('This host cannot create a symlink or directory junction.')

    def test_windows_reparse_attribute_refuses_at_file_and_ancestor_boundaries(self):
        case = self.case()
        actual_lstat = Path.lstat
        targets = [self.bundle / case['reference']['path'],
                   self.bundle / 'case_a', self.bundle, self.root]
        for target in targets:
            def reparse_lstat(path, *args, **kwargs):
                info = actual_lstat(path, *args, **kwargs)
                if path == target:
                    return SimpleNamespace(st_mode=info.st_mode, st_size=info.st_size,
                                           st_file_attributes=0x400)
                return info
            with self.subTest(target=target), patch.object(Path, 'lstat', reparse_lstat):
                self.assert_refused(self.manifest(case))

    def test_cli_emits_equal_and_mismatch_reports_with_distinct_exit_codes(self):
        for differing in (False, True):
            case = self.case()
            if differing:
                candidate = fictional_fixture()
                candidate['chunks'][0]['blocks'][0][3] = '1'
                self.replace_fixture(case, 'candidate', candidate)
            manifest_path = self.root / ('manifest_%s.json' % differing)
            report_path = self.root / ('report_%s.json' % differing)
            manifest_path.write_bytes(encoded(self.manifest(case)))
            with self.subTest(differing=differing):
                self.assertEqual(self.cli(manifest_path, report_path), 1 if differing else 0)
                report = json.loads(report_path.read_bytes())
                self.assertIs(report['matrix_equal'], not differing)
                self.assertEqual(report['counts']['blocks']['different'], 1 if differing else 0)

    def test_cli_refuses_ambiguous_or_nonfinite_manifest_without_output(self):
        valid = encoded(self.manifest(self.case()))
        malformed = [b'{', b'{"schema":1,"schema":2}', b'{"cases":NaN}',
                     valid.replace(b'"seed":0', b'"seed":NaN'),
                     valid.replace(b'"seed":0', b'"seed":1.5'),
                     valid.replace(b'"seed":0', b'"seed":0,"seed":0')]
        for index, data in enumerate(malformed):
            manifest_path = self.root / ('malformed_%d.json' % index)
            report_path = self.root / ('refused_%d.json' % index)
            manifest_path.write_bytes(data)
            with self.subTest(index=index):
                self.assertEqual(self.cli(manifest_path, report_path), 2)
                self.assertFalse(report_path.exists())

    def test_cli_output_creation_is_exclusive_and_preserves_existing_files(self):
        manifest_path = self.root / 'manifest.json'
        manifest_bytes = encoded(self.manifest(self.case()))
        manifest_path.write_bytes(manifest_bytes)
        report_path = self.root / 'existing-report.json'
        sentinel = b'Original existing report must survive.\n'
        report_path.write_bytes(sentinel)
        self.assertEqual(self.cli(manifest_path, report_path), 2)
        self.assertEqual(report_path.read_bytes(), sentinel)
        self.assertEqual(self.cli(manifest_path, manifest_path), 2)
        self.assertEqual(manifest_path.read_bytes(), manifest_bytes)

    def test_cli_nonplain_and_windows_device_output_names_refuse_without_mutation(self):
        manifest_path = self.root / 'snapshot.ilcs'
        manifest_bytes = encoded(self.manifest(self.case()))
        manifest_path.write_bytes(manifest_bytes)
        reference_path = self.bundle / 'case_a' / 'reference.json'
        reference_bytes = reference_path.read_bytes()
        entries = sorted(path.name for path in self.root.iterdir())
        for name in ('snapshot.ilcs:extra.json', 'NUL', 'CON.json', 'com1.json',
                     'LPT9', 'out.', 'out space'):
            # Do not open or inspect an ADS/device path: enumerate the ordinary
            # directory and verify the admitted input bytes after guard refusal.
            with self.subTest(name=name):
                self.assertEqual(self.cli(manifest_path, self.root / name), 2)
                self.assertEqual(sorted(path.name for path in self.root.iterdir()), entries)
                self.assertEqual(manifest_path.read_bytes(), manifest_bytes)
                self.assertEqual(reference_path.read_bytes(), reference_bytes)

    def test_cli_missing_altered_or_nonregular_validator_refuses_without_traceback(self):
        manifest_path = self.root / 'manifest.json'
        manifest_path.write_bytes(encoded(self.manifest(self.case())))
        runner_bytes = Path(matrix.__file__).read_bytes()
        for state in ('absent', 'altered', 'nonregular'):
            sandbox = self.root / ('isolated_validator_' + state)
            runner = sandbox / 'scratch' / 'worldgen-parity-matrix' / 'run_matrix.py'
            runner.parent.mkdir(parents=True)
            runner.write_bytes(runner_bytes)
            helper = runner.parent.parent / 'worldgen-parity-plan' / 'compare_fixtures.py'
            if state == 'altered':
                helper.parent.mkdir()
                helper.write_bytes(b'# Original deliberately altered owned test validator.\n')
            elif state == 'nonregular':
                helper.mkdir(parents=True)
            report_path = sandbox / 'report.json'
            result = subprocess.run([sys.executable, '-B', str(runner), str(manifest_path),
                                     str(self.bundle), str(report_path)],
                                    capture_output=True, timeout=10, check=False)
            with self.subTest(state=state):
                self.assertEqual(result.returncode, 2)
                self.assertFalse(report_path.exists())
                self.assertNotIn(b'Traceback', result.stdout + result.stderr)


if __name__ == '__main__':
    unittest.main()
