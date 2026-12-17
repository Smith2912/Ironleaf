#!/bin/sh
# One original bounded worker at a time; fresh process resets native custody.
# Never read/write/chown the existing /pumpkin volume. No alternate command.
set -eu
[ "$#" -eq 0 ] || exit 64
[ -n "${IRONLEAF_ALLOWED_UUID-}" ] || [ -n "${IRONLEAF_ALLOWED_UUIDS-}" ] || { echo 'One eligible UUID is required' >&2; exit 78; }
# Persistence is explicitly paired and opt-in. Neither path creation nor epoch
# discovery is allowed. The native store still verifies the actual owned root,
# writer fence, complete coherent record and exact expected epoch before use.
persistence=0
session_root=${IRONLEAF_SESSION_ROOT-}
session_epoch=${IRONLEAF_SESSION_EPOCH-}
has_region_save=0
region_save_dir=${IRONLEAF_REGION_SAVE_DIR-}
# Finite allowlisted operator selectors; missing values preserve existing defaults.
world_mode=${IRONLEAF_WORLD_MODE-yard}
case "$world_mode" in
    yard) serve_flag=--serve ;;
    normal-surface-preview) serve_flag=--serve-normal-surface-preview ;;
    normal-region-preview) serve_flag=--serve-normal-region-preview ;;
    overworld-streaming) serve_flag=--serve-overworld-streaming ;;
    overworld-multiplayer) serve_flag=--serve-overworld-multiplayer ;;
    *) echo 'Controlled world mode configuration refused' >&2; exit 78 ;;
esac
session_policy=${IRONLEAF_SESSION_POLICY-railway60}
case "$session_policy" in
    railway60)
        worker_timeout=215s
        worker_cpu=30:30
        ;;
    alpha30)
        worker_timeout=2000s
        worker_cpu=180:180
        ;;
    *) echo 'Controlled session policy configuration refused' >&2; exit 78 ;;
esac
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
if [ "${IRONLEAF_REGION_SAVE_DIR+x}" = x ]; then
    has_region_save=1
fi
case "$world_mode" in
    normal-surface-preview|normal-region-preview|overworld-streaming|overworld-multiplayer)
        if [ "$persistence" -eq 1 ]; then
            echo 'Preview world mode requires in-memory session configuration' >&2
            exit 78
        fi
        ;;
