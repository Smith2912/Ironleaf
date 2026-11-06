import hashlib
import os
import signal
import subprocess
import sys
import tempfile
import unittest

from cargo_adapter import BEGIN, END
from log_acceptance import MAX_BYTES, InvalidLog, accept
from supervisor_case_gate import check_case_evidence
from pathlib import Path
ADAPTER = str(Path(__file__).with_name("cargo_adapter.py").resolve())


def block(exe=b"shared_alpha_host", case=b"fresh_case", count=b"1"):
    return (b"     Running tests/shared_alpha_host.rs (/tmp/target/debug/deps/" + exe +
            b"-abcdef01)\n\nrunning " + count + b" test\ntest " + case +
            b" ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n")


def frame(body):
    return BEGIN + body + END + b"0\n"


class ParserTests(unittest.TestCase):
    def test_positive_and_fragment_reassembly(self):
        raw = frame(block())
        fragments = [raw[i:i+3] for i in range(0, len(raw), 3)]
        self.assertEqual(accept(b"".join(fragments), {"shared_alpha_host": {"fresh_case"}}), {"shared_alpha_host": 1})

    def test_invalid_cases(self):
        raw = frame(block())
        variants = [raw[:-1], raw.replace(b"fresh_case", b"other"),
                    frame(block() + block()), raw.replace(b"... ok", b"... ignored"),
                    raw.replace(b"1 passed", b"0 passed"), raw.replace(b"0 ignored", b"1 ignored"),
                    raw.replace(b"running 1 test", b"running 0 tests"),
                    raw.replace(b"shared_alpha_host-abcdef01", b"other-abcdef01"),
                    raw.replace(b"test result:", b"bad result:"),
                    raw.replace(b"0 filtered out", b"1 filtered out"),
                    raw.replace(END + b"0\n", END + b"1\n"),
                    raw.replace(b"test fresh_case ... ok\n", b"test fresh_case ... ok\ntest fresh_case ... ok\n")]
        for item in variants:
            with self.subTest(sha=hashlib.sha256(item).hexdigest()[:8]):
                with self.assertRaises(InvalidLog):
                    accept(item, {"shared_alpha_host": {"fresh_case"}})

    def test_bound(self):
        with self.assertRaises(InvalidLog):
            accept(b"x" * (MAX_BYTES + 1), {"x": {"y"}})

    def test_ambiguous_header(self):
        raw = frame(block().replace(b"\nrunning 1", b"\n     Running tests/other.rs (/tmp/other-abcdef01)\nrunning 1"))
        with self.assertRaises(InvalidLog):
            accept(raw, {"shared_alpha_host": {"fresh_case"}})

    def test_unrequired_failed_case_with_false_summary(self):
        raw = frame(block().replace(b"running 1 test", b"running 2 tests")
                    .replace(b"test fresh_case ... ok\n", b"test fresh_case ... ok\ntest other ... FAILED\n")
                    .replace(b"1 passed", b"2 passed"))
        with self.assertRaises(InvalidLog):
            accept(raw, {"shared_alpha_host": {"fresh_case"}})

    def test_doc_test_path_and_line(self):
        raw = frame(block() + b"   Doc-tests sample\n\nrunning 1 test\ntest src/lib.rs - item (line 4) ... ok\n"
                    b"test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n")
        self.assertEqual(accept(raw, {"shared_alpha_host": {"fresh_case"}}), {"shared_alpha_host": 1})

    def test_unrequired_contradictory_summary(self):
        raw = frame(block() + b"   Doc-tests sample\nrunning 0 tests\n"
                    b"test result: FAILED. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n")
        with self.assertRaises(InvalidLog):
            accept(raw, {"shared_alpha_host": {"fresh_case"}})

    def test_duplicate_and_malformed_required_manifest(self):
        for required in ({"shared_alpha_host": ["fresh_case", "fresh_case"]},
                         {"shared_alpha_host": [""]}, {"bad/name": ["fresh_case"]},
                         {"shared_alpha_host": "fresh_case"}):
            with self.subTest(required=required), self.assertRaises(InvalidLog):
                accept(frame(block()), required)


