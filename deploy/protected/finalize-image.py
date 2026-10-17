#!/usr/bin/env python3
"""Record an exact protected image identity without creating or running a container."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import stat
import subprocess

PRODUCT_COMMIT = "7af0a06c48bea2d45f46c413cf7577c1d183f882"
MANIFEST = "fc5152cf15b5f27496c8bc27b77351758046b835c301d78f2929d2900be3bb1d"


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--image-ref", required=True)
    parser.add_argument("--docker", type=Path, default=Path("/usr/bin/docker"))
    parser.add_argument("--package-provenance", type=Path, required=True)
    parser.add_argument("--docker-config", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    if args.docker.is_symlink():
        raise ValueError("Docker client symlink refused")
    docker = args.docker.resolve(strict=True)
    mode = docker.stat().st_mode
    if not stat.S_ISREG(mode) or stat.S_IMODE(mode) & 0o022:
        raise ValueError("regular nonwritable Docker client required")
    if args.output.exists() or args.output.is_symlink():
        raise ValueError("refuse provenance overwrite")
    provenance_path = args.package_provenance.resolve(strict=True)
    provenance = json.loads(provenance_path.read_text())
    if provenance.get("schema") != 1 or provenance.get("product_commit") != PRODUCT_COMMIT:
        raise ValueError("package provenance identity mismatch")
    if provenance.get("guard_manifest") != MANIFEST:
        raise ValueError("guard manifest mismatch")
    for key in ["package_commit", "package_tree"]:
        if not re.fullmatch(r"[0-9a-f]{40}", provenance.get(key, "")):
            raise ValueError(f"invalid package provenance {key}")
    for value in [
            provenance.get("binaries", {}).get("ironleaf-playtest-host", {}).get("sha256", ""),
            provenance.get("binaries", {}).get("ironleaf-playtest-supervisor", {}).get("sha256", ""),
            provenance.get("outer_controller", {}).get("sha256", "")]:
        if not re.fullmatch(r"[0-9a-f]{64}", value):
            raise ValueError("invalid artifact hash in package provenance")
    docker_config = args.docker_config.resolve(strict=True)
    if not docker_config.is_dir() or any(docker_config.iterdir()):
        raise ValueError("empty Docker config directory required")
    template = "\n".join([
        "{{.Id}}",
        "{{json .Config.Entrypoint}}",
        "{{json .Config.Cmd}}",
        "{{json .Config.Env}}",
        "{{.Config.User}}",
        "{{.Config.WorkingDir}}",
        "{{json .Config.Volumes}}",
        "{{len .Config.Labels}}",
        '{{index .Config.Labels "org.ironleaf.package.commit"}}',
        '{{index .Config.Labels "org.ironleaf.package.tree"}}',
        '{{index .Config.Labels "org.ironleaf.package.provenance-sha256"}}',
        '{{index .Config.Labels "org.ironleaf.product.commit"}}',
        '{{index .Config.Labels "org.ironleaf.guard.manifest"}}',
    ])
    result = subprocess.run([
        str(docker), "--config", str(docker_config),
        "--host", "unix:///var/run/docker.sock", "image", "inspect",
        "--format", template, args.image_ref,
    ], check=True, capture_output=True, text=True, timeout=10,
       env={"PATH": "/usr/bin:/bin", "LANG": "C"})
    lines = result.stdout.rstrip("\n").splitlines()
    expected_tail = [
        '["/usr/local/bin/ironleaf-playtest-supervisor"]',
        "null",
        '["PATH=/usr/bin:/bin"]',
        "2626:2626",
        "/var/lib/ironleaf-playtest",
        "null",
        "5",
        provenance["package_commit"],
        provenance["package_tree"],
        digest(provenance_path),
        PRODUCT_COMMIT,
        MANIFEST,
    ]
    if len(lines) != 13 or not lines[0].startswith("sha256:") or lines[1:] != expected_tail:
        raise ValueError("protected image configuration mismatch")
    image_id = lines[0]
    if len(image_id) != 71 or any(c not in "0123456789abcdef" for c in image_id[7:]):
        raise ValueError("invalid image content identifier")
    record = {
        "schema": 1,
        "image_id": image_id,
        "package_provenance_sha256": digest(provenance_path),
        "package_commit": provenance["package_commit"],
        "package_tree": provenance["package_tree"],
        "product_commit": PRODUCT_COMMIT,
        "guard_manifest": MANIFEST,
        "host_sha256": provenance["binaries"]["ironleaf-playtest-host"]["sha256"],
        "supervisor_sha256": provenance["binaries"]["ironleaf-playtest-supervisor"]["sha256"],
        "controller_sha256": provenance["outer_controller"]["sha256"],
        "scope": "image metadata only; no container created or executed",
    }
    args.output.write_text(json.dumps(record, sort_keys=True, indent=2) + "\n")


if __name__ == "__main__":
    main()
