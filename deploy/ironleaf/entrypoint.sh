#!/bin/sh
set -eu
# Railway volumes appear at startup; image-time ownership is hidden by the mount.
if [ -n "${RAILWAY_SERVICE_ID:-}" ] && [ "${RAILWAY_VOLUME_MOUNT_PATH:-}" != /pumpkin ]; then
    echo "Ironleaf staging requires its isolated volume mounted at /pumpkin" >&2
    exit 1
fi
if [ "$(id -u)" = 0 ]; then
    # New test volume only. Do not recursively change existing worlds or other volumes.
    chown 2613:2613 /pumpkin
    exec gosu 2613:2613 /usr/local/bin/ironleaf-entrypoint
fi
if [ "$(id -u)" != 2613 ] || [ "$(id -g)" != 2613 ] || [ ! -w /pumpkin ]; then
    echo "Ironleaf staging requires writable /pumpkin as UID/GID 2613" >&2
    exit 1
fi
if [ ! -e /pumpkin/pumpkin.toml ]; then
    cp /opt/ironleaf/pumpkin.toml /pumpkin/pumpkin.toml
    chmod 0640 /pumpkin/pumpkin.toml
fi
if [ ! -f /pumpkin/pumpkin.toml ] || [ ! -r /pumpkin/pumpkin.toml ] || [ ! -w /pumpkin/pumpkin.toml ]; then
    echo "Staging pumpkin.toml must be a readable, writable regular file" >&2
    exit 1
fi
cd /pumpkin
exec /usr/local/bin/pumpkin
