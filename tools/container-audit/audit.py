#!/usr/bin/env python3
"""Bounded, declarative Dockerfile lint; never builds or executes a recipe."""
import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import shlex
import sys
import tomllib

MAX_BYTES = 256 * 1024
MISLEADING = {"ironleaf-host", "ironleaf-status-host", "ironleaf-worker-dummy"}
LIMITATION = ("Static declarations checked only. PASS is not provenance clearance, "
              "authentication/cleanup qualification, deployment approval or playable readiness.")


class Refusal(ValueError):
    pass


def read_bounded(path):
    with Path(path).open("rb") as source:
        raw = source.read(MAX_BYTES + 1)
    if len(raw) > MAX_BYTES:
        raise Refusal(f"input exceeds {MAX_BYTES} bytes: {path}")
    return raw.decode("utf-8")


def safe_path(value):
    if not isinstance(value, str) or not value or any(c in value for c in "\\$*?["):
        raise Refusal(f"uncontrolled path: {value!r}")
    path = PurePosixPath(value)
    if path.is_absolute() or ".." in path.parts or value in {".", "./"}:
        raise Refusal(f"uncontrolled path: {value!r}")
    return value


def legacy(value):
    # A tripwire for known names, not a provenance detector.
    return "pumpkin" in value.lower() or "docs/governance" in value.lower() or value.lower().endswith(".jar")


def instructions(text):
    if len(text.encode("utf-8")) > MAX_BYTES:
        raise Refusal("Dockerfile exceeds input limit")
    pending = ""
    for number, raw in enumerate(text.splitlines(), 1):
        stripped = raw.strip()
        if not pending and (not stripped or stripped.startswith("#")):
            continue
        if "<<" in stripped:
            raise Refusal(f"line {number}: heredocs outside supported dialect")
        if stripped.endswith("\\"):
            pending += stripped[:-1] + " "
            continue
        line = pending + stripped
        pending = ""
        name, separator, value = line.partition(" ")
        if not separator:
            raise Refusal(f"line {number}: malformed instruction")
        yield name.upper(), value.strip()
    if pending:
        raise Refusal("unterminated continuation")


