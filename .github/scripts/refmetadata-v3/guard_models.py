"""Original guard models; never call probe main or inspect installed software.

--pure uses injected in-memory values only. --posix/--all require a separately
admitted Linux run and create only tiny owned fixtures beneath /tmp. The draft
root-ancestor policy tests preserve the original intended-refusal assertions.
"""
import ast
import hashlib
import io
import json
from pathlib import Path
import posixpath
import re
import stat
import sys
from types import SimpleNamespace
import unittest

EXPECTED_SHA256 = '5558fde347cfe57e4bf993886deb3c618afce730f89a0bed115f885d2aa41755'
SOURCE = Path(__file__).resolve().parent.parent / 'REF_EXECUTOR_METADATA_PROBE_V3-20261021/probe_executor_metadata.py'
CONSTANTS = {'MAX_ENTRIES', 'MAX_DEPTH', 'MAX_READ', 'MAX_REPORT', 'WORK_SECONDS',
             'TOTAL_SECONDS', 'REPORT_ENVELOPE_RESERVE', 'CHUNK', 'JDK_PREFIXES', 'DOCKER_CANDIDATES',
             'DOCKER_EXCLUDED_ALIASES', 'OS_CANDIDATES', 'PACKAGE_STATUS', 'PACKAGE_NAMES', 'RELEASE_KEYS',
             'OS_KEYS', 'ENV_KEYS', 'SAFE_PATH'}
FUNCTIONS = {'identity', 'metadata', 'bounded_environment', 'path_allowed', 'hard_deadline', 'inspect_canonical_docker'}

class Clock:
    def __init__(self): self.now = 100.0
    def monotonic(self): return self.now

def info(mode=0o644, uid=1000, size=4, kind=stat.S_IFREG):
    return SimpleNamespace(st_dev=1, st_ino=20, st_mode=kind | mode, st_uid=uid,
        st_gid=1000, st_nlink=1, st_size=size, st_mtime_ns=1, st_ctime_ns=1)

class Values:
    def __init__(self, data=None): self.data, self.lookups = data or {}, []
    def get(self, name):
        self.lookups.append(name)
        return self.data.get(name)

class NoIO:
    # Symbolic flags only; no claim about actual POSIX enforcement in pure mode.
    O_RDONLY, O_DIRECTORY, O_NOFOLLOW, O_CLOEXEC, O_NONBLOCK = 0, 1, 2, 4, 8
    path = posixpath
    def __init__(self): self.environ = Values()
    def geteuid(self): return 1000
    def __getattr__(self, name):
        raise AssertionError('pure model attempted unprovided OS operation: ' + name)

def load(os_model, clock):
    raw = SOURCE.read_bytes()
    assert len(raw) <= 32768 and hashlib.sha256(raw).hexdigest() == EXPECTED_SHA256
    tree = ast.parse(raw, filename=str(SOURCE))
    imports = [n.names[0].name for n in tree.body if isinstance(n, ast.Import)]
    assert imports == ['hashlib', 'json', 'os', 're', 'signal', 'stat', 'sys', 'time']
    selected = []
    for node in tree.body:
        if isinstance(node, ast.Assign) and all(isinstance(t, ast.Name) and t.id in CONSTANTS for t in node.targets):
            selected.append(node)
        elif isinstance(node, ast.FunctionDef) and node.name in FUNCTIONS:
            selected.append(node)
        elif isinstance(node, ast.ClassDef) and node.name in {'StopCollection', 'Collector'}:
            selected.append(node)
    scope = dict(hashlib=hashlib, json=json, os=os_model, re=re, stat=stat, time=clock)
    # Execute selected reviewed definitions, not imports, main, CLI or host collection.
    exec(compile(ast.Module(body=selected, type_ignores=[]), 'pinned-guard-definitions', 'exec'), scope)
    assert 'main' not in scope
    return scope

class RootDescriptors(NoIO):
    def __init__(self, root_mode=0o755, root_uid=1000, root_kind=stat.S_IFDIR):
        super().__init__()
        self.root_mode, self.root_uid, self.nextfd = root_mode, root_uid, 10
        self.root_kind = root_kind
        self.opened, self.checked = set(), []
    def open(self, name, flags, dir_fd=None):
        self.nextfd += 1
        self.opened.add(self.nextfd)
        return self.nextfd
    def close(self, fd): self.opened.remove(fd)
    def fstat(self, fd):
        self.checked.append(fd)
        return info(self.root_mode if fd == 11 else 0o755,
                    self.root_uid if fd == 11 else 1000,
                    kind=self.root_kind if fd == 11 else stat.S_IFDIR)
    def lstat(self, path):
        if path == '/': return info(self.root_mode, self.root_uid, kind=self.root_kind)
        return info(kind=stat.S_IFDIR)

