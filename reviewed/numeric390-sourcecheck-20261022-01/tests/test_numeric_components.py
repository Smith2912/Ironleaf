"""Affected synthetic component tests only; no JVM, Docker or official JAR.

Filesystem cases require POSIX and exercise tiny authored ZIPs in owned temp
roots. Skipping those cases on Windows is NOT qualification of their guards.
"""
import copy
import hashlib
import json
import os
from pathlib import Path
import stat
import tempfile
import time
import unittest
from unittest.mock import patch
import warnings
import zipfile

import numeric_config as config
import numeric_consumer as consumer
import numeric_materializer as materializer


def encoded(value):
    return json.dumps(value, separators=(",", ":")).encode("ascii") + b"\n"


def fixture():
    expected = consumer.binding({"source_scope_sha256": "a" * 64,
        "jdk_tree_sha256": "b" * 64, "run_token": "c" * 32, "human_record_sha256": "d" * 64})
    entries = json.loads(config.CLASSPATH_RAW)["entries"]
    cp = [{"path": "/world/classpath/" + r["output_name"], "bytes": r["bytes"],
           "sha256": r["sha256"], "allocated_bytes": (r["bytes"] + 4095) // 4096 * 4096,
           "device": 1, "inode": index + 1} for index, r in enumerate(entries)]
    helper = {"bytes": config.HELPER_BYTES, "sha256": config.HELPER_SHA, "device": 1, "inode": 99}
    custody = {"schema": "ironleaf-numeric-custody-v1", "source_binding": expected,
        "classpath_before": cp, "classpath_after": copy.deepcopy(cp),
        "helper_before": helper, "helper_after": dict(helper), "allocated_world_bytes": 80 * 1048576}
    header = {"kind": "header", "schema": "ironleaf-official-numeric-v1", "expected_values": 390,
        "float_format": "raw-ieee754-binary32", "domain_sha256": config.DOMAIN_SHA,
        "classpath_manifest_sha256": config.CLASSPATH_SHA, "outer_jar_sha256": config.JAR_SHA}
    domain = json.loads(config.DOMAIN_RAW)
    samples = []
    for seed in domain["seeds_signed_decimal"]:
        for x, y, z in domain["points_block_xyz"]:
            for family, names in (("named_input", domain["named_density_keys"]),
                                  ("raw_noise", domain["raw_noise_keys"])):
                for name in names:
                    samples.append({"kind": "sample", "family": family, "field": name,
                        "seed": seed, "x": x, "y": y, "z": z, "bits": "00000000"})
    samples[0]["bits"] = "80000000"  # Authored signed-zero protocol value, not a Java observation.
    return header, samples, expected, custody


def packed(header, samples):
    raw = b"".join(map(encoded, samples))
    return encoded(header) + raw + encoded({"kind": "complete", "values": 390,
        "sample_rows_sha256": hashlib.sha256(raw).hexdigest()})


def original_packed(samples, header=None, footer=None):
    return encoded(header or {"kind": "header", "schema": "ironleaf-original-numeric-v1",
        "expected_values": 390, "float_format": "raw-ieee754-binary32"}) + b"".join(map(encoded, samples)) + encoded(
        footer or {"kind": "complete", "values": 390})


