#!/usr/bin/env python3
"""Inventory a staged image with readelf; never execute or load its ELF objects."""
import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import subprocess
import sys
import tempfile

MAX_MANIFEST = 1024 * 1024
MAX_OBJECT = 512 * 1024 * 1024
MAX_OUTPUT = 4 * 1024 * 1024
READELF = "/usr/bin/readelf"


def parse_metadata(output):
    """Parse readelf -hW -lW -dW output, retaining every search-path entry."""
    result = {"interpreter": None, "needed": [], "rpath": [], "runpath": [],
              "soname": None, "class": None, "machine": None}
    interpreter = re.findall(r"\[Requesting program interpreter:\s*([^\]]+)\]", output)
    if len(interpreter) > 1:
        raise ValueError("multiple interpreter records")
    if interpreter:
        result["interpreter"] = interpreter[0].strip()
    for key, label in (("class", "Class"), ("machine", "Machine")):
        match = re.search(r"^\s*" + label + r":\s*(.+)$", output, re.MULTILINE)
        if match:
            result[key] = match.group(1).strip()
    for tag, value in re.findall(r"\((NEEDED|RPATH|RUNPATH|SONAME)\)[^\n]*?\[([^\]\n]*)\]", output):
        if tag == "SONAME":
            if result["soname"] is not None:
                raise ValueError("multiple SONAME records")
            result["soname"] = value
        else:
            result[{"NEEDED": "needed", "RPATH": "rpath", "RUNPATH": "runpath"}[tag]].append(value)
    if result["class"] is None or result["machine"] is None:
        raise ValueError("ELF header metadata missing")
    return result


def read_metadata(path):
    # readelf parses bytes; ldd, ELF interpreters and target programs are never run.
    with tempfile.TemporaryFile() as output:
        process = subprocess.Popen([READELF, "-hW", "-lW", "-dW", "--", str(path)],
                                   stdout=output, stderr=subprocess.STDOUT)
        try:
            process.wait(timeout=10)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
            raise ValueError("readelf exceeded 10 seconds") from None
        size = output.tell()
        if size > MAX_OUTPUT:
            raise ValueError("readelf output exceeds 4 MiB")
        output.seek(0)
        data = output.read(MAX_OUTPUT).decode("utf-8", errors="replace")
        if process.returncode != 0:
            raise ValueError("readelf failed: " + data[:1000])
    return parse_metadata(data)


def image_path(root, name):
    if not isinstance(name, str) or not name or "\\" in name or "\x00" in name:
        raise ValueError("invalid image path")
    path = PurePosixPath(name)
    if ".." in path.parts:
        raise ValueError("image path must not contain '..'")
    # Resolve image symlinks ourselves: absolute links refer to the image root,
    # never to the audit host. Follow at most 40 symlinks.
    pending = list(path.parts[1:] if path.is_absolute() else path.parts)
    resolved = []
    links = 0
    while pending:
        part = pending.pop(0)
        if part in ("", "."):
            continue
        if part == "..":
            if not resolved:
                raise ValueError("symlink escapes image root")
            resolved.pop()
            continue
        candidate = root.joinpath(*resolved, part)
        if candidate.is_symlink():
            links += 1
            if links > 40:
                raise ValueError("image symlink loop or excessive depth")
            target = PurePosixPath(candidate.readlink().as_posix())
            if target.is_absolute():
                resolved = []
                pending = list(target.parts[1:]) + pending
            else:
                pending = list(target.parts) + pending
        else:
            resolved.append(part)
    return root.joinpath(*resolved)


def validate_manifest(manifest):
    if not isinstance(manifest, dict) or manifest.get("version") != 1:
        raise ValueError("manifest version must be 1")
    libraries = manifest.get("libraries", [])
    if not isinstance(libraries, list) or len(libraries) > 128:
        raise ValueError("libraries must be an array of at most 128 entries")
    entries = [("executable", manifest.get("executable"))]
    if manifest.get("interpreter") is not None:
        entries.append(("interpreter", manifest["interpreter"]))
    names = set()
    for entry in libraries:
        if not isinstance(entry, dict):
            raise ValueError("library entry must be an object")
        soname = entry.get("soname")
        if not isinstance(soname, str) or not soname or "/" in soname or soname in names:
            raise ValueError("library SONAMEs must be unique, nonempty basenames")
        names.add(soname)
        entries.append(("library", entry))
    for _, entry in entries:
        if not isinstance(entry, dict) or not isinstance(entry.get("path"), str):
            raise ValueError("each object requires a path")
        if not re.fullmatch(r"[0-9a-f]{64}", str(entry.get("sha256", ""))):
            raise ValueError("each object requires a lowercase SHA256 digest")
    return entries