class PureGuards(unittest.TestCase):
    def setUp(self):
        self.os, self.clock = NoIO(), Clock()
        self.ns = load(self.os, self.clock)
        self.c = self.ns['Collector']()
        self.Stop = self.ns['StopCollection']
    def test_fixed_policy_rejects_escape_and_unlisted_candidates(self):
        allowed = self.ns['path_allowed']
        for path, policy in [('/home/user/key', 'jdk'), ('/usr/lib/jvm/../private', 'jdk'),
                             ('/usr/lib/jvm//x', 'jdk'), ('/usr/bin/docker-extra', 'docker'),
                             ('/proc/version', 'os'), ('/etc/passwd', 'package')]:
            self.assertFalse(allowed(path, policy))
        self.assertTrue(allowed('/usr/lib/jvm/jdk-25', 'jdk'))
        self.assertTrue(allowed('/usr/bin/docker', 'docker'))
    def test_exact_three_environment_keys_no_inventory(self):
        self.os.environ = Values({'JAVA_HOME_25_X64':'/usr/lib/jvm/jdk-25', 'ImageOS':'ubuntu24',
                                  'ImageVersion':'x', 'SECRET':'must not be requested'})
        self.ns['bounded_environment']()
        self.assertEqual(self.os.environ.lookups, ['JAVA_HOME_25_X64', 'ImageOS', 'ImageVersion'])
    def test_environment_controls_and_length_refused(self):
        for value in ['x\ny', 'x'*513, '\u00e9']:
            self.os.environ = Values({'JAVA_HOME_25_X64':value})
            with self.assertRaises(self.Stop): self.ns['bounded_environment']()
    def test_leaf_foreign_owner_and_group_other_write_refused(self):
        for value in [info(uid=9999), info(mode=0o664), info(mode=0o646)]:
            self.assertFalse(self.c.safe_owner_mode(value))
        self.assertTrue(self.c.safe_owner_mode(info()))
    def test_exact_entry_budget_precedes_next_debit(self):
        for _ in range(self.ns['MAX_ENTRIES']): self.c.entry()
        with self.assertRaisesRegex(self.Stop, 'entry_budget'): self.c.entry()
        self.assertEqual(self.c.entries, 2048)
    def test_deadline_boundary_without_sleep(self):
        self.clock.now = self.c.deadline - 0.01
        self.c.check()
        self.clock.now = self.c.deadline
        with self.assertRaisesRegex(self.Stop, 'monotonic_work_deadline'): self.c.check()
    def test_body_read_budget_refuses_before_any_open(self):
        self.c.read_bytes = self.ns['MAX_READ'] - 3
        with self.assertRaisesRegex(self.Stop, 'aggregate_read_budget'):
            self.c.regular('/not-opened', info(size=4))
    def test_row_output_budget_no_extra_append(self):
        self.ns['MAX_REPORT'] = 65536 + 96
        self.c.add({'kind':'tiny'})
        before = (len(self.c.rows), self.c.row_bytes)
        with self.assertRaisesRegex(self.Stop, 'report_row_budget'): self.c.add({'x':'a'*96})
        self.assertEqual((len(self.c.rows), self.c.row_bytes), before)
    def test_changed_stat_identity_includes_ctime_owner_and_link_count(self):
        identity = self.ns['identity']
        for key in ['st_ctime_ns', 'st_uid', 'st_nlink']:
            a, b = info(), info()
            setattr(b, key, getattr(b, key)+1)
            self.assertNotEqual(identity(a), identity(b))
    def test_writable_root_descriptor_must_be_refused(self):
        self._root_refusal(RootDescriptors(root_mode=0o777))
    def test_foreign_root_descriptor_must_be_refused(self):
        self._root_refusal(RootDescriptors(root_uid=9999))
    def test_non_directory_root_descriptor_must_be_refused(self):
        self._root_refusal(RootDescriptors(root_kind=stat.S_IFREG))
    def test_canonical_root_policy_refuses_before_descendants(self):
        for model in [RootDescriptors(root_mode=0o777), RootDescriptors(root_uid=9999),
                      RootDescriptors(root_kind=stat.S_IFREG)]:
            ns=load(model, Clock()); c=ns['Collector']()
            with self.assertRaisesRegex(ns['StopCollection'],'root_ancestor_directory_owner_or_mode'):
                c.canonical('/usr/lib/jvm/jdk-25','jdk')
            self.assertEqual(c.entries,1)
            self.assertEqual(c.rows[0]['observations'][0]['path'],'/')
            self.assertFalse(c.rows[0]['observations'][0]['owner_mode_collection_policy_ok'])
    def test_canonical_root_observed_and_debited_only_once(self):
        ns=load(RootDescriptors(),Clock()); c=ns['Collector']()
        c.canonical('/usr/lib/jvm/jdk-25','jdk')
        before=c.entries
        c.canonical('/usr/lib/jvm/jdk-25','jdk')
        self.assertEqual(before,5)
        self.assertEqual(c.entries,before)
        self.assertEqual(c.rows[1]['observations'][0]['path'],'/')
    def _root_refusal(self, model):
        ns = load(model, Clock())
        try:
            with self.assertRaises(ns['StopCollection']):
                ns['Collector']().open_canonical('/safe/jdk/file')
        finally:
            for fd in list(model.opened): model.close(fd)

