#!/usr/bin/env python3
"""Original offline export/comparison orchestration; origin remains external evidence."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import stat
import sys
import types

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[1]
MAX_CONTROL_BYTES = 262144
MAX_ARTIFACT_BYTES = 16777216
MAX_TOTAL_BYTES = 134217728
MAX_REPORT_BYTES = 4194304
MAX_REASON_CHARS = 512
SOURCES = {
    'candidate-observation-export/validate_admitted_evidence.py':
        'a5e21affe3c016791ab919927afed81bc0672ec23ec5ba32735b59889aa32038',
    'candidate-observation-export/export_observation.py':
        '4502d512fec5631bdecd0be1a72e5fe91bd6a9bba51c125ef1ec830e9c3258c3',
    'vanilla-observation-compare/compare_observations.py':
        'e49e8a7561cc9d0f73a0d870a66bb012e168e1472a61f287f073f6abd7589002',
    'worldgen-parity-matrix/run_matrix.py':
        '4fb84a42f2f92181099f0a817b4bfc8e61e8e838723ee46160c50703cbdb6751',
    'worldgen-parity-plan/compare_fixtures.py':
        '11223c07309db9e41c153b1f29b36181324659d67b15400d3eb5744523b577ee',
    'worldgen-reference/admit_bundle.py':
        '34f9142ab95c8d8b2286939a2f01c756b0fa552b565ab3dd6ecd5d3d4a9f3a1a',
}
STAGES = ('helper_identity', 'control_manifest', 'export_manifest', 'input_budget',
          'candidate_export', 'domain_contract', 'reference_observation', 'partial_comparison')


class Refused(ValueError):
    pass


def require(condition, reason):
    if not condition:
        raise Refused(reason)


def plain(path, directory=False):
    """Check literal ancestors before resolving, matching existing custody policy."""
    path = Path(os.path.abspath(path))
    for index, item in enumerate([path, *path.parents]):
        info = item.lstat()
        require(not stat.S_ISLNK(info.st_mode) and
                not getattr(info, 'st_file_attributes', 0) & 0x400 and
                (stat.S_ISDIR(info.st_mode) if index or directory else stat.S_ISREG(info.st_mode)),
                'regular unlinked input/source ancestor required')


def load_helpers():
    """Pin every reused source before executing the existing exporter chain.

    The complete-neighbor admission source is pinned for the explicit not-run
    gate. It is not executed: this partial route supplies none of its fixtures.
    """
    sources, exporter_source = [], None
    for relative, expected in sorted(SOURCES.items()):
        path = ROOT / relative
        plain(path)
        with path.open('rb') as stream:
            raw = stream.read(MAX_CONTROL_BYTES + 1)
        normalized = raw.replace(b'\r\n', b'\n')
        actual = hashlib.sha256(normalized).hexdigest()
        require(len(raw) <= MAX_CONTROL_BYTES and actual == expected,
                'original helper identity mismatch: ' + relative)
        sources.append({'path': relative, 'bytes': len(raw),
                        'raw_sha256': hashlib.sha256(raw).hexdigest(), 'lf_sha256': actual})
        if relative == 'candidate-observation-export/export_observation.py':
            exporter_source = normalized
    path = ROOT / 'candidate-observation-export/export_observation.py'
    module = types.ModuleType('original_readiness_exporter')
    module.__file__ = str(path)
    exec(compile(exporter_source, str(path), 'exec'), module.__dict__)
    require(module.initialization_error is None,
            'original exporter unavailable: ' + str(module.initialization_error))
    module.matrix.ready()
    return module, sources


def bounded_encode(value, maximum=MAX_REPORT_BYTES):
    result = bytearray()
    encoder = json.JSONEncoder(sort_keys=True, separators=(',', ':'), ensure_ascii=True,
                               allow_nan=False)
    for piece in encoder.iterencode(value):
        raw = piece.encode('ascii')
        require(len(result) + len(raw) + 1 <= maximum, 'report byte bound')
        result.extend(raw)
    result.append(10)
    return bytes(result)


def base_report():
    implementation_sha256 = None
    try:
        with Path(__file__).open('rb') as stream:
            implementation = stream.read(MAX_CONTROL_BYTES + 1)
        require(len(implementation) <= MAX_CONTROL_BYTES, 'implementation source byte bound')
        implementation_sha256 = hashlib.sha256(implementation).hexdigest()
    except (OSError, ValueError):
        # Failure reports must remain possible if local source evidence vanishes.
        pass
    return {'schema': 'ironleaf-candidate-output-readiness-v1', 'status': 'refused',
            'stages': {name: {'status': 'not-run', 'reason': 'earlier stage unavailable'}
                       for name in STAGES},
            'refusal': None, 'sources': [], 'inputs': [],
            'implementation_sha256': implementation_sha256,
            'candidate_export_receipt': None, 'comparison': None,
            'measured_sample_mismatches': None, 'artifact_read_charge_bytes': None,
            'full_admission': {
                'rust_envelope': 'not-attempted', 'complete_neighbor_bundle': 'not-attempted',
                'unavailable_inputs': [
                    'complete native block and quart-biome draft',
                    'typed complete heightmaps', 'seven complete generation metadata domains',
                    'external stage/revision/dependency witness',
                    'complete singleton neighbor fixtures and semantic link evidence'],
                'reason': 'ILCS partial observations cannot supply the Rust envelope or full saved domains'},
            'qualifications': {
                'source_receipts_authenticated': False, 'rust_envelope_admitted': False,
                'complete_neighbor_bundle_admitted': False,
                'genuine_vanilla_comparison_established_by_tool': False, 'worldgen_parity': False}}


def refused(report, stage, error):
    reason = str(error)[:MAX_REASON_CHARS]
    report['status'] = 'refused'
    report['stages'][stage] = {'status': 'refused', 'reason': reason}
    report['refusal'] = {'stage': stage, 'reason': reason}
    report['comparison'] = None
    report['measured_sample_mismatches'] = None
    return report


def finish(report):
    try:
        bounded_encode(report, MAX_REPORT_BYTES)
    except (ValueError, RecursionError) as error:
        # Keep a small, explicit refusal instead of publishing a partial result.
        report['candidate_export_receipt'] = None
        report['comparison'] = None
        refused(report, 'report_encoding', error)
        bounded_encode(report, MAX_REPORT_BYTES)
    return report


def export_read_reservation(exporter, manifest):
    """Account for upstream declared reads only; no new semantic/count engine."""
    exporter.keys(manifest, {'schema', 'domain', 'scope', 'mapping', 'snapshots'}, 'export manifest')
    require(manifest['schema'] in ('ironleaf-candidate-observation-export-v1',
                                   'ironleaf-candidate-observation-export-v2'), 'export manifest schema')
    linked = manifest['schema'] == 'ironleaf-candidate-observation-export-v2'
    rows = manifest['snapshots']
    require(type(rows) is list and 0 < len(rows) <= 36, 'upstream snapshot inventory bound')
    records = [manifest[key] for key in ('domain', 'scope', 'mapping')]
    for row in rows:
        row_fields = {'position', 'snapshot', 'view', 'exporter_receipt'}
        extra = ('admitted_evidence', 'admission_requirements') if linked else ()
        exporter.keys(row, row_fields | set(extra), 'snapshot inventory row')
        records.extend(row[key] for key in ('snapshot', 'view', 'exporter_receipt', *extra))
    total = 0
    for record in records:
        exporter.matrix.validate_artifact(record, MAX_ARTIFACT_BYTES)
        total += record['bytes']
        require(total <= MAX_TOTAL_BYTES, 'combined artifact read bound')
    return total


def _run(control, bundle_root, exporter, sources):
    report = base_report()
    report['sources'] = sources
    stage, bundle, merged = 'helper_identity', None, {}

    def completed(name):
        report['stages'][name] = {'status': 'completed', 'reason': None}

    def artifact(record, maximum):
        exporter.matrix.validate_artifact(record, maximum)
        previous = merged.get(record['path'])
        require(previous is None or previous == record, 'cross-stage artifact declaration conflict')
        raw = bundle.read(record)
        merged[record['path']] = dict(record)
        return exporter.matrix.decode_json(raw)

    try:
        require(report['implementation_sha256'] is not None, 'implementation source identity unavailable')
        completed(stage)
        stage = 'control_manifest'
        exporter.matrix.core.bounded_tree(control)
        exporter.keys(control, {'schema', 'export_manifest', 'reference'}, 'readiness control')
        require(control['schema'] == 'ironleaf-candidate-output-readiness-control-v1',
                'readiness control schema')
        bundle = exporter.matrix.FrozenBundle(bundle_root)
        completed(stage)
        stage = 'export_manifest'
        manifest = artifact(control['export_manifest'], MAX_CONTROL_BYTES)
        completed(stage)
        stage = 'input_budget'
        upstream_charge = export_read_reservation(exporter, manifest)
        exporter.matrix.validate_artifact(manifest['domain'], MAX_ARTIFACT_BYTES)
        future_charge = manifest['domain']['bytes']
        reference = control['reference']
        if reference is not None:
            exporter.matrix.validate_artifact(reference, MAX_ARTIFACT_BYTES)
            future_charge += reference['bytes']
        # Reserve a whole control-file cap even for the in-memory API. Repeated
        # reads are charged independently, as in the retained FrozenBundle.
        reserved = MAX_CONTROL_BYTES + bundle.total + upstream_charge + future_charge
        require(reserved <= MAX_TOTAL_BYTES, 'combined artifact read bound')
        completed(stage)
        stage = 'candidate_export'
        candidate, receipt = exporter.export_observation(manifest, bundle_root)
        require(receipt['admitted_bytes'] == upstream_charge, 'upstream read reservation mismatch')
        for record in receipt['inputs']:
            previous = merged.get(record['path'])
            require(previous is None or previous == record, 'cross-stage artifact declaration conflict')
            merged[record['path']] = dict(record)
        report['candidate_export_receipt'] = receipt
        completed(stage)
        stage = 'domain_contract'
        domain = artifact(manifest['domain'], MAX_ARTIFACT_BYTES)
        exporter.partial.validate_contract(domain)
        completed(stage)
        if reference is None:
            for name in ('reference_observation', 'partial_comparison'):
                report['stages'][name] = {'status': 'not-run', 'reason': 'no reference observation supplied'}
            report['status'] = 'export-only'
        else:
            stage = 'reference_observation'
            reference_observation = artifact(reference, MAX_ARTIFACT_BYTES)
            exporter.partial.validate_observation(reference_observation)
            completed(stage)
            stage = 'partial_comparison'
            comparison = exporter.partial.compare_observations(reference_observation, candidate, domain)
            report['comparison'] = comparison
            report['measured_sample_mismatches'] = comparison['counts']['different']
            completed(stage)
            report['status'] = 'compared'
        report['artifact_read_charge_bytes'] = MAX_CONTROL_BYTES + bundle.total + receipt['admitted_bytes']
        require(report['artifact_read_charge_bytes'] == reserved, 'combined read reservation mismatch')
    except (OSError, ValueError, TypeError, KeyError, RecursionError) as error:
        refused(report, stage, error)
    report['inputs'] = [merged[name] for name in sorted(merged)]
    return finish(report)


def preflight(control, bundle_root):
    """Run existing export/partial comparison in memory; never write inputs."""
    try:
        exporter, sources = load_helpers()
    except (OSError, ValueError) as error:
        return finish(refused(base_report(), 'helper_identity', error))
    return _run(control, bundle_root, exporter, sources)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('control')
    parser.add_argument('bundle_root')
    parser.add_argument('report')
    args = parser.parse_args(argv)
    try:
        exporter, sources = load_helpers()
        raw = None
        try:
            plain(args.control)
            with Path(args.control).open('rb') as stream:
                raw = stream.read(MAX_CONTROL_BYTES + 1)
            require(len(raw) <= MAX_CONTROL_BYTES, 'control file byte bound')
            control = exporter.matrix.decode_json(raw)
        except (OSError, ValueError) as error:
            report = refused(base_report(), 'control_manifest', error)
            report['sources'] = sources
            report['stages']['helper_identity'] = {'status': 'completed', 'reason': None}
        else:
            report = _run(control, args.bundle_root, exporter, sources)
        if raw is not None:
            report['control_read'] = {'bytes': len(raw), 'sha256': hashlib.sha256(raw).hexdigest(),
                                      'complete': len(raw) <= MAX_CONTROL_BYTES}
            if len(raw) <= MAX_CONTROL_BYTES:
                report['control_raw_sha256'] = hashlib.sha256(raw).hexdigest()
        report = finish(report)
        encoded = bounded_encode(report, MAX_REPORT_BYTES)
        exporter.matrix.validate_output(args.report)
        with Path(args.report).open('xb') as stream:
            require(stream.write(encoded) == len(encoded), 'partial report write')
            stream.flush()
        return 2 if report['status'] == 'refused' else 0
    except (OSError, ValueError) as error:
        # Invalid output custody/helper identity never permits a replacement.
        print(json.dumps({'status': 'refused', 'reason': str(error)[:MAX_REASON_CHARS],
                          'measured_sample_mismatches': None}), file=sys.stderr)
        return 2


if __name__ == '__main__':
    raise SystemExit(main())
