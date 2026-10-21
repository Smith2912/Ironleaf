"""Synthetic original ILCS contracts, not Minecraft captures or parity fixtures."""
import copy
import struct
from pathlib import Path
import unittest

import export_observation as exporter
import test_export_observation as legacy


class AdmittedEvidenceTests(unittest.TestCase):
    def setUp(self):
        self.fixture = legacy.CandidateObservationExportTests(
            'test_literal_negative_coordinates_default_explicit_and_unknown_statuses')
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.bundle = self.fixture.bundle

    def packet(self):
        packet = self.fixture.packet()
        short = packet['domain']['identity']
        short.update(dimension='minecraft:overworld', generator='minecraft:noise')
        full = {key: short[key] for key in
                ('version', 'protocol', 'data_version', 'seed', 'dimension', 'generator',
                 'settings_sha256')}
        full.update(minimum_y=-64, maximum_y=320, registry_sha256='4' * 64,
                    data_packs_sha256=short['packs_sha256'], generation_flags_hex='0001ff')
        packet['scope'].update(schema='ironleaf-candidate-snapshot-scope-v2',
                               identity=copy.deepcopy(short), vertical=[-64, 320],
                               admitted_identity=copy.deepcopy(full))
        packet['mapping']['identity_sha256'] = legacy.digest(short)
        packet['manifest']['schema'] = 'ironleaf-candidate-observation-export-v2'
        for field in ('domain', 'scope', 'mapping'):
            self.fixture.save(packet, field)
        dependencies = []
        for index, (dx, dz) in enumerate(((-1, -1), (-1, 0), (-1, 1), (0, -1),
                                         (0, 1), (1, -1), (1, 0), (1, 1))):
            dependencies.append({'position': [-1 + dx, dz], 'identity': copy.deepcopy(full),
                                 'stage': 'full-frozen-before-ticks', 'revision': index + 2,
                                 'receipt_sha256': format(index + 2, '064x')})
        requirements = {'schema': 'ironleaf-admitted-snapshot-requirements-v1',
                        'identity': copy.deepcopy(full), 'position': [-1, 0],
                        'heightmap_names': ['WORLD_SURFACE'], 'revision': 1,
                        'receipt_sha256': '5' * 64, 'dependencies': dependencies}
        witness = {key: copy.deepcopy(requirements[key]) for key in
                   ('identity', 'position', 'revision', 'receipt_sha256', 'dependencies')}
        witness['stage'] = 'full-frozen-before-ticks'
        qualifications = {key: False for key in
                          ('source_receipts_authenticated', 'semantics_qualified',
                           'full_neighbor_closure_qualified', 'native_phase_qualified',
                           'genuine_vanilla_comparison', 'worldgen_parity')}
        qualifications['downstream_python_identity_validation'] = 'not-attempted'
        metadata = {key: {'status': 'known-empty'} for key in
                    ('structure_starts', 'structure_references', 'feature_results',
                     'block_entities', 'block_ticks', 'fluid_ticks')}
        metadata['lighting'] = {'status': 'opaque-bytes', 'payload_hex': '00ff01'}
        evidence = {'schema': 'ironleaf-admitted-snapshot-evidence-v1',
                    'projection': 'original-ilcs-block-projection-v1',
                    'identity': copy.deepcopy(full), 'position': [-1, 0], 'vertical': [-64, 320],
                    'snapshot_hex': legacy.LITERAL_SNAPSHOT.hex(),
                    'biomes': {'layout': 'x-z-y-global-quart', 'ids': [11] * 1536},
                    'heightmaps': [{'name': 'WORLD_SURFACE', 'columns': [-64] * 256}],
                    'metadata': metadata, 'witness': witness, 'qualifications': qualifications}
        packet.update(evidence=evidence, requirements=requirements)
        self.save_link(packet)
        return packet

    def save_link(self, packet):
        row = packet['manifest']['snapshots'][0]
        for field, key in (('evidence', 'admitted_evidence'),
                           ('requirements', 'admission_requirements')):
            row[key] = self.fixture.artifact(field + '.json', legacy.encoded(packet[field]) + b'\n')

    def refuse(self, packet, reason=None):
        self.save_link(packet)
        with self.assertRaisesRegex(exporter.Refused, reason or '.*'):
            exporter.export_observation(packet['manifest'], self.bundle)

    def replace_snapshot(self, packet, count):
        entries = [[0, -64 + index // 16, index % 16, 7] for index in range(count)]
        packet['view']['entries'] = entries
        raw = struct.pack('>4sHHiiII', b'ILCS', 1, 0, -1, 0, 5, count)
        raw += b''.join(struct.pack('>BiBI', *entry) for entry in entries)
        packet['evidence']['snapshot_hex'] = raw.hex()
        packet['manifest']['snapshots'][0]['snapshot'] = self.fixture.artifact('snapshot.ilcs', raw)
        self.fixture.save(packet, 'view')
        self.save_link(packet)

    def replace_flags(self, packet, raw_bytes):
        identities = [packet['scope']['admitted_identity'], packet['requirements']['identity'],
                      packet['evidence']['identity'], packet['evidence']['witness']['identity']]
        identities += [row['identity'] for row in packet['requirements']['dependencies']]
        identities += [row['identity'] for row in packet['evidence']['witness']['dependencies']]
        for value in identities:
            value['generation_flags_hex'] = 'ab' * raw_bytes
        self.fixture.save(packet, 'scope')
        self.save_link(packet)

    def test_full_snapshot_hex_crosses_legacy_scalar_boundary_without_losing_link(self):
        for count in (202, 203):
            with self.subTest(entries=count):
                packet = self.packet()
                self.replace_snapshot(packet, count)
                _, receipt = exporter.export_observation(packet['manifest'], self.bundle)
                self.assertIs(receipt['qualifications']['admitted_envelope_link_validated'], True)
                self.assertEqual(len(packet['evidence']['snapshot_hex']), (24 + count * 10) * 2)

    def test_complete_opaque_metadata_crosses_legacy_scalar_boundary(self):
        for count in (2048, 2049):
            with self.subTest(bytes=count):
                packet = self.packet()
                packet['evidence']['metadata']['lighting']['payload_hex'] = 'ab' * count
                self.save_link(packet)
                _, receipt = exporter.export_observation(packet['manifest'], self.bundle)
                self.assertIs(receipt['qualifications']['worldgen_parity'], False)
                self.assertEqual(packet['evidence']['metadata']['lighting']['payload_hex'], 'ab' * count)

    def test_full_identity_flags_have_their_own_inclusive_byte_bound(self):
        packet = self.packet()
        self.replace_flags(packet, 4096)
        _, receipt = exporter.export_observation(packet['manifest'], self.bundle)
        self.assertIs(receipt['qualifications']['admitted_envelope_link_validated'], True)
        self.replace_flags(packet, 4097)
        self.refuse(packet, 'hex bound')

    def test_v2_hex_exception_never_applies_to_unknown_paths_or_ordinary_strings(self):
        packet = self.packet()
        packet['evidence']['unexpected'] = 'ab' * 2049
        self.refuse(packet, 'ordinary string bound')
        packet = self.packet()
        packet['evidence']['metadata']['unknown'] = {'payload_hex': 'ab' * 2049}
        self.refuse(packet, 'ordinary string bound')
        packet = self.packet()
        packet['scope']['provenance']['kind'] = 'x' * 4097
        self.fixture.save(packet, 'scope')
        self.refuse(packet, 'ordinary string bound')

    def test_v2_json_rejects_duplicates_nonfinite_floats_and_excessive_depth(self):
        for raw in (b'{"snapshot_hex":"00","snapshot_hex":"00"}',
                    b'{"x":NaN}', b'{"x":1.5}', b'[' * 21 + b'0' + b']' * 21):
            with self.subTest(raw=raw):
                packet = self.packet()
                packet['manifest']['snapshots'][0]['admitted_evidence'] = self.fixture.artifact(
                    'evidence.json', raw)
                with self.assertRaisesRegex(exporter.Refused, 'bounded admitted JSON'):
                    exporter.export_observation(packet['manifest'], self.bundle)

    def test_literal_negative_chunk_projection_preserves_full_input_evidence(self):
        packet = self.packet()
        observation, receipt = exporter.export_observation(packet['manifest'], self.bundle)
        self.assertEqual(receipt['schema'], 'ironleaf-candidate-observation-export-receipt-v2')
        self.assertEqual([row.get('value') for row in observation['samples'][1:4]],
                         [legacy.BASE, legacy.EXPLICIT, legacy.BASE])
        self.assertEqual(observation['samples'][0]['status'], 'unmeasured')
        self.assertEqual(receipt['structural_links'][0]['position'], [-1, 0])
        self.assertIs(receipt['qualifications']['admitted_envelope_link_validated'], True)
        self.assertIs(receipt['qualifications']['raw_snapshot_to_view_link_authenticated'], False)
        self.assertIs(receipt['qualifications']['worldgen_parity'], False)
        self.assertEqual(packet['evidence']['biomes']['ids'], [11] * 1536)
        self.assertEqual(packet['evidence']['metadata']['lighting']['payload_hex'], '00ff01')
        names = {row['path'] for row in receipt['inputs']}
        self.assertTrue({'snapshot.ilcs', 'evidence.json', 'requirements.json'} <= names)
        self.assertEqual(receipt['admitted_bytes'], sum(row['bytes'] for row in receipt['inputs']))

    def test_same_position_view_tampering_is_refused_before_semantic_mapping(self):
        packet = self.packet()
        packet['view']['entries'][0][3] = 9
        self.fixture.save(packet, 'view')
        self.refuse(packet, 'byte linkage')

    def test_raw_snapshot_tampering_cannot_be_hidden_by_matching_evidence(self):
        packet = self.packet()
        raw = legacy.LITERAL_SNAPSHOT[:-1] + b'\x09'
        packet['manifest']['snapshots'][0]['snapshot'] = self.fixture.artifact('snapshot.ilcs', raw)
        packet['evidence']['snapshot_hex'] = raw.hex()
        self.refuse(packet, 'byte linkage')

    def test_full_hex_is_linked_to_exact_binary_not_only_header_or_hash_claim(self):
        packet = self.packet()
        packet['evidence']['snapshot_hex'] = legacy.LITERAL_SNAPSHOT.hex()[:-2] + '09'
        self.refuse(packet, 'encoded snapshot evidence')

    def test_malformed_or_noncanonical_snapshot_refuses(self):
        variants = [legacy.LITERAL_SNAPSHOT + b'\0', legacy.LITERAL_SNAPSHOT[:-1],
                    legacy.LITERAL_SNAPSHOT[:5] + b'\x02' + legacy.LITERAL_SNAPSHOT[6:],
                    legacy.LITERAL_SNAPSHOT[:7] + b'\x01' + legacy.LITERAL_SNAPSHOT[8:]]
        for raw in variants:
            with self.subTest(raw=raw.hex()):
                packet = self.packet()
                packet['manifest']['snapshots'][0]['snapshot'] = self.fixture.artifact('snapshot.ilcs', raw)
                packet['evidence']['snapshot_hex'] = raw.hex()
                self.refuse(packet)

    def test_complete_identity_cannot_change_registry_flags_or_seed_under_same_short_scope(self):
        for key, value in [('registry_sha256', '6' * 64), ('generation_flags_hex', '01'),
                           ('seed', 8), ('data_packs_sha256', '7' * 64)]:
            with self.subTest(field=key):
                packet = self.packet()
                packet['evidence']['identity'][key] = value
                self.refuse(packet, 'identity')

    def test_expected_requirements_and_every_neighbor_field_are_checked(self):
        mutations = [('position', [-1, 0]), ('revision', 88), ('receipt_sha256', '9' * 64),
                     ('stage', 'post-ticks'), ('identity', {})]
        for key, value in mutations:
            with self.subTest(field=key):
                packet = self.packet()
                packet['evidence']['witness']['dependencies'][0][key] = value
                self.refuse(packet)
        packet = self.packet()
        packet['evidence']['witness']['dependencies'].pop()
        self.refuse(packet, 'inventory')

    def test_heightmap_names_columns_and_exact_boundaries_are_required(self):
        packet = self.packet()
        packet['evidence']['heightmaps'][0]['columns'][0] = 320
        self.save_link(packet)
        exporter.export_observation(packet['manifest'], self.bundle)
        for value in (321, -65, True, 0.0):
            with self.subTest(value=value):
                packet = self.packet()
                packet['evidence']['heightmaps'][0]['columns'][0] = value
                self.refuse(packet)
        packet = self.packet()
        packet['evidence']['heightmaps'][0]['columns'].pop()
        self.refuse(packet)

    def test_missing_unknown_empty_or_incomplete_domains_never_gain_admission(self):
        for name, value in [('lighting', {'status': 'known-empty'}),
                            ('structure_starts', {'status': 'unknown'}),
                            ('fluid_ticks', {'status': 'opaque-bytes', 'payload_hex': ''})]:
            with self.subTest(domain=name):
                packet = self.packet()
                packet['evidence']['metadata'][name] = value
                self.refuse(packet)
        packet = self.packet()
        del packet['evidence']['metadata']['block_entities']
        self.refuse(packet)
        packet = self.packet()
        packet['evidence']['biomes']['ids'].pop()
        self.refuse(packet)

    def test_boolean_numeric_aliases_and_claimed_qualification_upgrades_refuse(self):
        for key in ('source_receipts_authenticated', 'worldgen_parity'):
            packet = self.packet()
            packet['evidence']['qualifications'][key] = 0
            self.refuse(packet, 'qualification upgrade')
        packet = self.packet()
        packet['view']['entries'][0][0] = True
        self.fixture.save(packet, 'view')
        self.refuse(packet)
        packet = self.packet()
        packet['evidence']['biomes']['ids'][0] = True
        self.refuse(packet)

    def test_missing_requirement_artifact_has_no_v1_fallback_or_partial_cli_output(self):
        packet = self.packet()
        del packet['manifest']['snapshots'][0]['admission_requirements']
        control = self.fixture.root / 'manifest.json'
        control.write_bytes(legacy.encoded(packet['manifest']))
        observation, receipt = self.fixture.root / 'out.json', self.fixture.root / 'receipt.json'
        self.assertNotEqual(self.fixture.cli(control, observation, receipt), 0)
        self.assertFalse(observation.exists())
        self.assertFalse(receipt.exists())

    def test_legacy_v1_remains_explicitly_unlinked(self):
        packet = self.fixture.packet()
        _, receipt = exporter.export_observation(packet['manifest'], self.bundle)
        self.assertEqual(receipt['schema'], 'ironleaf-candidate-observation-export-receipt-v1')
        self.assertNotIn('structural_links', receipt)
        self.assertIs(receipt['qualifications']['raw_snapshot_to_view_link_authenticated'], False)


if __name__ == '__main__':
    unittest.main()