class CanonicalSelection(unittest.TestCase):
    """Six authored canonical cases rebound to the actual pinned definitions."""
    def setUp(self):
        self.ns=load(NoIO(),Clock())
        raw=SOURCE.read_bytes();text=raw.decode('utf-8');tree=ast.parse(raw)
        # Exact inverse proof requires no parent source to be fetched or shipped.
        start=text.index('def inspect_canonical_docker(');end=text.index('def path_allowed(',start)
        reverted=text[:start]+text[end:]
        reverted=reverted.replace('DOCKER_CANDIDATES = ("/usr/bin/docker",)\nDOCKER_EXCLUDED_ALIASES = ("/usr/local/bin/docker", "/bin/docker")\n',
          'DOCKER_CANDIDATES = ("/usr/bin/docker", "/usr/local/bin/docker", "/bin/docker")\n',1)
        start=reverted.index('              "docker_scope": {');end=reverted.index('              "limits":',start)
        reverted=reverted[:start]+reverted[end:]
        reverted=reverted.replace('        report["docker_selection"] = inspect_canonical_docker(collector)\n',
          '        for candidate in DOCKER_CANDIDATES:\n            collector.fixed_file(candidate, "docker")\n',1)
        assert len(reverted.encode())==25473
        assert hashlib.sha256(reverted.encode()).hexdigest()=='e2730f5dea6f1a9ed77a95e0d2160a79fd3b572943d2c6f51113dfd81742e940'
        self.tree=tree
    def selection(self,outcome):
        calls=[]
        def fixed_file(candidate,kind):
            self.assertEqual((candidate,kind),('/usr/bin/docker','docker'));calls.append(candidate)
            if isinstance(outcome,BaseException):raise outcome
            return outcome
        result=None
        try:result=self.ns['inspect_canonical_docker'](SimpleNamespace(fixed_file=fixed_file))
        finally:self.assertEqual(calls,['/usr/bin/docker'])
        return result
    def test_canonical_empty_bytes_hash_success(self):
        self.assertEqual(self.selection(b''),dict(attempted_candidate='/usr/bin/docker',selected_candidate='/usr/bin/docker',status='HASH_RECORDED'))
    def test_canonical_missing_has_no_alias_fallback(self):
        self.assertEqual(self.selection(None),dict(attempted_candidate='/usr/bin/docker',selected_candidate=None,status='UNAVAILABLE_NO_FALLBACK'))
    def test_unsafe_canonical_ancestor_still_refuses(self):
        with self.assertRaisesRegex(self.ns['StopCollection'],'ancestor_owner_or_mode'):
            self.selection(self.ns['StopCollection']('ancestor_owner_or_mode'))
    def test_unsafe_canonical_file_still_refuses(self):
        with self.assertRaisesRegex(self.ns['StopCollection'],'file_owner_or_mode'):
            self.selection(self.ns['StopCollection']('file_owner_or_mode'))
    def test_only_canonical_path_allowed_including_link_destination_policy(self):
        allowed=self.ns['path_allowed']
        self.assertTrue(allowed('/usr/bin/docker','docker'))
        for path in ['/usr/local/bin/docker','/bin/docker']:self.assertFalse(allowed(path,'docker'))
        self.assertEqual(self.ns['DOCKER_CANDIDATES'],('/usr/bin/docker',))
    def test_excluded_scope_is_NOT_INSPECTED_without_fallback(self):
        main=next(n for n in self.tree.body if isinstance(n,ast.FunctionDef) and n.name=='main')
        report=next(n.value for n in main.body if isinstance(n,ast.Assign) and any(isinstance(t,ast.Name) and t.id=='report' for t in n.targets))
        scope=next(v for k,v in zip(report.keys,report.values) if isinstance(k,ast.Constant) and k.value=='docker_scope')
        actual=eval(compile(ast.Expression(scope),'actual-declared-canonical-scope','eval'),self.ns)
        self.assertEqual(actual,dict(canonical_candidate='/usr/bin/docker',excluded_aliases=[
          dict(candidate=p,status='NOT_INSPECTED') for p in ['/usr/local/bin/docker','/bin/docker']],fallback_allowed=False,all_aliases_inspected=False))

