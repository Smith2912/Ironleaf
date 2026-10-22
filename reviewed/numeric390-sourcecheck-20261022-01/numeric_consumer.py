"""Strict finite numeric protocol consumer. No I/O or execution at import.

Synthetic acceptance proves this parser's contract only. Genuine origin still
depends on the independently admitted worker, custody and process/export seals.
"""
import hashlib
import json
import re

import numeric_config as config


def need(ok, reason):
    if not ok:
        raise ValueError(reason)


def decode(raw):
    def unique(pairs):
        result = {}
        for key, value in pairs:
            need(key not in result, "duplicate_numeric_JSON_key")
            result[key] = value
        return result
    return json.loads(raw, object_pairs_hook=unique,
                      parse_constant=lambda _: need(False, "nonfinite_JSON"))


def binding(consent):
    result = {
        "purpose": "official-numeric390-v1",
        "source_scope_sha256": consent["source_scope_sha256"],
        "jre_tree_sha256": consent["jdk_tree_sha256"],
        "run_token": consent["run_token"],
        "human_record_sha256": consent["human_record_sha256"],
        "jar_sha256": config.JAR_SHA,
        "helper_sha256": config.HELPER_SHA,
        "helper_source_sha256": config.SOURCE_SHA,
        "classpath_manifest_sha256": config.CLASSPATH_SHA,
        "domain_sha256": config.DOMAIN_SHA,
    }
    for key, value in result.items():
        if key == "purpose":
            continue
        size = 32 if key == "run_token" else 64
        need(type(value) is str and re.fullmatch("[0-9a-f]{" + str(size) + "}", value)
             and value != "0" * size, "source_binding_digest_or_token")
    return result


def validate_custody(custody, expected):
    need(type(custody) is dict and set(custody) == {
        "schema", "source_binding", "classpath_before", "classpath_after",
        "helper_before", "helper_after", "allocated_world_bytes"}, "numeric_custody_shape")
    need(custody["schema"] == "ironleaf-numeric-custody-v1"
         and custody["source_binding"] == expected, "exact_numeric_source_binding")
    plan = decode(config.CLASSPATH_RAW)
    before, after = custody["classpath_before"], custody["classpath_after"]
    need(type(before) is list and type(after) is list and before == after and len(before) == 40,
         "classpath40_bookends")
    for actual, row in zip(before, plan["entries"]):
        need(type(actual) is dict and set(actual) == {
            "path", "bytes", "sha256", "allocated_bytes", "device", "inode"}, "classpath_record_shape")
        need(actual["path"] == "/world/classpath/" + row["output_name"]
             and type(actual["bytes"]) is int and actual["bytes"] == row["bytes"]
             and actual["sha256"] == row["sha256"], "classpath_actual_identity")
        need(all(type(actual[key]) is int and actual[key] > 0
                 for key in ("allocated_bytes", "device", "inode")), "classpath_physical_identity")
    helper = custody["helper_before"]
    need(type(helper) is dict and helper == custody["helper_after"]
         and set(helper) == {"bytes", "sha256", "device", "inode"}
         and type(helper["bytes"]) is int and helper["bytes"] == config.HELPER_BYTES
         and helper["sha256"] == config.HELPER_SHA
         and all(type(helper[k]) is int and helper[k] > 0 for k in ("device", "inode")),
         "helper_actual_identity_bookends")
    need(type(custody["allocated_world_bytes"]) is int
         and sum(row["allocated_bytes"] for row in before)
         <= custody["allocated_world_bytes"] <= 112 * 1048576, "actual_world112MiB")


def _sample_rows(lines):
    need(hashlib.sha256(config.DOMAIN_RAW).hexdigest() == config.DOMAIN_SHA, "pinned_numeric_domain")
    domain = decode(config.DOMAIN_RAW)
    tuples = []
    for seed in domain["seeds_signed_decimal"]:
        for point in domain["points_block_xyz"]:
            for family, names in (("named_input", domain["named_density_keys"]),
                                  ("raw_noise", domain["raw_noise_keys"])):
                for name in names:
                    tuples.append((family, name, seed, *point))
    need(len(tuples) == len(set(tuples)) == 390, "unique_fixed_domain")
    need(len(lines) == 390, "exact390_sample_rows")
    bits_result = []
    for line, expected_tuple in zip(lines, tuples):
        row = decode(line)
        need(type(row) is dict and set(row) == {
            "kind", "family", "field", "seed", "x", "y", "z", "bits"}, "exact_sample_shape")
        need(row["kind"] == "sample" and type(row["seed"]) is str
             and all(type(row[k]) is int for k in ("x", "y", "z"))
             and (row["family"], row["field"], row["seed"], row["x"], row["y"], row["z"])
             == expected_tuple, "exact_ordered_tuple_and_types")
        bits = row["bits"]
        need(type(bits) is str and re.fullmatch("[0-9a-f]{8}", bits)
             and int(bits, 16) & 0x7f800000 != 0x7f800000, "finite_raw_binary32_bits")
        bits_result.append(bits)
    return bits_result, hashlib.sha256(b"".join(lines)).hexdigest()


