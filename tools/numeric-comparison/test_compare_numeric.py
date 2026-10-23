"""Focused synthetic comparison-contract tests; no Java, Rust or network.

These authored fixtures exercise the new comparison boundary, not the old
sixteen filesystem tests and not genuine reference equality.
"""
import copy
from contextlib import contextmanager
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

import compare_numeric as comparison


def encoded(value):
    return (json.dumps(value, separators=(",", ":")) + "\n").encode("ascii")


def fixture(consumer):
    domain = json.loads(consumer.config.DOMAIN_RAW)
    rows = [{"kind": "sample", "family": family, "field": field,
             "seed": seed, "x": x, "y": y, "z": z, "bits": "00000000"}
            for seed in domain["seeds_signed_decimal"]
            for x, y, z in domain["points_block_xyz"]
            for family, names in (("named_input", domain["named_density_keys"]),
                                  ("raw_noise", domain["raw_noise_keys"]))
            for field in names]
    rows[0]["bits"] = "80000000"
    return domain, rows


def original_bytes(rows):
    return encoded({"kind": "header", "schema": "ironleaf-original-numeric-v1",
                    "expected_values": 390, "float_format": "raw-ieee754-binary32"}) + b"".join(
        map(encoded, rows)) + encoded({"kind": "complete", "values": 390})


def original_receipts(raw, rows):
    row_hash = hashlib.sha256(b"".join(map(encoded, rows))).hexdigest()
    stdout = {"bytes": len(raw), "sha256": comparison.digest(raw)}
    extractor = {"source_head": "1" * 40, "source_tree": "2" * 40,
                 "actual_stdout": stdout, "actual_rows_sha256": row_hash,
                 "domain": {"sha256": comparison.DOMAIN_SHA},
                 "native_exit0_nootherwriters_source_env_lease_guards": True}
    extractor_raw = encoded(extractor)
    receipt = {"schema": "ironleaf-synthetic-original390-acceptance-v1", "synthetic": True,
               "head": "1" * 40, "tree": "2" * 40, "stdout": stdout,
               "actual_values": 390, "actual_records": 392,
               "sample_rows_sha256": row_hash,
               "extractor_seal_sha256": comparison.digest(extractor_raw)}
    return encoded(receipt), extractor_raw