class SandboxOS:
    """Real POSIX operations restricted to an owned fixture virtual filesystem."""
    path = posixpath
    def __init__(self, root, real_os):
        self.root, self.real, self.fds, self.read_calls = root, real_os, {}, 0
        self.read_hook = None
        self.environ = Values()
        for name in ['O_RDONLY','O_DIRECTORY','O_NOFOLLOW','O_CLOEXEC','O_NONBLOCK']:
            setattr(self, name, getattr(real_os, name))
    def geteuid(self): return self.real.geteuid()
    def mapped(self, path):
        assert path.startswith('/') and '..' not in path.split('/') and '//' not in path
        return self.root / path.lstrip('/')
    def checkfd(self, fd): assert fd in self.fds
    def name(self, name): assert name not in ['', '.', '..'] and '/' not in name
    def lstat(self, path): return self.real.lstat(self.mapped(path))
    def open(self, name, flags, dir_fd=None):
        if dir_fd is None:
            assert name == '/'
            fd = self.real.open(self.root, flags)
            virtual = '/'
        else:
            self.checkfd(dir_fd); self.name(name)
            fd = self.real.open(name, flags, dir_fd=dir_fd)
            virtual = posixpath.join(self.fds[dir_fd], name)
        self.fds[fd] = virtual
        return fd
    def close(self, fd):
        self.checkfd(fd); self.real.close(fd); del self.fds[fd]
    def fstat(self, fd): self.checkfd(fd); return self.real.fstat(fd)
    def stat(self, name, dir_fd, follow_symlinks):
        self.checkfd(dir_fd); self.name(name); assert follow_symlinks is False
        return self.real.stat(name, dir_fd=dir_fd, follow_symlinks=False)
    def readlink(self, name, dir_fd=None):
        if dir_fd is None: return self.real.readlink(self.mapped(name))
        self.checkfd(dir_fd); self.name(name)
        return self.real.readlink(name, dir_fd=dir_fd)
    def scandir(self, fd): self.checkfd(fd); return self.real.scandir(fd)
    def read(self, fd, count):
        self.checkfd(fd); self.read_calls += 1
        data = self.real.read(fd, count)
        if self.read_hook: self.read_hook(fd, data)
        return data

