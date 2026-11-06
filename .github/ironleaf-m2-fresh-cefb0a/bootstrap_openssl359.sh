#!/usr/bin/env bash
# Source candidate, not yet wired to the supervisor or qualified.
set -euo pipefail
: "${STORAGE_OWNED:?}"
cd -- "$STORAGE_OWNED"
test ! -e openssl-3.5.9.tar.gz && test ! -e openssl-3.5.9 && test ! -e openssl
curl --fail --location --silent --show-error --proto '=https' --proto-redir '=https' --max-time 120 --max-filesize 30000000 \
  https://github.com/openssl/openssl/releases/download/openssl-3.5.9/openssl-3.5.9.tar.gz \
  --output openssl-3.5.9.tar.gz
printf '%s  %s\n' 603f5602e2eef00d77fbd429d34dcd5822bb301757a1bc9cdb24c670f1eb859a openssl-3.5.9.tar.gz | sha256sum --strict --check
tar -xzf openssl-3.5.9.tar.gz
cd openssl-3.5.9
./Configure linux-x86_64 shared no-afalgeng --prefix="$STORAGE_OWNED/openssl" --openssldir="$STORAGE_OWNED/openssl/ssl" --libdir=lib
make -j1
HARNESS_JOBS=1 make test
make install_sw