def bundle_fixture(consumer):
    domain, rows = fixture(consumer)
    original = original_bytes(rows)
    original_receipt, extractor = original_receipts(original, rows)
    expected = consumer.binding({"source_scope_sha256": "a" * 64,
                                 "jdk_tree_sha256": "b" * 64,
                                 "run_token": "c" * 32, "human_record_sha256": "d" * 64})
    plan = json.loads(consumer.config.CLASSPATH_RAW)
    entries = [{"path": "/world/classpath/" + entry["output_name"],
                "bytes": entry["bytes"], "sha256": entry["sha256"],
                "allocated_bytes": ((entry["bytes"] + 4095) // 4096) * 4096,
                "device": 1, "inode": index + 1}
               for index, entry in enumerate(plan["entries"])]
    helper = {"bytes": consumer.config.HELPER_BYTES, "sha256": consumer.config.HELPER_SHA,
              "device": 1, "inode": 99}
    custody = {"schema": "ironleaf-numeric-custody-v1", "source_binding": expected,
               "classpath_before": entries, "classpath_after": copy.deepcopy(entries),
               "helper_before": helper, "helper_after": dict(helper),
               "allocated_world_bytes": 80 * 1048576}
    samples = b"".join(map(encoded, rows))
    official = encoded({"kind": "header", "schema": "ironleaf-official-numeric-v1",
                        "expected_values": 390, "float_format": "raw-ieee754-binary32",
                        "domain_sha256": consumer.config.DOMAIN_SHA,
                        "classpath_manifest_sha256": consumer.config.CLASSPATH_SHA,
                        "outer_jar_sha256": consumer.config.JAR_SHA}) + samples + encoded(
        {"kind": "complete", "values": 390, "sample_rows_sha256": comparison.digest(samples)})
    custody_raw = encoded(custody)
    receipt = {"schema": "ironleaf-synthetic-official390-acceptance-v1",
               "status": "SYNTHETIC_FIXTURE_ONLY", "synthetic": True,
               "source_binding": expected, "vector_sha256": comparison.digest(official),
               "rows_sha256": comparison.digest(samples),
               "custody_sha256": comparison.digest(custody_raw),
               "root_evidence_sha256": "e" * 64, "actual_run_identity": "synthetic:fixture:001"}
    inputs = {"original_vectors": original, "original_acceptance": original_receipt,
              "original_extractor": extractor, "official_vectors": official,
              "official_custody": custody_raw, "official_acceptance": encoded(receipt)}
    return {"schema": "ironleaf-numeric390-comparison-plan-v1", "mode": "synthetic",
            "comparator_sha256": comparison.digest(Path(comparison.__file__).read_bytes()),
            "domain_sha256": comparison.DOMAIN_SHA,
            "original_source": {"head": "1" * 40, "tree": "2" * 40},
            "expected_official_binding": expected,
            "files": {role: {"path": role + ".json", "bytes": len(raw),
                             "sha256": comparison.digest(raw)} for role, raw in inputs.items()}}, inputs


def repin(plan, inputs, role, raw):
    inputs[role] = raw
    plan["files"][role].update(bytes=len(raw), sha256=comparison.digest(raw))


@contextmanager
def owned_temp():
    temporary = tempfile.TemporaryDirectory(prefix="ironleaf-numeric-comparison-")
    root = Path(temporary.name).resolve()
    assert root.parent == Path(tempfile.gettempdir()).resolve()
    assert root.name.startswith("ironleaf-numeric-comparison-")
    try:
        yield root
    finally:
        # Only this exclusively created synthetic-test root is recursively removed.
        assert root.resolve() == root and not root.is_symlink()
        temporary.cleanup()


class ComparisonCoreTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        # Explicit local qualified source input, never an implicit product dep.
        cls.consumer_root = (Path(__file__).resolve().parents[3]
                             / "OFFICIAL_NUMERIC_PROBE_RUNTIME_CANDIDATE_R2-20261022")
        cls.consumer = comparison.load_consumer(cls.consumer_root)

    def test_exact_raw_bits_preserve_signed_zero_and_single_bit_differences(self):
        domain, rows = fixture(self.consumer)
        left = [row["bits"] for row in rows]
        right = left.copy()
        right[0], right[7], right[389] = "00000000", "00000001", "3f800001"
        result = comparison.compare_bits(left, right, domain)
        self.assertEqual((result["values_compared"], result["equal"], result["mismatch"]),
                         (390, 387, 3))
        self.assertEqual([row["index"] for row in result["mismatches"]], [0, 7, 389])
        self.assertEqual(result["first_mismatch"]["original_bits"], "80000000")
        self.assertEqual(result["first_mismatch"]["seed"], "-9223372036854775808")
        self.assertEqual(result["counts"]["family"]["raw_noise"]["mismatch"], 2)

    def test_equal_values_account_for_every_field_family_and_seed(self):
        domain, rows = fixture(self.consumer)
        values = [row["bits"] for row in rows]
        result = comparison.compare_bits(values, values, domain)
        self.assertEqual((result["equal"], result["mismatch"], result["first_mismatch"]),
                         (390, 0, None))
        self.assertEqual(result["counts"]["family"]["named_input"]["equal"], 210)
        self.assertEqual(result["counts"]["family"]["raw_noise"]["equal"], 180)
        self.assertTrue(all(value["equal"] == 30 for value in result["counts"]["field"].values()))
        self.assertTrue(all(value["equal"] == 78 for value in result["counts"]["seed"].values()))

    def test_original_fixture_requires_explicit_synthetic_receipt(self):
        _, rows = fixture(self.consumer)
        raw = original_bytes(rows)
        receipt, extractor = original_receipts(raw, rows)
        result = comparison.original_evidence(self.consumer, raw, receipt, extractor, "synthetic")
        self.assertEqual(result["original_values_validated"], 390)
        self.assertFalse(result["genuine_origin_or_comparison_proved"])
        with self.assertRaisesRegex(comparison.Refused, "accepted_original_ROOT_receipt"):
            comparison.original_evidence(self.consumer, raw, receipt, extractor, "reference")

    def test_original_wrong_source_or_domain_is_refused_even_with_new_receipt_digest(self):
        _, rows = fixture(self.consumer)
        raw = original_bytes(rows)
        receipt_raw, extractor_raw = original_receipts(raw, rows)
        for key, value in (("source_head", "3" * 40),
                           ("domain", {"sha256": "4" * 64})):
            extractor = json.loads(extractor_raw)
            extractor[key] = value
            changed = encoded(extractor)
            receipt = json.loads(receipt_raw)
            receipt["extractor_seal_sha256"] = comparison.digest(changed)
            with self.subTest(key=key), self.assertRaises(comparison.Refused):
                comparison.original_evidence(self.consumer, raw, encoded(receipt), changed, "synthetic")

    def test_missing_duplicate_and_reordered_tuples_are_refusals_not_mismatches(self):
        _, rows = fixture(self.consumer)
        mutations = [rows[:-1], rows + [rows[0]], [rows[0], rows[0]] + rows[2:],
                     [rows[1], rows[0]] + rows[2:]]
        for changed in mutations:
            raw = original_bytes(changed)
            receipt, extractor = original_receipts(raw, changed)
            with self.subTest(length=len(changed)), self.assertRaises(ValueError):
                comparison.original_evidence(self.consumer, raw, receipt, extractor, "synthetic")

    def test_malformed_JSON_and_duplicate_receipt_keys_fail_closed(self):
        for raw in (b"{", b'{"ok":true,"ok":false}', b'{"x":NaN}', b'\xff'):
            with self.subTest(raw=raw), self.assertRaises(comparison.Refused):
                comparison.decode(raw)

    def test_receipt_execution_guard_is_not_truthy_coercion(self):
        _, rows = fixture(self.consumer)
        raw = original_bytes(rows)
        receipt_raw, extractor_raw = original_receipts(raw, rows)
        for value in (False, 1, "true", None):
            extractor = json.loads(extractor_raw)
            extractor["native_exit0_nootherwriters_source_env_lease_guards"] = value
            changed = encoded(extractor)
            receipt = json.loads(receipt_raw)
            receipt["extractor_seal_sha256"] = comparison.digest(changed)
            with self.subTest(value=value), self.assertRaises(comparison.Refused):
                comparison.original_evidence(self.consumer, raw, encoded(receipt), changed, "synthetic")


class ComparisonEntryTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.consumer_root = (Path(__file__).resolve().parents[3]
                             / "OFFICIAL_NUMERIC_PROBE_RUNTIME_CANDIDATE_R2-20261022")
        cls.consumer = comparison.load_consumer(cls.consumer_root)

    def test_complete_synthetic_pair_never_claims_genuine_parity(self):
        plan, inputs = bundle_fixture(self.consumer)
        report = comparison.compare_bundle(plan, inputs, self.consumer)
        self.assertTrue(report["synthetic"])
        self.assertEqual(report["evidence_mode"], "synthetic")
        self.assertFalse(report["genuine_origin_independently_proved_by_tool"])
        self.assertFalse(report["full_worldgen_parity_proved"])
        self.assertEqual((report["comparison"]["equal"], report["comparison"]["mismatch"]), (390, 0))

    def test_new_official_bits_produce_exact_tuple_report_after_receipt_binding(self):
        plan, inputs = bundle_fixture(self.consumer)
        lines = inputs["official_vectors"].splitlines(keepends=True)
        row = json.loads(lines[1]); row["bits"] = "00000000"; lines[1] = encoded(row)
        rows_sha = comparison.digest(b"".join(lines[1:-1]))
        lines[-1] = encoded({"kind": "complete", "values": 390, "sample_rows_sha256": rows_sha})
        repin(plan, inputs, "official_vectors", b"".join(lines))
        receipt = json.loads(inputs["official_acceptance"])
        receipt.update(vector_sha256=comparison.digest(inputs["official_vectors"]), rows_sha256=rows_sha)
        repin(plan, inputs, "official_acceptance", encoded(receipt))
        report = comparison.compare_bundle(plan, inputs, self.consumer)
        self.assertEqual((report["comparison"]["equal"], report["comparison"]["mismatch"]), (389, 1))
        mismatch = report["comparison"]["first_mismatch"]
        self.assertEqual((mismatch["field"], mismatch["original_bits"], mismatch["reference_bits"]),
                         ("minecraft:overworld/temperature", "80000000", "00000000"))

    def test_missing_null_or_wrong_official_receipt_is_never_optional(self):
        for mutation in ("missing", "null", "wrong_shape"):
            plan, inputs = bundle_fixture(self.consumer)
            if mutation == "missing":
                del inputs["official_acceptance"]
            else:
                repin(plan, inputs, "official_acceptance", b"null" if mutation == "null" else b"{}")
            with self.subTest(mutation=mutation), self.assertRaises(comparison.Refused):
                comparison.compare_bundle(plan, inputs, self.consumer)

    def test_missing_either_origin_vector_or_receipt_is_a_refusal(self):
        for role in ("original_vectors", "original_acceptance", "official_vectors", "official_acceptance"):
            plan, inputs = bundle_fixture(self.consumer)
            del inputs[role]
            with self.subTest(role=role), self.assertRaisesRegex(comparison.Refused, "required_both_origin_bytes"):
                comparison.compare_bundle(plan, inputs, self.consumer)

    def test_replayed_official_origin_source_or_run_binding_is_refused(self):
        for field, value in (("run_token", "f" * 32), ("source_scope_sha256", "f" * 64),
                             ("human_record_sha256", "f" * 64), ("domain_sha256", "f" * 64)):
            plan, inputs = bundle_fixture(self.consumer)
            receipt = json.loads(inputs["official_acceptance"])
            receipt["source_binding"][field] = value
            repin(plan, inputs, "official_acceptance", encoded(receipt))
            with self.subTest(field=field), self.assertRaisesRegex(comparison.Refused, "replay_or_source"):
                comparison.compare_bundle(plan, inputs, self.consumer)

    def test_replayed_original_receipt_and_extractor_cannot_change_plan_source(self):
        plan, inputs = bundle_fixture(self.consumer)
        extractor = json.loads(inputs["original_extractor"])
        extractor["source_head"] = "3" * 40
        repin(plan, inputs, "original_extractor", encoded(extractor))
        receipt = json.loads(inputs["original_acceptance"])
        receipt.update(head="3" * 40, extractor_seal_sha256=comparison.digest(inputs["original_extractor"]))
        repin(plan, inputs, "original_acceptance", encoded(receipt))
        with self.assertRaisesRegex(comparison.Refused, "original_source_vs_plan"):
            comparison.compare_bundle(plan, inputs, self.consumer)

    def test_input_and_consumer_source_pins_are_not_learned_from_payloads(self):
        for mutation in ("plan_domain", "plan_source", "input"):
            plan, inputs = bundle_fixture(self.consumer)
            if mutation == "plan_domain": plan["domain_sha256"] = "f" * 64
            elif mutation == "plan_source": plan["comparator_sha256"] = "f" * 64
            else: inputs["original_vectors"] += b" "
            with self.subTest(mutation=mutation), self.assertRaises(comparison.Refused):
                comparison.compare_bundle(plan, inputs, self.consumer)
        with owned_temp() as root:
            (root / "numeric_config.py").write_text("raise RuntimeError('must not execute')", encoding="ascii")
            with self.assertRaisesRegex(comparison.Refused, "input_digest_mismatch"):
                comparison.load_consumer(root)

    def test_custody_helper_and_classpath_mismatches_remain_refusals(self):
        for member in ("helper_after", "classpath_after"):
            plan, inputs = bundle_fixture(self.consumer)
            custody = json.loads(inputs["official_custody"])
            if member == "helper_after": custody[member]["sha256"] = "f" * 64
            else: custody[member][0]["inode"] += 1
            repin(plan, inputs, "official_custody", encoded(custody))
            receipt = json.loads(inputs["official_acceptance"])
            receipt["custody_sha256"] = comparison.digest(inputs["official_custody"])
            repin(plan, inputs, "official_acceptance", encoded(receipt))
            with self.subTest(member=member), self.assertRaises(comparison.Refused):
                comparison.compare_bundle(plan, inputs, self.consumer)

    def test_synthetic_receipts_cannot_be_promoted_by_mode_or_schema_spelling(self):
        plan, inputs = bundle_fixture(self.consumer)
        with self.assertRaisesRegex(comparison.Refused, "accepted_official_ROOT_receipt"):
            comparison.official_evidence(self.consumer, inputs["official_vectors"],
                inputs["official_custody"], inputs["official_acceptance"],
                plan["expected_official_binding"], "reference")
        plan["mode"] = "reference"
        with self.assertRaisesRegex(comparison.Refused, "comparison_fixed_original_source"):
            comparison.compare_bundle(plan, inputs, self.consumer)

    def test_proposed_future_receipt_adapter_is_exact_data_only_not_origin_proof(self):
        plan, inputs = bundle_fixture(self.consumer)
        receipt = json.loads(inputs["official_acceptance"])
        del receipt["synthetic"]
        receipt.update(schema="ironleaf-root-accepted-official-numeric390-v1",
                       status="ACCEPTED_OFFICIAL_NUMERIC390")
        # Hypothetical adapter syntax over entirely authored fixtures. No ROOT
        # receipt was issued and no reference-origin report is produced here.
        result = comparison.official_evidence(self.consumer, inputs["official_vectors"],
            inputs["official_custody"], encoded(receipt), plan["expected_official_binding"], "reference")
        self.assertFalse(result["Rust_equality_or_worldgen_parity_proved"])
        mutations = [("actual_run_identity", ""), ("actual_run_identity", "x" * 257),
                     ("actual_run_identity", "bad\nidentity"), ("root_evidence_sha256", "0" * 64),
                     ("rows_sha256", "f" * 64), ("unrecognized_claim", True)]
        for key, value in mutations:
            changed = dict(receipt); changed[key] = value
            with self.subTest(key=key, value=value), self.assertRaises(comparison.Refused):
                comparison.official_evidence(self.consumer, inputs["official_vectors"],
                    inputs["official_custody"], encoded(changed), plan["expected_official_binding"], "reference")

    def test_actual_accepted_original_chain_binds_but_missing_official_receipt_still_refuses(self):
        coord = self.consumer_root.parent
        accepted_root = coord / "ORIGINAL_NUMERIC_PRODUCER_CHECKS_R2-20261022"
        paths = {"original_vectors": accepted_root / "04-original-extract/stdout.log",
                 "original_acceptance": coord / "ORIGINAL_NUMERIC_PRODUCER_ROOT_ACTUAL_ACCEPTANCE-20261022.json",
                 "original_extractor": accepted_root / "ACTUAL_ORIGINAL_EXTRACTOR_SEAL.json"}
        expected = {"original_vectors": comparison.ORIGINAL_STDOUT,
                    "original_acceptance": comparison.ORIGINAL_ACCEPTANCE,
                    "original_extractor": "54eba54626b8c43617c0ebb80cee07246b568d5040e023017168fe8fefa255fe"}
        originals = {role: comparison.read_pinned(path, expected[role]) for role, path in paths.items()}
        result = comparison.original_evidence(self.consumer, originals["original_vectors"],
            originals["original_acceptance"], originals["original_extractor"], "reference")
        self.assertEqual(result["sample_rows_sha256"], comparison.ORIGINAL_ROWS)
        with owned_temp() as root:
            plan, inputs = bundle_fixture(self.consumer)
            plan.update(mode="reference", original_source={"head": comparison.ORIGINAL_SOURCE,
                                                          "tree": comparison.ORIGINAL_TREE})
            for role, path in paths.items():
                plan["files"][role] = {"path": str(path), "bytes": len(originals[role]), "sha256": expected[role]}
            for role in ("official_vectors", "official_custody"):
                (root / plan["files"][role]["path"]).write_bytes(inputs[role])
            plan["files"]["official_acceptance"] = {"path": "NOT-ISSUED-official-ROOT-receipt.json",
                                                      "bytes": 1, "sha256": "f" * 64}
            raw = encoded(plan); path = root / "plan.json"; path.write_bytes(raw)
            with self.assertRaisesRegex(comparison.Refused, "input_unavailable:official_acceptance"):
                comparison.run_plan(path, comparison.digest(raw), self.consumer_root)

    def test_origin_stream_swap_is_refused_even_if_receipts_are_rehashed(self):
        plan, inputs = bundle_fixture(self.consumer)
        wrong = inputs["official_vectors"]
        receipt, extractor = original_receipts(wrong, [])
        repin(plan, inputs, "original_vectors", wrong)
        repin(plan, inputs, "original_acceptance", receipt)
        repin(plan, inputs, "original_extractor", extractor)
        with self.assertRaises(comparison.Refused):
            comparison.compare_bundle(plan, inputs, self.consumer)

    def test_nested_malformed_evidence_is_refused_without_unhandled_traceback(self):
        for field in ("stdout", "head", "actual_values"):
            plan, inputs = bundle_fixture(self.consumer)
            receipt = json.loads(inputs["original_acceptance"])
            receipt[field] = []
            repin(plan, inputs, "original_acceptance", encoded(receipt))
            with self.subTest(field=field), self.assertRaises(comparison.Refused):
                comparison.compare_bundle(plan, inputs, self.consumer)

    def test_cli_seals_plan_and_publishes_new_synthetic_report_only(self):
        with owned_temp() as root:
            plan, inputs = bundle_fixture(self.consumer)
            for role, raw in inputs.items(): (root / plan["files"][role]["path"]).write_bytes(raw)
            plan_raw = encoded(plan); (root / "plan.json").write_bytes(plan_raw)
            output = root / "report.json"
            args = [sys.executable, "-I", "-S", "-B", comparison.__file__,
                    "--plan", str(root / "plan.json"), "--plan-sha256", comparison.digest(plan_raw),
                    "--consumer-root", str(self.consumer_root), "--report", str(output)]
            result = subprocess.run(args, capture_output=True, timeout=10)
            self.assertEqual((result.returncode, result.stdout, result.stderr), (0, b"", b""))
            report_raw = output.read_bytes(); report = json.loads(report_raw)
            self.assertTrue(report["synthetic"])
            self.assertEqual(report["plan_sha256"], comparison.digest(plan_raw))
            self.assertLessEqual(len(report_raw), comparison.MAX_REPORT)
            refused = subprocess.run(args, capture_output=True, timeout=10)
            self.assertEqual(refused.returncode, 2)
            self.assertEqual(output.read_bytes(), report_raw)
            # Missing reference receipt creates no report, never a fallback result.
            (root / plan["files"]["official_acceptance"]["path"]).unlink()
            args[-1] = str(root / "missing-report.json")
            refused = subprocess.run(args, capture_output=True, timeout=10)
            self.assertEqual(refused.returncode, 2)
            self.assertFalse((root / "missing-report.json").exists())
            self.assertIn(b"input_unavailable:official_acceptance", refused.stderr)

    def test_pinned_plan_mutation_or_nonlocal_path_refuses_before_comparison(self):
        with owned_temp() as root:
            raw = encoded({"schema": "not-the-plan"}); path = root / "plan.json"
            path.write_bytes(raw)
            with self.assertRaisesRegex(comparison.Refused, "input_digest_mismatch"):
                comparison.run_plan(path, "f" * 64, self.consumer_root)
        for value in ("https://example.invalid/a", "//remote/share/a", "\\\\remote\\share\\a"):
            with self.subTest(value=value), self.assertRaises(comparison.Refused):
                comparison.local_path(value, Path.cwd())

    def test_bounded_input_requires_an_ordinary_local_file_before_open(self):
        with owned_temp() as root:
            for item in (root, root / "empty.json"):
                if item != root: item.write_bytes(b"")
                with self.subTest(path=item), self.assertRaisesRegex(comparison.Refused, "bounded_regular_input"):
                    comparison.read_pinned(item, "a" * 64)
        with self.assertRaisesRegex(comparison.Refused, "local_files_only"):
            comparison.read_pinned("\\\\not-contacted\\share\\file", "a" * 64)

    def test_cli_exact_mismatch_has_exit_one_and_a_complete_report(self):
        with owned_temp() as root:
            plan, inputs = bundle_fixture(self.consumer)
            lines = inputs["official_vectors"].splitlines(keepends=True)
            changed = json.loads(lines[1]); changed["bits"] = "00000000"; lines[1] = encoded(changed)
            rows_sha = comparison.digest(b"".join(lines[1:-1]))
            lines[-1] = encoded({"kind": "complete", "values": 390, "sample_rows_sha256": rows_sha})
            repin(plan, inputs, "official_vectors", b"".join(lines))
            receipt = json.loads(inputs["official_acceptance"])
            receipt.update(vector_sha256=comparison.digest(inputs["official_vectors"]), rows_sha256=rows_sha)
            repin(plan, inputs, "official_acceptance", encoded(receipt))
            for role, raw in inputs.items(): (root / plan["files"][role]["path"]).write_bytes(raw)
            plan_raw = encoded(plan); (root / "plan.json").write_bytes(plan_raw)
            output = root / "mismatch.json"
            result = subprocess.run([sys.executable, "-I", "-S", "-B", comparison.__file__,
                "--plan", str(root / "plan.json"), "--plan-sha256", comparison.digest(plan_raw),
                "--consumer-root", str(self.consumer_root), "--report", str(output)],
                capture_output=True, timeout=10)
            self.assertEqual((result.returncode, result.stdout, result.stderr), (1, b"", b""))
            report = json.loads(output.read_bytes())
            self.assertEqual((report["comparison"]["values_compared"], report["comparison"]["mismatch"]), (390, 1))
            self.assertTrue(report["synthetic"])

    def test_report_bound_reserved_names_and_exclusive_output(self):
        with owned_temp() as root:
            for name in ("CON.json", "LPT1.txt", "trailing.", ".."):
                with self.subTest(name=name), self.assertRaises(comparison.Refused):
                    comparison.publish({}, root / name)
            with self.assertRaisesRegex(comparison.Refused, "report_byte_limit"):
                comparison.publish({"large": "x" * comparison.MAX_REPORT}, root / "large.json")


if __name__ == "__main__":
    unittest.main()
