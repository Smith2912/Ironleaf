"""Finite synthetic lockfile tests; no Cargo, dependencies, servers or network."""

from contextlib import redirect_stderr, redirect_stdout
import io
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import inventory


LOCAL = 'version = 4\n[[package]]\nname = "original"\nversion = "0.1.0"\n'
REGISTRY = (
    'version = 4\n[[package]]\nname = "fictional-library"\nversion = "2.0.0"\n'
    'source = "registry+https://example.invalid/index"\n'
    'checksum = "' + "a" * 64 + '"\n'
)


class InventoryTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="ironleaf-inventory-test-")
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.write("Cargo.lock", LOCAL)

    def write(self, path, contents):
        target = self.root / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(contents, encoding="utf-8")
        return target

    def test_scopes_sources_versions_checksums_and_names(self):
        self.write("scratch/z/Cargo.lock", REGISTRY)
        self.write("scratch/a/Cargo.lock", LOCAL.replace("original", "Pumpkin-example")
                   + '\n[[package]]\nname = "git-example"\nversion = "3.0.0"\n'
                   'source = "git+https://example.invalid/library#012345"\n')
        locks = inventory.inventory(self.root)["locks"]
        self.assertEqual([lock["path"] for lock in locks],
                         ["Cargo.lock", "scratch/a/Cargo.lock", "scratch/z/Cargo.lock"])
        self.assertEqual(locks[0]["scope"], "root-workspace")
        self.assertEqual(locks[1]["scope"], "standalone-scratch")
        self.assertEqual(locks[1]["counts_by_source"], {"local": 1, "registry": 0, "git": 1})
        self.assertEqual(locks[1]["pumpkin_named_package_count"], 1)
        package = locks[2]["packages"][0]
        self.assertEqual(package["version"], "2.0.0")
        self.assertEqual(package["checksum"], "a" * 64)
        self.assertEqual(package["source"], "registry+https://example.invalid/index")

    def test_output_is_root_independent_and_stable(self):
        self.write("Cargo.lock", LOCAL + 'dependencies = ["z", "a"]\n')
        other = self.root / "other"
        other.mkdir()
        (other / "Cargo.lock").write_bytes((self.root / "Cargo.lock").read_bytes())
        self.assertEqual(inventory.render(self.root), inventory.render(other))
        self.assertEqual(inventory.render(self.root), inventory.render(self.root))
        self.assertEqual(inventory.inventory(self.root)["locks"][0]["packages"][0]
                         ["dependencies"], ["a", "z"])

    def test_license_is_unknown_without_verified_metadata(self):
        self.write("Cargo.lock", LOCAL + 'license = "unverified-claim"\n')
        package = inventory.inventory(self.root)["locks"][0]["packages"][0]
        self.assertIsNone(package["license"])
        self.assertIn("not verified", package["license_status"])

    def test_duplicate_identity_rejected(self):
        self.write("Cargo.lock", LOCAL + LOCAL.split("\n", 1)[1])
        with self.assertRaisesRegex(ValueError, "duplicate"):
            inventory.inventory(self.root)

    def test_bad_and_missing_registry_checksums_rejected(self):
        for contents in (REGISTRY.replace("a" * 64, "invalid"),
                         REGISTRY.rsplit("checksum", 1)[0]):
            with self.subTest(contents=contents):
                self.write("Cargo.lock", contents)
                with self.assertRaisesRegex(ValueError, "checksum"):
                    inventory.inventory(self.root)

    def test_oversized_input_rejected(self):
        with patch.object(inventory, "MAX_LOCK_BYTES", 8):
            with self.assertRaisesRegex(ValueError, "byte limit"):
                inventory.inventory(self.root)

    def test_invalid_format_and_dependencies_rejected(self):
        for contents, message in ((LOCAL.replace("version = 4", "version = 3"), "format"),
                                  (LOCAL + 'dependencies = [1]\n', "dependencies")):
            with self.subTest(message=message):
                self.write("Cargo.lock", contents)
                with self.assertRaisesRegex(ValueError, message):
                    inventory.inventory(self.root)

    def test_symlink_input_rejected(self):
        self.write("real.lock", LOCAL)
        (self.root / "Cargo.lock").unlink()
        (self.root / "Cargo.lock").symlink_to(self.root / "real.lock")
        with self.assertRaisesRegex(ValueError, "non-symlink"):
            inventory.inventory(self.root)

    def test_check_reports_match_and_mismatch(self):
        receipt = self.write("inventory.json", inventory.render(self.root))
        arguments = ["inventory.py", "--root", str(self.root), "--check", str(receipt)]
        with patch("sys.argv", arguments), redirect_stdout(io.StringIO()):
            self.assertEqual(inventory.main(), 0)
        receipt.write_text("{}\n", encoding="utf-8")
        with patch("sys.argv", arguments), redirect_stderr(io.StringIO()) as errors:
            self.assertEqual(inventory.main(), 1)
        self.assertIn("differs", errors.getvalue())


if __name__ == "__main__":
    unittest.main()
