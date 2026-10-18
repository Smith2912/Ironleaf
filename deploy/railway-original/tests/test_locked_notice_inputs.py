"""Exercise the image's real lock/notice inputs offline; no image or dependency execution."""
import hashlib
import json
from pathlib import Path
import shlex
import shutil
import subprocess
import tempfile
import tomllib
import unittest

ROOT = Path(__file__).resolve().parents[3]
NOTICES = ROOT / "third_party/locked-notices"


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def checksum_commands():
    recipe = (ROOT / "deploy/railway-original/Dockerfile").read_text()
    start = recipe.index("RUN sha256sum --strict --check /opt/ironleaf/notices/CARGO_LOCK_SHA256")
    stop = recipe.index("    && cargo build --locked", start)
    command = recipe[start + 4:stop].replace("\\\n", " ").strip()
    # This test executes only the two reviewed checksum operations, never Cargo.
    expected = ("sha256sum --strict --check /opt/ironleaf/notices/CARGO_LOCK_SHA256 "
                "&& (cd /opt/ironleaf/notices && sha256sum --strict --check SHA256SUMS)")
    if " ".join(command.split()) != expected:
        raise AssertionError("review the changed Docker integrity commands")
    return command


class LockedNoticeInputs(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="ironleaf-image-inputs-")
        self.addCleanup(self.temp.cleanup)
        self.stage = Path(self.temp.name)
        self.build = self.stage / "build"
        self.build.mkdir()
        for name in ("Cargo.toml", "Cargo.lock", "LICENSE", "THIRD_PARTY_NOTICES.md"):
            shutil.copyfile(ROOT / name, self.build / name)
        self.notices = self.stage / "opt/ironleaf/notices"
        shutil.copytree(NOTICES, self.notices)

    def run_checks(self):
        # Preserve /build-relative targets and the separate notice cwd. Translate
        # only the container's /opt prefix into this unprivileged staged root.
        command = checksum_commands().replace("/opt/ironleaf/notices", shlex.quote(str(self.notices)))
        return subprocess.run(["/bin/sh", "-c", command], cwd=self.build,
                              capture_output=True, text=True, timeout=10)

    def test_lock_and_complete_notice_inventory_are_exact(self):
        lock = tomllib.loads((ROOT / "Cargo.lock").read_text())
        index = json.loads((NOTICES / "NOTICE_INDEX.json").read_text())
        actual = {(p["name"], p["version"], p["source"], p["checksum"])
                  for p in lock["package"] if p.get("source")}
        recorded = {(p["name"], p["version"], p["registry"], p["crate_sha256"])
                    for p in index["packages"]}
        self.assertEqual(actual, recorded)
        self.assertEqual(len(actual), index["registry_package_count"])
        self.assertEqual(len(recorded), len(index["packages"]))
        lock_hash = digest(ROOT / "Cargo.lock")
        self.assertEqual(index["cargo_lock_sha256"], lock_hash)
        self.assertEqual((NOTICES / "CARGO_LOCK_SHA256").read_text(), lock_hash + "  Cargo.lock\n")
        indexed = {"CARGO_LOCK_SHA256", "NOTICE_INDEX.json"}
        for package in index["packages"]:
            for notice in package["notice_files"]:
                relative = Path(notice["bundle_path"])
                self.assertFalse(relative.is_absolute())
                self.assertNotIn("..", relative.parts)
                path = NOTICES / relative
                self.assertTrue(path.is_file())
                self.assertFalse(path.is_symlink())
                self.assertEqual(digest(path), notice["sha256"])
                indexed.add(relative.as_posix())
        sealed = {}
        for line in (NOTICES / "SHA256SUMS").read_text().splitlines():
            checksum, name = line.split("  ", 1)
            self.assertRegex(checksum, r"^[0-9a-f]{64}$")
            self.assertNotIn(name, sealed)
            self.assertEqual(digest(NOTICES / name), checksum)
            sealed[name] = checksum
        actual_files = {p.relative_to(NOTICES).as_posix() for p in NOTICES.rglob("*") if p.is_file()}
        self.assertEqual(set(sealed), indexed)
        self.assertEqual(actual_files, indexed | {"SHA256SUMS"})

    def test_actual_docker_checksum_commands_pass_in_staged_layout(self):
        result = self.run_checks()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("Cargo.lock: OK", result.stdout)
        self.assertIn("NOTICE_INDEX.json: OK", result.stdout)

    def test_lock_and_notice_tampering_both_refuse(self):
        lock = self.build / "Cargo.lock"
        original = lock.read_bytes()
        lock.write_bytes(original + b"\n")
        result = self.run_checks()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("Cargo.lock: FAILED", result.stdout)
        lock.write_bytes(original)
        index = json.loads((self.notices / "NOTICE_INDEX.json").read_text())
        notice = self.notices / index["packages"][0]["notice_files"][0]["bundle_path"]
        notice.write_bytes(notice.read_bytes() + b"\nTAMPER FIXTURE\n")
        result = self.run_checks()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("Cargo.lock: OK", result.stdout)
        self.assertIn(": FAILED", result.stdout)


if __name__ == "__main__":
    unittest.main()
