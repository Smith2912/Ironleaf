"""Isolated mock regression: AST-extracted reader functions, never import the helper."""
import ast
import errno
from pathlib import Path, PurePosixPath
import re
import unittest

SCRIPTS = Path(__file__).resolve().parent
# Frozen original reader: pure regression fixture; no external checkout dependency.
ORIGINAL_READER = 'def headroom():\n    available = int(next(x.split()[1] for x in Path("/proc/meminfo").read_text().splitlines()\n                         if x.startswith("MemAvailable:")))*1024\n    # Resolve the actual cgroup; no assumed root-only memory limit.\n    relative = next(x.split(":", 2)[2] for x in Path("/proc/self/cgroup").read_text().splitlines()\n                    if x.startswith("0::"))\n    directory = Path("/sys/fs/cgroup") / relative.lstrip("/")\n    while directory.is_relative_to(Path("/sys/fs/cgroup")):\n        limit = (directory / "memory.max").read_text().strip()\n        if limit != "max":\n            available = min(available, int(limit)-int((directory / "memory.current").read_text()))\n        if directory == Path("/sys/fs/cgroup"):\n            break\n        directory = directory.parent\n    return available'
MEMINFO = "MemTotal: 8388608 kB\nMemAvailable: 2097152 kB\n"
MOUNT = "29 23 0:26 / /sys/fs/cgroup rw,nosuid,nodev,noexec - cgroup2 cgroup rw\n"


def extract(path, names, namespace):
    tree = ast.parse(path.read_text(encoding="utf-8"), filename=str(path))
    selected = [node for node in tree.body if isinstance(node, ast.FunctionDef) and node.name in names]
    if {node.name for node in selected} != set(names):
        raise AssertionError("expected pure reader functions not found")
    # No imports, global statements, helper main, subprocess or native code are selected.
    exec(compile(ast.Module(body=selected, type_ignores=[]), str(path), "exec"), namespace)
    return namespace


def mock_read(files):
    def read(path):
        if str(path) not in files:
            raise FileNotFoundError(errno.ENOENT, "mock file missing", str(path))
        return files[str(path)]
    return read


class HeadroomMocks(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.functions = extract(SCRIPTS / "qualify_nativefrontend26a5520.py",
                                ["require", "cgroup_path", "memory_headroom_from_text", "headroom"],
                                {"PurePosixPath": PurePosixPath, "re": re})

    def fixture(self):
        return {"/sys/fs/cgroup/cgroup.controllers": "cpuset cpu io memory pids\n"}

    def calculate(self, files=None, member="0::/\n", mounts=MOUNT, meminfo=MEMINFO):
        return self.functions["memory_headroom_from_text"](
            meminfo, member, mounts, mock_read(self.fixture() if files is None else files))

    def test_true_root_missing_both_nonroot_files(self):
        self.assertEqual(self.calculate(), 2*1024**3)

    def test_tighter_real_ancestor_limits(self):
        files = self.fixture() | {"/sys/fs/cgroup/a/memory.max": "600",
                                "/sys/fs/cgroup/a/memory.current": "200",
                                "/sys/fs/cgroup/a/b/memory.max": "1000",
                                "/sys/fs/cgroup/a/b/memory.current": "100"}
        self.assertEqual(self.calculate(files, "0::/a/b\n"), 400)

    def test_actual_mountpoint_mapping(self):
        files = {"/mapped/cgroup.controllers": "memory",
                 "/mapped/a/memory.max": "900", "/mapped/a/memory.current": "100"}
        self.assertEqual(self.calculate(files, "0::/a\n", MOUNT.replace("/sys/fs/cgroup", "/mapped")), 800)

    def test_missing_nonroot_counter_fails_with_filename(self):
        for missing in ("memory.max", "memory.current"):
            with self.subTest(missing=missing):
                files = self.fixture() | {"/sys/fs/cgroup/a/memory.max": "max",
                                         "/sys/fs/cgroup/a/memory.current": "1"}
                del files["/sys/fs/cgroup/a/"+missing]
                with self.assertRaises(FileNotFoundError) as raised:
                    self.calculate(files, "0::/a\n")
                self.assertEqual(raised.exception.filename, "/sys/fs/cgroup/a/"+missing)

    def test_root_exception_is_narrow(self):
        cases = [{}, {"/sys/fs/cgroup/cgroup.controllers": "cpu pids"},
                 self.fixture() | {"/sys/fs/cgroup/memory.current": "0"},
                 self.fixture() | {"/sys/fs/cgroup/memory.max": "max"},
                 self.fixture() | {"/sys/fs/cgroup/memory.max": "max",
                                   "/sys/fs/cgroup/memory.current": "0"},
                 self.fixture() | {"/sys/fs/cgroup/memory.max": "600",
                                   "/sys/fs/cgroup/memory.current": "200"}]
        for files in cases:
            with self.subTest(files=files), self.assertRaises((RuntimeError, FileNotFoundError)):
                self.calculate(files)

    def test_malformed_missing_or_ambiguous_metadata_refuses(self):
        cases = [dict(meminfo="MemTotal: 12 kB\n"), dict(meminfo=MEMINFO+"MemAvailable: 1 kB\n"),
                 dict(member=""), dict(member="0::/\n0::/a\n"), dict(member="bad\n"),
                 dict(member="0::/a/../b\n"), dict(member="0:://\n"), dict(member="0::/a//b\n"),
                 dict(mounts=""), dict(mounts=MOUNT+MOUNT), dict(mounts="bad\n"),
                 dict(mounts=MOUNT.replace(" / /sys", " /../ /sys")),
                 dict(mounts=MOUNT.replace(" / /sys", " /a /sys"), member="0::/a/b\n")]
        for values in cases:
            with self.subTest(values=values), self.assertRaises(RuntimeError):
                self.calculate(**values)

    def test_malformed_nonroot_counter_refuses(self):
        files = self.fixture() | {"/sys/fs/cgroup/a/memory.max": "invalid",
                                 "/sys/fs/cgroup/a/memory.current": "1"}
        with self.assertRaises(RuntimeError):
            self.calculate(files, "0::/a\n")

    def test_missing_proc_inputs_report_actual_filename(self):
        for missing in ("/proc/meminfo", "/proc/self/cgroup", "/proc/self/mountinfo"):
            files = {"/proc/meminfo": MEMINFO, "/proc/self/cgroup": "0::/\n",
                     "/proc/self/mountinfo": MOUNT} | self.fixture()
            del files[missing]
            class FixturePath(PurePosixPath):
                def read_text(self):
                    return mock_read(files)(str(self))
            self.functions["Path"] = FixturePath
            with self.subTest(missing=missing), self.assertRaises(FileNotFoundError) as raised:
                self.functions["headroom"]()
            self.assertEqual(raised.exception.filename, missing)

    def test_original_reader_reproduces_root_fixture_failure(self):
        files = self.fixture() | {"/proc/meminfo": MEMINFO, "/proc/self/cgroup": "0::/\n"}
        class FixturePath(PurePosixPath):
            def read_text(self):
                return mock_read(files)(str(self))
        original = {"Path": FixturePath}
        exec(compile(ast.parse(ORIGINAL_READER), "<frozen-original-reader>", "exec"), original)
        with self.assertRaises(FileNotFoundError) as raised:
            original["headroom"]()
        self.assertEqual(raised.exception.filename, "/sys/fs/cgroup/memory.max")


if __name__ == "__main__":
    unittest.main(verbosity=2)