class PosixFixtures(unittest.TestCase):
    def setUp(self):
        # Reached only under separately admitted Linux --posix/--all invocation.
        import os
        import tempfile
        self.real = os
        self.tmp = tempfile.TemporaryDirectory(prefix='ironleaf-metadata-guard-', dir='/tmp')
        self.root = Path(self.tmp.name)
        (self.root/'safe/jdk').mkdir(parents=True)
        self.written = 0
        self.shim = SandboxOS(self.root, os)
        self.ns = load(self.shim, Clock())
        self.ns['JDK_PREFIXES'] = ('/safe/',)
        self.c = self.ns['Collector']()
        self.Stop = self.ns['StopCollection']
    def tearDown(self):
        for fd in list(self.shim.fds): self.shim.close(fd)
        self.root.chmod(0o700)
        self.tmp.cleanup()
    def tiny(self, name, data=b'abcd'):
        self.written += len(data); self.assertLessEqual(self.written, 65536)
        p=self.shim.mapped(name); p.parent.mkdir(parents=True,exist_ok=True); p.write_bytes(data); p.chmod(0o600)
        return p
    def test_symlink_final_escape_refused_before_body_read(self):
        self.tiny('/outside/secret', b'owned-secret-fixture')
        self.real.symlink('/outside/secret', self.root/'safe/jdk/link')
        with self.assertRaisesRegex(self.Stop, 'symlink_destination_outside_policy'):
            self.c.canonical('/safe/jdk/link', 'jdk')
        self.assertEqual(self.shim.read_calls, 0)
    def test_ancestor_symlink_nofollow_is_enforced(self):
        self.tiny('/outside/file')
        self.real.symlink('/outside', self.root/'safe/jdk/link')
        with self.assertRaises(OSError): self.c.open_canonical('/safe/jdk/link/file')
    def test_changed_file_is_refused_by_held_fd_bookend(self):
        p=self.tiny('/safe/jdk/file', b'0123456789abcdef'); self.ns['CHUNK']=4
        def change(_fd,_data):
            self.shim.read_hook=None
            with p.open('ab') as f: f.write(b'!')
            self.written+=1; self.assertLessEqual(self.written,65536)
        self.shim.read_hook=change
        with self.assertRaisesRegex(self.Stop, 'file_bookend_changed'):
            self.c.regular('/safe/jdk/file', self.shim.lstat('/safe/jdk/file'))
        self.assertEqual(self.shim.fds,{})
    def test_writable_file_refused_before_open(self):
        p=self.tiny('/safe/jdk/file'); p.chmod(0o666)
        with self.assertRaisesRegex(self.Stop, 'file_owner_or_mode'):
            self.c.regular('/safe/jdk/file',self.shim.lstat('/safe/jdk/file'))
        self.assertEqual(self.shim.read_calls,0)
    def test_aggregate_read_budget_across_tiny_files(self):
        self.tiny('/safe/jdk/a'); self.tiny('/safe/jdk/b'); self.ns['MAX_READ']=6
        self.c.regular('/safe/jdk/a',self.shim.lstat('/safe/jdk/a'))
        with self.assertRaisesRegex(self.Stop,'aggregate_read_budget'):
            self.c.regular('/safe/jdk/b',self.shim.lstat('/safe/jdk/b'))
        self.assertEqual(self.c.read_bytes,4)
    def test_descendant_symlink_is_metadata_only(self):
        self.tiny('/outside/secret'); self.real.symlink('/outside/secret',self.root/'safe/jdk/link')
        self.c.jdk('/safe/jdk')
        self.assertEqual(self.shim.read_calls,0)
        self.assertEqual(self.c.jdk_records[0]['kind'],'symlink_not_followed')
    def test_relative_depth_is_refused(self):
        (self.root/'safe/jdk/a/b/c').mkdir(parents=True); self.ns['MAX_DEPTH']=3
        with self.assertRaisesRegex(self.Stop,'jdk_relative_depth'): self.c.jdk('/safe/jdk')
        self.assertEqual(self.shim.fds,{})
    def test_entry_budget_stops_tiny_directory(self):
        for name in ['a','b','c']: self.tiny('/safe/jdk/'+name)
        self.ns['MAX_ENTRIES']=4
        with self.assertRaisesRegex(self.Stop,'entry_budget'): self.c.jdk('/safe/jdk')
        self.assertLessEqual(self.c.entries,4)
    def test_real_writable_fixture_root_must_be_refused(self):
        self.root.chmod(0o777); self.tiny('/safe/jdk/file')
        fd=None
        try:
            with self.assertRaises(self.Stop): fd=self.c.open_canonical('/safe/jdk/file')
        finally:
            if fd is not None: self.shim.close(fd)

def main():
    global SOURCE
    args=sys.argv[1:]
    if '--probe-source' in args:
        i=args.index('--probe-source'); SOURCE=Path(args[i+1]); del args[i:i+2]
    if args not in [['--pure'],['--posix'],['--all']]: return 2
    mode=args[0]
    if mode!='--pure' and sys.platform!='linux':
        print(json.dumps(dict(status='POSIX_IO_NOTRUN',reason='Linux required; no pretend pass')))
        return 2
    suite=unittest.TestSuite()
    if mode in ['--pure','--all']:
        suite.addTests(unittest.defaultTestLoader.loadTestsFromTestCase(PureGuards))
        suite.addTests(unittest.defaultTestLoader.loadTestsFromTestCase(CanonicalSelection))
    if mode in ['--posix','--all']:suite.addTests(unittest.defaultTestLoader.loadTestsFromTestCase(PosixFixtures))
    stream=io.StringIO(); result=unittest.TextTestRunner(stream=stream,verbosity=2).run(suite)
    log=stream.getvalue(); assert len(log.encode())<=65536
    print(json.dumps(dict(mode=mode,source_sha256=EXPECTED_SHA256,tests_run=result.testsRun,
        failures=len(result.failures),errors=len(result.errors),skips=len(result.skipped),
        success=result.wasSuccessful(),POSIX_IO='NOTRUN' if mode=='--pure' else 'OWNED_TINY_FIXTURES_ONLY',
        fixture_body_byte_cap=65536,actual_probe_main_run=False,host_software_read=False,
        kernel_alarm_certified=False,log=log)))
    return 0 if result.wasSuccessful() else 1

if __name__=='__main__':raise SystemExit(main())
