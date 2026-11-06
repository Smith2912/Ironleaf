import hashlib
from pathlib import Path
import tempfile
import unittest
import subprocess
import sys
import os
import ast
from pinned_launcher import verify_bundle


class LauncherTests(unittest.TestCase):
    @unittest.skipUnless(hasattr(os, "O_NOFOLLOW") and hasattr(os, "O_NONBLOCK"), "requires POSIX open flags")
    def test_verify_then_reject_tamper_and_manifest_change(self):
        with tempfile.TemporaryDirectory() as root:
            root = Path(root)
            raw = b"original\n"
            (root / "component.py").write_bytes(raw)
            manifest = (hashlib.sha256(raw).hexdigest() + "  component.py\n").encode()
            (root / "BUNDLE_SHA256.txt").write_bytes(manifest)
            digest = hashlib.sha256(manifest).hexdigest()
            verify_bundle(root, digest, {"component.py"})
            (root / "component.py").write_bytes(b"modified\n")
            with self.assertRaises(ValueError):
                verify_bundle(root, digest, {"component.py"})
            (root / "BUNDLE_SHA256.txt").write_bytes(b"changed\n")
            with self.assertRaises(ValueError):
                verify_bundle(root, digest, {"component.py"})

    @unittest.skipUnless(hasattr(os, "O_NOFOLLOW") and hasattr(os, "O_NONBLOCK"), "requires POSIX open flags")
    def test_reject_duplicate_and_path_escape(self):
        for row in (b"0" * 64 + b"  ../x\n", b"0" * 64 + b"  a\n" + b"0" * 64 + b"  a\n"):
            with self.subTest(row=row), tempfile.TemporaryDirectory() as root:
                root = Path(root); (root / "BUNDLE_SHA256.txt").write_bytes(row)
                with self.assertRaises(ValueError):
                    verify_bundle(root, hashlib.sha256(row).hexdigest(), {"a"})

    @unittest.skipUnless(hasattr(os, "O_NOFOLLOW") and hasattr(os, "O_NONBLOCK"), "requires POSIX open flags")
    def test_reject_symlink_fifo_and_extra_entry(self):
        with tempfile.TemporaryDirectory() as root:
            root = Path(root)
            data = b"source\n"
            row = (hashlib.sha256(data).hexdigest() + "  a\n").encode()
            (root / "BUNDLE_SHA256.txt").write_bytes(row)
            digest = hashlib.sha256(row).hexdigest()
            (root / "a").write_bytes(data)
            (root / "extra.py").write_bytes(b"")
            with self.assertRaises(ValueError): verify_bundle(root, digest, {"a"})
            (root / "extra.py").unlink()
            (root / "a").unlink()
            (root / "a").symlink_to("BUNDLE_SHA256.txt")
            with self.assertRaises(OSError): verify_bundle(root, digest, {"a"})
            (root / "a").unlink()
            os.mkfifo(root / "a")
            with self.assertRaises(ValueError): verify_bundle(root, digest, {"a"})

    def test_direct_nonisolated_start_refuses_before_bundle(self):
        launcher = str(Path(__file__).with_name("pinned_launcher.py"))
        run = subprocess.run([sys.executable, launcher], stdout=subprocess.PIPE,
                             stderr=subprocess.PIPE, timeout=10)
        self.assertNotEqual(run.returncode, 0)
        self.assertIn(b"requires independently pinned Python with -I -S -B", run.stderr)

    def test_isolated_child_ignores_pythonpath_and_sitecustomize(self):
        with tempfile.TemporaryDirectory() as root:
            root = Path(root)
            marker = root / "started"
            (root / "sitecustomize.py").write_text("from pathlib import Path\nPath(%r).write_text('bad')\n" % str(marker))
            env = dict(os.environ, PYTHONPATH=str(root))
            run = subprocess.run([sys.executable, "-I", "-S", "-B", "-c", "print('ok')"],
                                 env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=10)
            self.assertEqual(run.returncode, 0)
            self.assertEqual(run.stdout.strip(), b"ok")
            self.assertFalse(marker.exists())

    def test_supervisor_child_interpreter_flags_are_pinned_in_source(self):
        source = Path(__file__).with_name("qualify_nativefrontend26a5520.py").read_text(encoding="utf8")
        tree = ast.parse(source)
        lists = [n for n in ast.walk(tree) if isinstance(n, ast.List)]
        def isolated(seq):
            return (len(seq.elts) >= 4 and isinstance(seq.elts[0], ast.Attribute) and
                    isinstance(seq.elts[0].value, ast.Name) and seq.elts[0].value.id == "sys" and
                    seq.elts[0].attr == "executable" and
                    all(isinstance(item, ast.Constant) for item in seq.elts[1:4]) and
                    [item.value for item in seq.elts[1:4]] == ["-I", "-S", "-B"])
        self.assertEqual(sum(isolated(node) for node in lists), 2)


if __name__ == "__main__":
    unittest.main()
