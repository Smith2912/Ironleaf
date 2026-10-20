#!/bin/sh
# Proposed one-use test-container hold. NOT installed or executed.
set -eu
[ "$#" -eq 0 ] || exit 64
[ "${RAILWAY_PROJECT_ID-}" = 1b356c1f-9ae3-4808-a6c1-1ae35a36d812 ] || exit 78
[ "${RAILWAY_ENVIRONMENT_ID-}" = 32097378-36b9-45c6-8ecc-ef9d3244a4dd ] || exit 78
[ "${RAILWAY_SERVICE_ID-}" = 0da3f945-d423-467c-8936-863013def4dc ] || exit 78
[ -n "${RAILWAY_DEPLOYMENT_ID-}" ] || exit 78
[ "$RAILWAY_DEPLOYMENT_ID" != cb194edb-9299-4fe1-8f94-dc1d3478c140 ] || exit 78
[ "${IRONLEAF_SESSION_ROOT-}" = /app ] || exit 78
[ "${IRONLEAF_SESSION_EPOCH-}" = 5 ] || exit 78
[ "${IRONLEAF_YARD_PROFILE-legacy8}" = legacy8 ] || exit 78
hold_uid=$(id -u)
case "$hold_uid" in 0|2626) ;; *) exit 78 ;; esac
[ -d /app ] && [ ! -L /app ] || exit 78
[ -z "$(find /app -mindepth 1 -maxdepth 1 -print -quit)" ] || exit 78
hold=/tmp/ironleaf-restore-5fcd73d8
[ ! -e "$hold" ] && [ ! -L "$hold" ] || exit 78
umask 077
mkdir -m 700 "$hold"
printf '%s\n' "$RAILWAY_DEPLOYMENT_ID" > "$hold/waiting"
printf 'Original Ironleaf checked-save transfer hold uid=%s; no worker started.\n' "$hold_uid"
if /usr/bin/timeout --signal=TERM --kill-after=2s 300s /bin/sh -ec '
  marker=/tmp/ironleaf-restore-5fcd73d8/release
  while [ ! -e "$marker" ] && [ ! -L "$marker" ]; do sleep 1; done
  [ -f "$marker" ] && [ ! -L "$marker" ]
  [ "$(stat -c %h "$marker")" = 1 ]
  [ "$(stat -c %s "$marker")" = 108 ]
  [ "$(cat "$marker")" = 5fcd73d88af055870abf0a5451fbb272926bddc6:5:3b21673d006410851a1935f298387ce05c6e4776f5915680680d20f895950603 ]
  checkpoint=/app/playable.ilpf
  [ -f "$checkpoint" ] && [ ! -L "$checkpoint" ]
  [ "$(stat -c %h "$checkpoint")" = 1 ]
  [ "$(stat -c %s "$checkpoint")" = 8172 ]
  [ "$(sha256sum "$checkpoint" | cut -d " " -f 1)" = 3b21673d006410851a1935f298387ce05c6e4776f5915680680d20f895950603 ]
'; then
  exec /usr/local/bin/ironleaf-railway-entrypoint
else
  echo 'Checked-save transfer not released; original worker remains stopped.' >&2
  exit 78
fi