class AdapterTests(unittest.TestCase):
    def run_child(self, source):
        return subprocess.run([sys.executable, "-B", ADAPTER, sys.executable, "-c", source],
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=10)

    def test_merged_writes_and_eof(self):
        p = self.run_child("import os; os.write(2,b'abc'); os.write(1,b'def')")
        self.assertEqual((p.returncode, p.stdout, p.stderr), (0, BEGIN + b"abcdef" + END + b"0\n", b""))

    def test_failure_has_no_success_frame(self):
        p = self.run_child("import sys; sys.exit(7)")
        self.assertEqual(p.returncode, 7)
        self.assertNotIn(END, p.stdout)

    def test_no_program(self):
        p = subprocess.run([sys.executable, "-B", ADAPTER], stdout=subprocess.PIPE, timeout=10)
        self.assertEqual(p.returncode, 64)

    def test_missing_executable_does_not_emit_success(self):
        p = subprocess.run([sys.executable, "-B", ADAPTER, "ironleaf-definitely-not-a-command"],
                           stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=10)
        self.assertNotEqual(p.returncode, 0)
        self.assertTrue(p.stdout.startswith(BEGIN))
        self.assertNotIn(END, p.stdout)

    @unittest.skipUnless(os.name == "posix", "POSIX signal transport")
    def test_signal_requires_external_group_cleanup(self):
        p = subprocess.Popen([sys.executable, "-B", ADAPTER, sys.executable, "-u", "-c",
                              "import time; print('ready',flush=True); time.sleep(20)"],
                             stdout=subprocess.PIPE, stderr=subprocess.PIPE, start_new_session=True)
        try:
            self.assertEqual(p.stdout.readline(), BEGIN)
            self.assertEqual(p.stdout.readline(), b"ready\n")
            p.send_signal(signal.SIGTERM)
            self.assertEqual(p.wait(timeout=5), 128 + signal.SIGTERM)
            os.killpg(p.pid, signal.SIGTERM)
            stdout, _ = p.communicate(timeout=5)
            self.assertNotIn(END, stdout)
        finally:
            try:
                os.killpg(p.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            p.communicate()


class SupervisorGateTests(unittest.TestCase):
    def test_exact_bytes_and_closure_are_required(self):
        raw = frame(block())
        record = {"label": "storage-tests", "exit": 0, "stop_confirmed": True,
                  "reader_eof": {"stdout": True, "stderr": True}, "readers_closed": True,
                  "outputs_closed": True, "logs": {"stdout": {"bytes": len(raw),
                  "sha256": hashlib.sha256(raw).hexdigest()}}}
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / "raw.log"
            path.write_bytes(raw)
            self.assertEqual(check_case_evidence(path, record, {"shared_alpha_host": ["fresh_case"]}),
                             {"shared_alpha_host": 1})
            for field in ("stop_confirmed", "readers_closed", "outputs_closed"):
                changed = dict(record, **{field: False})
                with self.subTest(field=field), self.assertRaises(InvalidLog):
                    check_case_evidence(path, changed, {"shared_alpha_host": ["fresh_case"]})
            changed = dict(record, reader_eof={"stdout": True, "stderr": False})
            with self.assertRaises(InvalidLog):
                check_case_evidence(path, changed, {"shared_alpha_host": ["fresh_case"]})
            path.write_bytes(raw + b"late")
            with self.assertRaises(InvalidLog):
                check_case_evidence(path, record, {"shared_alpha_host": ["fresh_case"]})
            path.write_bytes(raw.replace(b"fresh_case", b"other_case"))
            with self.assertRaises(InvalidLog):
                check_case_evidence(path, record, {"shared_alpha_host": ["fresh_case"]})

    @unittest.skipUnless(os.name == "posix", "POSIX inherited pipe")
    def test_late_descendant_output_after_end_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            release = os.path.join(directory, "release")
            source = ("import os,time,sys; p=os.fork(); "
                      "exec(\"while not os.path.exists(sys.argv[1]): time.sleep(.01)\\n"
                      "os.write(1,b'late\\\\n')\\nos._exit(0)\") if p == 0 else None")
            p = subprocess.Popen([sys.executable, "-B", ADAPTER, sys.executable, "-c", source, release],
                                 stdout=subprocess.PIPE, stderr=subprocess.PIPE, start_new_session=True)
            try:
                self.assertEqual(p.stdout.readline(), BEGIN)
                self.assertEqual(p.stdout.readline(), END + b"0\n")
                with open(release, "xb"):
                    pass
                tail, _ = p.communicate(timeout=5)
                raw = BEGIN + END + b"0\n" + tail
                self.assertEqual(tail, b"late\n")
                with self.assertRaises(InvalidLog):
                    accept(raw, {"shared_alpha_host": {"fresh_case"}})
            finally:
                try:
                    os.killpg(p.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                p.communicate()


if __name__ == "__main__":
    unittest.main()
