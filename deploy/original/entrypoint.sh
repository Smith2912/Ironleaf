#!/bin/sh
set -eu
fail() { printf '%s\n' "Ironleaf packaging refused: $*" >&2; exit 78; }
# Reject ambient loader hooks even when empty: launch policy has one native owner.
[ "${LD_PRELOAD+x}" != x ] || fail 'LD_PRELOAD must be absent'
[ "${LD_AUDIT+x}" != x ] || fail 'LD_AUDIT must be absent'
[ "${LD_LIBRARY_PATH+x}" != x ] || fail 'LD_LIBRARY_PATH must be absent'
[ "${IRONLEAF_GAMEPLAY_ADMISSION+x}" != x ] || fail 'no admission environment toggle is supported'
[ "${IRONLEAF_WORLD_ROOT+x}" != x ] || fail 'world selection is fixed in the reviewed CLI'
[ "$#" -eq 0 ] || fail 'no alternate executable or application arguments permitted'
[ -n "${IRONLEAF_ALLOWED_UUID-}" ] || fail 'one private membership UUID must be configured'
[ "${RAILWAY_VOLUME_MOUNT_PATH-}" != /pumpkin ] || fail 'legacy world mount must not be attached'
native=/opt/ironleaf/native/openssl-3.5.9
[ -f "$native/SHA256SUMS" ] || fail 'native manifest missing'
(cd "$native" && sha256sum --strict --check SHA256SUMS >/dev/null) || fail 'native digest mismatch'
export LD_LIBRARY_PATH="$native/lib"
export OPENSSL_CONF="$native/openssl.cnf"
export OPENSSL_MODULES="$native/lib/ossl-modules"
export OPENSSL_DIR="$native"
export IRONLEAF_OPENSSL_359_PREFIX="$native"
export OPENSSL_NO_VENDOR=1
export SSL_CERT_FILE=/etc/ssl/certs/ca-certificates.crt
export SSL_CERT_DIR=/opt/ironleaf/native/openssl-3.5.9/empty-certs
case "${IRONLEAF_WORLD_MODE-fresh}" in
  fresh)
    [ "${IRONLEAF_WORLD_EPOCH+x}" != x ] || fail 'fresh mode cannot select a stored epoch'
    exec /usr/local/bin/ironleaf-playtest-host --serve --bind 0.0.0.0:25565 --fresh-world /var/lib/ironleaf-playtest/fresh-world --allow-uuid "$IRONLEAF_ALLOWED_UUID" ;;
  resume)
    [ -n "${IRONLEAF_WORLD_EPOCH-}" ] || fail 'resume requires explicit expected epoch'
    exec /usr/local/bin/ironleaf-playtest-host --serve --bind 0.0.0.0:25565 --resume-world /var/lib/ironleaf-playtest/fresh-world --epoch "$IRONLEAF_WORLD_EPOCH" --allow-uuid "$IRONLEAF_ALLOWED_UUID" ;;
  *) fail 'world mode must be fresh or resume' ;;
esac
