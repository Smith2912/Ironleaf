"""Offline comparison of two provenance-bound numeric390 streams.

This tool executes no producer or Minecraft code. ROOT supplies the invocation
and receipt pins; a stream cannot attest its own origin. Synthetic mode remains
explicit throughout the report and never establishes genuine reference parity.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import sys
from types import ModuleType

DOMAIN_SHA = "ada1de7527cb082c6fba654e3fafd39a545cee374d1c82fac512b244c8273709"
CONSUMER_SHA = "43ce804f67d29c157c07893ab734de0a54dcc26f0ccdfbe2adcb5d0ee91609b8"
CONFIG_SHA = "6637a0bbee7d18fd65e3b4c87028fd6e41492001b0a47bede4da60602d7d729a"
ORIGINAL_SOURCE = "920ddbeffdffaea697b9d757c6562a1658e89836"
ORIGINAL_ACCEPTANCE = "54c8587a182ff07642b3558673865eb090e8a680d7bc97b3a85cc8d438bce5e0"
ORIGINAL_TREE = "837a8854952a38c7da13348e2d73bb92d1a6e136"
ORIGINAL_STDOUT = "79f6f2ebb3bef55727e1bfef51fece344abbaf3ac109c0f5650dc35560c72417"
ORIGINAL_ROWS = "de60a430186c8d8529c420a422ea5b9142f7fb95ae167e97402fb1c8554fd2e6"
ORIGINAL_BINARY = "2f2fe583979bd41d3c1b8a11eb3acf2b8c036d67917a28c01b04b085ed072c69"
MAX_INPUT = 131072
MAX_REPORT = 524288
ROLES = ("original_vectors", "original_acceptance", "original_extractor",
         "official_vectors", "official_custody", "official_acceptance")


class Refused(ValueError):
    """Invalid or insufficient evidence; not a numerical mismatch."""


def need(condition, reason):
    if not condition:
        raise Refused(reason)


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def decode(raw):
    def unique(pairs):
        result = {}
        for key, value in pairs:
            need(key not in result, "duplicate_JSON_key")
            result[key] = value
        return result
    try:
        return json.loads(raw, object_pairs_hook=unique,
                          parse_constant=lambda _: need(False, "nonfinite_JSON"))
    except (UnicodeError, json.JSONDecodeError, RecursionError) as error:
        raise Refused("invalid_JSON") from error


def ordinary_path(path):
    value = os.fspath(path)
    need(type(value) is str and not value.startswith(("\\\\", "//"))
         and "://" not in value, "local_files_only")
    path = Path(os.path.abspath(path))
    for component in (path, *path.parents):
        info = component.lstat()
        need(not stat.S_ISLNK(info.st_mode)
             and not getattr(info, "st_file_attributes", 0) & 0x400,
             "symlink_or_reparse_path")
    return path


def read_pinned(path, expected_sha, maximum=MAX_INPUT):
    need(type(expected_sha) is str and re.fullmatch("[0-9a-f]{64}", expected_sha)
         and expected_sha != "0" * 64, "required_input_digest")
    path = ordinary_path(path)
    leaf = path.lstat()
    need(stat.S_ISREG(leaf.st_mode) and 0 < leaf.st_size <= maximum, "bounded_regular_input")
    flags = os.O_RDONLY | getattr(os, "O_BINARY", 0) | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0)
    fd = os.open(path, flags)
    with os.fdopen(fd, "rb") as stream:
        before = os.fstat(stream.fileno())
        need(stat.S_ISREG(before.st_mode) and 0 < before.st_size <= maximum,
             "bounded_regular_input")
        raw = stream.read(maximum + 1)
        after = os.fstat(stream.fileno())
    # Windows path stat and fstat disagree about ctime semantics. Identity uses
    # device/file index, size and last-write time rather than that ambiguous field.
    fields = ("st_dev", "st_ino", "st_size", "st_mtime_ns")
    identity = lambda info: tuple(getattr(info, key) for key in fields)
    need(len(raw) == before.st_size and identity(before) == identity(after)
         == identity(path.stat()), "input_changed_during_read")
    need(digest(raw) == expected_sha, "input_digest_mismatch")
    return raw


def load_consumer(root):
    """Reuse exact accepted original Python sources, without editing/copying them."""
    root = Path(root)
    config_raw = read_pinned(root / "numeric_config.py", CONFIG_SHA)
    consumer_raw = read_pinned(root / "numeric_consumer.py", CONSUMER_SHA)
    config = ModuleType("numeric_config")
    exec(compile(config_raw, str(root / "numeric_config.py"), "exec"), config.__dict__)
    previous = sys.modules.get("numeric_config")
    sys.modules["numeric_config"] = config
    try:
        consumer = ModuleType("ironleaf_pinned_numeric_consumer")
        exec(compile(consumer_raw, str(root / "numeric_consumer.py"), "exec"), consumer.__dict__)
    finally:
        if previous is None:
            sys.modules.pop("numeric_config", None)
        else:
            sys.modules["numeric_config"] = previous
    need(digest(config.DOMAIN_RAW) == DOMAIN_SHA, "consumer_domain_mismatch")
    return consumer


def compare_bits(original, official, domain):
    """Called only after both strict consumers and external receipt binding."""
    tuples = [(family, field, seed, *point)
              for seed in domain["seeds_signed_decimal"]
              for point in domain["points_block_xyz"]
              for family, names in (("named_input", domain["named_density_keys"]),
                                    ("raw_noise", domain["raw_noise_keys"]))
              for field in names]
    need(len(tuples) == len(set(tuples)) == len(original) == len(official) == 390,
         "comparison_domain_cardinality")
    groups = {"family": {}, "field": {}, "seed": {}}
    mismatches = []
    for index, (key, left, right) in enumerate(zip(tuples, original, official)):
        equal = left == right
        family, field, seed, x, y, z = key
        for category, name in (("family", family), ("field", field), ("seed", seed)):
            count = groups[category].setdefault(name, {"equal": 0, "mismatch": 0})
            count["equal" if equal else "mismatch"] += 1
        if not equal:
            mismatches.append({"index": index, "family": family, "field": field,
                               "seed": seed, "x": x, "y": y, "z": z,
                               "original_bits": left, "reference_bits": right})
    return {"values_compared": 390, "equal": 390 - len(mismatches),
            "mismatch": len(mismatches), "counts": groups,
            "first_mismatch": mismatches[0] if mismatches else None,
            "mismatches": mismatches}


def original_evidence(consumer, vectors, acceptance_raw, extractor_raw, mode):
    """Bind current original values to the already accepted actual ROOT chain."""
    acceptance, extractor = decode(acceptance_raw), decode(extractor_raw)
    need(type(acceptance) is dict and type(extractor) is dict, "original_receipt_shape")
    need(mode in ("reference", "synthetic"), "explicit_comparison_mode")
    if mode == "reference":
        need(digest(acceptance_raw) == ORIGINAL_ACCEPTANCE, "accepted_original_ROOT_receipt")
        need(acceptance.get("schema") == "ironleaf-root-original390-actual-qualification-acceptance-v1"
             and acceptance.get("head") == ORIGINAL_SOURCE
             and acceptance.get("tree") == ORIGINAL_TREE
             and acceptance.get("status") == "ALL_FOUR_LOCAL_WINDOWS_OPERATIONS_PASS_ORIGINAL390_DATA_SEALED"
             and acceptance.get("all_primary_identity_Job0_PIDempty_readers_env_Git_lease_guards_verified") is True,
             "accepted_original_source_and_execution")
        need(digest(vectors) == ORIGINAL_STDOUT
             and acceptance.get("sample_rows_sha256") == ORIGINAL_ROWS
             and acceptance.get("binary", {}).get("sha256") == ORIGINAL_BINARY,
             "original_fixed_source_dataset")
    else:
        need(acceptance.get("schema") == "ironleaf-synthetic-original390-acceptance-v1"
             and acceptance.get("synthetic") is True,
             "explicit_synthetic_original_receipt")
    need(acceptance.get("extractor_seal_sha256") == digest(extractor_raw), "original_extractor_seal_digest")
    need(extractor.get("source_head") == acceptance.get("head")
         and extractor.get("source_tree") == acceptance.get("tree")
         and type(acceptance.get("head")) is str
         and re.fullmatch("[0-9a-f]{40}", acceptance["head"])
         and type(acceptance.get("tree")) is str
         and re.fullmatch("[0-9a-f]{40}", acceptance["tree"]), "original_source_provenance")
    need(extractor.get("native_exit0_nootherwriters_source_env_lease_guards") is True,
         "original_extract_execution_guard")
    need(extractor.get("actual_stdout", {}).get("sha256") == digest(vectors)
         and extractor.get("actual_stdout", {}).get("bytes") == len(vectors)
         and acceptance.get("stdout", {}).get("sha256") == digest(vectors)
         and acceptance.get("stdout", {}).get("bytes") == len(vectors), "original_vector_receipts")
    result = consumer.validate_original_vectors(vectors)
    need(result["sample_rows_sha256"] == acceptance.get("sample_rows_sha256")
         == extractor.get("actual_rows_sha256"), "original_rows_receipts")
    need(extractor.get("domain", {}).get("sha256") == DOMAIN_SHA
         and result["domain_sha256"] == DOMAIN_SHA, "original_domain_receipt")
    need(type(acceptance.get("actual_values")) is int and acceptance["actual_values"] == 390
         and type(acceptance.get("actual_records")) is int and acceptance["actual_records"] == 392,
         "original_accepted_counts")
    return result


def object_value(value, reason):
    need(type(value) is dict, reason)
    return value


def official_evidence(consumer, vectors, custody_raw, acceptance_raw, expected, mode):
    receipt = object_value(decode(acceptance_raw), "official_receipt_shape")
    custody = object_value(decode(custody_raw), "official_custody_shape")
    fields = {"schema", "status", "source_binding", "vector_sha256", "rows_sha256",
              "custody_sha256", "root_evidence_sha256", "actual_run_identity"}
    if mode == "synthetic":
        need(set(receipt) == fields | {"synthetic"}
             and receipt.get("schema") == "ironleaf-synthetic-official390-acceptance-v1"
             and receipt.get("status") == "SYNTHETIC_FIXTURE_ONLY"
             and receipt.get("synthetic") is True, "explicit_synthetic_official_receipt")
    else:
        # This is a data adapter for a future externally pinned ROOT acceptance,
        # not a receipt minted by this tool and not human/runtime authorization.
        need(set(receipt) == fields
             and receipt.get("schema") == "ironleaf-root-accepted-official-numeric390-v1"
             and receipt.get("status") == "ACCEPTED_OFFICIAL_NUMERIC390",
             "accepted_official_ROOT_receipt")
    need(receipt.get("source_binding") == expected, "official_receipt_replay_or_source_mismatch")
    need(receipt["vector_sha256"] == digest(vectors)
         and receipt["custody_sha256"] == digest(custody_raw), "official_vector_custody_receipt")
    evidence = receipt["root_evidence_sha256"]
    need(type(evidence) is str and re.fullmatch("[0-9a-f]{64}", evidence)
         and evidence != "0" * 64, "official_root_evidence_pin")
    run = receipt["actual_run_identity"]
    need(type(run) is str and 0 < len(run) <= 256
         and all(32 <= ord(char) <= 126 for char in run) and run.strip(),
         "official_actual_run_identity")
    result = consumer.validate_vectors(vectors, expected, custody)
    need(receipt["rows_sha256"] == result["sample_rows_sha256"],
         "official_rows_receipt")
    result["root_evidence_sha256"] = evidence
    result["actual_run_identity"] = run
    return result


def validate_plan(plan):
    need(type(plan) is dict and set(plan) == {
        "schema", "mode", "comparator_sha256", "domain_sha256", "original_source",
        "expected_official_binding", "files"}, "exact_comparison_plan")
    need(plan["schema"] == "ironleaf-numeric390-comparison-plan-v1"
         and plan["mode"] in ("reference", "synthetic"), "comparison_plan_mode")
    need(plan["domain_sha256"] == DOMAIN_SHA, "comparison_plan_domain")
    need(plan["comparator_sha256"] == digest(Path(__file__).read_bytes()),
         "comparison_source_pin")
    source = object_value(plan["original_source"], "comparison_original_source")
    need(set(source) == {"head", "tree"}
         and all(type(value) is str and re.fullmatch("[0-9a-f]{40}", value)
                 for value in source.values()), "comparison_original_source")
    if plan["mode"] == "reference":
        need(source == {"head": ORIGINAL_SOURCE, "tree": ORIGINAL_TREE},
             "comparison_fixed_original_source")
    object_value(plan["expected_official_binding"], "comparison_expected_binding")
    files = object_value(plan["files"], "comparison_files")
    need(set(files) == set(ROLES), "required_both_origin_inputs")
    for role, item in files.items():
        need(type(item) is dict and set(item) == {"path", "bytes", "sha256"},
             "exact_file_pin:" + role)
        need(type(item["path"]) is str and 0 < len(item["path"]) <= 1024
             and type(item["bytes"]) is int and 0 < item["bytes"] <= MAX_INPUT,
             "bounded_file_pin:" + role)
        need(type(item["sha256"]) is str and re.fullmatch("[0-9a-f]{64}", item["sha256"])
             and item["sha256"] != "0" * 64, "file_digest:" + role)


def compare_bundle(plan, inputs, consumer):
    """Data API; callers must independently trust the supplied plan digest.

    CLI callers provide that digest explicitly. No producer/header/custody file
    can replace the external ROOT receipt pins, and no mode fallback exists.
    """
    try:
        validate_plan(plan)
        need(type(inputs) is dict and set(inputs) == set(ROLES), "required_both_origin_bytes")
        for role in ROLES:
            raw, pin = inputs[role], plan["files"][role]
            need(type(raw) is bytes and len(raw) == pin["bytes"]
                 and digest(raw) == pin["sha256"], "input_pin:" + role)
        acceptance = object_value(decode(inputs["original_acceptance"]), "original_acceptance_shape")
        need({key: acceptance.get(key) for key in ("head", "tree")} == plan["original_source"],
             "original_source_vs_plan")
        original = original_evidence(consumer, inputs["original_vectors"],
                                     inputs["original_acceptance"], inputs["original_extractor"], plan["mode"])
        official = official_evidence(consumer, inputs["official_vectors"], inputs["official_custody"],
                                     inputs["official_acceptance"], plan["expected_official_binding"], plan["mode"])
        domain = consumer.decode(consumer.config.DOMAIN_RAW)
        result = compare_bits(original["ordered_bits"], official["ordered_bits"], domain)
        return {
            "schema": "ironleaf-numeric390-comparison-report-v1",
            "evidence_mode": "synthetic" if plan["mode"] == "synthetic" else "ROOT-receipt-bound",
            "synthetic": plan["mode"] == "synthetic",
            "genuine_origin_independently_proved_by_tool": False,
            "full_worldgen_parity_proved": False,
            "source": {"comparator_sha256": plan["comparator_sha256"],
                       "consumer_sha256": CONSUMER_SHA, "config_sha256": CONFIG_SHA,
                       "original": plan["original_source"]},
            "domain_sha256": DOMAIN_SHA,
            "expected_official_binding": plan["expected_official_binding"],
            "official_attestation": {key: official[key]
                                     for key in ("root_evidence_sha256", "actual_run_identity")},
            "inputs": {role: {key: plan["files"][role][key] for key in ("bytes", "sha256")}
                       for role in ROLES},
            "sample_rows_sha256": {"original": original["sample_rows_sha256"],
                                   "official": official["sample_rows_sha256"]},
            "comparison": result,
            "unexplained_mismatches": result["mismatch"],
            "coverage": {"seeds": 5, "points_per_seed": 6, "named_fields": 7,
                         "raw_noises": 6, "base3d_mode": "scalar", "chunks_generated": 0},
            "limits": ["ROOT receipt origin is an external trusted-caller assertion, not software-issued authority.",
                       "No native-volume equivalence, complete terrain/router/biomes or chunk-generation parity.",
                       "No producer, Java classes, reference capture, network, build or deployment executed."]}
    except Refused:
        raise
    except (ValueError, TypeError, KeyError, AttributeError, IndexError, RecursionError) as error:
        raise Refused("malformed_or_unaccepted_evidence:" + str(error)[:180]) from error


def local_path(value, base):
    need(not value.startswith(("\\\\", "//")) and "://" not in value, "local_files_only")
    path = Path(value)
    return path if path.is_absolute() else base / path


def run_plan(path, plan_sha, consumer_root):
    """Read one externally pinned plan and its six bounded, disjoint inputs."""
    path = local_path(str(path), Path.cwd())
    try:
        plan_raw = read_pinned(path, plan_sha)
        plan = decode(plan_raw)
        validate_plan(plan)
        inputs, paths = {}, []
        for role in ROLES:
            pin = plan["files"][role]
            item = local_path(pin["path"], path.parent)
            paths.append(os.path.normcase(os.path.abspath(item)))
            try:
                inputs[role] = read_pinned(item, pin["sha256"])
            except OSError as error:
                raise Refused("input_unavailable:" + role) from error
        need(len(set(paths)) == len(paths), "origin_input_path_replay")
        # No module from a plan or vector is executed. Only these two exact
        # previously accepted original Python sources can supply the consumers.
        consumer = load_consumer(local_path(str(consumer_root), Path.cwd()))
        report = compare_bundle(plan, inputs, consumer)
        report["plan_sha256"] = digest(plan_raw)
        return report
    except Refused:
        raise
    except (OSError, ValueError, TypeError, KeyError, AttributeError, RecursionError) as error:
        raise Refused("comparison_input_refused:" + str(error)[:180]) from error


def publish(report, output):
    """Exclusive new report only. Preserve any partial file if a write fails."""
    path = local_path(str(output), Path.cwd())
    ordinary_path(path.parent)
    stem = path.name.split(".", 1)[0].upper()
    reserved = {"CON", "PRN", "AUX", "NUL"} | {f"{p}{n}" for p in ("COM", "LPT") for n in range(1, 10)}
    need(re.fullmatch("[A-Za-z0-9][A-Za-z0-9._-]{0,127}", path.name)
         and not path.name.endswith(".") and stem not in reserved, "plain_report_filename")
    raw = (json.dumps(report, sort_keys=True, separators=(",", ":"), ensure_ascii=True) + "\n").encode("ascii")
    need(len(raw) <= MAX_REPORT, "report_byte_limit")
    flags = os.O_WRONLY | os.O_CREAT | os.O_EXCL | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_BINARY", 0)
    fd = os.open(path, flags, 0o600)
    with os.fdopen(fd, "wb") as stream:
        need(stream.write(raw) == len(raw), "short_report_write")
        stream.flush()


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--plan", required=True)
    parser.add_argument("--plan-sha256", required=True, help="Externally trusted ROOT invocation pin")
    parser.add_argument("--consumer-root", required=True, help="Existing pinned numeric consumer/config directory")
    parser.add_argument("--report", required=True, help="New local filename; never overwritten")
    args = parser.parse_args(argv)
    report = None
    try:
        report = run_plan(args.plan, args.plan_sha256, args.consumer_root)
        publish(report, args.report)
    except (Refused, OSError) as error:
        print(json.dumps({"status": "REFUSED", "reason": str(error)[:240],
                          "comparison_performed": report is not None,
                          "report_published": False}), file=sys.stderr)
        return 2
    return 1 if report["comparison"]["mismatch"] else 0


if __name__ == "__main__":
    raise SystemExit(main())
