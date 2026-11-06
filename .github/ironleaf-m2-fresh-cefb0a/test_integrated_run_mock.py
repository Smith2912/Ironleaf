"""Synthetic integration against the actual draft run() and case gate.

Uses real tiny children and pipes; process identity, group stop, selector,
resource and signal operations are mocked on Windows. Not Linux custody proof.
"""
import ast
import hashlib
import io
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time
from types import SimpleNamespace
import unittest

from supervisor_case_gate import check_case_evidence
from test_log_draft_mock import BEGIN, END, block
from log_acceptance import InvalidLog

HERE = Path(__file__).resolve().parent


class IntegratedRun(unittest.TestCase):
    def test_real_run_and_gate_with_synthetic_child(self):
        tree = ast.parse((HERE / "qualify_nativefrontend26a5520.py").read_text(encoding="utf8"))
        wanted = {"require", "error_details", "finalize_io", "run"}
        selected = [n for n in tree.body if isinstance(n, ast.FunctionDef) and n.name in wanted]
        self.assertEqual({n.name for n in selected}, wanted)

        class Selector:
            def __init__(self): self.mapping = {}
            def register(self, stream, _event, data): self.mapping[stream] = SimpleNamespace(fileobj=stream, data=data)
            def unregister(self, stream): self.mapping.pop(stream)
            def get_map(self): return self.mapping
            def select(self, _timeout): return [(v, 1) for v in list(self.mapping.values())]
            def close(self): self.mapping.clear()

        with tempfile.TemporaryDirectory() as temp:
            base = Path(temp); (base / "evidence").mkdir(); children = []; events = []
            def launch(argv, **kwargs):
                kwargs.pop("preexec_fn", None); kwargs.pop("start_new_session", None)
                child = subprocess.Popen(argv, **kwargs); children.append(child); return child
            def processes():
                owner = (0, 0, "owner", "R", 0)
                if not children: return {os.getpid(): owner}
                pid = children[-1].pid
                return {pid: (os.getpid(), pid, "child", "R", pid), os.getpid(): owner}
            proxy_signal = SimpleNamespace(SIG_BLOCK=0, SIG_SETMASK=1, SIGTERM=15, SIGINT=2,
                                           pthread_sigmask=lambda *args: set())
            stream = SimpleNamespace(stdout=SimpleNamespace(buffer=io.BytesIO()),
                                     stderr=SimpleNamespace(buffer=io.BytesIO()), exc_info=sys.exc_info)
            scope = {"Path": Path, "os": os, "sys": stream, "time": time, "hashlib": hashlib,
                     "signal": proxy_signal, "subprocess": SimpleNamespace(Popen=launch, PIPE=subprocess.PIPE),
                     "selectors": SimpleNamespace(DefaultSelector=Selector, EVENT_READ=1),
                     "BASE": base, "SOURCE": base, "ENV": dict(os.environ), "MIB": 1024**2,
                     "EVIDENCE": 32*1024**2, "events": events, "known": {}, "ancestry": {},
                     "console_bytes": 0, "phase": "init", "supervisor_identity": None,
                     "sample": lambda: None, "headroom": lambda: 1024**3, "allocated": lambda _: 0,
                     "processes": processes, "launch_identity": lambda _: (os.getpid(), "owner"),
                     "owned_snapshot": lambda *args: {}, "peek_exit": lambda child: child.poll(),
                     "stop": lambda child, _: child.wait(timeout=3)}
            exec(compile(ast.Module(body=selected, type_ignores=[]), "draft-run", "exec"), scope)
            payload = BEGIN + block() + END + b"0\n"
            code = "import sys; sys.stdout.buffer.write(bytes.fromhex(sys.argv[1]))"
            scope["run"]("storage-tests", [sys.executable, "-c", code, payload.hex()], 10)
            row = next(e for e in events if e.get("label") == "storage-tests")
            path = base / "evidence/storage-tests.stdout.log"
            self.assertEqual(check_case_evidence(path, row, {"shared_alpha_host": ["fresh_case"]}),
                             {"shared_alpha_host": 1})
            path.write_bytes(payload + b"late")
            with self.assertRaises(InvalidLog):
                check_case_evidence(path, row, {"shared_alpha_host": ["fresh_case"]})


if __name__ == "__main__":
    unittest.main()
