"""Synthetic checks for non-skipped POSIX smoke acceptance."""
import hashlib
from pathlib import Path
import tempfile
import unittest

from log_acceptance import InvalidLog
from supervisor_case_gate import REQUIRED_SMOKES, MINIMUM_MODELS, check_mock_evidence


def lines():
    result = []
    for name in REQUIRED_SMOKES:
        result.append(name.rsplit(".", 1)[-1] + " (" + name + ") ... ok\n")
    return ("".join(result) + f"\nRan {MINIMUM_MODELS} tests in 1.000s\n\nOK\n").encode()


def check(raw):
    with tempfile.TemporaryDirectory() as root:
        path = Path(root) / "stderr.log"; path.write_bytes(raw)
        record = {"label": "supervision-models", "exit": 0, "stop_confirmed": True,
                  "reader_eof": {"stdout": True, "stderr": True}, "readers_closed": True,
                  "outputs_closed": True, "logs": {"stderr": {"bytes": len(raw),
                  "sha256": hashlib.sha256(raw).hexdigest()}}}
        return check_mock_evidence(path, record)


class SmokeGateTests(unittest.TestCase):
    def test_complete_accepts(self):
        check(lines())

    def test_skips_missing_duplicates_and_small_suite_refuse(self):
        raw = lines()
        first = raw.splitlines(keepends=True)[0]
        for invalid in (raw.replace(b" ... ok", b" ... skipped 'no'", 1), raw.replace(first, b"", 1),
                        raw.replace(first, first + first, 1), raw.replace(f"Ran {MINIMUM_MODELS}".encode(), b"Ran 0"),
                        raw.replace(b"\nOK\n", b"\nFAILED\n")):
            with self.subTest(raw=invalid[:40]), self.assertRaises(InvalidLog):
                check(invalid)


if __name__ == "__main__":
    unittest.main()
