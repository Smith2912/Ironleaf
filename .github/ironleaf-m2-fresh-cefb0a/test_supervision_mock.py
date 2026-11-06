"""Pure modeled regression checks. Never import/run the qualification helper."""
import ast
from pathlib import Path
import stat
from types import SimpleNamespace as NS
import unittest
from unittest.mock import patch

HELPER = Path(__file__).with_name("qualify_nativefrontend26a5520.py")
NAMES = {"require", "allocated", "peek_exit", "owned_snapshot", "signal_identity", "stop", "launch_identity"}


def definitions(**values):
    tree = ast.parse(HELPER.read_text(encoding="utf-8"))
    body = [node for node in tree.body if isinstance(node, ast.FunctionDef) and node.name in NAMES]
    assert {node.name for node in body} == NAMES
    scope = {"Path": Path, "stat": stat, "BASE": Path("owned"),
             "allocation_disappearances": 0, "known": {}, "ancestry": {},
             "supervisor_identity": (99, "supervisor"), **values}
    exec(compile(ast.Module(body=body, type_ignores=[]), str(HELPER), "exec"), scope)
    return scope


def row(parent=1, group=20, birth="a", state="R", session=20):
    return (parent, group, birth, state, session)


def rooted(children):
    return {99: row(parent=1, group=99, birth="supervisor", session=99), **children}


class Allocation(unittest.TestCase):
    def invoke(self, missing, root=Path("owned"), error_type=FileNotFoundError,
               walk_error=False, change_root=False):
        def walk(path, **options):
            if walk_error:
                options["onerror"](error_type(2, "fixture", str(missing)))
            else:
                yield str(missing.parent), [], [missing.name]
        calls = 0
        def lstat(path):
            nonlocal calls
            if path == root:
                calls += 1
                return NS(st_mode=stat.S_IFDIR | 0o700, st_blocks=2, st_dev=1,
                          st_ino=2 if change_root and calls > 1 else 1)
            if path == missing:
                raise error_type(2, "fixture", str(path))
            raise AssertionError(str(path))
        scope = definitions(os=NS(walk=walk))
        with patch.object(type(root), "lstat", lstat):
            result = scope["allocated"](root)
        return result, scope["allocation_disappearances"]

    def test_vanishing_compiler_and_cargo_files(self):
        for directory in ("tmp", "target", "cargo", "rustup", "openssl", "openssl-3.5.9"):
            with self.subTest(directory=directory):
                self.assertEqual(self.invoke(Path("owned") / directory / "ephemeral"), (1024, 1))

    def test_source_evidence_owner_and_top_level_loss_remain_fatal(self):
        for path in (Path("source/x"), Path("owned/evidence/log"), Path("owned/owner.json"), Path("owned/tmp")):
            with self.subTest(path=path):
                with self.assertRaises(FileNotFoundError):
                    self.invoke(path)

    def test_vanishing_walk_directory_is_narrow(self):
        self.assertEqual(self.invoke(Path("owned/tmp/nested"), walk_error=True), (1024, 1))
        with self.assertRaises(FileNotFoundError):
            self.invoke(Path("owned/evidence/nested"), walk_error=True)

    def test_permissions_and_replaced_root_refuse(self):
        with self.assertRaises(PermissionError):
            self.invoke(Path("owned/tmp/x"), error_type=PermissionError)
        with self.assertRaises(RuntimeError):
            self.invoke(Path("owned/tmp/x"), change_root=True)

    def test_allocation_root_disappearance_is_fatal(self):
        scope = definitions(os=NS(walk=lambda *a, **kw: self.fail("must stop before walking")))
        def absent(path):
            raise FileNotFoundError(2, "root disappeared", str(path))
        with patch.object(type(Path("owned")), "lstat", absent):
            with self.assertRaises(FileNotFoundError):
                scope["allocated"](Path("owned"))