def inspect(root, role, entry, metadata_reader):
    path = image_path(root, entry["path"])
    if not path.is_file() or path.stat().st_size > MAX_OBJECT:
        raise ValueError("object must be a regular file at most 512 MiB")
    digest = hashlib.sha256()
    with path.open("rb") as source:
        if source.read(4) != b"\x7fELF":
            raise ValueError("object is not ELF")
        source.seek(0)
        total = 0
        while chunk := source.read(1024 * 1024):
            total += len(chunk)
            if total > MAX_OBJECT:
                raise ValueError("object exceeds 512 MiB while hashing")
            digest.update(chunk)
    actual = digest.hexdigest()
    return {"role": role, "path": entry["path"],
            "resolved_image_path": "/" + path.relative_to(root).as_posix(),
            "expected_sha256": entry["sha256"], "actual_sha256": actual,
            "hash_matches": actual == entry["sha256"],
            "expected_soname": entry.get("soname"),
            "metadata": metadata_reader(path)}


def audit(root, manifest, metadata_reader=read_metadata):
    root = Path(root).resolve(strict=True)
    if not root.is_dir():
        raise ValueError("image root must be a directory")
    entries = validate_manifest(manifest)
    report = {"scope": "static ELF packaging inventory", "objects": [], "issues": [],
              "limitations": [
                  "No target execution, library loading, crypto, sockets or runtime qualification.",
                  "Library paths are manifest assertions; loader search order and reachability are not simulated.",
                  "Hashes establish equality to supplied expectations, not trusted provenance.",
                  "No symbol-version, ABI, provider, CA trust-store or containment qualification.",
                  "Use an immutable staged root: concurrent file changes are not detected reliably.",
                  "readelf has a 10-second timeout and 4 MiB accepted output limit; temporary output can grow before exit."]}
    for role, entry in entries:
        try:
            item = inspect(root, role, entry, metadata_reader)
            report["objects"].append(item)
            if not item["hash_matches"]:
                report["issues"].append(f"{entry['path']}: SHA256 mismatch")
            if role == "library" and item["metadata"]["soname"] != entry["soname"]:
                report["issues"].append(f"{entry['path']}: SONAME differs from manifest")
        except (OSError, ValueError) as error:
            report["issues"].append(f"{entry['path']}: {error}")
    packaged = {item["expected_soname"]: item for item in report["objects"]
                if item["role"] == "library"}
    for item in report["objects"]:
        item["needed_packages"] = []
        for needed in item["metadata"]["needed"]:
            library = packaged.get(needed)
            item["needed_packages"].append({"soname": needed,
                "path": library["path"] if library else None,
                "actual_sha256": library["actual_sha256"] if library else None})
            if library is None:
                report["issues"].append(f"{item['path']}: unaccounted DT_NEEDED {needed}")
        interpreter = item["metadata"]["interpreter"]
        if item["role"] == "executable":
            expected = manifest.get("interpreter", {}).get("path")
            if interpreter != expected:
                report["issues"].append(f"{item['path']}: interpreter differs from manifest")
    report["ok"] = not report["issues"]
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", required=True, help="immutable staged image filesystem")
    parser.add_argument("--manifest", required=True, help="expected paths and SHA256 hashes")
    args = parser.parse_args()
    try:
        path = Path(args.manifest)
        if path.stat().st_size > MAX_MANIFEST:
            raise ValueError("manifest exceeds 1 MiB")
        report = audit(args.root, json.loads(path.read_text(encoding="utf-8")))
    except (OSError, ValueError) as error:
        report = {"ok": False, "issues": [str(error)]}
    print(json.dumps(report, indent=2, sort_keys=True))
    return 0 if report["ok"] else 1


if __name__ == "__main__":
    sys.exit(main())
