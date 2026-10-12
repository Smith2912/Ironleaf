#!/usr/bin/env python3
"""Offline allowlisted copy; never runs OpenSSL, a container, or the server."""
import argparse
import hashlib
import os
from pathlib import Path
import shutil
import re
import subprocess
import tempfile


def regular_source(path: Path, root: Path) -> Path:
    resolved = path.resolve(strict=True)
    if not resolved.is_relative_to(root) or not resolved.is_file():
        raise ValueError(f"source escapes declared root or is not regular: {path}")
    return resolved


def check_abi(library: Path) -> None:
    # Metadata inspection only; never execute or dynamically load the library.
    info = subprocess.run(["readelf", "--version-info", str(library)],
                          check=True, capture_output=True, text=True, timeout=10).stdout
    versions = [tuple(map(int, value.split(".")))
                for value in re.findall(r"GLIBC_(\d+\.\d+)", info)]
    if not versions or max(versions) > (2, 41):
        raise ValueError("native GLIBC requirement exceeds pinned trixie 2.41 ABI")
    header = subprocess.run(["readelf", "--file-header", str(library)],
                            check=True, capture_output=True, text=True, timeout=10).stdout
    if "ELF64" not in header or "Advanced Micro Devices X86-64" not in header:
        raise ValueError("native input is not GNU x86_64 ELF64")


def stage(prefix: Path, license_file: Path, output: Path) -> None:
    prefix = prefix.resolve(strict=True)
    output = output.absolute()
    if output.exists() or output.is_symlink():
        raise ValueError("output already exists; refuse overwrite")
    header = regular_source(prefix / "include/openssl/opensslv.h", prefix)
    if '"3.5.9"' not in header.read_text():
        raise ValueError("OpenSSL 3.5.9 header guard missing")
    inputs = {}
    headers = prefix / "include/openssl"
    if headers.is_symlink():
        raise ValueError("header directory symlink refused")
    for path in sorted(headers.rglob("*")):
        if path.is_dir():
            if path.is_symlink():
                raise ValueError("header directory symlink refused")
            continue
        if path.suffix != ".h":
            raise ValueError("unexpected non-header input")
        inputs[path.relative_to(prefix).as_posix()] = regular_source(path, prefix)
    for name in ("libcrypto.so", "libcrypto.so.3", "libssl.so", "libssl.so.3"):
        # Installed link aliases must resolve inside this exact declared prefix.
        inputs["lib/" + name] = regular_source(prefix / "lib" / name, prefix)
    for name in ("libcrypto.so.3", "libssl.so.3"):
        check_abi(inputs["lib/" + name])
    if license_file.is_symlink() or not license_file.is_file():
        raise ValueError("license must be a declared regular file")
    if "Apache License" not in license_file.read_text():
        raise ValueError("declared OpenSSL license marker missing")
    inputs["LICENSE.txt"] = license_file.resolve(strict=True)
    output.parent.mkdir(parents=True, exist_ok=True)
    temporary = Path(tempfile.mkdtemp(prefix=".native-stage-", dir=output.parent))
    try:
        hashes = []
        for relative, source in sorted(inputs.items()):
            target = temporary / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source, target)
            target.chmod(0o644)
            hashes.append(f"{hashlib.sha256(target.read_bytes()).hexdigest()}  {relative}\n")
        # No legacy provider, engines, binaries, ambient config or credential files.
        (temporary / "openssl.cnf").write_text("# Deliberately empty: built-in default provider only.\n")
        hashes.append(f"{hashlib.sha256((temporary / 'openssl.cnf').read_bytes()).hexdigest()}  openssl.cnf\n")
        (temporary / "lib/ossl-modules").mkdir()
        (temporary / "empty-certs").mkdir()
        (temporary / "SHA256SUMS").write_text("".join(sorted(hashes)))
        temporary.chmod(0o755)
        for path in temporary.rglob("*"):
            path.chmod(0o755 if path.is_dir() else 0o644)
        os.rename(temporary, output)
    finally:
        if temporary.exists():
            shutil.rmtree(temporary)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--prefix", type=Path, required=True)
    parser.add_argument("--license", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=Path(__file__).parent / "native-input")
    args = parser.parse_args()
    stage(args.prefix, args.license, args.output)


if __name__ == "__main__":
    main()