class Ownership(unittest.TestCase):
    def fixture(self):
        return definitions(known={20: "leader"}, ancestry={}, os=NS(), processes=lambda: {})

    def test_missed_parent_same_session_and_unrelated_process(self):
        scope = self.fixture()
        current = rooted({20: row(birth="leader", state="Z"), 30: row(parent=999, birth="late"),
                          40: row(parent=1, birth="foreign", session=40, group=40)})
        self.assertEqual(set(scope["owned_snapshot"](current, 20)), {20, 30})

    def test_visible_descendant_escape_has_validated_parent(self):
        scope = self.fixture()
        current = rooted({20: row(birth="leader"), 30: row(parent=20, birth="escaped", session=30, group=30)})
        self.assertEqual(set(scope["owned_snapshot"](current, 20)), {20, 30})

    def test_leader_reuse_missing_or_changed_session_refuses(self):
        for leader in (None, row(birth="reuse"), row(birth="leader", session=99)):
            with self.subTest(leader=leader):
                scope = self.fixture()
                with self.assertRaises(RuntimeError):
                    scope["owned_snapshot"](rooted({20: leader} if leader else {}), 20)

    def test_stale_numeric_pid_is_not_owned(self):
        scope = self.fixture(); scope["known"][30] = "previous"
        current = rooted({20: row(birth="leader"), 30: row(parent=1, birth="new", session=30, group=30)})
        self.assertEqual(set(scope["owned_snapshot"](current, 20)), {20})

    def test_supervisor_and_preexisting_children_are_checked(self):
        scope = self.fixture(); scope["os"] = NS(getpid=lambda: 99)
        self.assertEqual(scope["launch_identity"](rooted({})), (99, "supervisor"))
        with self.assertRaises(RuntimeError):
            scope["launch_identity"](rooted({30: row(parent=99)}))
        changed = rooted({20: row(birth="leader")})
        changed[99] = row(birth="reused", group=99, session=99)
        with self.assertRaises(RuntimeError):
            scope["owned_snapshot"](changed, 20)

    def test_unseen_adopted_child_in_new_session_is_owned(self):
        scope = self.fixture()
        current = rooted({20: row(birth="leader", state="Z"),
                          30: row(parent=99, birth="orphan", session=30, group=30)})
        self.assertEqual(set(scope["owned_snapshot"](current, 20)), {20, 30})

    def test_pidfd_signal_after_identity_recheck_only(self):
        for actual_birth, expected in (("original", [(70, 15)]), ("reuse", []), (None, [])):
            with self.subTest(actual_birth=actual_birth):
                sent, closed = [], []
                os_fake = NS(pidfd_open=lambda pid, flags: 70, close=closed.append)
                snapshot = {30: row(birth=actual_birth)} if actual_birth else {}
                scope = definitions(os=os_fake, signal=NS(pidfd_send_signal=lambda fd, sig: sent.append((fd, sig))),
                                    processes=lambda: snapshot)
                scope["signal_identity"](30, "original", 15)
                self.assertEqual(sent, expected); self.assertEqual(closed, [70])

    def test_process_exit_during_pidfd_operations_is_safe(self):
        for vanished_at in ("open", "signal"):
            with self.subTest(vanished_at=vanished_at):
                closed = []
                def open_pid(pid, flags):
                    if vanished_at == "open":
                        raise ProcessLookupError()
                    return 70
                def send(fd, sig):
                    raise ProcessLookupError()
                scope = definitions(os=NS(pidfd_open=open_pid, close=closed.append),
                                    signal=NS(pidfd_send_signal=send), processes=lambda: {30: row(birth="a")})
                scope["signal_identity"](30, "a", 15)
                self.assertEqual(closed, [] if vanished_at == "open" else [70])

    def test_no_numeric_signals_or_premature_popen_reaping(self):
        tree = ast.parse(HELPER.read_text(encoding="utf-8"))
        for node in ast.walk(tree):
            if isinstance(node, ast.Call) and isinstance(node.func, ast.Attribute):
                self.assertNotIn(node.func.attr, {"kill", "killpg", "poll"})
        run = next(n for n in tree.body if isinstance(n, ast.FunctionDef) and n.name == "run")
        self.assertFalse(any(isinstance(n, ast.Call) and isinstance(n.func, ast.Attribute)
                             and n.func.attr == "wait" for n in ast.walk(run)))


