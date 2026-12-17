"""Print a Railway source pin only for an exact, qualified main push. Read only."""

import argparse
import json
import re
import subprocess
import sys

REPO = "Smith2912/Ironleaf"
# GitHub can report a successful workflow containing skipped jobs. Verify
# every required matrix entry using its expanded display name.
REQUIRED = {
    ".github/workflows/ci.yml": (
        "Format, Clippy & Workspace Build",
        "Isolated integration tests (disabled)",
        "Isolated integration tests (enabled)",
        "Railway native smoke (Rust 1.89.0)",
        "Railway native smoke (Rust 1.99.0)",
    ),
    ".github/workflows/ironleaf-alpha-qualification.yml": ("qualify",),
}


def github(endpoint):
    response = subprocess.run(
        ["gh", "api", "--hostname", "github.com", f"repos/{REPO}/actions/{endpoint}"],
        capture_output=True,
        timeout=30,
        check=True,
    )
    return json.loads(response.stdout)


def complete_page(data, key):
    rows = data[key]
    if not isinstance(rows, list) or len(rows) != data["total_count"]:
        raise ValueError("incomplete GitHub result")
    return rows


def require_success(row, sha, name):
    if (row["head_sha"], row["status"], row["conclusion"]) != (sha, "completed", "success"):
        raise ValueError(f"{name} has no completed success for {sha}")


def qualified_source(sha, fetch=github):
    if not re.fullmatch("[0-9a-f]{40}", sha):
        raise ValueError("supply a full lowercase Git commit SHA")
    runs = complete_page(
        fetch(f"runs?head_sha={sha}&event=push&branch=main&per_page=100"), "workflow_runs"
    )
    checks = []
    for path, names in REQUIRED.items():
        matches = [r for r in runs if r["path"] == path]
        if not matches:
            raise ValueError(f"missing {path}")
        run = max(matches, key=lambda r: (r["run_number"], r["run_attempt"]))
        if (
            run["event"] != "push"
            or run["head_branch"] != "main"
            or run["repository"]["full_name"] != REPO
            or run["head_repository"]["full_name"] != REPO
        ):
            raise ValueError(f"unexpected source for {path}")
        require_success(run, sha, path)
        run_id, attempt = run["id"], run["run_attempt"]
        if any(type(value) is not int or value < 1 for value in (run_id, attempt, run["run_number"])):
            raise ValueError("invalid workflow identifier")
        jobs = complete_page(
            fetch(f"runs/{run_id}/attempts/{attempt}/jobs?per_page=100"), "jobs"
        )
        for name in names:
            required = [j for j in jobs if j["name"] == name]
            if len(required) != 1:
                raise ValueError(f"missing or ambiguous job {name} for {path}")
            job = required[0]
            if (job["run_id"], job["run_attempt"]) != (run_id, attempt):
                raise ValueError(f"wrong workflow attempt for {name}")
            require_success(job, sha, name)
        checks.append(f"https://github.com/{REPO}/actions/runs/{run_id}/attempts/{attempt}")
    return {"repo": REPO, "branch": "main", "commitSha": sha}, checks


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("sha", help="full commit on main")
    parser.add_argument("--running-sha", help="compare with a successful Railway deployment")
    args = parser.parse_args(argv)
    try:
        pin, checks = qualified_source(args.sha)
        if args.running_sha is not None and args.running_sha != pin["commitSha"]:
            raise ValueError("deployed commit does not match qualified commit")
    except (OSError, subprocess.SubprocessError, ValueError, TypeError, KeyError) as exc:
        print(f"Promotion refused. {exc}", file=sys.stderr)
        return 1
    for url in checks:
        print(url, file=sys.stderr)
    print(json.dumps(pin))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