def validate_vectors(raw, expected_binding, custody):
    need(type(raw) is bytes and 0 < len(raw) <= 131072 and raw.isascii()
         and b"\r" not in raw and raw.endswith(b"\n"), "finite_ASCII_LF_vectors")
    # Expected identity is supplied by source-bound admitted callbacks, never
    # learned from the untrusted payload or its own custody report.
    expected = binding({"source_scope_sha256": expected_binding["source_scope_sha256"],
                        "jdk_tree_sha256": expected_binding["jre_tree_sha256"],
                        "run_token": expected_binding["run_token"],
                        "human_record_sha256": expected_binding["human_record_sha256"]})
    need(expected_binding == expected, "caller_exact_expected_binding")
    validate_custody(custody, expected)
    need(hashlib.sha256(config.DOMAIN_RAW).hexdigest() == config.DOMAIN_SHA
         and hashlib.sha256(config.CLASSPATH_RAW).hexdigest() == config.CLASSPATH_SHA,
         "pinned_fixed_domain_and_classpath")
    lines = raw.splitlines(keepends=True)
    need(len(lines) == 392, "exact392_records")
    header = decode(lines[0])
    need(header == {"kind": "header", "schema": "ironleaf-official-numeric-v1",
                    "expected_values": 390, "float_format": "raw-ieee754-binary32",
                    "domain_sha256": config.DOMAIN_SHA,
                    "classpath_manifest_sha256": config.CLASSPATH_SHA,
                    "outer_jar_sha256": config.JAR_SHA}
         and type(header.get("expected_values")) is int, "exact_numeric_header")
    ordered_bits, rows_hash = _sample_rows(lines[1:-1])
    trailer = decode(lines[-1])
    need(trailer == {"kind": "complete", "values": 390, "sample_rows_sha256": rows_hash}
         and type(trailer.get("values")) is int, "complete_numeric_rows_hash")
    return {"numeric_values_validated": 390, "sample_rows_sha256": rows_hash,
            "ordered_bits": ordered_bits,
            "source_binding": expected, "Rust_equality_or_worldgen_parity_proved": False}


def validate_original_vectors(raw):
    """Parse original-product bytes only; external ROOT seals attest their origin.

    Original frames intentionally contain no official artifact claims or hash.
    Matching parsed values alone never establishes a genuine comparison.
    """
    need(type(raw) is bytes and 0 < len(raw) <= 131072 and raw.isascii()
         and b"\r" not in raw and raw.endswith(b"\n"), "finite_original_ASCII_LF")
    lines = raw.splitlines(keepends=True)
    need(len(lines) == 392, "original_exact392_records")
    header, footer = decode(lines[0]), decode(lines[-1])
    need(header == {"kind": "header", "schema": "ironleaf-original-numeric-v1",
                    "expected_values": 390, "float_format": "raw-ieee754-binary32"}
         and type(header.get("expected_values")) is int, "distinct_exact_original_header")
    need(footer == {"kind": "complete", "values": 390}
         and type(footer.get("values")) is int, "exact_original_completion_without_source_hash")
    ordered_bits, rows_hash = _sample_rows(lines[1:-1])
    return {"original_values_validated": 390, "ordered_bits": ordered_bits,
            "sample_rows_sha256": rows_hash, "stdout_sha256": hashlib.sha256(raw).hexdigest(),
            "domain_sha256": config.DOMAIN_SHA, "genuine_origin_or_comparison_proved": False,
            "required_external_attestation": "ROOT-accepted exact original source/binary/stdout seal; genuine comparison also needs ROOT-accepted official runtime/export seal"}
