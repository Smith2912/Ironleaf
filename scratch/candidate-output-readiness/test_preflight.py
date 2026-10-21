"""Original fictional wrapper tests; no captures, native admission, or parity goldens."""
import contextlib
import copy
import hashlib
import importlib.util
import io
import json
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

import preflight


sys.dont_write_bytecode = True
REPOSITORY = Path(__file__).resolve().parents[2]
STAGES = ('helper_identity', 'control_manifest', 'export_manifest', 'input_budget',
          'candidate_export', 'domain_contract', 'reference_observation', 'partial_comparison')


def load_original_fixtures(filename='test_export_observation.py'):
    """Reuse the existing invented packet builder without collecting its tests."""
    directory = REPOSITORY / 'scratch' / 'candidate-observation-export'
    path = directory / filename
    spec = importlib.util.spec_from_file_location('original_readiness_fixtures', path)
    module = importlib.util.module_from_spec(spec)
    previous = list(sys.path)
    try:
        sys.path.insert(0, str(directory))
        spec.loader.exec_module(module)
    finally:
        sys.path[:] = previous
    return module


ORIGINAL_FIXTURES = load_original_fixtures()
ADMITTED_FIXTURES = load_original_fixtures('test_admitted_evidence.py')


def encoded(value):
    return json.dumps(value, sort_keys=True, separators=(',', ':'),
                      ensure_ascii=True).encode('ascii')