def audit(text, policy, context=None):
    """Return diagnostics. A supplied context checks declared manifest/source hashes."""
    errors = []
    try:
        if not isinstance(policy, dict) or policy.get("schema") != 1:
            raise Refusal("policy schema must be 1")
        production = policy["production"]
        manifest = safe_path(production["manifest"])
        package, binary = production["package"], production["bin"]
        if not all(isinstance(v, str) and re.fullmatch(r"[A-Za-z0-9_-]+", v) for v in (package, binary)):
            raise Refusal("invalid package/bin declaration")
        if package in MISLEADING or binary in MISLEADING:
            raise Refusal("status/slice/dummy target cannot declare playable production")
        graph = policy["graph"]
        if graph.get("origin") != "original-ironleaf" or not graph.get("review_receipt"):
            raise Refusal("explicit original graph and review receipt required")
        inputs = graph["inputs"]
        if not isinstance(inputs, dict) or manifest not in inputs or not inputs:
            raise Refusal("graph inputs must include production manifest")
        for path, digest in inputs.items():
            safe_path(path)
            if legacy(path) or not re.fullmatch(r"[0-9a-f]{64}", digest):
                raise Refusal(f"invalid graph input/hash: {path}")
        if not any(path.endswith("Cargo.lock") for path in inputs):
            raise Refusal("authoritative Cargo.lock input required")
        copies = policy["copies"]
        if not isinstance(copies, list) or not copies:
            raise Refusal("explicit copy allowlist required")
        for copy in copies:
            if set(copy) != {"from", "sources", "destination"} or not copy["sources"]:
                raise Refusal("copy entry needs from/sources/destination")
            for path in copy["sources"]:
                if legacy(path) or (copy["from"] == "context" and path not in inputs):
                    raise Refusal(f"unreviewed or legacy copy source: {path}")
                if copy["from"] == "context":
                    safe_path(path)
            if not isinstance(copy["destination"], str) or "$" in copy["destination"]:
                raise Refusal("copy destination must be literal")
        runs = policy["reviewed_runs"]
        if not isinstance(runs, list) or not all(isinstance(v, str) for v in runs):
            raise Refusal("reviewed_runs must be literal commands")
        native = policy["native"]
        if not isinstance(native.get("enabled"), bool):
            raise Refusal("native.enabled must be explicit boolean")
        if native["enabled"]:
            if native.get("target") != "x86_64-unknown-linux-gnu":
                raise Refusal("native target must match qualified GNU x86_64 ABI")
            if native.get("version") != "3.5.9" or not re.fullmatch(r"[0-9a-f]{64}", native.get("sha256", "")):
                raise Refusal("native OpenSSL 3.5.9 digest declaration required")
            if not native.get("review_receipt") or not native.get("runtime_files"):
                raise Refusal("native receipt and loader/provider runtime files required")
        stages, observed_copies, observed_runs, builds = [], [], [], []
        copy_stages = []
        startup = None
        current_stage = None
        for name, value in instructions(text):
            if legacy(value):
                errors.append(f"known legacy/reference tripwire in {name}")
            if name == "FROM":
                match = re.fullmatch(r"([^\s]+@sha256:[0-9a-f]{64}) AS ([a-z][a-z0-9_-]*)", value, re.I)
                if not match:
                    raise Refusal("FROM must use literal image digest and named stage")
                current_stage = match[2]
                if current_stage in stages:
                    raise Refusal("duplicate stage name")
                stages.append(current_stage)
            elif current_stage is None:
                raise Refusal("instruction before FROM is unsupported")
            elif name == "COPY":
                source_stage = "context"
                if value.startswith("--from="):
                    flag, _, value = value.partition(" ")
                    source_stage = flag[len("--from="):]
                    if source_stage not in stages[:-1]:
                        raise Refusal("COPY --from must reference a prior declared stage")
                parts = json.loads(value)
                if not isinstance(parts, list) or len(parts) < 2 or not all(isinstance(v, str) for v in parts):
                    raise Refusal("COPY must be JSON array with literal sources/destination")
                observed_copies.append({"from": source_stage, "sources": parts[:-1], "destination": parts[-1]})
                copy_stages.append(current_stage)
            elif name == "RUN":
                observed_runs.append(value)
                if value not in runs:
                    errors.append("RUN command missing exact reviewed_runs declaration")
                tokens = shlex.split(value)
                if tokens[:2] == ["cargo", "build"]:
                    # Deliberately accepts only a single Cargo command, no shell pipelines.
                    if any(t in value for t in (";", "&&", "|", "$", "`")):
                        raise Refusal("Cargo command must be literal and standalone")
                    expected = ["cargo", "build", "--release", "--locked", "--manifest-path", manifest,
                                "-p", package, "--bin", binary, "-j", "2"]
                    features = production.get("features", [])
                    if features:
                        expected += ["--no-default-features", "--features", ",".join(features)]
                    if native["enabled"]:
                        expected += ["--target", native["target"]]
                    if tokens != expected:
                        errors.append("Cargo build must match explicit package/bin/features/locked/jobs/target recipe")
                    builds.append(current_stage)
            elif name in {"CMD", "ENTRYPOINT"}:
                if startup is not None:
                    raise Refusal("use exactly one CMD or ENTRYPOINT")
                args = json.loads(value)
                if not isinstance(args, list) or not args or not all(isinstance(v, str) for v in args):
                    raise Refusal("start command must be an exec-form JSON array")
                if args != production["start"] or PurePosixPath(args[0]).name != binary or "$" in value:
                    errors.append("start command must name declared production binary with literal args")
                startup = current_stage
            elif name not in {"WORKDIR", "USER", "ENV", "LABEL", "EXPOSE", "STOPSIGNAL"}:
                raise Refusal(f"unsupported instruction: {name}; extend/review dialect explicitly")
        if observed_copies != copies:
            errors.append("COPY sequence differs from exact policy allowlist")
        if observed_runs != runs:
            errors.append("RUN sequence differs from exact reviewed policy")
        if len(builds) != 1 or builds[0] == stages[-1]:
            errors.append("exactly one explicit production build in a separate builder stage required")
        if not stages or startup != stages[-1]:
            errors.append("final stage must contain declared start command")
        artifact_suffix = "/target/" + (native["target"] + "/" if native["enabled"] else "") + "release/" + binary
        start_path = production["start"][0]
        if not any(stage == stages[-1] and c["from"] in builds and
                   len(c["sources"]) == 1 and c["sources"][0].endswith(artifact_suffix) and
                   c["destination"] in {start_path, str(PurePosixPath(start_path).parent) + "/"}
                   for c, stage in zip(observed_copies, copy_stages)):
            errors.append("declared target/release artifact must be copied from its builder to startup location")
        if native["enabled"]:
            copied = {p for c, stage in zip(observed_copies, copy_stages)
                      if stage == stages[-1] for p in c["sources"]}
            if not set(native["runtime_files"]).issubset(copied):
                errors.append("native runtime files missing from COPY declarations")
        if context is not None:
            root = Path(context).resolve()
            for path, digest in inputs.items():
                resolved = (root / path).resolve()
                if not resolved.is_relative_to(root) or not resolved.is_file():
                    errors.append(f"graph input missing/escaping context: {path}")
                else:
                    with resolved.open("rb") as source:
                        actual = hashlib.file_digest(source, "sha256").hexdigest()
                    if actual != digest:
                        errors.append(f"graph input hash mismatch: {path}")
            path = (root / manifest).resolve()
            if path.is_relative_to(root) and path.is_file():
                data = tomllib.loads(read_bounded(path))
                if data.get("package", {}).get("name") != package:
                    errors.append("production manifest package mismatch")
                entries = data.get("bin", [])
                if entries:
                    if not any(b.get("name") == binary and safe_path(str(path.parent.relative_to(root) / b.get("path", "src/main.rs"))) in inputs for b in entries):
                        errors.append("declared binary source missing from reviewed graph")
                elif binary != package or str(path.parent.relative_to(root) / "src/main.rs") not in inputs:
                    errors.append("implicit production binary/source missing from reviewed graph")
    except (Refusal, KeyError, TypeError, ValueError, IndexError, AttributeError, OSError) as error:
        errors.append(f"refused: {error}")
    return errors


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("dockerfile")
    parser.add_argument("policy")
    parser.add_argument("--context", help="verify declared file hashes and production manifest")
    args = parser.parse_args()
    try:
        errors = audit(read_bounded(args.dockerfile), json.loads(read_bounded(args.policy)), args.context)
    except (OSError, ValueError) as error:
        errors = [f"refused: {error}"]
    print(json.dumps({"result": "FAIL" if errors else "PASS", "errors": errors,
                      "context_checked": args.context is not None, "limitations": LIMITATION}, indent=2))
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
