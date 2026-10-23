#!/bin/sh
# TEST ONLY: finite window-wide worker admission; normal entrypoint unchanged.
# Never read/write/chown the existing /pumpkin volume. No alternate command.
set -eu
[ "$#" -eq 0 ] || exit 64
[ -n "${IRONLEAF_ALLOWED_UUID-}" ] || { echo 'One eligible UUID is required' >&2; exit 78; }
# Persistence is explicitly paired and opt-in. Neither path creation nor epoch
# discovery is allowed. The native store still verifies the actual owned root,
# writer fence, complete coherent record and exact expected epoch before use.
persistence=0
session_root=${IRONLEAF_SESSION_ROOT-}
session_epoch=${IRONLEAF_SESSION_EPOCH-}
# The parent forwards only one exact authored profile. Missing configuration
# preserves existing8 custody; records and peers never choose the profile.
yard_profile=${IRONLEAF_YARD_PROFILE-legacy8}
case "$yard_profile" in
    legacy8|material64) ;;
    *) echo 'Controlled yard profile configuration refused' >&2; exit 78 ;;
esac
if [ "${IRONLEAF_SESSION_ROOT+x}" = x ] || [ "${IRONLEAF_SESSION_EPOCH+x}" = x ]; then
    persistence=1
fi
# This function is invoked only in a subshell: exec preserves the timeout PID and
# its signal forwarding. No ambient loader/proxy or command override is passed.
exec_clean() {
    if [ "$persistence" -eq 1 ]; then
        exec /usr/bin/env -i PATH=/usr/bin:/bin LANG=C \
            IRONLEAF_ALLOWED_UUID="$IRONLEAF_ALLOWED_UUID" \
            IRONLEAF_YARD_PROFILE="$yard_profile" \
            IRONLEAF_SESSION_ROOT="$session_root" \
            IRONLEAF_SESSION_EPOCH="$session_epoch" "$@"
    else
        exec /usr/bin/env -i PATH=/usr/bin:/bin LANG=C \
            IRONLEAF_ALLOWED_UUID="$IRONLEAF_ALLOWED_UUID" \
            IRONLEAF_YARD_PROFILE="$yard_profile" "$@"
    fi
}
(exec_clean /usr/local/bin/ironleaf-railway-playtest --check-config) || exit 78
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
    # Every worker consumes one immutable slot BEFORE fork: status, failed
    # authentication, idle, successful checkpoint and all other outcomes count.
    # Quota or restart never refunds a slot. The fixed grant admits one replica.
    if /usr/local/bin/ironleaf-disposable-expiry --reserve-attempt; then
        :
    else
        permit_status=$?
        if [ "$permit_status" -eq 90 ]; then exit 0; fi
        exit "$permit_status"
    fi
    # Platform remains 1 CPU/2GB; per-worker limits are lower, not expanded.
    (exec_clean \
        /usr/bin/timeout --signal=TERM --kill-after=2s 215s \
        /usr/bin/prlimit --as=1073741824:1073741824 --cpu=30:30 \
        --nofile=128:128 --core=0:0 \
        /usr/local/bin/ironleaf-railway-playtest --serve) &
    worker=$!
    if wait "$worker"; then status=0; else status=$?; fi
    worker=''
    case "$status" in
        0|1) sleep 1 ;; # idle/ordinary session end: next independent attempt
        2)
            # Only the source-owned worker's exact, synced checkpoint outcome
            # may advance. Rust performs checked u64 arithmetic; no shell-width
            # truncation, log scraping, client claim or file-epoch guess.
            [ "$persistence" -eq 1 ] || exit 78
            session_epoch=$(exec_clean /usr/local/bin/ironleaf-railway-playtest --advance-session-epoch) || exit 78
            ;;
        *) exit "$status" ;; # setup/resource/watchdog failure stops service
    esac
done