class NumericConsumerTests(unittest.TestCase):
    def test_complete_synthetic390_signed_domain_and_negative_zero(self):
        h, rows, expected, custody = fixture()
        result = consumer.validate_vectors(packed(h, rows), expected, custody)
        self.assertEqual(result["numeric_values_validated"], 390)
        self.assertFalse(result["Rust_equality_or_worldgen_parity_proved"])
        self.assertEqual(rows[0]["seed"], "-9223372036854775808")
        self.assertEqual(rows[-1]["seed"], "9223372036854775807")
        original = consumer.validate_original_vectors(original_packed(rows))
        self.assertEqual(original["ordered_bits"], result["ordered_bits"])
        self.assertEqual(original["ordered_bits"][0], "80000000")
        self.assertFalse(original["genuine_origin_or_comparison_proved"])

    def test_duplicate_missing_extra_and_reordered_tuples_refused(self):
        h, rows, expected, custody = fixture()
        mutations = [rows[:-1], rows + [rows[0]], [rows[0], rows[0]] + rows[2:],
                     [rows[1], rows[0]] + rows[2:]]
        for changed in mutations:
            with self.subTest(length=len(changed)), self.assertRaises(ValueError):
                consumer.validate_vectors(packed(h, changed), expected, custody)
            with self.assertRaises(ValueError):
                consumer.validate_original_vectors(original_packed(changed))

    def test_exact_fields_coordinates_seed_and_types_not_just_count(self):
        h, rows, expected, custody = fixture()
        for key, value in [("field", "minecraft:overworld/depth"), ("family", "raw_noise"),
                           ("seed", "-09223372036854775808"), ("seed", -9223372036854775808),
                           ("x", True), ("y", -64.0), ("z", 1), ("unexpected", 0)]:
            changed = copy.deepcopy(rows)
            changed[0][key] = value
            with self.subTest(key=key, value=value), self.assertRaises(ValueError):
                consumer.validate_vectors(packed(h, changed), expected, custody)

    def test_bits_malformed_nonfinite_uppercase_and_numeric_refused(self):
        h, rows, expected, custody = fixture()
        for bits in ["0000000", "000000000", "7F800000", "7f800000", "ff800000",
                     "7fc00001", "gg000000", 0, True]:
            changed = copy.deepcopy(rows)
            changed[0]["bits"] = bits
            with self.subTest(bits=bits), self.assertRaises(ValueError):
                consumer.validate_vectors(packed(h, changed), expected, custody)

    def test_hash_completion_and_header_binding_are_required(self):
        h, rows, expected, custody = fixture()
        good = packed(h, rows)
        mutations = [good.replace(hashlib.sha256(b"".join(map(encoded, rows))).hexdigest().encode(), b"0" * 64),
                     good.rsplit(b"\n", 2)[0] + b"\n", good.replace(config.DOMAIN_SHA.encode(), b"0" * 64)]
        for raw in mutations:
            with self.subTest(bytes=len(raw)), self.assertRaises(ValueError):
                consumer.validate_vectors(raw, expected, custody)
        # Original has a distinct four-key header and two-key footer. It cannot
        # self-assert official JAR identity or a producer-side hash attestation.
        for raw in [original_packed(rows, header=h), original_packed(rows,
                footer={"kind": "complete", "values": 390, "sample_rows_sha256": "0" * 64})]:
            with self.assertRaises(ValueError):
                consumer.validate_original_vectors(raw)

    def test_duplicate_JSON_keys_and_extra_record_keys_refused(self):
        h, rows, expected, custody = fixture()
        raw = packed(h, rows).replace(b'"bits":"80000000"', b'"bits":"80000000","bits":"00000000"', 1)
        with self.assertRaisesRegex(ValueError, "duplicate_numeric_JSON_key"):
            consumer.validate_vectors(raw, expected, custody)
        changed = dict(h, extra=True)
        with self.assertRaises(ValueError):
            consumer.validate_vectors(packed(changed, rows), expected, custody)

    def test_ASCII_LF_size_and_trailing_data_are_bounded(self):
        h, rows, expected, custody = fixture()
        good = packed(h, rows)
        for raw in [b"\xef\xbb\xbf" + good, good.replace(b"\n", b"\r\n"), good[:-1],
                    good + b"{}\n", b" " * 131073]:
            with self.subTest(bytes=len(raw)), self.assertRaises(ValueError):
                consumer.validate_vectors(raw, expected, custody)

    def test_source_helper_classpath_and_allocation_custody_refused(self):
        h, rows, expected, custody = fixture()
        changes = []
        changed = copy.deepcopy(custody); changed["source_binding"]["source_scope_sha256"] = "e" * 64; changes.append(changed)
        changed = copy.deepcopy(custody); changed["helper_after"]["sha256"] = "e" * 64; changes.append(changed)
        changed = copy.deepcopy(custody); changed["classpath_after"][0]["inode"] += 1; changes.append(changed)
        changed = copy.deepcopy(custody); changed["classpath_after"] = changed["classpath_after"][:-1]; changes.append(changed)
        changed = copy.deepcopy(custody); changed["allocated_world_bytes"] = 112 * 1048576 + 1; changes.append(changed)
        for changed in changes:
            with self.assertRaises(ValueError):
                consumer.validate_vectors(packed(h, rows), expected, changed)
        wrong_expected = dict(expected, helper_sha256="e" * 64)
        with self.assertRaises(ValueError):
            consumer.validate_vectors(packed(h, rows), wrong_expected, custody)


class StageFixture:
    """Synthetic dependency seam, not a Docker/native lifecycle model."""
    @staticmethod
    def require(value, reason):
        if not value:
            raise ValueError(reason)

    @staticmethod
    def tick(deadline):
        StageFixture.require(time.monotonic() < deadline, "test_deadline")

    @staticmethod
    def ordinary_directory(path):
        for part in (path, *path.parents):
            StageFixture.require(stat.S_ISDIR(part.lstat().st_mode), "ordinary_directory_ancestry")

    @staticmethod
    def physical_tree(root, deadline):
        return sum(p.lstat().st_blocks * 512 for p in [root, *root.rglob("*")])