class WaitAndStop(unittest.TestCase):
    def test_waitid_retains_leader_and_preserves_exit_status(self):
        flags = []
        child = NS(pid=20, returncode=None)
        for state, expected in ((None, None), (NS(si_pid=20, si_code=1, si_status=7), 7),
                                (NS(si_pid=20, si_code=2, si_status=9), -9)):
            fake = NS(P_PID=1, WEXITED=2, WNOHANG=4, WNOWAIT=8, CLD_EXITED=1, CLD_KILLED=2, CLD_DUMPED=3,
                      waitid=lambda *args: flags.append(args) or state)
            scope = definitions(os=fake)
            self.assertEqual(scope["peek_exit"](child), expected)
            self.assertIsNone(child.returncode)
        self.assertTrue(all(item == (1, 20, 14) for item in flags))
        child.returncode = 0
        with self.assertRaises(RuntimeError):
            scope["peek_exit"](child)

    def test_term_kill_unknown_session_child_reaped_before_leader(self):
        clock, sent, waits = [0.0], [], []
        current = rooted({20: row(parent=99, birth="leader", state="Z"),
                          30: row(parent=99, birth="late", state="R", session=30, group=30)})
        child = NS(pid=20, returncode=None)
        def signal_target(pid, birth, sig):
            self.assertIsNone(child.returncode)
            sent.append((pid, birth, sig))
            if sig == 9:
                item = list(current[pid]); item[3] = "Z"; current[pid] = tuple(item)
        def waitpid(pid, options):
            self.assertIsNone(child.returncode)
            waits.append(pid); del current[pid]; return (pid, 0)
        def wait(timeout):
            self.assertEqual(set(current), {20, 99})
            waits.append(20); del current[20]; child.returncode = 0; return 0
        child.wait = wait
        fake_time = NS(monotonic=lambda: clock[0], sleep=lambda dt: clock.__setitem__(0, clock[0]+dt))
        scope = definitions(known={20: "leader"}, ancestry={}, processes=lambda: current.copy(),
                            signal=NS(SIGTERM=15, SIGKILL=9), time=fake_time,
                            os=NS(getpid=lambda: 99, WNOHANG=1, waitpid=waitpid))
        scope["signal_identity"] = signal_target
        scope["stop"](child, 20)
        self.assertEqual(sent, [(30, "late", 15), (30, "late", 9)])
        self.assertEqual(waits, [30, 20]); self.assertLessEqual(clock[0], 10.1)

    def test_survivor_prevents_false_stop_confirmation(self):
        clock = [0.0]
        current = rooted({20: row(parent=99, birth="leader")})
        child = NS(pid=20, returncode=None, wait=lambda **kw: self.fail("must not reap leader"))
        scope = definitions(known={20: "leader"}, ancestry={}, processes=lambda: current.copy(),
                            signal=NS(SIGTERM=15, SIGKILL=9),
                            time=NS(monotonic=lambda: clock[0], sleep=lambda dt: clock.__setitem__(0, clock[0]+dt)))
        scope["signal_identity"] = lambda *args: None
        with self.assertRaisesRegex(RuntimeError, "UNCONFIRMED_STOP live"):
            scope["stop"](child, 20)
        self.assertLessEqual(clock[0], 10.2)


if __name__ == "__main__":
    unittest.main()


class FullWorkspaceSummary(unittest.TestCase):
    def parser(self):
        import re
        tree = ast.parse(HELPER.read_text(encoding="utf-8"))
        body = [node for node in tree.body if isinstance(node, ast.FunctionDef) and node.name in {"require", "summarize_libtest"}]
        scope = {"re": re}
        exec(compile(ast.Module(body=body, type_ignores=[]), str(HELPER), "exec"), scope)
        return scope["summarize_libtest"]

    def test_actual_summary_counts_and_ignored(self):
        data = b"test result: ok. 3 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.01s\n"
        self.assertEqual(self.parser()(data)["ignored"], 1)
        self.assertEqual(self.parser()(data)["passed"], 3)

    def test_truncated_zero_and_filtered_refuse(self):
        for data in (b"test result: ok. 3 passed", b"test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.0s\n", b"test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 0.0s\n"):
            with self.assertRaises(RuntimeError):
                self.parser()(data)

    def test_failed_or_malformed_summary_among_successes_refuses(self):
        good = b"test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.0s\n"
        for bad in (b"test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.0s\n", b"test result: nonsense\n", b"test result: ok. 1 passed"):
            with self.assertRaises(RuntimeError):
                self.parser()(good + bad)
