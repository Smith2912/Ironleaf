"""Synthetic parser checks only; no native library or compiler is loaded."""
import unittest
from cargo_adapter import BEGIN, END
from log_acceptance import InvalidLog, accept

CASE = "ffi::tests::qualified_native_worker_pairs_and_retained_cfb8_fixture"
EXPECTED = {"ironleaf_native_offline_candidate": [CASE]}

def sample(case=CASE, result="ok", count=1):
    return (BEGIN + b"     Running unittests src/lib.rs (/tmp/ironleaf_native_offline_candidate-abcdef01)\n\n" +
            f"running {count} test\ntest {case} ... {result}\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out; finished in 0.01s\n".encode() + END + b"0\n")

class NativeCaseGateTests(unittest.TestCase):
    def test_exact_synthetic_provider_case(self):
        accept(sample(), EXPECTED, allow_filtered=True, exact_cases=True)

    def test_missing_wrong_or_ignored_provider_case_refuses(self):
        for raw in (sample(case="wrong"), sample(result="ignored"), sample(count=0)):
            with self.subTest(raw=raw), self.assertRaises(InvalidLog):
                accept(raw, EXPECTED, allow_filtered=True, exact_cases=True)

ALLOCATOR_CASES = [
    "session_pipeline::connection_generation_tests::generation_never_wraps_or_reuses_after_exhaustion",
    "session_pipeline::connection_generation_tests::concurrent_allocations_are_distinct",
]

class AllocatorCaseGateTests(unittest.TestCase):
    def test_two_exact_cases_and_zero_test_refusal(self):
        header = BEGIN + b"     Running unittests src/lib.rs (/tmp/ironleaf_playtest_host-abcdef01)\n\n"
        cases = "".join(f"test {case} ... ok\n" for case in ALLOCATOR_CASES).encode()
        summary = b"test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 3 filtered out; finished in 0.01s\n"
        accept(header + b"running 2 tests\n" + cases + summary + END + b"0\n",
               {"ironleaf_playtest_host": ALLOCATOR_CASES}, allow_filtered=True, exact_cases=True)
        zero = header + b"running 0 tests\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 3 filtered out; finished in 0.01s\n" + END + b"0\n"
        with self.assertRaises(InvalidLog):
            accept(zero, {"ironleaf_playtest_host": ALLOCATOR_CASES}, allow_filtered=True, exact_cases=True)