@unittest.skipUnless(os.name == "posix", "POSIX filesystem guard evidence is NOT RUN on Windows")
class NumericMaterializerTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.world = self.root / "world"; self.world.mkdir(mode=0o700)
        self.jar = self.root / "authored.zip"
        self.data = b"authored-synthetic-JAR-bytes"
        self.name = "META-INF/libraries/synthetic.jar"
        self.rows = [{"source_member": self.name, "output_name": "000.jar",
                      "bytes": len(self.data), "sha256": hashlib.sha256(self.data).hexdigest()}]
        self.deadline = time.monotonic() + 10

    def archive(self, entries=None):
        with warnings.catch_warnings():
            warnings.simplefilter("ignore", UserWarning)
            with zipfile.ZipFile(self.jar, "w") as archive:
                for name, data in entries or [(self.name, self.data)]:
                    archive.writestr(name, data)

    def materialize(self, rows=None, stage=StageFixture):
        return materializer._write_members(stage, self.jar, self.world / "classpath",
                                           self.rows if rows is None else rows, self.world, self.deadline)

    def test_small_authored_zip_real_file_hash_and_readonly_mode(self):
        self.archive(); self.materialize()
        output = self.world / "classpath/000.jar"
        self.assertEqual(output.read_bytes(), self.data)
        self.assertEqual(stat.S_IMODE(output.stat().st_mode), 0o400)

    def test_input_traversal_output_escape_and_repeated_rows_refused(self):
        self.archive()
        for rows in [[dict(self.rows[0], source_member="META-INF/libraries/../../escaped.jar")],
                     [dict(self.rows[0], output_name="../escaped.jar")], self.rows * 2]:
            with self.assertRaises(ValueError):
                self.materialize(rows)
        self.assertFalse((self.root / "escaped.jar").exists())

    def test_duplicate_zip_members_refused(self):
        self.archive([(self.name, self.data), (self.name, self.data)])
        with self.assertRaisesRegex(ValueError, "unique_zip_member"):
            self.materialize()

    def test_zip_symlink_and_live_destination_link_refused(self):
        info = zipfile.ZipInfo(self.name); info.create_system = 3
        info.external_attr = (stat.S_IFLNK | 0o777) << 16
        self.archive([(info, self.data)])
        with self.assertRaisesRegex(ValueError, "ordinary_exact_zip_member"):
            self.materialize()
        # A separate fresh world exercises the actual filesystem ancestor guard.
        linked = self.root / "linked-world"; linked.symlink_to(self.world, target_is_directory=True)
        with self.assertRaises(ValueError):
            materializer._write_members(StageFixture, self.jar, linked / "classpath",
                                         self.rows, linked, self.deadline)

    def test_declared_size_and_digest_fail_closed(self):
        self.archive()
        with self.assertRaisesRegex(ValueError, "ordinary_exact_zip_member"):
            self.materialize([dict(self.rows[0], bytes=len(self.data) + 1)])
        # First refusal created only its owned empty directory; no retry in production.
        (self.world / "classpath").rmdir()
        with self.assertRaisesRegex(ValueError, "complete_member_size_hash"):
            self.materialize([dict(self.rows[0], sha256="0" * 64)])

    def test_existing_output_directory_is_not_reused(self):
        self.archive(); (self.world / "classpath").mkdir()
        with self.assertRaises(FileExistsError):
            self.materialize()

    def test_allocated_cap_and_zero_progress_write_refused(self):
        self.archive()
        with patch.object(StageFixture, "physical_tree", return_value=112 * 1048576 + 1):
            with self.assertRaisesRegex(ValueError, "unchanged112MiB"):
                self.materialize()
        # Independent temporary world, preserving the earlier failed synthetic evidence.
        self.world = self.root / "second-world"; self.world.mkdir()
        with patch.object(materializer.os, "write", return_value=0):
            with self.assertRaisesRegex(ValueError, "classpath_output_progress"):
                self.materialize()

    def test_linked_outer_zip_inode_and_deadline_refused(self):
        self.archive(); os.link(self.jar, self.root / "second-link.zip")
        with self.assertRaisesRegex(ValueError, "ordinary_outer_zip"):
            self.materialize()
        self.deadline = time.monotonic() - 1
        with self.assertRaisesRegex(ValueError, "test_deadline"):
            self.materialize()
