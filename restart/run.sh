#!/usr/bin/env bash
set -euo pipefail
test "$(uname -m)" = x86_64
test "$(git -C source rev-parse HEAD)" = e94076b2d7845059b01b70ffdd6549082d8ddbbd
test "$(git -C native-controls rev-parse HEAD)" = ace4854e0521d2fcb4497851bd274a294733784a
native="$PWD/native-controls/.github/ironleaf-m2-fresh-cefb0a"
printf '%s  %s\n' \
  '0a5a0bd8db2a50eb312dd3dc0f6de5f7abb3444d81eb6e4d0a915a0753527726' "$native/bootstrap_openssl359.sh" \
  '1ad6ca0369a581d48943f0a8caa42cf6c41ca3737276640905813435e561f994' "$native/bootstrap_storage693886.sh" \
  'dbc3e3548dbf8426eceaefc8111dd3f02a38dd280c2f29b297d1c6a1ee2fd29d' controls/restart/EFFECTIVE_SOURCE_MANIFEST.json \
  '988808003a4f00fa715e97ba414eb701542ba739eed9485e3e463f79c1ba7254' controls/restart/disposable_restart.rs | sha256sum --strict --check
python3 -I -S -B - <<'PY'
import hashlib, json, subprocess
from pathlib import Path

root = Path("source")
package = Path("controls/restart")
manifest = json.loads((package / "EFFECTIVE_SOURCE_MANIFEST.json").read_bytes())
rows = manifest["files"]
paths = {row["path"] for row in rows}
overlays = (
    "crates/ironleaf-host/src/diagnostic_connection.rs",
    "crates/ironleaf-playtest-host/src/controlled_alpha_worker.rs",
    "crates/ironleaf-playtest-host/src/controlled_resident_loop.rs",
    "crates/ironleaf-playtest-host/src/session_loop.rs",
    "crates/ironleaf-playtest-host/src/session_pipeline.rs",
)
def sha(data):
    return hashlib.sha256(data).hexdigest()

assert len(paths) == len(rows) == 1515
assert sha(json.dumps(rows, sort_keys=True, separators=(",", ":")).encode()) == (
    "1c15c2d0e31f6471aa1bae23b04d108430d4018ad126edc783be4793d2811d88"
)
assert paths == set(subprocess.check_output(
    ["git", "-C", str(root), "ls-files", "-z"]
).decode().rstrip("\0").split("\0"))
assert sum(row["bytes"] for row in rows) == 16_232_760
for row in rows:
    name = row["path"]
    file = root / name
    payload = package / "overlays" / name if name in overlays else file
    assert file.is_file() and not file.is_symlink(), name
    data = payload.read_bytes()
    assert len(data) == row["bytes"] and sha(data) == row["sha256"], name
    if name in overlays:
        file.write_bytes(data)
assert sha((root / "Cargo.lock").read_bytes()) == (
    "6a43397bcc693d1324065b81878e114bc87167efb2e33e1fd532578b88fb8f1e"
)
target = root / "crates/ironleaf-playtest-host/tests/disposable_restart.rs"
target.parent.mkdir(exist_ok=True)
with target.open("xb") as out:
    out.write((package / "disposable_restart.rs").read_bytes())
print("candidate: 1515 exact files, verified tool inputs and test overlay")
PY

export SOURCE_DIR="$PWD/source"
export STORAGE_OWNED
STORAGE_OWNED=$(mktemp -d "$RUNNER_TEMP/ironleaf-restart.XXXXXXXX")
mkdir -m 700 "$STORAGE_OWNED/world"
test "$(df -PB1 "$STORAGE_OWNED" | awk 'NR==2 {print $4}')" -ge 10737418240
export RUSTUP_HOME="$STORAGE_OWNED/rustup" CARGO_HOME="$STORAGE_OWNED/cargo"
export CARGO_TARGET_DIR="$STORAGE_OWNED/target"
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
export STORAGE_RUSTUP_LAUNCHER
STORAGE_RUSTUP_LAUNCHER=$(command -v rustup)
bash "$native/bootstrap_storage693886.sh"
bash "$native/bootstrap_openssl359.sh" build
bash "$native/bootstrap_openssl359.sh" install
export IRONLEAF_OPENSSL_359_PREFIX="$STORAGE_OWNED/openssl"
export OPENSSL_DIR="$IRONLEAF_OPENSSL_359_PREFIX" OPENSSL_NO_VENDOR=1
export LD_LIBRARY_PATH="$IRONLEAF_OPENSSL_359_PREFIX/lib"
export OPENSSL_CONF=/dev/null OPENSSL_MODULES="$LD_LIBRARY_PATH/ossl-modules"
cargo="$RUSTUP_HOME/toolchains/1.99.0-x86_64-unknown-linux-gnu/bin/cargo"
rustc="$RUSTUP_HOME/toolchains/1.99.0-x86_64-unknown-linux-gnu/bin/rustc"
if (
  cd "$SOURCE_DIR"
  RUSTC="$rustc" "$cargo" test --locked --offline -j1 -p ironleaf-playtest-host \
    --features railway-playtest --test disposable_restart --no-run --message-format=json
) > "$STORAGE_OWNED/cargo.json"; then
  :
