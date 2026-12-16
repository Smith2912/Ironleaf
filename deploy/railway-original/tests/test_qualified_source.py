"""Exercise the source pin interface offline. No credentials or Railway writes."""

import contextlib
import importlib.util
import io
import json
from pathlib import Path
import subprocess
import unittest
from unittest import mock


SPEC = importlib.util.spec_from_file_location(
    "qualified_source", Path(__file__).resolve().parents[1] / "qualified_source.py"
)
gate = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(gate)
SHA = "a" * 40
OLD = "f" * 40


class Qualification(unittest.TestCase):
    def setUp(self):
        self.source = {"repo": gate.REPO, "branch": "main", "commitSha": OLD}
        self.runs = {"total_count": 2, "workflow_runs": []}
        self.jobs = {}
        for run_id, (path, names) in enumerate(gate.REQUIRED.items(), 1):
            success = dict(head_sha=SHA, run_attempt=2, status="completed", conclusion="success")
            self.runs["workflow_runs"].append(dict(
                success, id=run_id, path=path, run_number=5, event="push", head_branch="main",
                repository={"full_name": gate.REPO}, head_repository={"full_name": gate.REPO},
            ))
            self.jobs[run_id] = [dict(success, name=name, run_id=run_id) for name in names]

    def github(self, command, **kwargs):
        self.assertEqual(command[:4], ["gh", "api", "--hostname", "github.com"])
        endpoint = command[4].split("/actions/")[1]
        paths = {f"runs/{i}/attempts/2/jobs?per_page=100": i for i in self.jobs}
        if endpoint in paths:
            jobs = self.jobs[paths[endpoint]]
            page = {"total_count": len(jobs), "jobs": jobs}
        else:
            self.assertEqual(endpoint, f"runs?head_sha={SHA}&event=push&branch=main&per_page=100")
            page = self.runs
        return subprocess.CompletedProcess(command, 0, stdout=json.dumps(page))

    def run_gate(self, *args, expect=1, api=None):
        out = io.StringIO()
        with mock.patch.object(subprocess, "run", side_effect=api or self.github), \
                contextlib.redirect_stderr(io.StringIO()), contextlib.redirect_stdout(out):
            result = gate.main(list(args))
        self.assertEqual(result, expect)
        if result == 0:
            self.source = json.loads(out.getvalue())
        else:
            self.assertEqual(out.getvalue(), "")
            self.assertEqual(self.source["commitSha"], OLD)

    def test_failed_run_leaves_disposable_source_pinned_until_success(self):
        run = self.runs["workflow_runs"][1]
        run["conclusion"] = "failure"
        self.run_gate(SHA)
        run["conclusion"] = "success"
        self.run_gate(SHA, expect=0)
        self.assertEqual(self.source, {"repo": gate.REPO, "branch": "main", "commitSha": SHA})
        self.run_gate(SHA, "--running-sha", self.source["commitSha"], expect=0)

    def test_older_green_is_not_enough(self):
        self.runs["workflow_runs"].append(dict(
            self.runs["workflow_runs"][0], run_number=6, status="queued", conclusion=None
        ))
        self.runs["total_count"] += 1
        self.run_gate(SHA)

    def test_missing_untrusted_and_mismatched_evidence(self):
        for area, key, value in [
            ("run", "event", "workflow_dispatch"), ("run", "event", "pull_request"),
            ("run", "head_branch", "feature"), ("run", "head_sha", OLD),
            ("run", "head_repository", {"full_name": "other/Ironleaf"}),
            ("run", "status", "in_progress"), ("run", "conclusion", "cancelled"),
            ("run", "path", "other.yml"), ("job", "conclusion", "skipped"),
            ("job", "status", "queued"), ("job", "head_sha", OLD),
            ("job", "run_attempt", 1), ("job", "run_id", 7), ("job", "name", "other"),
        ]:
            row = self.runs["workflow_runs"][0] if area == "run" else self.jobs[2][0]
            with self.subTest(area=area, key=key, value=value), mock.patch.dict(row, {key: value}):
                self.run_gate(SHA)

    def test_green_workflow_requires_each_renderer_and_rust_job(self):
        checks = self.jobs[1]
        self.assertEqual({j["name"] for j in checks}, {
            "Format, Clippy & Workspace Build",
            "Isolated integration tests (disabled)",
            "Isolated integration tests (enabled)",
            "Railway native smoke (Rust 1.89.0)",
            "Railway native smoke (Rust 1.99.0)",
        })
        for job in checks:
            with self.subTest(name=job["name"]):
                for change in (
                    {"conclusion": "skipped"}, {"conclusion": "failure"},
                    {"head_sha": OLD}, {"run_id": 2}, {"run_attempt": 1},
                ):
                    with mock.patch.dict(job, change):
                        self.run_gate(SHA)
                with mock.patch.dict(self.jobs, {1: [j for j in checks if j is not job]}):
                    self.run_gate(SHA)
                with mock.patch.dict(self.jobs, {1: checks + [dict(job)]}):
                    self.run_gate(SHA)
        self.run_gate(SHA, expect=0)

    def test_unavailable_or_incomplete_results_never_emit_a_pin(self):
        self.run_gate("main")
        self.run_gate(SHA[:12])
        self.run_gate(SHA, "--running-sha", OLD)
        self.run_gate(SHA, api=subprocess.TimeoutExpired(["gh"], 30))
        self.run_gate(SHA, api=FileNotFoundError("gh"))
        self.runs["total_count"] = 101
        self.run_gate(SHA)
        self.runs.pop("workflow_runs")
        self.run_gate(SHA)
