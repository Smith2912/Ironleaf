#!/bin/sh
# One original bounded worker at a time; fresh process resets native custody.
# Never read/write/chown the existing /pumpkin volume. No alternate command.
set -eu
[ "$#" -eq 0 ] || exit 64
[ -n "${IRONLEAF_ALLOWED_UUID-}" ] || { echo 'One eligible UUID is required' >&2; exit 78; }
# No ambient loader/proxy or command overrides reach the native worker.
/usr/bin/env -i PATH=/usr/bin:/bin LANG=C \
    IRONLEAF_ALLOWED_UUID="$IRONLEAF_ALLOWED_UUID" \
    /usr/local/bin/ironleaf-railway-playtest --check-config || exit 78
worker=''
stop() {
    trap - TERM INT
    if [ -n "$worker" ]; then
        kill -TERM "$worker" 2>/dev/null || :
        wait "$worker" 2>/dev/null || :
    fi
    exit 0
}
trap stop TERM INT
while :; do
    # Platform remains 1 CPU/2GB; per-worker limits are lower, not expanded.
    /usr/bin/env -i PATH=/usr/bin:/bin LANG=C \
        IRONLEAF_ALLOWED_UUID="$IRONLEAF_ALLOWED_UUID" \
        /usr/bin/timeout --signal=TERM --kill-after=2s 165s \
        /usr/bin/prlimit --as=1073741824:1073741824 --cpu=30:30 \
        --nofile=128:128 --core=0:0 \
        /usr/local/bin/ironleaf-railway-playtest --serve &
    worker=$!
    if wait "$worker"; then status=0; else status=$?; fi
    worker=''
    case "$status" in
        0|1) sleep 1 ;; # idle/ordinary session end: next independent attempt
        *) exit "$status" ;; # setup/resource/watchdog failure stops service
    esac
done