else
  cargo_exit=$?
  python3 -I -S -B - "$STORAGE_OWNED/cargo.json" <<'PY' || echo "Cargo diagnostic extraction failed"
import json
import sys

remaining = 16_384
with open(sys.argv[1], encoding="utf-8") as report:
    for line in report:
        row = json.loads(line)
        if row.get("reason") != "compiler-message" or row["message"]["level"] != "error":
            continue
        message = row["message"]
        raw = (message.get("rendered") or message["message"] + "\n").encode("utf-8")
        sys.stdout.buffer.write(raw[:remaining])
        remaining -= min(remaining, len(raw))
        if remaining == 0:
            break
PY
  exit "$cargo_exit"
fi
test "$(du -s -B1 "$CARGO_TARGET_DIR" | cut -f1)" -le 8589934592
executables=$(python3 -I -S -B - "$STORAGE_OWNED/cargo.json" "$CARGO_TARGET_DIR" "$SOURCE_DIR" <<'PY'
import json, sys
from pathlib import Path
rows = [json.loads(line) for line in Path(sys.argv[1]).open()]
target = Path(sys.argv[2]).resolve(strict=True)
manifest = Path(sys.argv[3]).resolve(strict=True) / "crates/ironleaf-playtest-host/Cargo.toml"
for name, kind in (("disposable_restart", "test"), ("ironleaf-railway-playtest", "bin")):
    matches = [
        Path(row["executable"]).resolve(strict=True) for row in rows
        if row["reason"] == "compiler-artifact" and row["target"]["name"] == name
        and row["target"]["kind"] == [kind] and row["executable"] is not None
        and Path(row["manifest_path"]).resolve(strict=True) == manifest
    ]
    assert len(matches) == 1 and matches[0].is_file() and matches[0].is_relative_to(target), name
    print(matches[0])
PY
)
mapfile -t artifacts <<< "$executables"
test "${#artifacts[@]}" = 2
exe=${artifacts[0]}
worker=${artifacts[1]}
sha256sum "$exe" "$worker" "$IRONLEAF_OPENSSL_359_PREFIX/lib/libcrypto.so.3"
host_net=$(readlink /proc/self/ns/net)
sudo -n unshare --net -- bash -se -- "$host_net" "$(id -u)" "$(id -g)" "$LD_LIBRARY_PATH" \
  "$STORAGE_OWNED/world" "$exe" "$worker" "$OPENSSL_CONF" "$OPENSSL_MODULES" <<'NS'
set -euo pipefail
test "$(readlink /proc/self/ns/net)" != "$1"
ip link set dev lo up
test "$(ip -o link show | awk -F ': ' '{ print $2 }')" = lo
test -z "$(ip route show)"
test -z "$(ip -6 route show)"
exec setpriv --reuid "$2" --regid "$3" --clear-groups env -i \
  "LD_LIBRARY_PATH=$4" "IRONLEAF_TEST_DISPOSABLE_ROOT=$5" "IRONLEAF_TEST_VERIFIED_WORKER=$7" \
  "OPENSSL_CONF=$8" "OPENSSL_MODULES=$9" \
  timeout --kill-after=3s 45s "$6" --exact same_disposable_checkpoint_survives_two_clean_worker_exits --nocapture
NS
sha256sum "$STORAGE_OWNED/world/playable.ilpf"
# GitHub retires this disposable runner and all job-owned scratch at job exit.