class CandidateOutputReadinessTests(unittest.TestCase):
    def test_pinned_loader_selects_exporter_with_sibling_validator_present(self):
        exporter, sources = preflight.load_helpers()
        self.assertIsNone(exporter.initialization_error)
        self.assertTrue(callable(exporter.export_observation))
        self.assertTrue(callable(exporter.admitted.validate_link))
        self.assertEqual(sum(row['path'].startswith('candidate-observation-export/')
                             for row in sources), 2)

    def admitted_packet(self):
        fixture = ADMITTED_FIXTURES.AdmittedEvidenceTests(
            'test_literal_negative_chunk_projection_preserves_full_input_evidence')
        fixture.setUp()
        self.addCleanup(fixture.doCleanups)
        packet = fixture.packet()
        control = {'schema': 'ironleaf-candidate-output-readiness-control-v1',
                   'export_manifest': fixture.fixture.artifact(
                       'export-manifest.json', encoded(packet['manifest'])), 'reference': None}
        return fixture, packet, control

    def test_v2_full_evidence_read_reservation_and_export_only_qualifications(self):
        fixture, packet, control = self.admitted_packet()
        report = preflight.preflight(control, fixture.bundle)
        self.assertEqual(report['status'], 'export-only')
        receipt = report['candidate_export_receipt']
        self.assertIs(receipt['qualifications']['admitted_envelope_link_validated'], True)
        self.assertIs(report['qualifications']['rust_envelope_admitted'], False)
        self.assertIs(report['qualifications']['worldgen_parity'], False)
        self.assertEqual(report['full_admission']['complete_neighbor_bundle'], 'not-attempted')
        self.assertIsNone(report['measured_sample_mismatches'])
        inventory = {row['path'] for row in report['inputs']}
        self.assertTrue({'evidence.json', 'requirements.json'} <= inventory)
        expected = sum(row['bytes'] for row in receipt['inputs'])
        self.assertEqual(receipt['admitted_bytes'], expected)

    def test_v2_complete_hex_boundaries_pass_through_actual_preflight(self):
        for field, count in (('snapshot', 202), ('snapshot', 203),
                             ('opaque', 2048), ('opaque', 2049), ('flags', 4096)):
            with self.subTest(field=field, count=count):
                fixture, packet, control = self.admitted_packet()
                if field == 'snapshot':
                    fixture.replace_snapshot(packet, count)
                elif field == 'opaque':
                    packet['evidence']['metadata']['lighting']['payload_hex'] = 'ab' * count
                    fixture.save_link(packet)
                else:
                    fixture.replace_flags(packet, count)
                control['export_manifest'] = fixture.fixture.artifact(
                    'export-manifest.json', encoded(packet['manifest']))
                report = preflight.preflight(control, fixture.bundle)
                self.assertEqual(report['status'], 'export-only', report['refusal'])
                self.assertIs(report['candidate_export_receipt']['qualifications']
                              ['admitted_envelope_link_validated'], True)
                self.assertIs(report['qualifications']['worldgen_parity'], False)

    def test_v2_changed_actual_link_refuses_before_reference_or_comparison(self):
        fixture, packet, control = self.admitted_packet()
        packet['evidence']['witness']['revision'] = 99
        fixture.save_link(packet)
        control['export_manifest'] = fixture.fixture.artifact(
            'export-manifest.json', encoded(packet['manifest']))
        report = preflight.preflight(control, fixture.bundle)
        self.assertEqual(report['status'], 'refused')
        self.assertEqual(report['refusal']['stage'], 'candidate_export')
        self.assertIn('witness', report['refusal']['reason'])
        self.assertEqual(report['stages']['reference_observation']['status'], 'not-run')
        self.assertIsNone(report['comparison'])

    def test_v2_declared_full_evidence_budget_is_reserved_before_artifact_read(self):
        fixture, packet, control = self.admitted_packet()
        packet['manifest']['snapshots'][0]['admitted_evidence']['bytes'] = 16777217
        control['export_manifest'] = fixture.fixture.artifact(
            'export-manifest.json', encoded(packet['manifest']))
        report = preflight.preflight(control, fixture.bundle)
        self.assertEqual(report['status'], 'refused')
        self.assertEqual(report['refusal']['stage'], 'input_budget')
        self.assertIsNone(report['candidate_export_receipt'])

    def setUp(self):
        self.fixture = ORIGINAL_FIXTURES.CandidateObservationExportTests(
            'test_literal_negative_coordinates_default_explicit_and_unknown_statuses')
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.root, self.bundle = self.fixture.root, self.fixture.bundle

    def artifact(self, name, raw):
        return self.fixture.artifact(name, raw)

    def reference_for(self, packet):
        reference = {
            'schema': 'ironleaf-partial-sample-observation-v1',
            'identity': copy.deepcopy(packet['domain']['identity']),
            'phase': 'post-stop-saved-state',
            'provenance': {'kind': 'synthetic', 'source_sha256': '1' * 64,
                           'receipt_sha256': '2' * 64},
            'samples': [],
        }
        for requested in packet['domain']['samples']:
            if requested['domain'] == 'biomes':
                value = 'original:fictional_biome'
            elif requested['coordinate'] == [-1, -1, 0]:
                value = ORIGINAL_FIXTURES.EXPLICIT
            else:
                value = ORIGINAL_FIXTURES.BASE
            reference['samples'].append({
                **copy.deepcopy(requested), 'status': 'qualified',
                'qualification_sha256': '3' * 64, 'value': copy.deepcopy(value),
            })
        return reference

    def make_control(self, include_reference=True):
        packet = self.fixture.packet()
        reference = self.reference_for(packet)
        control = {
            'schema': 'ironleaf-candidate-output-readiness-control-v1',
            'export_manifest': self.artifact('export-manifest.json', encoded(packet['manifest'])),
            'reference': self.artifact('reference.json', encoded(reference))
            if include_reference else None,
        }
        return packet, control, reference

    def save_manifest(self, packet, control):
        control['export_manifest'] = self.artifact('export-manifest.json', encoded(packet['manifest']))

    def save_reference(self, reference, control):
        control['reference'] = self.artifact('reference.json', encoded(reference))

    def bundle_snapshot(self):
        return {path.relative_to(self.bundle).as_posix(): path.read_bytes()
                for path in self.bundle.rglob('*') if path.is_file()}

    def assert_qualifications(self, report):
        self.assertEqual(report['schema'], 'ironleaf-candidate-output-readiness-v1')
        self.assertEqual(report['implementation_sha256'],
                         hashlib.sha256(Path(preflight.__file__).read_bytes()).hexdigest())
        self.assertEqual(report['full_admission']['rust_envelope'], 'not-attempted')
        self.assertEqual(report['full_admission']['complete_neighbor_bundle'], 'not-attempted')
        self.assertTrue(report['full_admission']['unavailable_inputs'])
        self.assertEqual(report['qualifications'], {
            'source_receipts_authenticated': False,
            'rust_envelope_admitted': False,
            'complete_neighbor_bundle_admitted': False,
            'genuine_vanilla_comparison_established_by_tool': False,
            'worldgen_parity': False,
        })

    def assert_refused(self, report, stage):
        self.assert_qualifications(report)
        self.assertEqual(report['status'], 'refused')
        self.assertEqual(report['refusal']['stage'], stage)
        self.assertEqual(report['stages'][stage]['status'], 'refused')
        self.assertEqual(report['stages'][stage]['reason'], report['refusal']['reason'])
        self.assertIsInstance(report['refusal']['reason'], str)
        self.assertTrue(report['refusal']['reason'])
        self.assertLessEqual(len(report['refusal']['reason']), 512)
        self.assertIsNone(report['comparison'])
        self.assertIsNone(report['measured_sample_mismatches'])
        if stage in STAGES:
            for future in STAGES[STAGES.index(stage) + 1:]:
                self.assertEqual(report['stages'][future]['status'], 'not-run', future)

    def cli(self, control_path, output):
        stdout, stderr = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
            code = preflight.main([str(control_path), str(self.bundle), str(output)])
        return code, stdout.getvalue(), stderr.getvalue()

    def test_actual_export_and_comparison_are_preserved_with_literal_counts(self):
        packet, control, reference = self.make_control()
        before = self.bundle_snapshot()
        candidate, receipt = ORIGINAL_FIXTURES.exporter.export_observation(packet['manifest'], self.bundle)
        comparison = ORIGINAL_FIXTURES.exporter.partial.compare_observations(
            reference, candidate, packet['domain'])
        report = preflight.preflight(control, self.bundle)
        self.assertEqual(report['status'], 'compared')
        self.assertIsNone(report['refusal'])
        self.assertEqual(report['candidate_export_receipt'], receipt)
        self.assertEqual(report['comparison'], comparison)
        self.assertEqual(report['comparison']['counts'], {
            'requested': 5, 'comparable': 2, 'equal': 2, 'different': 0, 'uncomparable': 3,
        })
        self.assertEqual(report['comparison']['domains'], {
            'blocks': {'requested': 4, 'comparable': 2, 'equal': 2, 'different': 0, 'uncomparable': 2},
            'biomes': {'requested': 1, 'comparable': 0, 'equal': 0, 'different': 0, 'uncomparable': 1},
        })
        self.assertEqual(report['measured_sample_mismatches'], 0)
        for stage in STAGES:
            self.assertEqual(report['stages'][stage], {'status': 'completed', 'reason': None})
        self.assertEqual(self.bundle_snapshot(), before)
        self.assert_qualifications(report)

    def test_one_measured_difference_does_not_count_unavailable_samples(self):
        _, control, reference = self.make_control()
        for row in reference['samples']:
            if row['domain'] == 'blocks' and row['coordinate'] == [-1, -1, 0]:
                row['value'] = copy.deepcopy(ORIGINAL_FIXTURES.BASE)
        self.save_reference(reference, control)
        report = preflight.preflight(control, self.bundle)
        self.assertEqual(report['status'], 'compared')
        self.assertEqual(report['comparison']['counts'], {
            'requested': 5, 'comparable': 2, 'equal': 1, 'different': 1, 'uncomparable': 3,
        })
        self.assertEqual(report['measured_sample_mismatches'], 1)
        self.assertEqual(report['comparison']['different_samples'][0]['coordinate'], [-1, -1, 0])
        self.assert_qualifications(report)

    def test_export_only_keeps_comparison_and_mismatches_unknown(self):
        _, control, _ = self.make_control(include_reference=False)
        report = preflight.preflight(control, self.bundle)
        self.assertEqual(report['status'], 'export-only')
        self.assertIsNone(report['refusal'])
        self.assertIsNone(report['comparison'])
        self.assertIsNone(report['measured_sample_mismatches'])
        self.assertEqual(report['candidate_export_receipt']['sample_statuses'],
                         {'qualified': 2, 'unmeasured': 1, 'excluded': 1, 'missing': 1})
        for stage in STAGES[:6]:
            self.assertEqual(report['stages'][stage]['status'], 'completed')
        for stage in STAGES[6:]:
            self.assertEqual(report['stages'][stage]['status'], 'not-run')
        self.assert_qualifications(report)

    def test_sources_and_merged_inputs_pin_exact_bytes_without_record_rewrites(self):
        packet, control, _ = self.make_control()
        report = preflight.preflight(control, self.bundle)
        self.assertEqual(report['status'], 'compared')
        expected = [control['export_manifest'], control['reference']]
        expected += [packet['manifest'][key] for key in ('domain', 'scope', 'mapping')]
        expected += [packet['manifest']['snapshots'][0][key]
                     for key in ('snapshot', 'view', 'exporter_receipt')]
        self.assertEqual(report['inputs'], sorted(expected, key=lambda record: record['path']))
        sources = report['sources']
        self.assertEqual([record['path'] for record in sources], sorted({record['path'] for record in sources}))
        self.assertTrue({'candidate-observation-export/export_observation.py',
                         'vanilla-observation-compare/compare_observations.py',
                         'worldgen-parity-matrix/run_matrix.py',
                         'worldgen-parity-plan/compare_fixtures.py',
                         'worldgen-reference/admit_bundle.py'} <= {record['path'] for record in sources})
        for record in sources:
            self.assertEqual(set(record), {'path', 'bytes', 'raw_sha256', 'lf_sha256'})
            raw = (REPOSITORY / 'scratch' / record['path']).read_bytes()
            self.assertEqual(record['bytes'], len(raw))
            self.assertEqual(record['raw_sha256'], hashlib.sha256(raw).hexdigest())
            self.assertEqual(record['lf_sha256'], hashlib.sha256(raw.replace(b'\r\n', b'\n')).hexdigest())

    def test_export_hash_scope_and_mapping_refusals_stop_at_candidate_export(self):
        for change in ('hash', 'scope-identity', 'missing-mapping'):
            with self.subTest(change=change):
                packet, control, _ = self.make_control()
                if change == 'hash':
                    packet['manifest']['scope']['sha256'] = '0' * 64
                elif change == 'scope-identity':
                    packet['scope']['identity']['seed'] = -18
                    self.fixture.save(packet, 'scope')
                else:
                    packet['mapping']['states'] = packet['mapping']['states'][1:]
                    self.fixture.save(packet, 'mapping')
                self.save_manifest(packet, control)
                with self.assertRaises(ORIGINAL_FIXTURES.exporter.Refused) as upstream:
                    ORIGINAL_FIXTURES.exporter.export_observation(packet['manifest'], self.bundle)
                report = preflight.preflight(control, self.bundle)
                self.assert_refused(report, 'candidate_export')
                self.assertEqual(report['refusal']['reason'], str(upstream.exception))
                self.assertIsNone(report['candidate_export_receipt'])

    def test_export_manifest_hash_and_malformed_json_refuse_before_export(self):
        for change in ('hash', 'duplicate', 'float'):
            with self.subTest(change=change):
                _, control, _ = self.make_control()
                if change == 'hash':
                    control['export_manifest']['sha256'] = '0' * 64
                else:
                    raw = b'{"a":1,"a":2}' if change == 'duplicate' else b'{"a":1.5}'
                    control['export_manifest'] = self.artifact('invalid-manifest.json', raw)
                report = preflight.preflight(control, self.bundle)
                self.assert_refused(report, 'export_manifest')
                self.assertIsNone(report['candidate_export_receipt'])

    def test_control_exact_fields_schema_and_scalar_types_refuse(self):
        _, control, _ = self.make_control()
        variants = []
        for field in ('schema', 'export_manifest', 'reference'):
            value = copy.deepcopy(control)
            del value[field]
            variants.append(value)
        value = copy.deepcopy(control)
        value['unexpected'] = True
        variants.append(value)
        value = copy.deepcopy(control)
        value['schema'] = 'original:unsupported-control'
        variants.extend([value, [], {'schema': 1.5}])
        for value in variants:
            with self.subTest(control=value):
                report = preflight.preflight(value, self.bundle)
                self.assert_refused(report, 'control_manifest')
                self.assertIsNone(report['candidate_export_receipt'])

    def test_artifact_shape_and_limits_refuse_at_the_stage_that_checks_them(self):
        for field, stage in (('export_manifest', 'export_manifest'), ('reference', 'input_budget')):
            for change in ('extra', 'bool-size', 'oversized', 'traversal'):
                with self.subTest(field=field, change=change):
                    _, control, _ = self.make_control()
                    record = control[field]
                    if change == 'extra':
                        record['unknown'] = 0
                    elif change == 'bool-size':
                        record['bytes'] = True
                    elif change == 'oversized':
                        record['bytes'] = (262144 if field == 'export_manifest' else 16777216) + 1
                    else:
                        record['path'] = '../outside.json'
                    self.assert_refused(preflight.preflight(control, self.bundle), stage)

    def test_reference_hash_and_observation_schema_refuse_without_mismatch_counts(self):
        for change in ('hash', 'schema'):
            with self.subTest(change=change):
                _, control, reference = self.make_control()
                if change == 'hash':
                    control['reference']['sha256'] = '0' * 64
                else:
                    reference['schema'] = 'original:unsupported-observation'
                    self.save_reference(reference, control)
                report = preflight.preflight(control, self.bundle)
                self.assert_refused(report, 'reference_observation')
                self.assertIsNotNone(report['candidate_export_receipt'])
                self.assertEqual(report['stages']['domain_contract']['status'], 'completed')

    def test_valid_reference_identity_or_phase_mismatch_refuses_at_comparison(self):
        for change in ('identity', 'phase'):
            with self.subTest(change=change):
                _, control, reference = self.make_control()
                if change == 'identity':
                    reference['identity']['seed'] = -18
                else:
                    reference['phase'] = 'generation-snapshot'
                self.save_reference(reference, control)
                report = preflight.preflight(control, self.bundle)
                self.assert_refused(report, 'partial_comparison')
                self.assertEqual(report['stages']['reference_observation']['status'], 'completed')
                self.assertIsNotNone(report['candidate_export_receipt'])

    def test_absent_reference_samples_remain_uncomparable_in_a_compared_report(self):
        _, control, reference = self.make_control()
        reference['samples'] = []
        self.save_reference(reference, control)
        report = preflight.preflight(control, self.bundle)
        self.assertEqual(report['status'], 'compared')
        self.assertEqual(report['comparison']['verdict'], 'inconclusive')
        self.assertEqual(report['comparison']['counts'], {
            'requested': 5, 'comparable': 0, 'equal': 0, 'different': 0, 'uncomparable': 5,
        })
        self.assertFalse(report['comparison']['qualifications']['requested_domain_fully_measured'])
        self.assertEqual(report['measured_sample_mismatches'], 0)
        self.assert_qualifications(report)

    def test_combined_read_reservation_has_an_inclusive_finite_boundary(self):
        self.assertEqual(preflight.MAX_TOTAL_BYTES, 128 * 1024 * 1024)
        self.assertEqual(preflight.MAX_CONTROL_BYTES, 256 * 1024)
        self.assertEqual(preflight.MAX_ARTIFACT_BYTES, 16 * 1024 * 1024)
        packet, control, _ = self.make_control()
        upstream = [packet['manifest'][key] for key in ('domain', 'scope', 'mapping')]
        upstream += [packet['manifest']['snapshots'][0][key]
                     for key in ('snapshot', 'view', 'exporter_receipt')]
        charge = (262144 + control['export_manifest']['bytes'] + control['reference']['bytes']
                  + packet['manifest']['domain']['bytes'] + sum(record['bytes'] for record in upstream))
        with patch.object(preflight, 'MAX_TOTAL_BYTES', charge):
            report = preflight.preflight(control, self.bundle)
            self.assertEqual(report['status'], 'compared')
            self.assertEqual(report['artifact_read_charge_bytes'], charge)
        with patch.object(preflight, 'MAX_TOTAL_BYTES', charge - 1):
            report = preflight.preflight(control, self.bundle)
            self.assert_refused(report, 'input_budget')
            self.assertIsNone(report['candidate_export_receipt'])
        self.assertEqual(preflight.MAX_TOTAL_BYTES, 128 * 1024 * 1024)

    def test_oversized_comparison_result_becomes_a_bounded_report_refusal(self):
        """Only the report-size control path uses an explicitly synthetic result."""
        self.assertEqual(preflight.MAX_REPORT_BYTES, 4 * 1024 * 1024)
        packet, control, reference = self.make_control()
        candidate, _ = ORIGINAL_FIXTURES.exporter.export_observation(packet['manifest'], self.bundle)
        comparison = ORIGINAL_FIXTURES.exporter.partial.compare_observations(
            reference, candidate, packet['domain'])
        comparison['original_fictional_padding'] = 'X' * 32768
        exporter, sources = preflight.load_helpers()
        with patch.object(preflight, 'load_helpers', return_value=(exporter, sources)), \
                patch.object(exporter.partial, 'compare_observations', return_value=comparison), \
                patch.object(preflight, 'MAX_REPORT_BYTES', 16384):
            report = preflight.preflight(control, self.bundle)
        self.assert_refused(report, 'report_encoding')
        self.assertEqual(report['stages']['partial_comparison']['status'], 'completed')
        self.assertIsNone(report['candidate_export_receipt'])
        self.assertLessEqual(len(encoded(report)) + 1, 16384)
        self.assertNotIn('X' * 100, encoded(report).decode('ascii'))
        self.assertEqual(preflight.MAX_REPORT_BYTES, 4 * 1024 * 1024)

    def test_helper_identity_failure_is_bounded_and_precedes_all_input_stages(self):
        _, control, _ = self.make_control()
        with patch.object(preflight, 'load_helpers', side_effect=ValueError('fictional-' + 'r' * 2000)):
            report = preflight.preflight(control, self.bundle)
        self.assert_refused(report, 'helper_identity')
        self.assertEqual(len(report['refusal']['reason']), 512)
        self.assertEqual(report['sources'], [])
        self.assertEqual(report['inputs'], [])

    def test_unavailable_own_source_refuses_before_control_or_artifact_work(self):
        _, control, _ = self.make_control()
        own_source, original_open = Path(preflight.__file__), Path.open
        failed_source_reads, other_reads = [], []

        def fail_only_own_source(path, *args, **kwargs):
            if path == own_source:
                failed_source_reads.append(path)
                raise OSError('fictional unavailable implementation source')
            other_reads.append(path)
            return original_open(path, *args, **kwargs)

        with patch.object(Path, 'open', new=fail_only_own_source):
            report = preflight.preflight(control, self.bundle)
        self.assertTrue(failed_source_reads)
        self.assertFalse(any(path.is_relative_to(self.bundle) for path in other_reads))
        self.assertEqual(report['status'], 'refused')
        self.assertEqual(report['refusal']['stage'], 'helper_identity')
        self.assertEqual(report['stages']['helper_identity']['status'], 'refused')
        self.assertTrue(report['refusal']['reason'])
        self.assertLessEqual(len(report['refusal']['reason']), 512)
        # Unlike normal and ordinary refusal reports, this injected failure has
        # explicitly made the wrapper's own implementation evidence unavailable.
        self.assertIsNone(report['implementation_sha256'])
        self.assertEqual(report['inputs'], [])
        for field in ('candidate_export_receipt', 'comparison', 'measured_sample_mismatches'):
            self.assertIsNone(report[field], field)
        for stage in STAGES[1:]:
            self.assertEqual(report['stages'][stage]['status'], 'not-run', stage)
        self.assertEqual(report['full_admission']['rust_envelope'], 'not-attempted')
        self.assertEqual(report['full_admission']['complete_neighbor_bundle'], 'not-attempted')
        self.assertTrue(report['qualifications'])
        self.assertTrue(all(value is False for value in report['qualifications'].values()))

    def test_cli_malformed_control_writes_a_bounded_refusal_at_a_valid_destination(self):
        self.make_control()
        malformed = (b'{', b'{"schema":1,"schema":2}', b'{"schema":1.5}',
                     b'{"schema":NaN}', b' ' * (262144 + 1))
        for index, raw in enumerate(malformed):
            with self.subTest(index=index):
                control_path = self.root / 'control.json'
                control_path.write_bytes(raw)
                output = self.root / ('refused-' + str(index) + '.json')
                before = self.bundle_snapshot()
                code, _, _ = self.cli(control_path, output)
                self.assertEqual(code, 2)
                report_raw = output.read_bytes()
                self.assertLessEqual(len(report_raw), 4194304)
                report_raw.decode('ascii')
                report = json.loads(report_raw)
                self.assert_refused(report, 'control_manifest')
                self.assertEqual(report['control_read'], {
                    'bytes': len(raw), 'sha256': hashlib.sha256(raw).hexdigest(),
                    'complete': len(raw) <= 262144,
                })
                if len(raw) > 262144:
                    self.assertNotIn('control_raw_sha256', report)
                self.assertEqual(control_path.read_bytes(), raw)
                self.assertEqual(self.bundle_snapshot(), before)

    def test_cli_success_and_existing_output_preservation(self):
        for with_reference in (False, True):
            with self.subTest(with_reference=with_reference):
                _, control, _ = self.make_control(include_reference=with_reference)
                control_path = self.root / 'control.json'
                control_raw = encoded(control) + b'\n'
                control_path.write_bytes(control_raw)
                output = self.root / ('compared.json' if with_reference else 'export-only.json')
                code, _, _ = self.cli(control_path, output)
                self.assertEqual(code, 0)
                report = json.loads(output.read_bytes())
                self.assertEqual(report['status'], 'compared' if with_reference else 'export-only')
                self.assertEqual(report['control_raw_sha256'], hashlib.sha256(control_raw).hexdigest())
                self.assertEqual(report['control_read'], {
                    'bytes': len(control_raw), 'sha256': hashlib.sha256(control_raw).hexdigest(),
                    'complete': True,
                })
                original_output = output.read_bytes()
                code, _, _ = self.cli(control_path, output)
                self.assertEqual(code, 2)
                self.assertEqual(output.read_bytes(), original_output)
                self.assertEqual(control_path.read_bytes(), control_raw)
        code, _, _ = self.cli(control_path, control_path)
        self.assertEqual(code, 2)
        self.assertEqual(control_path.read_bytes(), control_raw)

    def test_cli_unsafe_output_leaves_refuse_before_any_special_path_is_opened(self):
        _, control, _ = self.make_control(include_reference=False)
        control_path = self.root / 'control.json'
        control_path.write_bytes(encoded(control))
        before = self.bundle_snapshot()
        root_names = {path.name for path in self.root.iterdir()}
        for name in ('snapshot.ilcs:extra.json', 'NUL', 'CON.json', 'com1.json', 'LPT9', 'out.', 'out space'):
            with self.subTest(name=name):
                # Only production receives this literal name; the test never opens it.
                code, _, _ = self.cli(control_path, self.root / name)
                self.assertEqual(code, 2)
                self.assertEqual({path.name for path in self.root.iterdir()}, root_names)
                self.assertEqual(self.bundle_snapshot(), before)


if __name__ == '__main__':
    unittest.main()
