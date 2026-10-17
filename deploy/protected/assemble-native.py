#!/usr/bin/env python3
"""Stage the exact qualified OpenSSL 3.5.9 link/runtime input without execution."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

LIBCRYPTO_SHA256 = "9761787211f072a53ca6477f71a2d9ba9813456208b4f785983f74b82e8db906"
LICENSE_SHA256 = "7d5450cb2d142651b8afa315b5f238efc805dad827d91ba367d8516bc9d49e7a"
HEADER_MANIFEST_SHA256 = "3f1325785950bc55e7219b03f3c4e1858663148ab7adcb2053d444c8322070f4"


def digest(path: Path) -> str:
    value = hashlib.sha256()
    with path.open("rb") as source:
        while block := source.read(1024 * 1024):
            value.update(block)
    return value.hexdigest()


def regular(path: Path) -> Path:
    if path.is_symlink() or not path.is_file():
        raise ValueError(f"regular input file required: {path}")
    return path


def verify_abi(path: Path) -> None:
    environment = {"PATH": "/usr/bin:/bin", "LANG": "C", "LC_ALL": "C"}
    header = subprocess.run(
        ["/usr/bin/readelf", "--file-header", str(path)], check=True,
        capture_output=True, text=True, timeout=10, env=environment).stdout
    versions = subprocess.run(
        ["/usr/bin/readelf", "--version-info", str(path)], check=True,
        capture_output=True, text=True, timeout=10, env=environment).stdout
    glibc = [tuple(map(int, value.split(".")))
             for value in re.findall(r"GLIBC_(\d+\.\d+)", versions)]
    if ("ELF64" not in header or "Advanced Micro Devices X86-64" not in header
            or not glibc or max(glibc) > (2, 41)):
        raise ValueError("qualified libcrypto ABI mismatch")


def assemble(args: argparse.Namespace) -> None:
    prefix = args.prefix.resolve(strict=True)
    license_path = regular(args.license.resolve(strict=True))
    output = args.output
    if output.exists() or output.is_symlink():
        raise ValueError("refuse native output overwrite")
    library = regular(prefix / "lib/libcrypto.so.3")
    if digest(library) != LIBCRYPTO_SHA256 or digest(license_path) != LICENSE_SHA256:
        raise ValueError("qualified OpenSSL input identity mismatch")
    verify_abi(library)
    version_header = regular(prefix / "include/openssl/opensslv.h")
    version = version_header.read_text()
    expected = {
        "OPENSSL_VERSION_MAJOR": "3",
        "OPENSSL_VERSION_MINOR": "5",
        "OPENSSL_VERSION_PATCH": "9",
    }
    for name, value in expected.items():
        if not re.search(rf"^# define {name}\s+{value}$", version, re.MULTILINE):
            raise ValueError("OpenSSL header version mismatch")
    if '# define OPENSSL_VERSION_TEXT "OpenSSL 3.5.9 29 Sep 2026"' not in version:
        raise ValueError("OpenSSL version text mismatch")
    headers = prefix / "include/openssl"
    if headers.is_symlink() or not headers.is_dir():
        raise ValueError("OpenSSL header directory required")
    header_files = sorted(path for path in headers.rglob("*") if path.is_file())
    if (not header_files or any(path.is_symlink() for path in headers.rglob("*"))
            or any(path.suffix != ".h" for path in header_files)):
        raise ValueError("OpenSSL header inventory refused")
    header_rows = [
        f"{digest(path)}  {path.relative_to(prefix).as_posix()}\n"
        for path in header_files
    ]
    header_manifest_sha256 = hashlib.sha256("".join(header_rows).encode()).hexdigest()
    if len(header_files) != 142 or header_manifest_sha256 != HEADER_MANIFEST_SHA256:
        raise ValueError("qualified OpenSSL header manifest mismatch")
    temporary = Path(tempfile.mkdtemp(prefix=".native-input-", dir=output.parent))
    try:
        for source in header_files:
            relative = source.relative_to(prefix / "include")
            target = temporary / "include" / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source, target)
        (temporary / "lib").mkdir()
        shutil.copyfile(library, temporary / "lib/libcrypto.so")
        shutil.copyfile(library, temporary / "lib/libcrypto.so.3")
        shutil.copyfile(license_path, temporary / "LICENSE.txt")
        (temporary / "openssl.cnf").write_text(
            "# Deliberately empty: built-in default provider only.\n")
        for relative in ["lib/ossl-modules", "lib/engines-3", "empty-certs"]:
            (temporary / relative).mkdir(parents=True)
        identity = {
            "schema": 1,
            "version": "OpenSSL 3.5.9 29 Sep 2026",
            "qualified_mapped_libcrypto_sha256": LIBCRYPTO_SHA256,
            "staged_link_libcrypto_sha256": digest(temporary / "lib/libcrypto.so"),
            "staged_runtime_libcrypto_sha256": digest(temporary / "lib/libcrypto.so.3"),
            "license_sha256": LICENSE_SHA256,
            "header_count": len(header_files),
            "header_manifest_sha256": header_manifest_sha256,
            "empty_runtime_directories": [
                "empty-certs", "lib/engines-3", "lib/ossl-modules",
            ],
            "openssl_configuration":
                "deliberately empty; built-in default provider only",
            "scope": "static staging only; native library not executed",
        }
        (temporary / "NATIVE_INPUT.json").write_text(
            json.dumps(identity, sort_keys=True, indent=2) + "\n")
        rows = []
        for path in sorted(temporary.rglob("*")):
            if path.is_symlink():
                raise ValueError("native stage symlink refused")
            if path.is_file() and path.name != "SHA256SUMS":
                rows.append(f"{digest(path)}  {path.relative_to(temporary).as_posix()}\n")
        (temporary / "SHA256SUMS").write_text("".join(rows))
        temporary.chmod(0o755)
        for path in temporary.rglob("*"):
            path.chmod(0o755 if path.is_dir() else 0o644)
        temporary.rename(output)
    finally:
        if temporary.exists():
            shutil.rmtree(temporary)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--prefix", type=Path, required=True)
    parser.add_argument("--license", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    assemble(parser.parse_args())


if __name__ == "__main__":
    main()
