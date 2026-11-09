"""Fake JDK/files/process metadata only. Never execute javac."""
import hashlib
import os
from pathlib import Path
import struct
import tempfile
import unittest
from unittest.mock import patch
import java_syntax as j


def class_bytes(name='FiniteStaticObserver'):
    name = name.encode('ascii')
    return (b'\xca\xfe\xba\xbe' + struct.pack('>HHH', 0, 69, 3) +
            b'\x01' + struct.pack('>H', len(name)) + name + b'\x07\x00\x01' + b'\x00\x21\x00\x02\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00')


class Models(unittest.TestCase):
    def setUp(self):
        root = os.environ.get('IRONLEAF_JAVA_MODEL_ROOT') or os.environ.get('STORAGE_OWNED')
        if not root:
            raise RuntimeError('IRONLEAF_JAVA_MODEL_ROOT must name authorized outer report directory')
        self.temp = tempfile.TemporaryDirectory(prefix='model-', dir=root)
        self.addCleanup(self.temp.cleanup)
        self.base = Path(self.temp.name).absolute()
        self.home = self.base / 'fake-jdk'
        (self.home / 'bin').mkdir(parents=True)
        (self.home / 'lib').mkdir()
        (self.home / 'release').write_bytes(b'JAVA_VERSION="25.0.1"\n')
        (self.home / 'bin' / 'javac').write_bytes(b'NOT AN EXECUTABLE - MODEL ONLY')
        (self.home / 'lib' / 'modules').write_bytes(b'MODEL MODULE BYTES')
        self.env = {'JAVA_HOME_25_X64': str(self.home), 'JAVA_TOOL_OPTIONS': '-javaagent:bad',
                    '_JAVA_OPTIONS': 'bad', 'JDK_JAVA_OPTIONS': 'bad', 'CLASSPATH': 'bad',
                    'PYTHONPATH': 'bad', 'LD_PRELOAD': 'bad', 'DYLD_INSERT_LIBRARIES': 'bad',
                    'JAVA_FOO': 'bad', 'JRE_HOME': 'bad', 'LANG': 'C'}
        self.access = patch.object(j.os, 'access', return_value=True)
        self.access.start()
        self.addCleanup(self.access.stop)

    def prepare(self):
        return j.prepare(self.env, self.base)

    def generated(self, plan, name='FiniteStaticObserver'):
        p = Path(plan['classes']) / (name + '.class')
        p.write_bytes(class_bytes(name))
        return p

    def logs(self, stdout=b'javac 25.0.1\n', stderr=b''):
        (self.base / 'evidence').mkdir(exist_ok=True)
        label = 'jdk25-version'
        record = {'label': label, 'exit': 0, 'stop_confirmed': True,
                  'reader_eof': {'stdout': True, 'stderr': True}, 'readers_closed': True,
                  'outputs_closed': True, 'primary_failure': None, 'stop_failure': None,
                  'log_finalization_failure': None, 'logs': {}}
        for stream, data in [('stdout', stdout), ('stderr', stderr)]:
            (self.base / 'evidence' / (label + '.' + stream + '.log')).write_bytes(data)
            record['logs'][stream] = {'bytes': len(data), 'sha256': hashlib.sha256(data).hexdigest()}
        return record

    def test_plan_exact_argv_clean_env(self):
        p = self.prepare()
        prefix = [str(self.home / 'bin' / 'javac'), '-J-Xms16m', '-J-Xmx128m']
        self.assertEqual(p['version_argv'], prefix + ['--version'])
        self.assertEqual(p['compile_argv'], prefix + ['-proc:none', '--release', '25', '-classpath', p['empty'], '-sourcepath', p['empty'], '-d', p['classes'], p['source']])
        self.assertEqual(set(p['env']), {'JAVA_HOME', 'LANG', 'LC_ALL'})
        self.assertEqual(p['source_identity']['sha256'], j.SOURCE_SHA256)

    def test_missing_home_refuses_before_dirs(self):
        with self.assertRaises(ValueError):
            j.prepare({}, self.base)
        self.assertFalse((self.base / 'java-syntax').exists())

    def test_non25_release_refuses_before_dirs(self):
        for value in ('24', '250', '25-ea', '26.3'):
            with self.subTest(value=value):
                (self.home / 'release').write_text('JAVA_VERSION="' + value + '"\n')
                with self.assertRaises(ValueError):
                    self.prepare()
                self.assertFalse((self.base / 'java-syntax').exists())

    def test_bad_source_refuses_before_dirs(self):
        with patch.object(j, 'SOURCE_SHA256', '0' * 64), self.assertRaises(ValueError):
            self.prepare()
        self.assertFalse((self.base / 'java-syntax').exists())

    def test_fresh_root_refuses(self):
        self.prepare()
        with self.assertRaises(ValueError):
            self.prepare()

    def test_finish_hashes_and_cleanup(self):
        p = self.prepare()
        self.generated(p)
        self.generated(p, 'FiniteStaticObserver$Row')
        receipt = j.finish(p)
        self.assertEqual(len(receipt['classes']), 2)
        self.assertEqual(receipt['cleanup'], {'removed_classes': 2, 'leftovers': False})
        self.assertFalse(Path(p['root']).exists())

    def test_unknown_file_no_deletion(self):
        p = self.prepare()
        generated = self.generated(p)
        (Path(p['classes']) / 'foreign.txt').write_bytes(b'preserve')
        with self.assertRaises(ValueError):
            j.cleanup(p)
        self.assertTrue(generated.exists())

    def test_empty_contamination_no_deletion(self):
        p = self.prepare()
        generated = self.generated(p)
        (Path(p['empty']) / 'foreign').write_bytes(b'preserve')
        with self.assertRaises(ValueError):
            j.cleanup(p)
        self.assertTrue(generated.exists())

    def test_no_classes_refuses(self):
        p = self.prepare()
        with self.assertRaises(ValueError):
            j.finish(p)
        self.assertFalse(j.cleanup(p)['leftovers'])

    def test_nine_classes_refuse(self):
        p = self.prepare()
        self.generated(p)
        for i in range(8):
            self.generated(p, 'FiniteStaticObserver$C' + str(i))
        with self.assertRaises(ValueError):
            j.finish(p)

    def test_oversize_class_refuses(self):
        p = self.prepare()
        self.generated(p).write_bytes(b'x' * 65)
        with patch.object(j, 'CLASS_LIMIT', 64), self.assertRaises(ValueError):
            j.finish(p)

    def test_bad_magic_version_name_refuse(self):
        p = self.prepare()
        f = self.generated(p)
        for data in (b'bad', class_bytes('Foreign'), class_bytes().replace(b'\x00E', b'\x00D', 1)):
            with self.subTest(data=data[:10]):
                f.write_bytes(data)
                with self.assertRaises(ValueError):
                    j.finish(p)

    def test_jdk_changed_refuses(self):
        p = self.prepare()
        self.generated(p)
        (self.home / 'lib' / 'modules').write_bytes(b'changed')
        with self.assertRaises(ValueError):
            j.finish(p)

    def test_source_changed_model_refuses(self):
        p = self.prepare()
        self.generated(p)
        p['source_identity'] = dict(p['source_identity'], sha256='0' * 64)
        with self.assertRaises(ValueError):
            j.finish(p)

    def test_owned_directory_replaced_refuses(self):
        p = self.prepare()
        p['directories']['classes'] = (-1, -1)
        with self.assertRaises(ValueError):
            j.cleanup(p)

    def test_leftovers_refuse(self):
        p = self.prepare()
        self.generated(p)
        (Path(p['root']) / 'leftover').write_bytes(b'preserve')
        with self.assertRaises(ValueError):
            j.finish(p)

    def test_closed_logs_accept_zero(self):
        r = self.logs(b'', b'')
        self.assertEqual(j.closed_logs(self.base, r['label'], r), {'stdout': b'', 'stderr': b''})

    def test_closed_logs_all_failure_fields(self):
        r = self.logs()
        for key, value in [('exit', 1), ('exit', False), ('stop_confirmed', False), ('readers_closed', False), ('outputs_closed', False), ('primary_failure', 'timeout'), ('stop_failure', 'stop'), ('log_finalization_failure', 'log'), ('timed_out', True), ('reader_eof', {'stdout': True, 'stderr': False})]:
            with self.subTest(key=key, value=value), self.assertRaises(ValueError):
                j.closed_logs(self.base, r['label'], dict(r, **{key: value}))

    def test_raw_log_binding(self):
        r = self.logs()
        r['logs']['stdout']['sha256'] = '0' * 64
        with self.assertRaises(ValueError):
            j.closed_logs(self.base, r['label'], r)

    def test_combined_log_limit(self):
        r = self.logs(b'x' * 32768, b'y' * 32769)
        with self.assertRaises(ValueError):
            j.closed_logs(self.base, r['label'], r)

    def test_exact_version(self):
        for good in (b'javac 25\n', b'javac 25.0.1\r\n', b'javac 25.0.1+8\n'):
            self.assertTrue(j.accept_version(good, b''))
        for bad in (b'javac 24\n', b'javac 250\n', b'javac 25-ea\n', b'javac 25\nextra', b' java 25\n'):
            with self.assertRaises(ValueError):
                j.accept_version(bad, b'')
        with self.assertRaises(ValueError):
            j.accept_version(b'javac 25\n', b'warning')

    def test_fake_observed_proc(self):
        p = self.prepare()
        identity = p['jdk']['javac']
        fake = type('Stat', (), {'st_dev': identity['device'], 'st_ino': identity['inode']})()
        original_stat = Path.stat
        def model_stat(path, *args, **kwargs):
            return fake if path == Path('/proc/123/exe') else original_stat(path, *args, **kwargs)
        with patch.object(j.os, 'readlink', return_value=identity['path']), patch.object(Path, 'stat', model_stat):
            self.assertEqual(j.observe_process(123, p)['sha256'], identity['sha256'])
        with patch.object(j.os, 'readlink', return_value='/wrong/exe'), patch.object(Path, 'stat', model_stat), self.assertRaises(ValueError):
            j.observe_process(123, p)


if __name__ == '__main__':
    unittest.main()
