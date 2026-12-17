"""Run the actual shell control flow with finite synthetic executable fixtures.

Only fixed tool paths and the one-second pause are translated in an owned copy.
No server, JVM, account, resource provisioning, listener or native backend runs.
Rust's separate durable tests prove storage; these tests prove parent sequencing.
"""
import json
import os
from pathlib import Path
import select
import shlex
import signal
import subprocess
import sys
import tempfile
import tomllib
import unittest

ROOT = Path(__file__).resolve().parents[3]
SOURCE = ROOT / 'deploy/railway-original/entrypoint.sh'


@unittest.skipUnless(Path('/bin/sh').is_file(), 'requires the actual POSIX shell')
class EntrypointLifecycle(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix='ironleaf-entrypoint-')
        self.addCleanup(self.temp.cleanup)
        self.stage = Path(self.temp.name)
        self.events = self.stage / 'events.jsonl'
        self.plan = self.stage / 'plan.json'
        self.counter = self.stage / 'counter'
        self.worker = self.stage / 'worker'
        self.worker.write_text('#!' + sys.executable + '\n' + '''
import json, os, pathlib, sys
stage = pathlib.Path(__file__).resolve().parent
plan = json.loads((stage / 'plan.json').read_text())
command = sys.argv[1:]
event = {'command': command, 'environment': dict(os.environ)}
with (stage / 'events.jsonl').open('a') as stream:
    stream.write(json.dumps(event) + '\\n')
root = os.environ.get('IRONLEAF_SESSION_ROOT')
epoch = os.environ.get('IRONLEAF_SESSION_EPOCH')
paired = root is not None or epoch is not None
valid = not paired or (root and epoch and
    (epoch == 'fresh' or (epoch.isascii() and epoch.isdecimal() and
     not epoch.startswith('0') and int(epoch) <= 2**64-1)))
world_mode = os.environ.get('IRONLEAF_WORLD_MODE', 'yard')
session_policy = os.environ.get('IRONLEAF_SESSION_POLICY', 'railway60')
yard_profile = os.environ.get('IRONLEAF_YARD_PROFILE', 'legacy8')
region_save_dir = os.environ.get('IRONLEAF_REGION_SAVE_DIR')
preview = world_mode in (
    'normal-surface-preview',
    'normal-region-preview',
    'overworld-streaming',
    'overworld-multiplayer',
)
expected_serve = {
    'yard': ['--serve'],
    'normal-surface-preview': ['--serve-normal-surface-preview'],
    'normal-region-preview': ['--serve-normal-region-preview'],
    'overworld-streaming': ['--serve-overworld-streaming'],
    'overworld-multiplayer': ['--serve-overworld-multiplayer'],
}.get(world_mode)
valid_region_save = region_save_dir is None or (
    world_mode in ('normal-region-preview', 'overworld-streaming', 'overworld-multiplayer')
    and not paired
    and bool(region_save_dir)
    and region_save_dir.startswith('/')
    and '/./' not in region_save_dir
    and '/../' not in region_save_dir
    and not region_save_dir.endswith('/.')
    and not region_save_dir.endswith('/..')
    and region_save_dir != '/pumpkin'
    and not region_save_dir.startswith('/pumpkin/')
)
valid_mode = (
    expected_serve is not None
    and session_policy in ('railway60', 'alpha30')
    and yard_profile in ('legacy8', 'material64')
    and not (preview and paired)
    and valid_region_save
)
if command == ['--check-config']:
    writable = not paired or epoch != str(2**64-1)
    sys.exit(0 if valid and valid_mode and writable else 78)
if command == ['--advance-session-epoch']:
    if not valid or not valid_mode or not paired:
        sys.exit(78)
    value = 1 if epoch == 'fresh' else int(epoch) + 1
    if value > 2**64-1:
        sys.exit(78)
    print(value)
    sys.exit(0)
if command != expected_serve or not valid or not valid_mode or (paired and epoch == str(2**64-1)):
    sys.exit(78)
if 'shutdown' in plan:
    import signal, time
    signal.signal(signal.SIGTERM, signal.SIG_IGN)
    print('ready', flush=True)
    deadline = time.monotonic() + 18
    while not (stage / '.ironleaf-shutdown').exists():
        if time.monotonic() > deadline:
            sys.exit(79)
        time.sleep(0.01)
    print('marker', flush=True)
    time.sleep(plan['shutdown'])
    sys.exit(plan['codes'][0])
counter = stage / 'counter'
index = int(counter.read_text()) if counter.exists() else 0
counter.write_text(str(index + 1))
codes = plan['codes']
sys.exit(codes[index] if index < len(codes) else 78)
''')
        self.worker.chmod(0o700)
        self.limits = self.stage / 'limits.jsonl'
        self.timeout = self.stage / 'timeout'
        self.timeout.write_text('#!/bin/sh\n[ "$1" = --signal=TERM ] && '
                                '[ "$2" = --kill-after=2s ] || exit 91\n'
                                'case "$3" in 215s|2000s) ;; *) exit 91 ;; esac\n'
                                'printf "timeout=%s\\n" "$3" >> ' + shlex.quote(str(self.limits)) + '\n'
                                'shift 3\nexec "$@"\n')
        self.timeout.chmod(0o700)
        self.prlimit = self.stage / 'prlimit'
        self.prlimit.write_text('#!/bin/sh\n'
                                'if [ "$1" = --as=1610612736:1610612736 ]; then\n'
                                '  [ "$2" = --nofile=1024:1024 ] && [ "$3" = --core=0:0 ] || exit 92\n'
                                '  printf "prlimit=multiplayer\\n" >> ' + shlex.quote(str(self.limits)) + '\n'
                                '  shift 3\n'
                                '  exec "$@"\n'
                                'fi\n'
                                '[ "$1" = --as=1073741824:1073741824 ] && '
                                '[ "$3" = --nofile=128:128 ] && '
                                '[ "$4" = --core=0:0 ] || exit 92\n'
                                'case "$2" in --cpu=30:30|--cpu=180:180) ;; *) exit 92 ;; esac\n'
                                'printf "prlimit=%s\\n" "$2" >> ' + shlex.quote(str(self.limits)) + '\n'
                                'shift 4\nexec "$@"\n')
        self.prlimit.chmod(0o700)
        source_bytes = SOURCE.read_bytes()
        self.assertNotIn(b'\r', source_bytes, 'container shell input must use LF')
        source = source_bytes.decode('utf-8')
        for original, translated in [
            ('/usr/local/bin/ironleaf-railway-playtest', self.worker),
            ('/usr/bin/timeout', self.timeout), ('/usr/bin/prlimit', self.prlimit),
        ]:
            self.assertIn(original, source)
            source = source.replace(original, shlex.quote(str(translated)))
        self.assertIn('sleep 1', source)
        source = source.replace('sleep 1', ':')
        self.entry = self.stage / 'entrypoint.sh'
        self.entry.write_text(source)

    def check_shutdown(self, delay, worker_exit, expected_exit, message=b'', marker_failure=False):
        self.plan.write_text(json.dumps({'codes': [worker_exit], 'shutdown': delay}))
        if marker_failure:
            (self.stage / '.ironleaf-shutdown').mkdir()
        env = {'PATH': '/usr/bin:/bin', 'IRONLEAF_WORLD_MODE': 'overworld-multiplayer',
               'IRONLEAF_ALLOWED_UUID': '01010101-0101-0101-0101-010101010101',
               'IRONLEAF_REGION_SAVE_DIR': str(self.stage)}
        with subprocess.Popen(['/bin/sh', str(self.entry)], env=env,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE) as process:
            self.assertTrue(select.select([process.stdout], [], [], 5)[0])
            self.assertEqual(process.stdout.readline().strip(), b'ready')
            process.send_signal(signal.SIGTERM)
            output, errors = process.communicate(timeout=15)
            if not marker_failure:
                self.assertIn(b'marker', output)
            self.assertEqual(process.returncode, expected_exit, errors)
            self.assertIn(message, errors)

    def test_platform_configs_leave_time_for_the_supervisor(self):
        for config in (ROOT / 'railway.toml', SOURCE.with_name('railway.toml')):
            with self.subTest(path=config):
                deploy = tomllib.loads(config.read_text())['deploy']
                self.assertEqual(int(deploy['drainingSeconds']), 15)

    def test_confirmed_shutdown(self):
        self.check_shutdown(0, 0, 0)

    def test_slow_checkpoint_can_finish(self):
        self.check_shutdown(3, 0, 0)

    def test_shutdown_propagates_write_failure(self):
        self.check_shutdown(0, 78, 78, b'final save failed')

    def test_shutdown_enforces_deadline_even_if_worker_ignores_term(self):
        self.check_shutdown(18, 0, 124, b'timed out')

    def test_shutdown_marker_failure(self):
        self.check_shutdown(0, 0, 78, b'marker failed', marker_failure=True)

    def run_entry(self, codes, root=None, epoch=None, yard_profile=None,
                  world_mode=None, session_policy=None, region_save_dir=None,
                  allowed_uuids=None, include_single_uuid=True, recovery=None, settings=None):
        self.plan.write_text(json.dumps({'codes': codes}))
        if self.limits.exists():
            self.limits.unlink()
        environment = {
            'PATH': '/usr/bin:/bin',
            'IRONLEAF_TEST_SECRET': 'must-not-reach-worker',
            'HTTPS_PROXY': 'http://invalid.test:1',
            'OPENSSL_CONF': '/must-not-reach-worker',
        }
        environment.update(settings or {})
        if include_single_uuid:
            environment['IRONLEAF_ALLOWED_UUID'] = '01010101-0101-0101-0101-010101010101'
        if allowed_uuids is not None:
            environment['IRONLEAF_ALLOWED_UUIDS'] = allowed_uuids
        if root is not None:
            environment['IRONLEAF_SESSION_ROOT'] = root
        if epoch is not None:
            environment['IRONLEAF_SESSION_EPOCH'] = epoch
        if yard_profile is not None:
            environment['IRONLEAF_YARD_PROFILE'] = yard_profile
        if world_mode is not None:
            environment['IRONLEAF_WORLD_MODE'] = world_mode
        if session_policy is not None:
            environment['IRONLEAF_SESSION_POLICY'] = session_policy
        if region_save_dir is not None:
            environment['IRONLEAF_REGION_SAVE_DIR'] = region_save_dir
        if recovery is not None:
            environment['IRONLEAF_RECOVER_FALLEN_FROM'] = recovery
        result = subprocess.run(['/bin/sh', str(self.entry)], env=environment,
                                capture_output=True, text=True, timeout=10)
        events = ([json.loads(line) for line in self.events.read_text().splitlines()]
                  if self.events.exists() else [])
        expected_policy = 'railway60' if session_policy is None else session_policy
        expected_timeout = '2000s' if expected_policy == 'alpha30' else '215s'
        expected_cpu = '--cpu=180:180' if expected_policy == 'alpha30' else '--cpu=30:30'
        limits = (self.limits.read_text().splitlines() if self.limits.exists() else [])
        if world_mode == 'overworld-multiplayer':
            for entry in limits:
                self.assertEqual(entry, 'prlimit=multiplayer')
            if events:
                self.assertIn('prlimit=multiplayer', limits)
        else:
            for entry in limits:
                if entry.startswith('timeout='):
                    self.assertEqual(entry, f'timeout={expected_timeout}')
                elif entry.startswith('prlimit='):
                    self.assertEqual(entry, f'prlimit={expected_cpu}')
        if limits:
            if world_mode == 'overworld-multiplayer':
                self.assertIn('worker_as_bytes=1610612736 worker_nofile=1024 worker_timeout=none worker_cpu_limit=none',
                              result.stderr)
            else:
                self.assertIn(f'worker_as_bytes=1073741824 worker_nofile=128 worker_timeout={expected_timeout} '
                              f'worker_cpu_limit={expected_cpu.removeprefix("--cpu=")}', result.stderr)
        for event in events:
            for key in ('IRONLEAF_TEST_SECRET', 'HTTPS_PROXY', 'OPENSSL_CONF'):
                self.assertNotIn(key, event['environment'])
            self.assertEqual(event['environment']['PATH'], '/usr/bin:/bin')
            self.assertEqual(event['environment']['LANG'], 'C')
            self.assertEqual(event['environment']['IRONLEAF_WORLD_MODE'],
                             'yard' if world_mode is None else world_mode)
            self.assertEqual(event['environment']['IRONLEAF_SESSION_POLICY'], expected_policy)
            self.assertEqual(event['environment']['IRONLEAF_YARD_PROFILE'],
                             'legacy8' if yard_profile is None else yard_profile)
            if region_save_dir is None:
                self.assertNotIn('IRONLEAF_REGION_SAVE_DIR', event['environment'])
            else:
                self.assertEqual(event['environment']['IRONLEAF_REGION_SAVE_DIR'], region_save_dir)
        return result, events

    def test_default_is_disposable_and_status_or_refusal_never_advances(self):
        result, events = self.run_entry([0, 1, 78])
        self.assertEqual(result.returncode, 78, result.stderr)
        self.assertEqual([e['command'][0] for e in events],
                         ['--check-config', '--serve', '--serve', '--serve'])
        for event in events:
            self.assertNotIn('IRONLEAF_SESSION_ROOT', event['environment'])
            self.assertNotIn('IRONLEAF_SESSION_EPOCH', event['environment'])

    def test_confirmed_save_advances_once_and_no_save_preserves_exact_epoch(self):
        root = str(self.stage / "owned session ' $(literal)")
        result, events = self.run_entry([0, 1, 2, 0, 2, 78], root, 'fresh')
        self.assertEqual(result.returncode, 78, result.stderr)
        served = [e for e in events if e['command'] == ['--serve']]
        self.assertEqual([e['environment']['IRONLEAF_SESSION_EPOCH'] for e in served],
                         ['fresh', 'fresh', 'fresh', '1', '1', '2'])
        self.assertEqual(len([e for e in events if e['command'] == ['--advance-session-epoch']]), 2)
        self.assertTrue(all(e['environment']['IRONLEAF_SESSION_ROOT'] == root for e in events))
        self.assertFalse(Path(root).exists())

    def test_uncertain_storage_stops_without_advancing_or_retrying(self):
        result, events = self.run_entry([78, 2], str(self.stage / 'owned'), '7')
        self.assertEqual(result.returncode, 78)
        self.assertEqual([e['command'][0] for e in events], ['--check-config', '--serve'])

    def test_false_confirmed_save_in_disposable_mode_halts(self):
        result, events = self.run_entry([2, 0])
        self.assertEqual(result.returncode, 78)
        self.assertEqual([e['command'][0] for e in events], ['--check-config', '--serve'])

    def test_terminal_epoch_refuses_initial_writable_startup(self):
        result, events = self.run_entry([2, 0], str(self.stage / 'owned'), str(2**64 - 1))
        self.assertEqual(result.returncode, 78)
        self.assertEqual([e['command'][0] for e in events], ['--check-config'])
        self.assertFalse(self.counter.exists())

    def test_last_representable_save_does_not_admit_an_unsaveable_session(self):
        result, events = self.run_entry([2, 2], str(self.stage / 'owned'), str(2**64 - 2))
        self.assertEqual(result.returncode, 78)
        self.assertEqual([e['command'][0] for e in events],
                         ['--check-config', '--serve', '--advance-session-epoch', '--serve'])
        self.assertEqual(events[-1]['environment']['IRONLEAF_SESSION_EPOCH'], str(2**64 - 1))
        self.assertEqual(self.counter.read_text(), '1')

    def test_partial_configuration_halts_before_a_worker(self):
        result, events = self.run_entry([2], str(self.stage / 'owned'))
        self.assertEqual(result.returncode, 78)
        self.assertEqual([e['command'][0] for e in events], ['--check-config'])

    def test_explicit_material64_survives_clean_workers_and_epoch_advancement(self):
        root = str(self.stage / 'owned explicit material profile')
        result, events = self.run_entry([2, 78], root, 'fresh', 'material64')
        self.assertEqual(result.returncode, 78)
        self.assertEqual([e['command'][0] for e in events],
                         ['--check-config', '--serve', '--advance-session-epoch', '--serve'])
        self.assertEqual([e['environment']['IRONLEAF_SESSION_EPOCH']
                          for e in events if e['command'] == ['--serve']], ['fresh', '1'])
        self.assertFalse(Path(root).exists())

    def test_explicit_legacy8_survives_disposable_clean_worker_forwarding(self):
        result, events = self.run_entry([78], yard_profile='legacy8')
        self.assertEqual(result.returncode, 78)
        self.assertEqual([e['command'][0] for e in events], ['--check-config', '--serve'])
        self.assertFalse(self.events.read_text().find('material64') >= 0)

    def test_invalid_profile_stops_before_any_worker_or_epoch_action(self):
        for value in ('', '64', 'Legacy8', 'material64 ', '../legacy8',
                      '$(literal)', 'legacy8\nmaterial64'):
            with self.subTest(value=value):
                result, events = self.run_entry([2, 78], str(self.stage / 'owned'),
                                                'fresh', value)
                self.assertEqual(result.returncode, 78)
                self.assertEqual(events, [])
                self.assertFalse(self.counter.exists())

    def test_normal_region_preview_with_alpha30_and_material64(self):
        result, events = self.run_entry(
            [0, 78],
            yard_profile='material64',
            world_mode='normal-region-preview',
            session_policy='alpha30',
        )
        self.assertEqual(result.returncode, 78, result.stderr)
        self.assertEqual(
            [e['command'][0] for e in events],
            ['--check-config', '--serve-normal-region-preview', '--serve-normal-region-preview'],
        )
        for event in events:
            self.assertNotIn('IRONLEAF_SESSION_ROOT', event['environment'])
            self.assertNotIn('IRONLEAF_SESSION_EPOCH', event['environment'])
        self.assertEqual(
            self.limits.read_text().splitlines(),
            ['timeout=2000s', 'prlimit=--cpu=180:180', 'timeout=2000s', 'prlimit=--cpu=180:180'],
        )

    def test_normal_surface_preview_defaults_to_railway60_limits(self):
        result, events = self.run_entry([78], world_mode='normal-surface-preview')
        self.assertEqual(result.returncode, 78, result.stderr)
        self.assertEqual([e['command'][0] for e in events],
                         ['--check-config', '--serve-normal-surface-preview'])
        self.assertEqual(
            self.limits.read_text().splitlines(),
            ['timeout=215s', 'prlimit=--cpu=30:30'],
        )

    def test_preview_mode_refuses_session_persistence_before_worker(self):
        for mode in ('normal-region-preview', 'normal-surface-preview'):
            with self.subTest(mode=mode):
                result, events = self.run_entry(
                    [0], root=str(self.stage / 'owned'), epoch='fresh', world_mode=mode
                )
                self.assertEqual(result.returncode, 78)
                self.assertEqual(events, [])
                self.assertFalse(self.counter.exists())

    def test_invalid_world_mode_or_session_policy_stops_before_worker(self):
        for bad_mode in ('', 'region', 'normal_region_preview', '../yard'):
            with self.subTest(world_mode=bad_mode):
                result, events = self.run_entry([0], world_mode=bad_mode)
                self.assertEqual(result.returncode, 78)
                self.assertEqual(events, [])
        for bad_policy in ('', 'Alpha30', 'railway30', 'alpha60'):
            with self.subTest(session_policy=bad_policy):
                result, events = self.run_entry([0], session_policy=bad_policy)
                self.assertEqual(result.returncode, 78)
                self.assertEqual(events, [])

    def test_normal_region_preview_forwards_region_save_dir_cleanly(self):
        save_dir = '/var/lib/ironleaf-region/plains'
        result, events = self.run_entry(
            [0, 78],
            yard_profile='material64',
            world_mode='normal-region-preview',
            session_policy='alpha30',
            region_save_dir=save_dir,
        )
        self.assertEqual(result.returncode, 78, result.stderr)
        self.assertEqual(
            [e['command'][0] for e in events],
            ['--check-config', '--serve-normal-region-preview', '--serve-normal-region-preview'],
        )
        for event in events:
            self.assertEqual(event['environment']['IRONLEAF_REGION_SAVE_DIR'], save_dir)
            self.assertNotIn('IRONLEAF_SESSION_ROOT', event['environment'])
            self.assertNotIn('IRONLEAF_SESSION_EPOCH', event['environment'])

    def test_region_save_dir_refused_for_yard_and_surface_preview(self):
        for mode in (None, 'yard', 'normal-surface-preview'):
            with self.subTest(world_mode=mode):
                result, events = self.run_entry(
                    [0],
                    world_mode=mode,
                    region_save_dir='/var/lib/ironleaf-region/plains',
                )
                self.assertEqual(result.returncode, 78)
                self.assertEqual(events, [])
                self.assertFalse(self.counter.exists())

    def test_region_save_dir_refused_when_paired_with_session_persistence(self):
        result, events = self.run_entry(
            [0],
            root=str(self.stage / 'owned'),
            epoch='fresh',
            world_mode='normal-region-preview',
            region_save_dir='/var/lib/ironleaf-region/plains',
        )
        self.assertEqual(result.returncode, 78)
        self.assertEqual(events, [])
        self.assertFalse(self.counter.exists())

    def test_region_save_dir_refuses_pumpkin_and_relative_or_traversal_paths(self):
        for bad_path in (
            '',
            'relative/path',
            './relative',
            '/.',
            '/..',
            '/var/lib/.',
            '/var/lib/..',
            '/var/./lib',
            '/var/../lib',
            '/pumpkin',
            '/pumpkin/',
            '/pumpkin/plains',
        ):
            with self.subTest(region_save_dir=bad_path):
                result, events = self.run_entry(
                    [0],
                    world_mode='normal-region-preview',
                    region_save_dir=bad_path,
                )
                self.assertEqual(result.returncode, 78)
                self.assertEqual(events, [])
                self.assertFalse(self.counter.exists())

    def test_overworld_streaming_with_and_without_region_save_dir(self):
        for save_dir in (None, '/var/lib/ironleaf-region/overworld'):
            with self.subTest(region_save_dir=save_dir):
                self.events.unlink(missing_ok=True)
                self.limits.unlink(missing_ok=True)
                self.counter.unlink(missing_ok=True)
                result, events = self.run_entry(
                    [0, 78],
                    yard_profile='material64',
                    world_mode='overworld-streaming',
                    session_policy='alpha30',
                    region_save_dir=save_dir,
                )
                self.assertEqual(result.returncode, 78, result.stderr)
                self.assertEqual(
                    [e['command'][0] for e in events],
                    ['--check-config', '--serve-overworld-streaming', '--serve-overworld-streaming'],
                )
                for event in events:
                    self.assertNotIn('IRONLEAF_SESSION_ROOT', event['environment'])
                    self.assertNotIn('IRONLEAF_SESSION_EPOCH', event['environment'])
                    if save_dir is None:
                        self.assertNotIn('IRONLEAF_REGION_SAVE_DIR', event['environment'])
                    else:
                        self.assertEqual(event['environment']['IRONLEAF_REGION_SAVE_DIR'], save_dir)

    def test_overworld_streaming_refuses_session_persistence(self):
        for save_dir in (None, '/var/lib/ironleaf-region/overworld'):
            with self.subTest(region_save_dir=save_dir):
                result, events = self.run_entry(
                    [0],
                    root=str(self.stage / 'owned'),
                    epoch='fresh',
                    world_mode='overworld-streaming',
                    region_save_dir=save_dir,
                )
                self.assertEqual(result.returncode, 78)
                self.assertEqual(events, [])
                self.assertFalse(self.counter.exists())

    def test_overworld_multiplayer_with_multi_uuids_and_region_save_dir(self):
        multi = '02020202-0202-0202-0202-020202020202,03030303-0303-0303-0303-030303030303'
        for save_dir in (None, '/var/lib/ironleaf-region/overworld'):
            with self.subTest(region_save_dir=save_dir):
                self.events.unlink(missing_ok=True)
                self.limits.unlink(missing_ok=True)
                self.counter.unlink(missing_ok=True)
                result, events = self.run_entry(
                    [0, 78],
                    yard_profile='material64',
                    world_mode='overworld-multiplayer',
                    session_policy='alpha30',
                    region_save_dir=save_dir,
                    allowed_uuids=multi,
                    include_single_uuid=False,
                )
                self.assertEqual(result.returncode, 78, result.stderr)
                self.assertEqual(
                    [e['command'][0] for e in events],
                    ['--check-config', '--serve-overworld-multiplayer', '--serve-overworld-multiplayer'],
                )
                for event in events:
                    self.assertNotIn('IRONLEAF_ALLOWED_UUID', event['environment'])
                    self.assertEqual(event['environment']['IRONLEAF_ALLOWED_UUIDS'], multi)
                    if save_dir is None:
                        self.assertNotIn('IRONLEAF_REGION_SAVE_DIR', event['environment'])
                    else:
                        self.assertEqual(event['environment']['IRONLEAF_REGION_SAVE_DIR'], save_dir)

    def test_multiplayer_policy_reaches_both_clean_launches(self):
        key = self.stage / 'authority key.der'
        key.write_bytes((ROOT / 'crates/ironleaf-java/src/signed_chat/authority.bin').read_bytes())
        settings = {
            'IRONLEAF_OPERATOR_UUIDS': '01010101-0101-0101-0101-010101010101',
            'IRONLEAF_CHAT_AUTHORITY_DER': str(key),
            'IRONLEAF_BUG_REPORT_URL': 'https://example.org/report?project=one&test=2',
            'IRONLEAF_VERBOSE_DIAGNOSTICS': '1',
        }
        result, events = self.run_entry([78], world_mode='overworld-multiplayer',
                                        allowed_uuids='02020202-0202-0202-0202-020202020202',
                                        settings=settings)
        self.assertEqual([e['command'][0] for e in events],
                         ['--check-config', '--serve-overworld-multiplayer'])
        for event in events:
            for name, value in settings.items():
                self.assertEqual(event['environment'][name], value)
                if len(value) > 1:
                    self.assertNotIn(value, result.stdout + result.stderr)

    def test_unreadable_policy_and_invalid_diagnostics_stop_before_check(self):
        for settings in [{'IRONLEAF_CHAT_AUTHORITY_DER': str(self.stage / 'absent')},
                         {'IRONLEAF_CHAT_AUTHORITY_DER': str(self.stage)},
                         {'IRONLEAF_CHAT_AUTHORITY_DER': 'relative'},
                         {'IRONLEAF_VERBOSE_DIAGNOSTICS': 'yes'}]:
            result, events = self.run_entry([78], world_mode='overworld-multiplayer',
                                            settings=settings)
            self.assertEqual(result.returncode, 78)
            self.assertEqual(events, [])

    def test_fall_recovery_is_scoped_to_one_multiplayer_save_generation(self):
        mode = 'overworld-multiplayer'
        root = str(self.stage / 'region')
        for world, save, value in [
            (mode, None, '19'), ('overworld-streaming', root, '19'),
            (mode, root, '0'), (mode, root, '01'), (mode, root, 'not-a-number'),
            (mode, root, '1' * 21), (mode, root, '12 13'),
        ]:
            with self.subTest(world=world, value=value):
                result, events = self.run_entry([78], world_mode=world,
                                                region_save_dir=save, recovery=value)
                self.assertEqual(result.returncode, 78)
                self.assertEqual(events, [])
        _, events = self.run_entry([0, 78], world_mode=mode, region_save_dir=root, recovery='19')
        self.assertEqual([e['command'][0] for e in events],
                         ['--check-config', '--serve-overworld-multiplayer', '--serve-overworld-multiplayer'])
        for event in events[:2]:
            self.assertEqual(event['environment']['IRONLEAF_RECOVER_FALLEN_FROM'], '19')
        self.assertNotIn('IRONLEAF_RECOVER_FALLEN_FROM', events[2]['environment'])

    def test_overworld_multiplayer_refuses_session_persistence_and_missing_uuids(self):
        result, events = self.run_entry(
            [0],
            root=str(self.stage / 'owned'),
            epoch='fresh',
            world_mode='overworld-multiplayer',
            region_save_dir='/var/lib/ironleaf-region/overworld',
        )
        self.assertEqual(result.returncode, 78)
        self.assertEqual(events, [])
        result_no_uuid, events_no_uuid = self.run_entry(
            [0],
            world_mode='overworld-multiplayer',
            include_single_uuid=False,
        )
        self.assertEqual(result_no_uuid.returncode, 78)
        self.assertEqual(events_no_uuid, [])


if __name__ == '__main__':
    unittest.main()
