"""Actual bounded settlement logic around synthetic failures; no Rust or network."""
import ast
import contextlib
import ctypes
import hashlib
import io
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from types import SimpleNamespace
import unittest
from unittest import mock

from receipt_logic import EXPECTED_PHASES, EXPECTED_SOURCE, EXPECTED_TREE, encode_settlement, inventory_digest, parse_settlement, work_phase_deadline

HERE = Path(__file__).resolve().parent


class OsProxy:
    def __init__(self, environ):
        self.environ = environ
        self.WNOWAIT = 1

    def __getattr__(self, name):
        if name == "waitid":
            return lambda *args: None
        if name == "pidfd_open":
            return lambda *args: os.open(os.devnull, os.O_RDONLY)
        return getattr(os, name)


class SettlementRegression(unittest.TestCase):
    def test_split_native_phase_order_is_required(self):
        self.assertEqual(EXPECTED_PHASES, ('supervision-models', 'jdk25-version', 'jdk25-helper-compile', 'bootstrap', 'integration-default-check', 'integration-renderer-check', 'host-default-check', 'host-shared-check', 'affected-tests', 'host-storage-tests', 'cipher-default-lib-tests', 'auth-default-lib-tests', 'affected-clippy', 'affected-format', 'auth-clippy', 'auth-format', 'cipher-clippy', 'cipher-format', 'full-workspace-tests', 'full-workspace-doctests', 'full-renderer-tests', 'full-workspace-clippy', 'full-workspace-format', 'full-workspace-release-build', 'native-build', 'native-install', 'native-typecheck', 'native-storage-tests', 'native-fixed-fixture', 'native-fixed-workload', 'entry-native-release-build', 'strict-native-feature-clippy'))

    def test_pinned_source_inventory_census_matches_bookend(self):
        manifest = json.loads((HERE / "source_inventory.json").read_text())
        paths = [entry["path"] for entry in manifest["entries"]]
        self.assertEqual(len(paths), 1515)
        self.assertEqual(manifest["source"], EXPECTED_SOURCE)
        self.assertEqual(manifest["tree"], EXPECTED_TREE)
        self.assertEqual(len(paths), len(set(paths)))
        tree = ast.parse((HERE / "qualify_nativefrontend26a5520.py").read_text())
        tables = [ast.literal_eval(n.value) for n in tree.body if isinstance(n, ast.Assign) and any(isinstance(t, ast.Name) and t.id == "FILES" for t in n.targets)]
        self.assertEqual(len(tables), 1)
        self.assertEqual(len(tables[0]), 86)
        inventory = {entry["path"]:entry["sha256"] for entry in manifest["entries"]}
        # The consumed 9032 candidate pin must never qualify this repaired source.
        self.assertNotEqual(tables[0]["crates/ironleaf-integration/src/shared_association.rs"], '99e31276d2f88e1c4482df91b308eb13c0c124ecd21d40ccccf6b8551dcfdc1d')
        # The consumed e08 test pin must not qualify the lexical-scope lint repair.
        self.assertNotEqual(tables[0]["crates/ironleaf-integration/src/shared_live_ground_tests.rs"], 'ff331434caec04320307b06fa44892786fbaf174b637cfd7b010dbb541d292ea')
        for path in ("scratch/auth-admission-candidate/Cargo.toml", "scratch/auth-admission-candidate/Cargo.lock"):
            self.assertIn(path, tables[0])
        bootstrap = (HERE / "bootstrap_storage693886.sh").read_text()
        self.assertIn('"$tool/cargo" fetch --locked --manifest-path "$SOURCE_DIR/scratch/auth-admission-candidate/Cargo.toml"', bootstrap)
        for path, digest in tables[0].items():
            self.assertEqual(digest, inventory[path], path)
        bookend = next(n for n in tree.body if isinstance(n, ast.FunctionDef) and n.name == "bookend")
        checks = [n for n in ast.walk(bookend) if isinstance(n, ast.Call) and isinstance(n.func, ast.Name) and n.func.id == "require" and len(n.args) > 1 and isinstance(n.args[1], ast.Constant) and n.args[1].value == "source inventory count/duplicates"]
        self.assertEqual(len(checks), 1)
        self.assertEqual(ast.literal_eval(checks[0].args[0].comparators[-1]), len(paths))

    @staticmethod
    def phase(label, code=0):
        return {"label": label, "exit": code, "stop_confirmed": True,
                "reader_eof": {"stdout": True, "stderr": True},
                "readers_closed": True, "outputs_closed": True}

    def test_actual_typecheck_uses_verified_source_manifest_with_owned_cwd(self):
        tree = ast.parse((HERE / "qualify_nativefrontend26a5520.py").read_text(encoding="utf8"))
        selected = [n for n in tree.body if isinstance(n, ast.FunctionDef) and
                    n.name in {"require", "error_details", "emit_result", "sanitize_build_environment", "main"}]
        with tempfile.TemporaryDirectory() as tmp:
            temp = Path(tmp)
            source = temp / "source"
            runner = temp / "runner"
            source.mkdir(); runner.mkdir()
            environ = dict(os.environ, SOURCE_DIR=str(source), RUNNER_TEMP=str(runner))
            env = dict(environ); events = []
            namespace = {"__file__": str(HERE / "qualify_nativefrontend26a5520.py"),
                         "os": OsProxy(environ), "sys": SimpleNamespace(platform="linux", executable=sys.executable),
                         "signal": SimpleNamespace(SIGCHLD=1, SIG_IGN=2, getsignal=lambda _: 0,
                                                   pidfd_send_signal=lambda *args: None),
                         "ctypes": SimpleNamespace(CDLL=lambda _: SimpleNamespace(prctl=lambda *args: 0)),
                         "Path": Path, "stat": __import__("stat"), "hashlib": hashlib, "json": json, "time": time,
                         "shutil": SimpleNamespace(which=lambda _: "synthetic-rustup"),
                         "canonical": __import__("receipt_logic").canonical,
                         "encode_settlement": encode_settlement, "inventory_digest": inventory_digest,
                         "START": time.monotonic(), "MIB": 1024**2, "COMMIT": EXPECTED_SOURCE, "TREE": EXPECTED_TREE,
                         "FILES": {}, "TESTS": (), "ENV": env, "events": events,
                         "console_bytes": 0, "phase": "initialization", "result_emitted": False,
                         "qualification_passed": False, "bookend": lambda: {"file": "c" * 40},
                         "sample": lambda: None, "check_mock_evidence": lambda *_: None, "phase_bytes": lambda *_: b"synthetic", "accept_focused": lambda *_, **kw: None,
                         "accept_full_suite": lambda *_, **kw: {"passed": 1, "ignored": []}, "work_phase_deadline": work_phase_deadline}
            namespace.update(CIPHER_REQUIRED_CASES=("synthetic-cipher",), AUTH_REQUIRED_CASES=("synthetic-auth",),
                cases_manifest=lambda: {"cases": [{"domain": "fixture"}, {"domain": "workload"}], "entry": {}},
                seal_provider=lambda _: {"synthetic": True}, check_provider=lambda _: {"synthetic": True},
                emit_raw=lambda *_: None, accept_scratch_suite=lambda *_: {"passed": 1, "ignored": []},
                accept_native_domain=lambda raw, rows, *_: {"processes": [[1 if rows[0]["domain"] == "fixture" else 2, "synthetic"]]},
                accept_native_entry=lambda *_: {"launched": False})
            seen = []; commands = []
            def run(label, argv, seconds, cwd=None, absolute_deadline=None):
                commands.append((label, argv, cwd, env.get("RUSTFLAGS")))
                if label == "native-typecheck":
                    seen.append((argv, cwd))
                if label == "strict-native-feature-clippy":
                    events.append(self.phase(label, 23))
                    namespace["phase"] = label + ":running"
                    raise RuntimeError("stopped after observing final strict Clippy")
                events.append(self.phase(label))
            namespace.update(java_syntax=SimpleNamespace(
                prepare=lambda env, base: {"env": dict(env), "version_argv": ["synthetic-javac", "--version"], "compile_argv": ["synthetic-javac", "compile"]},
                closed_logs=lambda *_: {"stdout": b"javac 25\n", "stderr": b""}, accept_version=lambda *_: "javac 25",
                finish=lambda _: {"cleanup": {"leftovers": False}}, cleanup=lambda _: {"leftovers": False}),
                java_console_bytes=0, java_plan=None)
            namespace["run"] = run
            exec(compile(ast.Module(body=selected, type_ignores=[]), "selected-actual-helper", "exec"), namespace)
            captured = io.StringIO()
            with contextlib.redirect_stdout(captured), self.assertRaisesRegex(RuntimeError, "observing final strict"):
                namespace["main"]()
            self.assertEqual([row[0] for row in commands], list(EXPECTED_PHASES))
            parsed = parse_settlement(captured.getvalue().splitlines())
            self.assertEqual(parsed["status"], "FAIL")
            self.assertEqual(parsed["phases"][-1]["label"], "strict-native-feature-clippy")
            self.assertEqual(parsed["phases"][-1]["exit"], 23)
            self.assertFalse(namespace["qualification_passed"])
            by_label = {row[0]:row for row in commands}
            for label in ('native-typecheck','strict-native-feature-clippy'):
                argv=by_label[label][1]
                self.assertIn('--lib',argv);self.assertIn('--bins',argv)
                self.assertEqual(argv[argv.index('--features')+1],'native-http,guarded-launch,outer-controller')
                self.assertNotIn('--all-features',argv)

            for label in ("integration-default-check", "integration-renderer-check", "host-default-check", "host-shared-check", "affected-clippy", "native-typecheck"):
                argv = by_label[label][1]
                self.assertEqual(argv[argv.index("--manifest-path")+1], str(source / "Cargo.toml"))
                self.assertTrue(all(flag in argv for flag in ("--locked", "--offline", "-j1")))
            for label, expected in (("affected-clippy", ["ironleaf-integration", "ironleaf-host"]), ("affected-format", ["ironleaf-integration", "ironleaf-host", "ironleaf-playtest-host"])):
                argv = by_label[label][1]
                self.assertEqual([argv[i+1] for i,v in enumerate(argv) if v == "-p"], expected)
            for label in ("integration-default-check", "host-default-check", "auth-clippy"):
                self.assertNotIn("--features", by_label[label][1])
            for label, expected in (("integration-renderer-check", "shared-snapshot-renderer"), ("host-shared-check", "shared-play"), ("affected-clippy", "ironleaf-integration/shared-snapshot-renderer,ironleaf-host/shared-play")):
                argv = by_label[label][1]
                self.assertEqual(argv[argv.index("--features")+1], expected)
            for label in ("auth-clippy", "auth-format"):
                argv = by_label[label][1]
                self.assertEqual(argv[argv.index("--manifest-path")+1], str(source / "scratch/auth-admission-candidate/Cargo.toml"))
                self.assertEqual(by_label[label][3], "-Dwarnings")
            self.assertTrue(all(flag in by_label["auth-clippy"][1] for flag in ("--locked", "--offline", "-j1")))
            self.assertEqual(by_label["auth-clippy"][1][-3:], ["--", "-D", "warnings"])
            self.assertEqual(by_label["auth-format"][1][-2:], ["--", "--check"])
            self.assertEqual(by_label["affected-clippy"][1][-3:], ["--", "-D", "warnings"])
            self.assertEqual(by_label["affected-clippy"][3], "-Dwarnings")
            self.assertNotIn("-Dwarnings", by_label["native-typecheck"][3])
            self.assertEqual(by_label["affected-format"][1][-2:], ["--", "--check"])
            full_labels = ("full-workspace-tests", "full-workspace-doctests", "full-renderer-tests", "full-workspace-clippy", "full-workspace-format", "full-workspace-release-build")
            for label in full_labels:
                argv = by_label[label][1]
                self.assertEqual(argv[argv.index("--manifest-path")+1], str(source / "Cargo.toml"))
                self.assertEqual(by_label[label][3], "-Dwarnings")
                self.assertNotIn("--all-features", argv)
                self.assertNotIn("--ignored", argv)
                self.assertNotIn("--include-ignored", argv)
                if label != "full-workspace-format":
                    self.assertTrue(all(flag in argv for flag in ("--locked", "--offline", "-j1")))
            self.assertTrue(all(flag in by_label["full-workspace-tests"][1] for flag in ("--workspace", "--all-targets")))
            self.assertIn("--doc", by_label["full-workspace-doctests"][1])
            self.assertNotIn("--all-targets", by_label["full-workspace-doctests"][1])
            self.assertIn("shared-snapshot-renderer", by_label["full-renderer-tests"][1])
            for label in ("full-workspace-tests", "full-workspace-doctests", "full-workspace-clippy", "full-workspace-release-build"):
                self.assertIn("--workspace", by_label[label][1])
                self.assertNotIn("--features", by_label[label][1])
            self.assertEqual(by_label["full-workspace-clippy"][1][-3:], ["--", "-D", "warnings"])
            self.assertEqual(by_label["full-workspace-format"][1][-3:], ["--all", "--", "--check"])
            self.assertIn("--release", by_label["full-workspace-release-build"][1])
            self.assertEqual(len(seen), 1)
            argv, cwd = seen[0]
            self.assertEqual(argv[1:], ["check", "--manifest-path", str(source / "Cargo.toml"),
                "-p", "ironleaf-playtest-host", "--lib", "--bins", "--features", "native-http,guarded-launch,outer-controller", "--locked", "--offline", "-j1"])
            self.assertEqual(cwd, runner / "ironleaf-m2-fresh-cefb0a")
            self.assertNotEqual(cwd, source)
            native = by_label["native-storage-tests"]
            self.assertEqual(native[1][-1], "native-storage-v1")
            self.assertEqual(native[1][1:4], ["-I", "-S", "-B"])
            self.assertNotIn("-Dwarnings", native[3])
            strict = by_label["strict-native-feature-clippy"]
            self.assertEqual(strict[1][1:], ["clippy", "--manifest-path", str(source / "Cargo.toml"), "-p", "ironleaf-playtest-host", "--lib", "--bins", "--tests", "--features", "native-http,guarded-launch,outer-controller", "--locked", "--offline", "-j1", "--", "-D", "warnings"])
            self.assertNotIn("-Dwarnings", strict[3])
            self.assertEqual(commands[-1][0], "strict-native-feature-clippy")

    def test_real_nonzero_child_finalizes_actual_main_failure_path(self):
        """Real child failure; Linux admission/process supervision is explicitly mocked."""
        tree = ast.parse((HERE / "qualify_nativefrontend26a5520.py").read_text(encoding="utf8"))
        selected = [n for n in tree.body if isinstance(n, ast.FunctionDef) and
                    n.name in {"require", "error_details", "emit_java_evidence", "emit_result", "sanitize_build_environment", "main"}]
        self.assertEqual({n.name for n in selected}, {"require", "error_details", "emit_java_evidence", "emit_result", "sanitize_build_environment", "main"})
        with tempfile.TemporaryDirectory() as tmp:
            environ = dict(os.environ, SOURCE_DIR=tmp, RUNNER_TEMP=tmp)
            env = dict(environ)
            events = []
            namespace = {"__file__": str(HERE / "qualify_nativefrontend26a5520.py"),
                         "os": OsProxy(environ), "sys": SimpleNamespace(platform="linux", executable=sys.executable),
                         "signal": SimpleNamespace(SIGCHLD=1, SIG_IGN=2, getsignal=lambda _: 0,
                                                   pidfd_send_signal=lambda *args: None),
                         "ctypes": SimpleNamespace(CDLL=lambda _: SimpleNamespace(prctl=lambda *args: 0)),
                         "Path": Path, "hashlib": hashlib, "json": json, "time": __import__("time"),
                         "shutil": SimpleNamespace(which=lambda _: "synthetic-rustup"),
                         "canonical": __import__("receipt_logic").canonical,
                         "encode_settlement": encode_settlement, "inventory_digest": inventory_digest,
                         "START": __import__("time").monotonic(), "MIB": 1024**2, "COMMIT": EXPECTED_SOURCE, "TREE": EXPECTED_TREE,
                         "FILES": {}, "TESTS": (), "ENV": env, "events": events,
                         "console_bytes": 0, "phase": "initialization", "result_emitted": False,
                         "qualification_passed": False, "bookend": lambda: {"file": "c" * 40},
                         "sample": lambda: None, "check_mock_evidence": lambda *_: None, "phase_bytes": lambda *_: b"synthetic", "accept_focused": lambda *_, **kw: None,
                         "accept_full_suite": lambda *_, **kw: {"passed": 1, "ignored": []}, "work_phase_deadline": work_phase_deadline}

            def run(label, argv, seconds, cwd=None, absolute_deadline=None):
                if label in ("supervision-models", "jdk25-version", "jdk25-helper-compile", "bootstrap"):
                    events.append(self.phase(label))
                    return ""
                self.assertEqual(label, "integration-default-check")
                child = subprocess.run([sys.executable, "-I", "-S", "-B", "-c", "raise SystemExit(23)"],
                                       stdout=subprocess.PIPE, stderr=subprocess.PIPE, check=False)
                events.append(dict(self.phase(label, child.returncode), primary_failure={"type": "RuntimeError"}))
                namespace["phase"] = label + ":running"
                raise RuntimeError("real nonzero synthetic child")

            namespace.update(java_syntax=SimpleNamespace(
                prepare=lambda env, base: {"env": dict(env), "version_argv": ["synthetic-javac", "--version"], "compile_argv": ["synthetic-javac", "compile"]},
                closed_logs=lambda *_: {"stdout": b"javac 25\n", "stderr": b""}, accept_version=lambda *_: "javac 25",
                finish=lambda _: {"cleanup": {"leftovers": False}}, cleanup=lambda _: {"leftovers": False}),
                java_console_bytes=0, java_plan=None)
            namespace["run"] = run
            exec(compile(ast.Module(body=selected, type_ignores=[]), "selected-actual-helper", "exec"), namespace)
            captured = io.StringIO()
            with contextlib.redirect_stdout(captured), self.assertRaisesRegex(RuntimeError, "real nonzero"):
                namespace["main"]()
            lines = captured.getvalue().splitlines()
            parsed = parse_settlement(lines)
            self.assertEqual(parsed["status"], "FAIL")
            self.assertEqual([row["label"] for row in parsed["phases"]],
                             ["supervision-models", "jdk25-version", "jdk25-helper-compile", "bootstrap", "integration-default-check"])
            self.assertEqual(parsed["phases"][-1]["exit"], 23)
            self.assertIs(parsed["phases"][-1]["stop_confirmed"], True)
            self.assertIs(parsed["final"]["source_bookend_passed"], True)
            self.assertEqual(parsed["final"]["source_before_sha256"], parsed["final"]["source_after_sha256"])
            self.assertFalse(namespace["qualification_passed"])
            self.assertTrue(all(len(line.encode("ascii")) <= 4096 for line in lines))

    def test_incomplete_duplicated_and_reordered_settlement_is_unknown(self):
        record = {"status": "FAIL", "source": EXPECTED_SOURCE, "tree": EXPECTED_TREE,
                  "source_before_sha256": "c" * 64, "source_after_sha256": "c" * 64,
                  "source_before_count": 1, "source_after_count": 1, "source_bookend_passed": True,
                  "events": [self.phase(label) for label in EXPECTED_PHASES[:3]] + [self.phase("bootstrap", 23)]}
        lines = encode_settlement(record, "d" * 64, True)
        self.assertEqual(parse_settlement(lines)["status"], "FAIL")
        for malformed in (lines[:-1], lines[1:], [lines[1], lines[0], lines[2]],
                          [lines[0], lines[0], lines[1], lines[2]], lines + [lines[-1]],
                          [lines[0], lines[1], lines[2][:-1]], [lines[0], lines[2]]):
            self.assertEqual(parse_settlement(malformed)["status"], "UNKNOWN")

    def test_success_requires_every_phase_and_matching_source_bookends(self):
        record = {"status": "PASS", "source": EXPECTED_SOURCE, "tree": EXPECTED_TREE,
                  "source_before_sha256": "c" * 64, "source_after_sha256": "c" * 64,
                  "source_before_count": 1515, "source_after_count": 1515, "source_bookend_passed": True,
                  "events": [self.phase(label) for label in EXPECTED_PHASES]}
        lines = encode_settlement(record, "d" * 64, True)
        self.assertEqual(parse_settlement(lines)["status"], "PASS")
        wrong_count = dict(record, source_before_count=1484, source_after_count=1484)
        self.assertEqual(parse_settlement(encode_settlement(wrong_count, "d" * 64, True))["status"], "UNKNOWN")
        changed = dict(record, source_after_sha256="e" * 64)
        self.assertEqual(parse_settlement(encode_settlement(changed, "d" * 64, True))["status"], "UNKNOWN")
        incomplete = dict(record, events=record["events"][:-1])
        self.assertEqual(parse_settlement(encode_settlement(incomplete, "d" * 64, True))["status"], "UNKNOWN")
        for label in EXPECTED_PHASES:
            if label.startswith("full-"):
                omitted = dict(record, events=[row for row in record["events"] if row["label"] != label])
                self.assertEqual(parse_settlement(encode_settlement(omitted, "d" * 64, True))["status"], "UNKNOWN")
        contradictory = dict(record, failure={"type": "RuntimeError", "phase": "test", "message": "failed"})
        self.assertEqual(parse_settlement(encode_settlement(contradictory, "d" * 64, True))["status"], "UNKNOWN")
        output_error = dict(record, events=[*record["events"][:-1], dict(record["events"][-1], log_finalization_failure={"type": "OSError"})])
        self.assertEqual(parse_settlement(encode_settlement(output_error, "d" * 64, True))["status"], "UNKNOWN")

    def test_full_suite_rejects_empty_filtered_ignored_and_runtime_doctests(self):
        from log_acceptance import accept_full_suite, InvalidLog, FULL_IGNORED
        def block(names, ignored=(), filtered=0):
            lines = [f"running {len(names)+len(ignored)} tests"]
            lines += [f"test {name} ... ok" for name in names]
            lines += [f"test {name} ... ignored, retained allocation hold" for name in ignored]
            lines += [f"test result: ok. {len(names)} passed; 0 failed; {len(ignored)} ignored; 0 measured; {filtered} filtered out; finished in 0.00s"]
            return ("\n".join(lines)+"\n").encode()
        good = block(["a", "b"], sorted(FULL_IGNORED))
        self.assertEqual(accept_full_suite(good)["passed"], 2)
        self.assertEqual(accept_full_suite(good)["ignored"], sorted(FULL_IGNORED))
        for bad in (b"", block([]), block(["a"], filtered=1), block(["a"], ["unapproved"]),
                    block(["a", "a"]), good[:-1], good.replace(b" ... ok", b" ... FAILED", 1),
                    b"running 1 test\ntest a ... ok\n", good.replace(b"2 passed", b"3 passed")):
            with self.subTest(bad=bad[:80]), self.assertRaises(InvalidLog):
                accept_full_suite(bad)
        docs = [f"src/lib.rs - case_{i} (line {i+1}) - compile fail" for i in range(15)]
        self.assertEqual(accept_full_suite(block(docs), doctests=True)["passed"], 15)
        for bad in (block(docs[:-1]), block([*docs[:-1], "executable example"]), block(docs, sorted(FULL_IGNORED))):
            with self.assertRaises(InvalidLog): accept_full_suite(bad, doctests=True)

    def test_work_budget_reserves_native_and_refuses_exhausted_groups(self):
        self.assertEqual(work_phase_deadline(0, 100, "full-workspace-tests", None), (1380, None))
        self.assertEqual(work_phase_deadline(0, 1380, "native-build", None), (2280, 1380))
        self.assertEqual(work_phase_deadline(0, 2279, "native-typecheck", 1380), (2280, 1380))
        for args in ((0, 1380, "full-workspace-tests", None), (0, 1381, "native-build", None),
                     (0, 2280, "native-typecheck", 1380), (0, 1200, "full-renderer-tests", 1100),
                     (0, -1, "bootstrap", None)):
            with self.subTest(args=args), self.assertRaises(ValueError): work_phase_deadline(*args)

    def test_native_storage_and_strict_share_native_budget(self):
        for label in ("native-storage-tests", "native-fixed-fixture", "native-fixed-workload", "entry-native-release-build", "strict-native-feature-clippy"):
            self.assertEqual(work_phase_deadline(0,2279,label,1380),(2280,1380))
            with self.assertRaises(ValueError): work_phase_deadline(0,2280,label,1380)
            with self.assertRaises(ValueError): work_phase_deadline(0,1381,label,None)
        record = {"status": "PASS", "source": EXPECTED_SOURCE, "tree": EXPECTED_TREE,
                  "source_before_sha256": "c" * 64, "source_after_sha256": "c" * 64,
                  "source_before_count": 1515, "source_after_count": 1515, "source_bookend_passed": True,
                  "events": [self.phase(label) for label in EXPECTED_PHASES]}
        for label in ("native-storage-tests", "native-fixed-fixture", "native-fixed-workload", "entry-native-release-build", "strict-native-feature-clippy"):
            missing=dict(record,events=[e for e in record["events"] if e["label"]!=label])
            self.assertEqual(parse_settlement(encode_settlement(missing,"d"*64,True))["status"],"UNKNOWN")
        failed=dict(record,events=[*record["events"][:-1],self.phase("strict-native-feature-clippy",23)])
        self.assertEqual(parse_settlement(encode_settlement(failed,"d"*64,True))["status"],"UNKNOWN")

    def test_native_storage_requires_closed_hashed_profile_log(self):
        from focused_adapter import NATIVE_STORAGE_PROFILE
        from focused_gate import accept_focused
        from log_acceptance import InvalidLog
        from supervisor_case_gate import phase_bytes
        from test_focused_gate_mock import sample
        rows=json.loads((HERE/'focused_storage_cases.json').read_text())['cases']
        raw=sample(rows)
        with tempfile.TemporaryDirectory() as tmp:
            path=Path(tmp)/'native-storage-tests.stdout.log';path.write_bytes(raw)
            record=dict(self.phase('native-storage-tests'),logs={'stdout':{'bytes':len(raw),'sha256':hashlib.sha256(raw).hexdigest()}})
            self.assertEqual(accept_focused(phase_bytes(path,record,'native-storage-tests','stdout'),rows,NATIVE_STORAGE_PROFILE),47)
            for change in ({'exit':23},{'stop_confirmed':False},{'reader_eof':{'stdout':True,'stderr':False}},{'readers_closed':False},{'outputs_closed':False}):
                with self.assertRaises(InvalidLog):phase_bytes(path,dict(record,**change),'native-storage-tests','stdout')
            path.write_bytes(raw+b'late')
            with self.assertRaises(InvalidLog):phase_bytes(path,record,'native-storage-tests','stdout')

    def test_actual_run_closes_readers_and_reports_log_finalization_failure(self):
        """Actual run/finalize_io with a real child; Linux PID/selector mechanisms mocked."""
        tree = ast.parse((HERE / "qualify_nativefrontend26a5520.py").read_text(encoding="utf8"))
        selected = [n for n in tree.body if isinstance(n, ast.FunctionDef) and
                    n.name in {"require", "error_details", "finalize_io", "run"}]
        self.assertEqual({n.name for n in selected}, {"require", "error_details", "finalize_io", "run"})

        class Selector:
            def __init__(self): self.mapping = {}
            def register(self, stream, _events, data): self.mapping[stream] = SimpleNamespace(fileobj=stream, data=data)
            def unregister(self, stream): self.mapping.pop(stream)
            def get_map(self): return self.mapping
            def select(self, _timeout): return [(value, 1) for value in list(self.mapping.values())]
            def close(self): self.mapping.clear()

        for inject_error, exit_code in ((False, 23), (True, 23), (True, 0)):
            with self.subTest(inject_error=inject_error, exit_code=exit_code), tempfile.TemporaryDirectory() as tmp:
                base = Path(tmp); (base / "evidence").mkdir(); children = []; events = []
                def launch(argv, **kwargs):
                    kwargs.pop("preexec_fn", None); kwargs.pop("start_new_session", None)
                    child = subprocess.Popen(argv, **kwargs); children.append(child); return child
                def processes():
                    if not children:
                        return {os.getpid(): (0, 0, "owner", "R", 0)}
                    pid = children[-1].pid
                    return {pid: (os.getpid(), pid, "child", "R", pid), os.getpid(): (0, 0, "owner", "R", 0)}
                proxy = SimpleNamespace(SIG_BLOCK=0, SIG_SETMASK=1, SIGTERM=15, SIGINT=2,
                                        pthread_sigmask=lambda *args: set())
                stream = SimpleNamespace(stdout=SimpleNamespace(buffer=io.BytesIO()),
                                         stderr=SimpleNamespace(buffer=io.BytesIO()), exc_info=sys.exc_info)
                namespace = {"Path": Path, "os": os, "sys": stream, "time": time, "hashlib": hashlib,
                             "signal": proxy, "subprocess": SimpleNamespace(Popen=launch, PIPE=subprocess.PIPE),
                             "selectors": SimpleNamespace(DefaultSelector=Selector, EVENT_READ=1),
                             "BASE": base, "SOURCE": base, "ENV": dict(os.environ), "MIB": 1024**2,
                             "EVIDENCE": 32 * 1024**2, "events": events, "known": {}, "ancestry": {},
                             "console_bytes": 0, "phase": "init", "supervisor_identity": None,
                             "sample": lambda: None, "headroom": lambda: 1024**3, "allocated": lambda _: 0,
                             "processes": processes, "launch_identity": lambda _: (os.getpid(), "owner"),
                             "owned_snapshot": lambda *args: {}, "peek_exit": lambda child: child.poll(),
                             "stop": lambda child, _group: child.wait(timeout=3)}
                exec(compile(ast.Module(body=selected, type_ignores=[]), "selected-real-run", "exec"), namespace)
                patcher = mock.patch.object(Path, "read_bytes", side_effect=OSError("synthetic log read failure")) if inject_error else contextlib.nullcontext()
                argv = [sys.executable, "-I", "-S", "-B", "-c",
                        f"import sys; print('out'); print('err', file=sys.stderr); raise SystemExit({exit_code})"]
                error_type = OSError if exit_code == 0 else RuntimeError
                with patcher, self.assertRaises(error_type):
                    namespace["run"]("integration-default-check", argv, 10)
                row = events[0]
                self.assertEqual(row["exit"], exit_code)
                self.assertTrue(row["stop_confirmed"])
                self.assertEqual(row["reader_eof"], {"stdout": True, "stderr": True})
                self.assertTrue(row["readers_closed"])
                self.assertTrue(row["outputs_closed"])
                result = {"status": "FAIL", "source": EXPECTED_SOURCE, "tree": EXPECTED_TREE,
                          "events": [self.phase(label) for label in EXPECTED_PHASES[:4]] + [row]}
                receipt = parse_settlement(encode_settlement(result, "d" * 64, True))
                self.assertEqual(receipt["status"], "FAIL")
                self.assertEqual(receipt["phases"][-1]["readers_closed"], True)
                if inject_error:
                    self.assertEqual(row["log_finalization_failure"]["type"], "OSError")
                    self.assertEqual(receipt["phases"][-1]["output_failure_type"], "OSError")
                else:
                    self.assertNotIn("log_finalization_failure", row)
                    self.assertEqual(receipt["phases"][-1]["output_failure_type"], "")

    def test_errexit_keeps_settlement_emitted_before_nonzero_exit(self):
        bash = shutil.which("bash") or ("C:/Program Files/Git/bin/bash.exe" if os.name == "nt" else None)
        if not bash or not Path(bash).is_file():
            self.skipTest("bash unavailable")
        record = {"status": "FAIL", "source": EXPECTED_SOURCE, "tree": EXPECTED_TREE, "events": []}
        payload = "\n".join(encode_settlement(record, "d" * 64, False))
        with tempfile.TemporaryDirectory() as tmp:
            script = Path(tmp) / "emit_then_fail.py"
            script.write_text("import sys\nprint(" + repr(payload) + ", flush=True)\nraise SystemExit(23)\n", encoding="utf8")
            env = dict(os.environ, SETTLEMENT_PYTHON=sys.executable, SETTLEMENT_SCRIPT=str(script))
            child = subprocess.run([bash, "--noprofile", "--norc", "-e", "-c",
                                    '"$SETTLEMENT_PYTHON" "$SETTLEMENT_SCRIPT"'],
                                   env=env, capture_output=True, text=True, check=False)
            self.assertEqual(child.returncode, 23, child.stderr)
            self.assertEqual(parse_settlement(child.stdout.splitlines())["status"], "FAIL")


if __name__ == "__main__":
    unittest.main()
