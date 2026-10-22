"""One explicit ROOT-admitted 16-case synthetic source check, no subprocesses.

This entry itself supplies no process supervisor or execution authority. An
existing qualified owner must pin/supervise its exact POSIX Python invocation.
"""
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import sys
import unittest

ROOT = Path(__file__).absolute().parent


def need(ok, reason):
    if not ok:
        raise RuntimeError(reason)


def load(name, path):
    need(name not in sys.modules, "exact_own_test_module_collision")
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


def main():
    need(os.name == "posix" and sys.flags.isolated and sys.flags.no_site
         and sys.flags.dont_write_bytecode, "qualified_POSIX_isolated_route_no_skipped_filesystem_proof")
    need(len(sys.argv) == 3 and sys.argv[1] == "--admitted-source-checks"
         and Path(sys.argv[2]).absolute() == ROOT / "ROOT_SOURCE_CHECK_ADMISSION.json",
         "one_exact_source_check_entry")
    manifest_raw = (ROOT / "SOURCE_CHECK_MANIFEST.json").read_bytes()
    need(len(manifest_raw) <= 1048576, "bounded_test_source_manifest")
    admission_raw = Path(sys.argv[2]).read_bytes()
    need(len(admission_raw) <= 16384, "bounded_test_admission")
    admission = json.loads(admission_raw)
    need(admission.get("schema") == "ironleaf-root-numeric-components-source-check-v1"
         and admission.get("admitted") is True
         and admission.get("scope") == "one-synthetic-numeric-components16"
         and admission.get("source_manifest_sha256") == hashlib.sha256(manifest_raw).hexdigest()
         and admission.get("entry_sha256") == hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
         "ROOT_exact_source_entry_and_owned_supervision_admission")
    manifest = json.loads(manifest_raw)
    before_env = os.environ.copy()

    def preserved():
        for row in manifest["files"]:
            path = ROOT.joinpath(*row["path"].split("/"))
            need(path.is_relative_to(ROOT) and ".." not in path.parts and not path.is_symlink(),
                 "owned_exact_test_source")
            raw = path.read_bytes()
            need(len(raw) == row["bytes"] and hashlib.sha256(raw).hexdigest() == row["sha256"],
                 "unchanged_exact_test_source_bytes")
        return True

    preserved()
    load("numeric_config", ROOT / "numeric_config.py")
    load("numeric_consumer", ROOT / "numeric_consumer.py")
    load("numeric_materializer", ROOT / "numeric_materializer.py")
    tests = load("pinned_numeric_component_tests", ROOT / "tests/test_numeric_components.py")
    suite = unittest.TestSuite([
        unittest.defaultTestLoader.loadTestsFromTestCase(tests.NumericConsumerTests),
        unittest.defaultTestLoader.loadTestsFromTestCase(tests.NumericMaterializerTests),
    ])
    need(suite.countTestCases() == 16, "exact16_new_affected_cases")
    result = unittest.TextTestRunner(verbosity=2).run(suite)
    need(preserved() and os.environ == before_env, "source_and_whole_environment_preserved")
    need(result.testsRun == 16 and not result.skipped and result.wasSuccessful(),
         "actual16pass_no_skips_or_synthetic_genuine_claim")
    print("NUMERIC_COMPONENTS_SYNTHETIC_PASS cases=16 genuine_vectors=0")


if __name__ == "__main__":
    main()
