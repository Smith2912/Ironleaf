"""Original fictional offline adapter tests; never game captures or parity goldens."""
import contextlib
import copy
import hashlib
import io
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import export_observation as exporter


def encoded(value):
    return json.dumps(value, sort_keys=True, separators=(',', ':'),
                      ensure_ascii=True).encode('ascii')


def digest(value):
    return hashlib.sha256(encoded(value)).hexdigest()


BASE = {'name': 'original:base', 'properties': {'fictional_kind': 'base'}}
EXPLICIT = {'name': 'original:explicit', 'properties': {'fictional_kind': 'explicit'}}
# Literal original ILCS v1 header and one entry; no decoder is reproduced here.
LITERAL_SNAPSHOT = bytes.fromhex(
    '494c4353 0001 0000 ffffffff 00000000 00000005 00000001 '
    '0f ffffffff 00 00000007')


class CandidateObservationExportTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix='ironleaf-original-export-')
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.bundle = self.root / 'bundle'
        self.bundle.mkdir()

    def artifact(self, name, raw):
        path = self.bundle / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(raw)
        return {'path': name, 'bytes': len(raw), 'sha256': hashlib.sha256(raw).hexdigest()}

    def packet(self):
        identity = {'version': '26.3', 'protocol': 777, 'data_version': 5023, 'seed': -17,
                    'dimension': 'original:fictional', 'generator': 'original:example',
                    'settings_sha256': 'a' * 64, 'packs_sha256': 'b' * 64}
        domain = {'schema': 'ironleaf-partial-domain-v1', 'identity': identity,
                  'phase_relation': 'generation-versus-saved', 'qualification_sha256': 'c' * 64,
                  'samples': [
                      {'domain': 'biomes', 'coordinate': [-1, 0, 0]},
                      {'domain': 'blocks', 'coordinate': [-16, 0, 0]},
                      {'domain': 'blocks', 'coordinate': [-1, -1, 0]},
                      {'domain': 'blocks', 'coordinate': [-1, 8, 0]},
                      {'domain': 'blocks', 'coordinate': [0, 0, 0]}]}
        scope = {'schema': 'ironleaf-candidate-snapshot-scope-v1',
                 'identity': copy.deepcopy(identity), 'vertical': [-4, 4],
                 'snapshot_semantics': 'original-ilcs-sparse-default-within-vertical-v1',
                 'qualification_sha256': 'd' * 64,
                 'provenance': {'kind': 'original-generation', 'source_sha256': 'f' * 64,
                                'receipt_sha256': '0' * 64}}
        mapping = {'schema': 'ironleaf-candidate-state-mapping-v1',
                   'identity_sha256': digest(identity), 'qualification_sha256': 'e' * 64,
                   'states': [{'state': 5, **copy.deepcopy(BASE)},
                              {'state': 7, **copy.deepcopy(EXPLICIT)}]}
        view = {'schema': 'ironleaf-candidate-snapshot-view-v1', 'position': [-1, 0],
                'default_state': 5, 'entries': [[15, -1, 0, 7]]}
        manifest = {'schema': 'ironleaf-candidate-observation-export-v1',
                    'domain': self.artifact('domain.json', encoded(domain)),
                    'scope': self.artifact('scope.json', encoded(scope)),
                    'mapping': self.artifact('mapping.json', encoded(mapping)),
                    'snapshots': [{'position': [-1, 0],
                                   'snapshot': self.artifact('snapshot.ilcs', LITERAL_SNAPSHOT),
                                   'view': self.artifact('view.json', encoded(view)),
                                   'exporter_receipt': self.artifact(
                                       'view.receipt', b'Original supplied receipt, unauthenticated.\x00\xff')}]}
        return {'manifest': manifest, 'domain': domain, 'scope': scope,
                'mapping': mapping, 'view': view}

    def save(self, packet, field):
        if field == 'view':
            row = packet['manifest']['snapshots'][0]
            row['view'] = self.artifact(row['view']['path'], encoded(packet['view']))
        else:
            manifest = packet['manifest']
            manifest[field] = self.artifact(manifest[field]['path'], encoded(packet[field]))

    def assert_refused(self, packet):
        with self.assertRaises(exporter.Refused):
            exporter.export_observation(packet['manifest'], self.bundle)

    def cli(self, manifest_path, observation_path, receipt_path):
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            return exporter.main([str(manifest_path), str(self.bundle),
                                  str(observation_path), str(receipt_path)])

    def test_literal_negative_coordinates_default_explicit_and_unknown_statuses(self):
        packet = self.packet()
        observation, _ = exporter.export_observation(packet['manifest'], self.bundle)
        expected = [
            ('biomes', [-1, 0, 0], 'unmeasured', None),
            ('blocks', [-16, 0, 0], 'qualified', BASE),
            ('blocks', [-1, -1, 0], 'qualified', EXPLICIT),
            ('blocks', [-1, 8, 0], 'excluded', None),
            ('blocks', [0, 0, 0], 'missing', None)]
        self.assertEqual([(row['domain'], row['coordinate'], row['status'], row.get('value'))
                          for row in observation['samples']], expected)
        self.assertEqual(observation['schema'], 'ironleaf-partial-sample-observation-v1')
        self.assertEqual(observation['identity'], packet['domain']['identity'])
        self.assertEqual(observation['phase'], 'generation-snapshot')
        self.assertEqual(observation['provenance'], packet['scope']['provenance'])
        for row in observation['samples']:
            if row['status'] == 'qualified':
                self.assertEqual(row['qualification_sha256'], 'e' * 64)
            else:
                self.assertNotIn('value', row)
                self.assertTrue(row['reason'])

    def test_receipt_binds_exact_inputs_and_keeps_external_links_unestablished(self):
        packet = self.packet()
        manifest = packet['manifest']
        observation, receipt = exporter.export_observation(manifest, self.bundle)
        artifacts = [manifest[key] for key in ('domain', 'scope', 'mapping')]
        artifacts += [manifest['snapshots'][0][key]
                      for key in ('snapshot', 'view', 'exporter_receipt')]
        self.assertEqual(receipt['schema'], 'ironleaf-candidate-observation-export-receipt-v1')
        self.assertEqual(receipt['inputs'], sorted(artifacts, key=lambda row: row['path']))
        self.assertEqual(receipt['admitted_bytes'], sum(row['bytes'] for row in artifacts))
        self.assertEqual(receipt['manifest_sha256'], digest(manifest))
        self.assertEqual(receipt['observation_sha256'], hashlib.sha256(encoded(observation) + b'\n').hexdigest())
        self.assertEqual(receipt['observed_vertical'], [-4, 4])
        self.assertEqual(receipt['supplied_chunks'], [[-1, 0]])
        self.assertEqual(receipt['sample_statuses'],
                         {'qualified': 2, 'unmeasured': 1, 'excluded': 1, 'missing': 1})
        self.assertEqual(receipt['snapshot_semantics_qualification_sha256'], 'd' * 64)
        self.assertEqual(receipt['mapping_qualification_sha256'], 'e' * 64)
        qualification = receipt['qualifications']
        for key in ('source_receipts_authenticated', 'raw_snapshot_to_view_link_authenticated',
                    'semantic_defaults_independently_resolved_by_tool',
                    'genuine_vanilla_comparison_established_by_tool', 'worldgen_parity'):
            self.assertIs(qualification[key], False)
        self.assertEqual(qualification['generation_attribution'], 'external-evidence-required')

    def test_emitted_observation_composes_with_existing_partial_comparator(self):
        packet = self.packet()
        candidate, _ = exporter.export_observation(packet['manifest'], self.bundle)
        reference = {'schema': 'ironleaf-partial-sample-observation-v1',
                     'identity': copy.deepcopy(packet['domain']['identity']),
                     'phase': 'post-stop-saved-state',
                     'provenance': {'kind': 'synthetic', 'source_sha256': '1' * 64,
                                    'receipt_sha256': '2' * 64}, 'samples': []}
        for requested in packet['domain']['samples']:
            value = ('original:fictional_biome' if requested['domain'] == 'biomes'
                     else EXPLICIT if requested['coordinate'] == [-1, -1, 0] else BASE)
            reference['samples'].append({**copy.deepcopy(requested), 'status': 'qualified',
                                         'qualification_sha256': '3' * 64,
                                         'value': copy.deepcopy(value)})
        result = exporter.partial.compare_observations(reference, candidate, packet['domain'])
        self.assertEqual(result['counts'], {'requested': 5, 'comparable': 2, 'equal': 2,
                                           'different': 0, 'uncomparable': 3})
        self.assertEqual(result['coverage']['candidate'],
                         {'qualified': 2, 'unmeasured': 1, 'excluded': 1, 'missing': 1})
        self.assertIs(result['qualifications']['requested_domain_fully_measured'], False)
        self.assertIs(result['qualifications']['genuine_vanilla_comparison_established_by_tool'], False)
        self.assertIs(result['qualifications']['worldgen_parity'], False)

    def test_effective_identity_mapping_identity_and_generation_phase_refuse(self):
        mutations = [('scope', lambda value: value['identity'].__setitem__('seed', -18)),
                     ('scope', lambda value: value['identity'].__setitem__('seed', False)),
                     ('domain', lambda value: value['identity'].__setitem__('protocol', True)),
                     ('domain', lambda value: value['identity'].__setitem__('settings_sha256', None)),
                     ('domain', lambda value: value.__setitem__('phase_relation', 'same-saved-phase')),
                     ('mapping', lambda value: value.__setitem__('identity_sha256', '0' * 64))]
        for index, (field, mutation) in enumerate(mutations):
            packet = self.packet()
            mutation(packet[field])
            self.save(packet, field)
            with self.subTest(index=index):
                self.assert_refused(packet)

    def test_scope_requires_explicit_semantics_vertical_and_generation_provenance(self):
        mutations = [lambda value: value.__setitem__('vertical', [4, -4]),
                     lambda value: value.__setitem__('vertical', [-4, 509]),
                     lambda value: value.__setitem__('vertical', [False, 4]),
                     lambda value: value.__setitem__('snapshot_semantics', 'implicit-air'),
                     lambda value: value.__setitem__('qualification_sha256', None),
                     lambda value: value['provenance'].__setitem__('kind', 'synthetic'),
                     lambda value: value['provenance'].__setitem__('receipt_sha256', 'A' * 64)]
        for index, mutation in enumerate(mutations):
            packet = self.packet()
            mutation(packet['scope'])
            self.save(packet, 'scope')
            with self.subTest(index=index):
                self.assert_refused(packet)

    def test_mapping_covers_default_and_even_unrequested_supplied_entries(self):
        for state in (5, 7):
            packet = self.packet()
            packet['mapping']['states'] = [row for row in packet['mapping']['states']
                                            if row['state'] != state]
            self.save(packet, 'mapping')
            with self.subTest(missing=state):
                self.assert_refused(packet)
        packet = self.packet()
        # This local coordinate is not requested by the domain but is still supplied.
        packet['view']['entries'].insert(0, [0, 0, 0, 9])
        self.save(packet, 'view')
        self.assert_refused(packet)

    def test_mapping_semantic_aliases_properties_order_and_integer_types_refuse(self):
        mutations = [lambda value: value['states'][1].update(copy.deepcopy(BASE)),
                     lambda value: value['states'].reverse(),
                     lambda value: value['states'][1].__setitem__('state', 5),
                     lambda value: value['states'][0].__setitem__('state', True),
                     lambda value: value['states'][0].__setitem__('name', 'Original:BASE'),
                     lambda value: value['states'][0]['properties'].__setitem__('fictional_kind', True),
                     lambda value: value['states'][0].pop('properties')]
        for index, mutation in enumerate(mutations):
            packet = self.packet()
            mutation(packet['mapping'])
            self.save(packet, 'mapping')
            with self.subTest(index=index):
                self.assert_refused(packet)

    def test_view_order_duplicates_redundant_defaults_and_coordinates_refuse(self):
        mutations = [lambda value: value['entries'].append([0, 0, 0, 7]),
                     lambda value: value['entries'].append([15, -1, 0, 7]),
                     lambda value: value['entries'][0].__setitem__(3, 5),
                     lambda value: value['entries'][0].__setitem__(0, 16),
                     lambda value: value['entries'][0].__setitem__(1, False),
                     lambda value: value['entries'][0].__setitem__(3, 2**32),
                     lambda value: value.__setitem__('default_state', True),
                     lambda value: value.__setitem__('position', [-2, 0])]
        for index, mutation in enumerate(mutations):
            packet = self.packet()
            mutation(packet['view'])
            self.save(packet, 'view')
            with self.subTest(index=index):
                self.assert_refused(packet)

    def test_snapshot_inventory_requires_bounded_unique_sorted_declared_positions(self):
        for count in (0, 2, 37):
            packet = self.packet()
            row = packet['manifest']['snapshots'][0]
            packet['manifest']['snapshots'] = [copy.deepcopy(row) for _ in range(count)]
            with self.subTest(count=count):
                self.assert_refused(packet)
        packet = self.packet()
        extra_view = copy.deepcopy(packet['view'])
        extra_view['position'] = [-2, 0]
        extra = copy.deepcopy(packet['manifest']['snapshots'][0])
        extra['position'] = [-2, 0]
        extra['view'] = self.artifact('earlier-view.json', encoded(extra_view))
        packet['manifest']['snapshots'].append(extra)
        self.assert_refused(packet)

    def test_manifest_and_each_structured_input_have_exact_fields(self):
        for location in ('manifest', 'scope', 'mapping', 'domain', 'view', 'inventory', 'artifact'):
            for operation in ('extra', 'missing'):
                packet = self.packet()
                if location == 'inventory':
                    target = packet['manifest']['snapshots'][0]
                elif location == 'artifact':
                    target = packet['manifest']['scope']
                else:
                    target = packet[location]
                if operation == 'extra':
                    target['unexpected'] = None
                else:
                    target.pop(next(iter(target)))
                if location in ('scope', 'mapping', 'domain', 'view'):
                    self.save(packet, location)
                with self.subTest(location=location, operation=operation):
                    self.assert_refused(packet)

    def test_every_artifact_requires_frozen_bytes_size_hash_and_presence(self):
        for field in ('domain', 'scope', 'mapping', 'snapshot', 'view', 'exporter_receipt'):
            for mutation in ('changed', 'truncated', 'missing'):
                packet = self.packet()
                container = (packet['manifest'] if field in ('domain', 'scope', 'mapping')
                             else packet['manifest']['snapshots'][0])
                path = self.bundle / container[field]['path']
                raw = path.read_bytes()
                if mutation == 'changed':
                    path.write_bytes(bytes([raw[0] ^ 1]) + raw[1:])
                elif mutation == 'truncated':
                    path.write_bytes(raw[:-1])
                else:
                    path.unlink()
                with self.subTest(field=field, mutation=mutation):
                    self.assert_refused(packet)
        packet = self.packet()
        row = packet['manifest']['snapshots'][0]
        row['snapshot'] = self.artifact('snapshot.ilcs', b'NOT-ILCS-original-test')
        self.assert_refused(packet)

    def test_artifact_types_limits_and_noncanonical_paths_refuse(self):
        mutations = [('domain', 'bytes', True), ('domain', 'bytes', 16 * 1024 * 1024 + 1),
                     ('scope', 'bytes', 262145), ('mapping', 'bytes', 262145),
                     ('domain', 'sha256', 'A' * 64), ('domain', 'path', './domain.json'),
                     ('domain', 'path', 'unused/../domain.json'),
                     ('domain', 'path', '../domain.json'), ('domain', 'path', 'domain.json:extra'),
                     ('domain', 'path', 'folder\\domain.json')]
        (self.bundle / 'unused').mkdir()
        for field, key, value in mutations:
            packet = self.packet()
            packet['manifest'][field][key] = value
            with self.subTest(field=field, key=key, value=value):
                self.assert_refused(packet)
        for field, bound in (('snapshot', 24 + 131072 * 10), ('exporter_receipt', 262144)):
            packet = self.packet()
            packet['manifest']['snapshots'][0][field]['bytes'] = bound + 1
            with self.subTest(field=field):
                self.assert_refused(packet)

    def test_malformed_duplicate_nonfinite_and_unsorted_domain_json_refuse(self):
        for raw in (b'{', b'{"schema":1,"schema":2}', b'{"value":NaN}',
                    b'{"value":1.0}', b'\xff'):
            packet = self.packet()
            packet['manifest']['domain'] = self.artifact('domain.json', raw)
            with self.subTest(raw=raw):
                self.assert_refused(packet)
        for duplicate in (False, True):
            packet = self.packet()
            if duplicate:
                packet['domain']['samples'].append(copy.deepcopy(packet['domain']['samples'][-1]))
            else:
                packet['domain']['samples'].reverse()
            self.save(packet, 'domain')
            with self.subTest(duplicate=duplicate):
                self.assert_refused(packet)

    def test_semantic_output_expansion_refuses_before_large_encoded_result(self):
        self.assertEqual(exporter.MAX_BYTES, 16 * 1024 * 1024)
        packet = self.packet()
        packet['domain']['samples'] = [{'domain': 'blocks', 'coordinate': [x, y, 0]}
                                       for x in range(-16, 0) for y in (0, 1)]
        for row in packet['mapping']['states']:
            row['properties']['fictional_large_value'] = 'v' * 2000
        self.save(packet, 'domain')
        self.save(packet, 'mapping')
        self.assertLess(packet['manifest']['domain']['bytes'], 32768)
        self.assertLess(packet['manifest']['mapping']['bytes'], 32768)
        # Thirty-two known block values expand beyond this cap from small frozen inputs.
        with patch.object(exporter, 'MAX_BYTES', 32768):
            self.assert_refused(packet)
        self.assertEqual(exporter.MAX_BYTES, 16 * 1024 * 1024)

    def test_cli_writes_bound_pair_and_preserves_existing_or_colliding_outputs(self):
        packet = self.packet()
        manifest_path = self.root / 'manifest.json'
        manifest_raw = encoded(packet['manifest'])
        manifest_path.write_bytes(manifest_raw)
        observation_path = self.root / 'observation.json'
        receipt_path = self.root / 'receipt.json'
        self.assertEqual(self.cli(manifest_path, observation_path, receipt_path), 0)
        observation_raw, receipt_raw = observation_path.read_bytes(), receipt_path.read_bytes()
        receipt = json.loads(receipt_raw)
        self.assertEqual(receipt['manifest_raw_sha256'], hashlib.sha256(manifest_raw).hexdigest())
        self.assertEqual(receipt['observation_sha256'], hashlib.sha256(observation_raw).hexdigest())
        self.assertEqual(self.cli(manifest_path, observation_path, receipt_path), 2)
        self.assertEqual(observation_path.read_bytes(), observation_raw)
        self.assertEqual(receipt_path.read_bytes(), receipt_raw)
        for existing_first in (True, False):
            first = self.root / ('first_%s.json' % existing_first)
            second = self.root / ('second_%s.json' % existing_first)
            existing, absent = (first, second) if existing_first else (second, first)
            existing.write_bytes(b'Original sentinel')
            self.assertEqual(self.cli(manifest_path, first, second), 2)
            self.assertEqual(existing.read_bytes(), b'Original sentinel')
            self.assertFalse(absent.exists())
        collision = self.root / 'collision.json'
        self.assertEqual(self.cli(manifest_path, collision, collision), 2)
        self.assertFalse(collision.exists())

    def test_cli_unsafe_output_leafs_refuse_without_opening_special_paths(self):
        packet = self.packet()
        manifest_path = self.root / 'snapshot.ilcs'
        manifest_raw = encoded(packet['manifest'])
        manifest_path.write_bytes(manifest_raw)
        names = sorted(path.name for path in self.root.iterdir())
        for bad_name in ('snapshot.ilcs:extra.json', 'NUL', 'CON.json', 'com1.json',
                         'LPT9', 'out.', 'out space'):
            for first_is_bad in (True, False):
                bad, plain = self.root / bad_name, self.root / 'plain.json'
                first, second = (bad, plain) if first_is_bad else (plain, bad)
                with self.subTest(name=bad_name, first_is_bad=first_is_bad):
                    self.assertEqual(self.cli(manifest_path, first, second), 2)
                    self.assertEqual(sorted(path.name for path in self.root.iterdir()), names)
                    self.assertEqual(manifest_path.read_bytes(), manifest_raw)


if __name__ == '__main__':
    unittest.main()
