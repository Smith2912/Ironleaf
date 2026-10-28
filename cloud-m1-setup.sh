#!/usr/bin/env bash
# Proposed setup for a disposable x86_64 GNU/Linux runner. Not yet run or
# qualified. Requires the exact source archive and a fresh empty setup directory.
set -euo pipefail

readonly expected_lock=91187678e8611b967ba454d3b87602a9fdbda7b3e254a09d286bc9fa72a3e49e
[[ $# == 2 ]] || { echo 'usage: cloud-m1-setup.sh SOURCE_ARCHIVE FRESH_EMPTY_SETUP_DIR' >&2; exit 2; }
source_archive=$1
setup_dir=$(cd -- "$2" && pwd -P)
[[ $(uname -s) == Linux && $(uname -m) == x86_64 ]] || { echo 'Linux x86_64 required' >&2; exit 1; }
[[ -z $(find "$setup_dir" -mindepth 1 -maxdepth 1 -print -quit) ]] || { echo 'setup directory must be empty' >&2; exit 1; }
for command in python3 curl sha256sum tar xz make gcc perl; do
  command -v "$command" >/dev/null || { echo "missing prerequisite: $command" >&2; exit 1; }
done
source_dir="$setup_dir/source"
# Read and authenticate the same immutable in-memory bytes that will be unpacked.
# The export omits one unrelated logo and is identified by its archive hash,
# not by pretending that the result is a full Git checkout.
python3 - "$source_archive" "$source_dir" <<'PY'
import hashlib, io, os, pathlib, sys, tarfile
archive, destination = sys.argv[1:]
with open(archive, 'rb') as f:
    data = f.read(2821426)
if len(data) != 2821425 or hashlib.sha256(data).hexdigest() != '3d688004fc916d3d7f55ae5b3d7656603b60ef696510607df17580aeecdf1ce9':
    raise SystemExit('source archive size or SHA-256 mismatch')
root = pathlib.Path(destination)
root.mkdir(mode=0o700)
seen = set()
total = 0
with tarfile.open(fileobj=io.BytesIO(data), mode='r:gz') as tf:
    members = tf.getmembers()
    if len(members) > 3000:
        raise SystemExit('too many archive members')
    for member in members:
        name = member.name.rstrip('/')
        parts = name.split('/')
        if not name or name.startswith('/') or any(p in ('', '.', '..') for p in parts) or name in seen:
            raise SystemExit('unsafe or duplicate archive path')
        seen.add(name)
        path = root.joinpath(*parts)
        if member.isdir():
            path.mkdir(parents=True, exist_ok=True)
        elif member.isfile():
            total += member.size
            if total > 64 * 1024 * 1024:
                raise SystemExit('archive expansion limit exceeded')
            path.parent.mkdir(parents=True, exist_ok=True)
            content = tf.extractfile(member)
            if content is None:
                raise SystemExit('missing archive content')
            with content, open(path, 'xb') as output:
                while chunk := content.read(1024 * 1024):
                    output.write(chunk)
            os.chmod(path, member.mode & 0o777)
        else:
            raise SystemExit('unsupported archive entry')
print('verified and extracted source archive: 3d688004fc916d3d7f55ae5b3d7656603b60ef696510607df17580aeecdf1ce9')
PY
printf '%s  %s\n' "$expected_lock" "$source_dir/Cargo.lock" | sha256sum -c -
mkdir "$setup_dir/archives" "$setup_dir/unpack" "$setup_dir/cargo-home" "$setup_dir/target"
rust_prefix="$setup_dir/rust-1.99.0"
ssl_prefix="$setup_dir/openssl-3.5.9"

fetch() {
  local url=$1 file=$2 digest=$3 size=$4
  curl --fail --location --proto '=https' --proto-redir '=https' --connect-timeout 30 --max-time 600 --output "$setup_dir/archives/$file" "$url"
  [[ $(wc -c < "$setup_dir/archives/$file") -eq $size ]] || { echo "size mismatch: $file" >&2; exit 1; }
  printf '%s  %s\n' "$digest" "$setup_dir/archives/$file" | sha256sum -c -
}
base=https://static.rust-lang.org/dist/2026-10-01
fetch "$base/rustc-1.99.0-x86_64-unknown-linux-gnu.tar.xz" rustc.tar.xz 77171ba2a0345fdf2abc4fedda55d6de078dae7a68527c28be8c77dcc9604bd5 84044652
fetch "$base/cargo-1.99.0-x86_64-unknown-linux-gnu.tar.xz" cargo.tar.xz d7674918d28093097614cd9728b6ca60db9ea3038f640f0bd1e9a4188c7568ce 10954432
fetch "$base/rust-std-1.99.0-x86_64-unknown-linux-gnu.tar.xz" rust-std.tar.xz 3e58dff2d0b72196b5ea4e90536e174d400de88564a52694686b81e091169933 31598812
fetch "$base/rustfmt-1.99.0-x86_64-unknown-linux-gnu.tar.xz" rustfmt.tar.xz b22c09ab9e258ec5571da170d88bd1624a4ea602e6d70d95720c5b47494cadce 2484024
fetch "$base/clippy-1.99.0-x86_64-unknown-linux-gnu.tar.xz" clippy.tar.xz 982442e32ad8dd3f0bb3a30db74038da5f71fd9bf1a865cc71da8ea5d4ec71ec 5232532
fetch https://github.com/openssl/openssl/releases/download/openssl-3.5.9/openssl-3.5.9.tar.gz openssl.tar.gz 603f5602e2eef00d77fbd429d34dcd5822bb301757a1bc9cdb24c670f1eb859a 53279637

for component in rustc cargo rust-std rustfmt clippy; do
  mkdir "$setup_dir/unpack/$component"
  tar -xJf "$setup_dir/archives/$component.tar.xz" -C "$setup_dir/unpack/$component"
  installer="$setup_dir/unpack/$component/$component-1.99.0-x86_64-unknown-linux-gnu/install.sh"
  [[ -f $installer ]] || { echo "missing installer: $component" >&2; exit 1; }
  /bin/sh "$installer" --prefix="$rust_prefix" --disable-ldconfig
done
tar -xzf "$setup_dir/archives/openssl.tar.gz" -C "$setup_dir/unpack"
(
  cd "$setup_dir/unpack/openssl-3.5.9"
  ./Configure linux-x86_64 shared no-tests --prefix="$ssl_prefix" --libdir=lib
  make -j1 build_sw
  make -j1 install_sw
)
[[ -f "$ssl_prefix/lib/libcrypto.so" ]]
grep -F '"3.5.9"' "$ssl_prefix/include/openssl/opensslv.h" >/dev/null
export PATH="$rust_prefix/bin:$PATH"
export CARGO_HOME="$setup_dir/cargo-home" CARGO_TARGET_DIR="$setup_dir/target"
export IRONLEAF_OPENSSL_359_PREFIX="$ssl_prefix"
rustc --version --verbose
cargo --version
rustfmt --version
cargo clippy --version
"$ssl_prefix/bin/openssl" version
# Setup network access is required for locked registry dependencies. Subsequent
# admitted test invocations must use --locked --offline and the same CARGO_HOME.
(cd "$source_dir" && cargo fetch --locked)
printf '\nSetup completed. Retain this output and export these values for the separately allocated test:\n'
printf 'PATH=%s/bin:$PATH\nCARGO_HOME=%s/cargo-home\nCARGO_TARGET_DIR=%s/target\nIRONLEAF_OPENSSL_359_PREFIX=%s\n' "$rust_prefix" "$setup_dir" "$setup_dir" "$ssl_prefix"