esac
if [ "$has_region_save" -eq 1 ]; then
    case "$world_mode" in
        normal-region-preview|overworld-streaming|overworld-multiplayer) ;;
        *)
            echo 'Region save directory requires normal-region-preview, overworld-streaming or overworld-multiplayer mode' >&2
            exit 78
            ;;
    esac
    [ "$persistence" -eq 0 ] || {
        echo 'Region save directory cannot be paired with session persistence' >&2
        exit 78
    }
    case "$region_save_dir" in
        '') echo 'Region save directory cannot be empty' >&2; exit 78 ;;
        /*) ;;
        *) echo 'Region save directory must be absolute' >&2; exit 78 ;;
    esac
    case "$region_save_dir" in
        */./*|*/../*|*/.|*/..)
            echo 'Region save directory cannot contain dot traversal segments' >&2
            exit 78
            ;;
    esac
    case "$region_save_dir" in
        /pumpkin|/pumpkin/*)
            echo 'Region save directory cannot target /pumpkin' >&2
            exit 78
            ;;
    esac
fi
# This function is invoked only in a subshell: exec preserves the timeout PID and
# its signal forwarding. No ambient loader/proxy or command override is passed.
exec_clean() {
    if [ "${IRONLEAF_ALLOWED_UUID+x}" = x ] && [ "${IRONLEAF_ALLOWED_UUIDS+x}" = x ]; then
        set -- IRONLEAF_ALLOWED_UUID="$IRONLEAF_ALLOWED_UUID" IRONLEAF_ALLOWED_UUIDS="$IRONLEAF_ALLOWED_UUIDS" "$@"
    elif [ "${IRONLEAF_ALLOWED_UUID+x}" = x ]; then
        set -- IRONLEAF_ALLOWED_UUID="$IRONLEAF_ALLOWED_UUID" "$@"
    elif [ "${IRONLEAF_ALLOWED_UUIDS+x}" = x ]; then
        set -- IRONLEAF_ALLOWED_UUIDS="$IRONLEAF_ALLOWED_UUIDS" "$@"
    fi
    # Keep both configuration checks and worker launches on the same
    # allowlisted settings. UUID membership, URL and key contents are
    # checked by the worker before it opens the world.
    if [ "${IRONLEAF_VERBOSE_DIAGNOSTICS+x}" = x ]; then
        case "$IRONLEAF_VERBOSE_DIAGNOSTICS" in 0|1) ;; *) exit 78 ;; esac
        set -- IRONLEAF_VERBOSE_DIAGNOSTICS="$IRONLEAF_VERBOSE_DIAGNOSTICS" "$@"
    fi
    if [ "$world_mode" = overworld-multiplayer ]; then
        if [ "${IRONLEAF_OPERATOR_UUIDS+x}" = x ]; then
            set -- IRONLEAF_OPERATOR_UUIDS="$IRONLEAF_OPERATOR_UUIDS" "$@"
        fi
        if [ "${IRONLEAF_CHAT_AUTHORITY_DER+x}" = x ]; then
            case "$IRONLEAF_CHAT_AUTHORITY_DER" in /*) ;; *) exit 78 ;; esac
            [ -f "$IRONLEAF_CHAT_AUTHORITY_DER" ] && [ -r "$IRONLEAF_CHAT_AUTHORITY_DER" ] || exit 78
            set -- IRONLEAF_CHAT_AUTHORITY_DER="$IRONLEAF_CHAT_AUTHORITY_DER" "$@"
        fi
        if [ "${IRONLEAF_BUG_REPORT_URL+x}" = x ]; then
            set -- IRONLEAF_BUG_REPORT_URL="$IRONLEAF_BUG_REPORT_URL" "$@"
        fi
    fi
    if [ "${IRONLEAF_WORLD_SEED+x}" = x ]; then
        set -- IRONLEAF_WORLD_SEED="$IRONLEAF_WORLD_SEED" "$@"
    fi
    if [ "${IRONLEAF_RECOVER_FALLEN_FROM+x}" = x ]; then
        [ "$world_mode" = overworld-multiplayer ] && [ "$has_region_save" -eq 1 ] || exit 78
        case "$IRONLEAF_RECOVER_FALLEN_FROM" in ''|0*|*[!0-9]*) exit 78 ;; esac
        [ "${#IRONLEAF_RECOVER_FALLEN_FROM}" -le 20 ] || exit 78
        set -- IRONLEAF_RECOVER_FALLEN_FROM="$IRONLEAF_RECOVER_FALLEN_FROM" "$@"
    fi
    if [ "$persistence" -eq 1 ]; then
        exec /usr/bin/env -i PATH=/usr/bin:/bin LANG=C \
            IRONLEAF_WORLD_MODE="$world_mode" \
            IRONLEAF_SESSION_POLICY="$session_policy" \
            IRONLEAF_YARD_PROFILE="$yard_profile" \
            IRONLEAF_SESSION_ROOT="$session_root" \
            IRONLEAF_SESSION_EPOCH="$session_epoch" "$@"
    elif [ "$has_region_save" -eq 1 ]; then
        exec /usr/bin/env -i PATH=/usr/bin:/bin LANG=C \
            IRONLEAF_WORLD_MODE="$world_mode" \
            IRONLEAF_SESSION_POLICY="$session_policy" \
            IRONLEAF_YARD_PROFILE="$yard_profile" \
            IRONLEAF_REGION_SAVE_DIR="$region_save_dir" "$@"
    else
        exec /usr/bin/env -i PATH=/usr/bin:/bin LANG=C \
            IRONLEAF_WORLD_MODE="$world_mode" \
            IRONLEAF_SESSION_POLICY="$session_policy" \
            IRONLEAF_YARD_PROFILE="$yard_profile" "$@"
    fi
}
(exec_clean /usr/local/bin/ironleaf-railway-playtest --check-config) || exit 78
# Report the limits passed to prlimit. AS is a process address-space
# ceiling, independent of the host's RAM or cgroup quota.
if [ "$world_mode" = overworld-multiplayer ]; then
    address_bytes=1610612736
    descriptors=1024
    worker_timeout=none
    worker_cpu=none
else
    address_bytes=1073741824
    descriptors=128
fi
echo "Ironleaf worker_as_bytes=$address_bytes worker_nofile=$descriptors worker_timeout=$worker_timeout worker_cpu_limit=$worker_cpu" >&2
worker=''
stop() {
    trap '' TERM INT
    [ -n "$worker" ] || exit 0
    if [ "$world_mode" = overworld-multiplayer ] && [ "$has_region_save" -eq 1 ]; then
        # The service requests 15 seconds. Reserve time for signals, reaping
        # and a bounded forced stop. Only the Rust worker can confirm a save.
        if (set -C; : > "$region_save_dir/.ironleaf-shutdown") 2>/dev/null; then
            i=0
            while [ "$i" -lt 100 ] && kill -0 "$worker" 2>/dev/null; do
                sleep 0.1
                i=$((i + 1))
            done
            if ! kill -0 "$worker" 2>/dev/null; then
                if wait "$worker"; then exit 0; else status=$?; fi
                echo "Ironleaf final save failed (worker exit $status)" >&2
                exit "$status"
            fi
            echo 'Ironleaf final save timed out, durability unconfirmed' >&2
            status=124
        else
            echo 'Ironleaf shutdown marker failed, durability unconfirmed' >&2
            status=78
        fi
        kill -TERM "$worker" 2>/dev/null || :
        i=0
        while [ "$i" -lt 10 ] && kill -0 "$worker" 2>/dev/null; do
            sleep 0.1
            i=$((i + 1))
        done
        kill -KILL "$worker" 2>/dev/null || :
        wait "$worker" 2>/dev/null || :
        exit "$status"
    fi
    kill -TERM "$worker" 2>/dev/null || :
    wait "$worker" 2>/dev/null || :
    exit 0
}
trap stop TERM INT
while :; do
    if [ "$world_mode" = overworld-multiplayer ]; then
        # Persistent multiplayer server runs without timeout/--cpu limits under expanded AS/FD caps.
        (exec_clean \
            /usr/bin/prlimit --as="$address_bytes:$address_bytes" \
            --nofile="$descriptors:$descriptors" --core=0:0 \
            /usr/local/bin/ironleaf-railway-playtest "$serve_flag") &
    else
        # Bounded worker profiles have both a CPU budget and a wall timeout.
        (exec_clean \
            /usr/bin/timeout --signal=TERM --kill-after=2s "$worker_timeout" \
            /usr/bin/prlimit --as="$address_bytes:$address_bytes" --cpu="$worker_cpu" \
            --nofile="$descriptors:$descriptors" --core=0:0 \
            /usr/local/bin/ironleaf-railway-playtest "$serve_flag") &
    fi
    worker=$!
    # A worker retry must not inherit an old operator request.
    unset IRONLEAF_RECOVER_FALLEN_FROM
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
