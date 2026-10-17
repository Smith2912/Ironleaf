"""Offline original synthetic contracts; no dependency code or native execution."""
import copy
import hashlib
import importlib.util
import io
import json
from pathlib import Path
import tarfile
import tempfile
import unittest
from unittest.mock import patch

SCRIPT = Path(__file__).resolve().parents[1] / "stage-notices.py"
SPEC = importlib.util.spec_from_file_location("stage_notices", SCRIPT)
stager = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(stager)


class Notices(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="ironleaf-notice-test-")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.registry = self.root / "registry"
        self.cache = self.root / "cache"
        self.supplements = self.root / "supplements"
        for p in (self.registry, self.cache, self.supplements):
            p.mkdir()
        self.identity = "fixture-1.0.0"
        self.package = {"name": "fixture", "version": "1.0.0", "source": "registry+https://github.com/rust-lang/crates.io-index"}
        self.cargo = b'[package]\nname="fixture"\nversion="1.0.0"\nlicense="MIT"\nrepository="https://github.com/example/fixture"\n'
        self.vcs = json.dumps({"git": {"sha1": "a" * 40}, "path_in_vcs": "crates/fixture"}).encode()
        self.archive = self.cache / (self.identity + ".crate")
        self.write_archive()
        source = self.registry / self.identity
        source.mkdir()
        (source / "Cargo.toml").write_bytes(self.cargo)
        raw = b"SYNTHETIC NOTICE CONTRACT TEST ONLY\n"
        target = self.supplements / self.identity / "LICENSE-MIT"
        target.parent.mkdir()
        target.write_bytes(raw)
        self.entry = {"name": "fixture", "version": "1.0.0", "archive_sha256": self.package["checksum"],
                      "repository": "https://github.com/example/fixture", "commit": "a" * 40,
                      "path_in_vcs": "crates/fixture", "license_declaration": "MIT", "files": [{
                          "path": self.identity + "/LICENSE-MIT", "upstream_path": "LICENSE-MIT",
                          "url": "https://github.com/example/fixture/blob/" + "a" * 40 + "/LICENSE-MIT",
                          "retrieval": "authorized GitHub read-only connector", "bytes": len(raw),
                          "sha256": hashlib.sha256(raw).hexdigest(),
                          "blob_sha1": hashlib.sha1(b"blob " + str(len(raw)).encode() + b"\0" + raw).hexdigest()}]}
        self.lock = self.root / "Cargo.lock"
        self.lock.write_text('version = 4\n[[package]]\n' + ''.join(f'{k} = "{v}"\n' for k, v in self.package.items()))
        self.manifest = self.root / "supplemental.json"
        self.write_manifest()
        components = []
        for name, image in stager.COMPONENTS.items():
            components.append({"name": name, "source_image": image, "version": "1.99.0" if name == "rust-stdlib" else "fixture",
                               "origin": "https://example.test/fixture", "source_root": str(target.parent),
                               "files": [{"path": "LICENSE-MIT", "sha256": hashlib.sha256(raw).hexdigest()}]})
        self.distribution = self.root / "distribution.json"
        self.distribution.write_text(json.dumps({"components": components}))
        self.output = self.root / "output"

    def write_archive(self, extra=()):
        with tarfile.open(self.archive, "w:gz") as tar:
            for name, raw in [("Cargo.toml", self.cargo), (".cargo_vcs_info.json", self.vcs), *extra]:
                item = tarfile.TarInfo(self.identity + "/" + name)
                item.size = len(raw)
                tar.addfile(item, io.BytesIO(raw))
        self.package["checksum"] = stager.digest(self.archive)

    def write_manifest(self, entries=None):
        self.manifest.write_text(json.dumps({"schema": 1, "cargo_lock_sha256": stager.digest(self.lock),
                                             "packages": [self.entry] if entries is None else entries}))

    def verify(self, entry=None):
        return stager.verify_supplemental(self.package, self.archive, self.entry if entry is None else entry, self.supplements)

    def collect(self, supplemental=True):
        stager.collect(self.lock, self.registry, self.cache, self.distribution, self.output,
                       self.manifest if supplemental else None, self.supplements if supplemental else None)

    def test_pipeline_preserves_exact_bytes_and_manifest_binding(self):
        self.collect()
        inventory = json.loads((self.output / "inventory.json").read_text())
        self.assertEqual(inventory["supplemental_manifest_sha256"], stager.digest(self.manifest))
        self.assertEqual(inventory["packages"][0]["supplemental_files"], self.entry["files"])
        self.assertEqual((self.output / "supplemental" / self.identity / "LICENSE-MIT").read_bytes(),
                         (self.supplements / self.identity / "LICENSE-MIT").read_bytes())
        self.assertTrue((self.output / "SHA256SUMS").is_file())

    def test_no_supplement_fails_without_output(self):
        with self.assertRaisesRegex(ValueError, "license text missing"):
            self.collect(False)
        self.assertFalse(self.output.exists())

    def test_package_identity_fields(self):
        for key in ("name", "version", "archive_sha256", "repository", "commit", "path_in_vcs", "license_declaration"):
            with self.subTest(key=key):
                entry = copy.deepcopy(self.entry)
                entry[key] = "wrong"
                with self.assertRaises(ValueError):
                    self.verify(entry)

    def test_notice_identity_fields(self):
        for key in ("path", "upstream_path", "url", "retrieval", "bytes", "sha256", "blob_sha1"):
            with self.subTest(key=key):
                entry = copy.deepcopy(self.entry)
                entry["files"][0][key] = "wrong"
                with self.assertRaises(ValueError):
                    self.verify(entry)

    def test_unsafe_and_nonancestor_paths(self):
        for value in ("/LICENSE", "../LICENSE", "LICENSE\n", "LICENSE\t", "LICENSE\x7f", "LICENSE\\MIT", "other/LICENSE", "crates/elsewhere/LICENSE"):
            with self.subTest(path=value):
                entry = copy.deepcopy(self.entry)
                entry["files"][0]["upstream_path"] = value
                with self.assertRaises(ValueError):
                    self.verify(entry)

    def test_changed_missing_and_symlink_bytes(self):
        target = self.supplements / self.identity / "LICENSE-MIT"
        original = target.read_bytes()
        target.write_bytes(b"changed")
        with self.assertRaises(ValueError):
            self.verify()
        target.unlink()
        with self.assertRaises(FileNotFoundError):
            self.verify()
        alternative = self.root / "notice"
        alternative.write_bytes(original)
        target.symlink_to(alternative)
        with self.assertRaises(ValueError):
            self.verify()

    def test_internal_symlink_ancestor(self):
        target = self.supplements / self.identity
        moved = self.supplements / "alias"
        target.rename(moved)
        target.symlink_to(moved, target_is_directory=True)
        with self.assertRaisesRegex(ValueError, "symlink"):
            self.verify()

    def test_empty_and_duplicate_notice_entries(self):
        for files in ([], self.entry["files"] * 2):
            entry = copy.deepcopy(self.entry)
            entry["files"] = files
            with self.assertRaises(ValueError):
                self.verify(entry)

    def test_archive_duplicate_metadata(self):
        self.write_archive([(".cargo_vcs_info.json", self.vcs)])
        self.entry["archive_sha256"] = self.package["checksum"]
        with self.assertRaisesRegex(ValueError, "duplicate"):
            self.verify()

    def test_archive_budget(self):
        with patch.object(stager, "MAX_FILES", 1):
            with self.assertRaisesRegex(ValueError, "finite"):
                self.verify()

    def test_changed_archive(self):
        with self.archive.open("ab") as file:
            file.write(b"changed")
        with self.assertRaisesRegex(ValueError, "checksum"):
            self.verify()

    def test_dirty_and_unsafe_vcs(self):
        for vcs in ({"git": {"sha1": "a" * 40, "dirty": True}, "path_in_vcs": "crates/fixture"},
                    {"git": {"sha1": "a" * 40}, "path_in_vcs": "crates/fixture\n"}):
            self.vcs = json.dumps(vcs).encode()
            self.write_archive()
            self.entry["archive_sha256"] = self.package["checksum"]
            with self.assertRaises(ValueError):
                self.verify()

    def test_manifest_pair_lock_duplicates_and_shape(self):
        with self.assertRaises(ValueError):
            stager.load_supplemental(self.manifest, None, self.lock)
        for data in ([], {"schema": 1, "cargo_lock_sha256": "wrong", "packages": []},
                     {"schema": 1, "cargo_lock_sha256": stager.digest(self.lock), "packages": [self.entry] * 2}):
            self.manifest.write_text(json.dumps(data))
            with self.assertRaises(ValueError):
                stager.load_supplemental(self.manifest, self.supplements, self.lock)

    def test_unused_supplement_refused(self):
        entry = copy.deepcopy(self.entry)
        entry["name"] = "unused"
        self.write_manifest([self.entry, entry])
        with self.assertRaisesRegex(ValueError, "unused"):
            self.collect()
        self.assertFalse(self.output.exists())

    def test_default_existing_notice_behavior_and_unused_override(self):
        raw = b"SYNTHETIC ARCHIVED NOTICE ONLY\n"
        self.write_archive([("LICENSE-MIT", raw)])
        (self.registry / self.identity / "LICENSE-MIT").write_bytes(raw)
        self.lock.write_text('version = 4\n[[package]]\n' + ''.join(f'{k} = "{v}"\n' for k, v in self.package.items()))
        self.write_manifest()
        with self.assertRaisesRegex(ValueError, "unused"):
            self.collect()
        self.collect(False)
        self.assertEqual((self.output / "cargo" / self.identity / "LICENSE-MIT").read_bytes(), raw)

    def test_finite_notice_copy_budget(self):
        with patch.object(stager, "MAX_TOTAL_BYTES", 1):
            with self.assertRaisesRegex(ValueError, "finite"):
                self.collect()
        self.assertFalse(self.output.exists())

    def test_authors_is_not_generically_accepted(self):
        self.assertFalse(stager.NOTICE.fullmatch("AUTHORS"))
        self.assertFalse(stager.r_efi_candidate(self.package))
        self.assertTrue(stager.r_efi_candidate({"name": "r-efi", "version": "6.0.0", "checksum": stager.R_EFI_CHECKSUM}))
        self.assertFalse(stager.r_efi_candidate({"name": "r-efi", "version": "6.0.1", "checksum": stager.R_EFI_CHECKSUM}))


if __name__ == "__main__":
    unittest.main()
