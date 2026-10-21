#!/usr/bin/env bash
# LOCAL DRAFT; Python supervisor owns deadlines, bounded logs and stop proof.
set -euo pipefail
: "${CONTROLLEDSOCKETENTRYFBC446A8TAIL6_OWNED:?}" "${SOURCE_DIR:?}" "${CONTROLLEDSOCKETENTRYFBC446A8TAIL6_RUSTUP_LAUNCHER:?}"
cd -- "$CONTROLLEDSOCKETENTRYFBC446A8TAIL6_OWNED"
test ! -e rustup && test ! -e cargo && test ! -e openssl
"$CONTROLLEDSOCKETENTRYFBC446A8TAIL6_RUSTUP_LAUNCHER" toolchain install 1.99.0 --profile minimal \
  --component rustfmt --component clippy --target x86_64-unknown-linux-gnu
tool="$RUSTUP_HOME/toolchains/1.99.0-x86_64-unknown-linux-gnu/bin"
test "$("$tool/cargo" --version | cut -d' ' -f2)" = 1.99.0
test "$("$tool/rustc" --version | cut -d' ' -f2)" = 1.99.0
printf '%s  %s\n' \
  e951141cc55a6cd7b9876d187bd30a3720e6086b99413af95e3b8de1cdd72f14 "$tool/cargo" \
  f3834d26669b03f6855fa54bd2381443123e860167bc0c7a8dd137e5cf6e5e4f "$tool/rustc" | sha256sum -c -
curl --fail --location --proto '=https' --proto-redir '=https' --tlsv1.2 \
  --max-time 180 --max-filesize 67108864 --output openssl-3.5.9.tar.gz \
  https://github.com/openssl/openssl/releases/download/openssl-3.5.9/openssl-3.5.9.tar.gz
test "$(stat -c '%s' openssl-3.5.9.tar.gz)" = 53279637
printf '%s  %s\n' 603f5602e2eef00d77fbd429d34dcd5822bb301757a1bc9cdb24c670f1eb859a openssl-3.5.9.tar.gz | sha256sum -c -
python3 - <<'PY'
from pathlib import Path, PurePosixPath
import tarfile
destination = Path.cwd().resolve()
with tarfile.open('openssl-3.5.9.tar.gz', 'r:gz') as archive:
    members = archive.getmembers()
    if sum(x.size for x in members) > 512*1024**2:
        raise RuntimeError('archive expanded size limit')
    for member in members:
        parts = PurePosixPath(member.name).parts
        if (not parts or parts[0] != 'openssl-3.5.9' or '..' in parts
                or PurePosixPath(member.name).is_absolute()
                or not (member.isfile() or member.isdir())):
            raise RuntimeError('unsafe archive member')
        if not (destination / member.name).resolve().is_relative_to(destination):
            raise RuntimeError('archive escaped owned prefix')
    archive.extractall(destination, members=members, filter='data')
PY
cd -- openssl-3.5.9
./Configure linux-x86_64 shared no-module no-autoload-config no-tests \
  --prefix="$OPENSSL_DIR" --openssldir="$OPENSSL_DIR/ssl" --libdir=lib \
  "-Wl,-rpath,$OPENSSL_DIR/lib"
make -j1
make -j1 install_sw
cd -- "$CONTROLLEDSOCKETENTRYFBC446A8TAIL6_OWNED"
# Original runtime probe: explicit load, exact numeric version, actual mapped path/hash.
python3 - <<'PY'
import ctypes, hashlib, json, os
from pathlib import Path
prefix = Path(os.environ['OPENSSL_DIR']).resolve(strict=True)
expected = (prefix / 'lib/libcrypto.so.3').resolve(strict=True)
library = ctypes.CDLL(str(expected), mode=os.RTLD_LOCAL | os.RTLD_NOW)
library.OpenSSL_version_num.restype = ctypes.c_ulong
if library.OpenSSL_version_num() != 0x30500090:
    raise RuntimeError('actual runtime OpenSSL version mismatch')
mapped = {Path(line.split()[-1]).resolve() for line in Path('/proc/self/maps').read_text().splitlines()
          if 'libcrypto.so' in line}
if mapped != {expected} or not expected.is_relative_to(prefix):
    raise RuntimeError('loaded libcrypto escaped prefix or mixed runtime')
library.OSSL_LIB_CTX_new.restype = ctypes.c_void_p
library.OSSL_LIB_CTX_free.argtypes = [ctypes.c_void_p]
library.OSSL_PROVIDER_load.argtypes = [ctypes.c_void_p, ctypes.c_char_p]
library.OSSL_PROVIDER_load.restype = ctypes.c_void_p
library.OSSL_PROVIDER_available.argtypes = [ctypes.c_void_p, ctypes.c_char_p]
library.OSSL_PROVIDER_unload.argtypes = [ctypes.c_void_p]
context = library.OSSL_LIB_CTX_new()
if not context:
    raise RuntimeError('explicit provider context unavailable')
provider = library.OSSL_PROVIDER_load(context, b'default')
try:
    if not provider or library.OSSL_PROVIDER_available(context, b'default') != 1:
        raise RuntimeError('explicit default provider unavailable')
finally:
    if provider and library.OSSL_PROVIDER_unload(provider) != 1:
        raise RuntimeError('default provider unload failed')
    library.OSSL_LIB_CTX_free(context)
owned = Path(os.environ['CONTROLLEDSOCKETENTRYFBC446A8TAIL6_OWNED'])
files = {'library': expected, 'opensslv.h': prefix / 'include/openssl/opensslv.h',
         'config': owned / 'openssl-3.5.9/config', 'Configure': owned / 'openssl-3.5.9/Configure',
         'configdata.pm': owned / 'openssl-3.5.9/configdata.pm', 'Makefile': owned / 'openssl-3.5.9/Makefile'}
receipt = {'runtime': hex(library.OpenSSL_version_num()), 'loaded': str(expected),
           'default_provider': 'explicit owned context load and availability PASS',
           'files': {name: {'path': str(path), 'sha256': hashlib.sha256(path.read_bytes()).hexdigest()}
                     for name, path in files.items()},
           'source_archive_sha256': '603f5602e2eef00d77fbd429d34dcd5822bb301757a1bc9cdb24c670f1eb859a'}
with (Path(os.environ['CONTROLLEDSOCKETENTRYFBC446A8TAIL6_OWNED']) / 'evidence/openssl-runtime.json').open('x') as handle:
    json.dump(receipt, handle)
print(json.dumps({'openssl_runtime': receipt}, sort_keys=True), flush=True)
PY
"$tool/cargo" fetch --locked --manifest-path "$SOURCE_DIR/Cargo.toml"
"$tool/cargo" fetch --locked --manifest-path "$SOURCE_DIR/scratch/native-offline-candidate/Cargo.toml"
