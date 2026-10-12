"""Synthetic metadata and inert byte fixtures only; readelf is mocked."""
import hashlib
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import audit

HEADER = "  Class: ELF64\n  Machine: Advanced Micro Devices X86-64\n"
DYNAMIC = HEADER + """
 [Requesting program interpreter: /lib64/ld-linux-x86-64.so.2]
 0x0000000000000001 (NEEDED) Shared library: [libcrypto.so.3]
 0x0000000000000001 (NEEDED) Shared library: [libc.so.6]
 0x000000000000000f (RPATH) Library rpath: [$ORIGIN/../lib:/legacy]
 0x000000000000001d (RUNPATH) Library runpath: [/opt/ironleaf/lib]
"""


class ParserTests(unittest.TestCase):
    def test_dynamic_fields_and_search_paths(self):
        result = audit.parse_metadata(DYNAMIC)
        self.assertEqual(result["needed"], ["libcrypto.so.3", "libc.so.6"])
        self.assertEqual(result["interpreter"], "/lib64/ld-linux-x86-64.so.2")
        self.assertEqual(result["rpath"], ["$ORIGIN/../lib:/legacy"])
        self.assertEqual(result["runpath"], ["/opt/ironleaf/lib"])

    def test_static_and_library(self):
        self.assertEqual(audit.parse_metadata(HEADER)["needed"], [])
        self.assertIsNone(audit.parse_metadata(HEADER)["interpreter"])
        self.assertEqual(audit.parse_metadata(HEADER +
            " 0x000e (SONAME) Library soname: [libcrypto.so.3]\n")["soname"], "libcrypto.so.3")

    def test_malformed_and_duplicate_interpreter(self):
        with self.assertRaises(ValueError):
            audit.parse_metadata("readelf: malformed input")
        with self.assertRaises(ValueError):
            audit.parse_metadata(DYNAMIC + "[Requesting program interpreter: /other]\n")


class InventoryTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.manifest = {"version": 1, "executable": self.object("/bin/server"),
                         "interpreter": self.object("/lib64/ld-linux-x86-64.so.2"),
                         "libraries": [self.object("/opt/lib/libcrypto.so.3", "libcrypto.so.3"),
                                       self.object("/lib/libc.so.6", "libc.so.6")]}

    def object(self, path, soname=None):
        file = self.root / path.lstrip("/")
        file.parent.mkdir(parents=True, exist_ok=True)
        data = b"\x7fELF synthetic inert bytes: " + path.encode()
        file.write_bytes(data)
        result = {"path": path, "sha256": hashlib.sha256(data).hexdigest()}
        if soname:
            result["soname"] = soname
        return result

    def metadata(self, path):
        if path.name == "server":
            return audit.parse_metadata(DYNAMIC)
        soname = path.name if path.name.startswith("lib") else None
        text = HEADER
        if soname:
            text += f" 0x000e (SONAME) Library soname: [{soname}]\n"
        return audit.parse_metadata(text)

    def run_audit(self):
        # Any attempt to run a metadata helper during these tests is a failure.
        with patch("audit.subprocess.Popen", side_effect=AssertionError("no helper execution")):
            return audit.audit(self.root, self.manifest, self.metadata)

    def test_complete_inventory(self):
        report = self.run_audit()
        self.assertTrue(report["ok"], report["issues"])
        self.assertEqual(report["objects"][0]["needed_packages"][0]["path"],
                         "/opt/lib/libcrypto.so.3")

    def test_missing_library_and_hash_mismatch(self):
        self.manifest["libraries"].pop()
        self.manifest["executable"]["sha256"] = "0" * 64
        report = self.run_audit()
        self.assertFalse(report["ok"])
        self.assertTrue(any("unaccounted DT_NEEDED libc.so.6" in x for x in report["issues"]))
        self.assertTrue(any("SHA256 mismatch" in x for x in report["issues"]))

    def test_interpreter_and_soname_mismatch(self):
        self.manifest["interpreter"]["path"] = "/lib/missing-loader"
        self.manifest["libraries"][0]["soname"] = "unexpected.so"
        issues = self.run_audit()["issues"]
        self.assertTrue(any("interpreter differs" in x for x in issues))
        self.assertTrue(any("SONAME differs" in x for x in issues))

    def test_transitive_dependency(self):
        def reader(path):
            result = self.metadata(path)
            if path.name == "libcrypto.so.3":
                result["needed"] = ["libmissing.so"]
            return result
        report = audit.audit(self.root, self.manifest, reader)
        self.assertTrue(any("unaccounted DT_NEEDED libmissing.so" in x for x in report["issues"]))

    def test_absolute_and_relative_image_symlinks(self):
        (self.root / "absolute").symlink_to("/opt/lib/libcrypto.so.3")
        (self.root / "relative").symlink_to("opt/lib/libcrypto.so.3")
        expected = self.root / "opt/lib/libcrypto.so.3"
        self.assertEqual(audit.image_path(self.root, "/absolute"), expected)
        self.assertEqual(audit.image_path(self.root, "relative"), expected)

    def test_traversal_symlink_escape_and_loop(self):
        (self.root / "escape").symlink_to("../outside")
        (self.root / "loop").symlink_to("loop")
        for name in ("../outside", "escape", "loop"):
            with self.subTest(name=name), self.assertRaises(ValueError):
                audit.image_path(self.root, name)

    def test_non_elf_and_manifest_validation(self):
        (self.root / "bin/server").write_text("#!/bin/sh\nexit 0\n")
        self.assertTrue(any("not ELF" in x for x in self.run_audit()["issues"]))
        self.manifest["libraries"].append(self.manifest["libraries"][0])
        with self.assertRaises(ValueError):
            self.run_audit()


if __name__ == "__main__":
    unittest.main()
