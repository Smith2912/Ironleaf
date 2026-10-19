"""Run the actual shell control flow with finite synthetic executable fixtures.

Only fixed tool paths and the one-second pause are translated in an owned copy.
No server, JVM, account, resource provisioning, listener or native backend runs.
Rust's separate durable tests prove storage; these tests prove parent sequencing.
"""
import json
import os
from pathlib import Path
import shlex
import subprocess
import sys
import tempfile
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
if command == ['--check-config']:
    writable = not paired or epoch != str(2**64-1)
    sys.exit(0 if valid and writable else 78)
if command == ['--advance-session-epoch']:
    if not valid or not paired:
        sys.exit(78)
    value = 1 if epoch == 'fresh' else int(epoch) + 1
    if value > 2**64-1:
        sys.exit(78)
    print(value)
    sys.exit(0)
if command != ['--serve'] or not valid or (paired and epoch == str(2**64-1)):
    sys.exit(78)
counter = stage / 'counter'
index = int(counter.read_text()) if counter.exists() else 0
counter.write_text(str(index + 1))
codes = plan['codes']
sys.exit(codes[index] if index < len(codes) else 78)
''')
        self.worker.chmod(0o700)
        self.timeout = self.stage / 'timeout'
        self.timeout.write_text('#!/bin/sh\n[ "$1" = --signal=TERM ] && '
                                '[ "$2" = --kill-after=2s ] && [ "$3" = 215s ] || exit 91\n'
                                'shift 3\nexec "$@"\n')
        self.timeout.chmod(0o700)
        self.prlimit = self.stage / 'prlimit'
        self.prlimit.write_text('#!/bin/sh\n[ "$1" = --as=1073741824:1073741824 ] && '
                               '[ "$2" = --cpu=30:30 ] && [ "$3" = --nofile=128:128 ] && '
                               '[ "$4" = --core=0:0 ] || exit 92\nshift 4\nexec "$@"\n')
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

    def run_entry(self, codes, root=None, epoch=None, yard_profile=None):
        self.plan.write_text(json.dumps({'codes': codes}))
        environment = {
            'PATH': '/usr/bin:/bin',
            'IRONLEAF_ALLOWED_UUID': '01010101-0101-0101-0101-010101010101',
            'IRONLEAF_TEST_SECRET': 'must-not-reach-worker',
            'HTTPS_PROXY': 'http://invalid.test:1',
            'OPENSSL_CONF': '/must-not-reach-worker',
        }
        if root is not None:
            environment['IRONLEAF_SESSION_ROOT'] = root
        if epoch is not None:
            environment['IRONLEAF_SESSION_EPOCH'] = epoch
        if yard_profile is not None:
            environment['IRONLEAF_YARD_PROFILE'] = yard_profile
        result = subprocess.run(['/bin/sh', str(self.entry)], env=environment,
                                capture_output=True, text=True, timeout=10)
        events = ([json.loads(line) for line in self.events.read_text().splitlines()]
                  if self.events.exists() else [])
        for event in events:
            for key in ('IRONLEAF_TEST_SECRET', 'HTTPS_PROXY', 'OPENSSL_CONF'):
                self.assertNotIn(key, event['environment'])
            self.assertEqual(event['environment']['PATH'], '/usr/bin:/bin')
            self.assertEqual(event['environment']['LANG'], 'C')
            self.assertEqual(event['environment']['IRONLEAF_YARD_PROFILE'],
                             'legacy8' if yard_profile is None else yard_profile)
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


if __name__ == '__main__':
    unittest.main()
