"""Linux-only original child fixtures for actual draft run(), not Cargo proof."""
import contextlib
import ctypes
import io
import importlib.util
import os
from pathlib import Path
import signal
import sys
import tempfile
import threading
import time
import unittest

from log_acceptance import InvalidLog, accept
from supervisor_case_gate import check_case_evidence

HERE = Path(__file__).resolve().parent


@unittest.skipUnless(sys.platform == "linux", "requires Linux process/session and pidfd APIs")
class OwnedRunTests(unittest.TestCase):
    def setUp(self):
        if not hasattr(os, "pidfd_open") or not hasattr(signal, "pidfd_send_signal"):
            self.skipTest("pidfd APIs missing")
        libc = ctypes.CDLL(None)
        previous = ctypes.c_int()
        self.assertEqual(libc.prctl(37, ctypes.byref(previous), 0, 0, 0), 0)
        self.assertEqual(libc.prctl(36, 1, 0, 0, 0), 0)
        self.addCleanup(lambda: self.assertEqual(libc.prctl(36, previous.value, 0, 0, 0), 0))
        spec = importlib.util.spec_from_file_location("owned_fixture_supervisor", HERE / "qualify_nativefrontend26a5520.py")
        self.mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.mod)
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.base = Path(self.tmp.name)
        (self.base / "evidence").mkdir()
        self.mod.BASE = self.base
        self.mod.SOURCE = self.base
        self.mod.ENV = dict(os.environ)
        # Only resource sampling is stubbed; actual pidfd/group/pipe run/stop
        # and actual output cap logic execute. No capacity qualification claimed.
        self.mod.sample = lambda: None
        self.mod.headroom = lambda: 1024**3
        self.mod.allocated = lambda _: 0
        self.mod.console_bytes = 0

    def row(self):
        return next(item for item in self.mod.events if item.get("label") == "storage-tests")

    def test_zero_exit_actual_group_eof_and_raw_gate(self):
        script = ("import os; os.write(1,b'IRONLEAF_AB_TEST_LOG_BEGIN_V1\\n'); "
                  "os.write(1,b'     Running tests/shared_alpha_host.rs (/tmp/shared_alpha_host-abcdef01)\\n"
                  "running 1 test\\ntest fresh_case ... ok\\ntest result: ok. 1 passed; 0 failed; "
                  "0 ignored; 0 measured; 0 filtered out; finished in 0.00s\\n'); "
                  "os.write(1,b'IRONLEAF_AB_TEST_LOG_END_V1 exit=0\\n')")
        self.mod.run("storage-tests", [sys.executable, "-I", "-S", "-B", "-c", script], 10)
        row = self.row()
        self.assertTrue(row["stop_confirmed"])
        self.assertEqual(row["reader_eof"], {"stdout": True, "stderr": True})
        result = check_case_evidence(self.base / "evidence/storage-tests.stdout.log", row,
                                     {"shared_alpha_host": ["fresh_case"]})
        self.assertEqual(result, {"shared_alpha_host": 1})

    def test_batched_adapter_owned_group_and_raw_gate(self):
        import json
        from batch_gate import accept_batches
        from supervisor_case_gate import phase_bytes
        manifest = json.loads((HERE / "batches.json").read_text())
        fake = self.base / "fake-cargo"
        fake.write_text("#!" + sys.executable + "\n" + """import json,sys
rows=json.loads(%r)
args=sys.argv[1:]
for b in rows:
    target=b['target']
    if args[2]==b['package'] and args[3:3+len(target)]==target and (not b['filter'] or b['filter'] in args):
        if not b['filter'] and any(x in args for x in ('shared_fresh_initializer::tests::','shared_alpha_owner::bundle_integration_tests::')): continue
        kind='unittests src/lib.rs' if target==['--lib'] else 'tests/'+target[1]+'.rs'
        print('     Running '+kind+' (/tmp/deps/'+b['exe']+'-abc123)')
        print('running '+str(len(b['cases']))+' tests')
        for name in b['cases']: print('test '+name+' ... ok')
        print('test result: ok. '+str(len(b['cases']))+' passed; 0 failed; 0 ignored; 0 measured; '+('2' if b['filter'] else '0')+' filtered out; finished in 0.00s')
        sys.exit(0)
sys.exit(71)
""" % json.dumps(manifest['batches']), encoding="utf8")
        fake.chmod(0o700)
        self.mod.run("storage-tests", [sys.executable, "-I", "-S", "-B", str(HERE / "batch_adapter.py"), str(fake)], 20)
        raw = phase_bytes(self.base / "evidence/storage-tests.stdout.log", self.row(), "storage-tests", "stdout")
        self.assertEqual(accept_batches(raw, manifest['batches']), 45)

    def test_focused_list_overflow_stops_owned_group(self):
        fake = self.base / "overflow-cargo"
        fake.write_text("#!" + sys.executable + "\n" + "import os,signal,time\nsignal.signal(signal.SIGPIPE,signal.SIG_IGN)\ntry:\n while True: os.write(1,b'x'*65536)\nexcept BrokenPipeError:\n time.sleep(60)\n", encoding="utf8")
        fake.chmod(0o700)
        # Keep the expected child diagnostic out of unittest's own one-line
        # progress stream while still checking the real supervisor output.
        captured = io.BytesIO()
        stderr = io.TextIOWrapper(captured, encoding="utf8", write_through=True)
        with contextlib.redirect_stderr(stderr), self.assertRaises(RuntimeError):
            self.mod.run("storage-tests", [sys.executable, "-I", "-S", "-B", str(HERE / "focused_adapter.py"), str(fake)], 20)
        diagnostic = captured.getvalue()
        self.assertIn(b"IRONLEAF_FOCUSED_DISCOVERY_FAILURE class=overflow", diagnostic)
        self.assertEqual(diagnostic, (self.base / "evidence/storage-tests.stderr.log").read_bytes())
        row = self.row()
        self.assertTrue(row.get("stop_confirmed"))
        self.assertEqual(row["reader_eof"], {"stdout": True, "stderr": True})
        self.assertLess((self.base / "evidence/storage-tests.stdout.log").stat().st_size, 4096)

    def test_shared_console_cap_fails_and_group_stops(self):
        self.mod.console_bytes = 30 * self.mod.MIB - 1
        with self.assertRaises(RuntimeError):
            self.mod.run("storage-tests", [sys.executable, "-I", "-S", "-B", "-c",
                                           "import os; os.write(1,b'overflow')"], 10)
        row = self.row()
        self.assertTrue(row.get("stop_confirmed"))
        self.assertIn("primary_failure", row)

    def test_late_owned_writer_after_marker_is_rejected(self):
        release = self.base / "release"
        log = self.base / "evidence/storage-tests.stdout.log"
        test_block = (b"     Running tests/shared_alpha_host.rs (/tmp/shared_alpha_host-abcdef01)\n"
                      b"running 1 test\ntest fresh_case ... ok\ntest result: ok. 1 passed; 0 failed; "
                      b"0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n")
        child = ("import os,time,sys; os.write(1,bytes.fromhex(sys.argv[2])); pid=os.fork(); "
                 "exec(\"while not os.path.exists(sys.argv[1]): time.sleep(.01)\\n"
                 "os.write(1,b'late\\\\n')\\nos._exit(0)\") if pid == 0 else None")
        failures = []
        def release_after_marker():
            deadline = time.monotonic() + 8
            while time.monotonic() < deadline:
                if log.exists() and b"IRONLEAF_AB_TEST_LOG_END_V1 exit=0\n" in log.read_bytes():
                    prefix = log.read_bytes()
                    try:
                        accept(prefix, {"shared_alpha_host": ["fresh_case"]})
                    except Exception as error:
                        failures.append("prefix did not pass: " + repr(error))
                    release.write_bytes(b"go")
                    return
                time.sleep(.01)
            failures.append("marker not observed")
        watcher = threading.Thread(target=release_after_marker, daemon=True)
        watcher.start()
        command = [sys.executable, "-I", "-S", "-B", str(HERE / "cargo_adapter.py"),
                   sys.executable, "-I", "-S", "-B", "-c", child, str(release), test_block.hex()]
        try:
            self.mod.run("storage-tests", command, 10)
        finally:
            watcher.join(timeout=9)
        self.assertFalse(failures)
        row = self.row()
        self.assertTrue(row["stop_confirmed"])
        self.assertEqual(row["reader_eof"], {"stdout": True, "stderr": True})
        with self.assertRaises(InvalidLog):
            check_case_evidence(log, row, {"shared_alpha_host": ["fresh_case"]})


if __name__ == "__main__":
    unittest.main()
