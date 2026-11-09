#!/usr/bin/env bash
set -euo pipefail
: "${STORAGE_OWNED:?}" "${SOURCE_DIR:?}" "${STORAGE_RUSTUP_LAUNCHER:?}"
cd -- "$STORAGE_OWNED"
test ! -e rustup && test ! -e cargo
"$STORAGE_RUSTUP_LAUNCHER" toolchain install 1.99.0 --profile minimal --component rustfmt --component clippy --target x86_64-unknown-linux-gnu
tool="$RUSTUP_HOME/toolchains/1.99.0-x86_64-unknown-linux-gnu/bin"
test "$("$tool/cargo" --version | cut -d' ' -f2)" = 1.99.0
test "$("$tool/rustc" --version | cut -d' ' -f2)" = 1.99.0
printf '%s  %s\n' e951141cc55a6cd7b9876d187bd30a3720e6086b99413af95e3b8de1cdd72f14 "$tool/cargo" f3834d26669b03f6855fa54bd2381443123e860167bc0c7a8dd137e5cf6e5e4f "$tool/rustc" | sha256sum -c -
# Observed hashes/version evidence only; these components and launcher lack accepted pins.
sha256sum "$(readlink -f "$STORAGE_RUSTUP_LAUNCHER")" "$tool/rustfmt" "$tool/cargo-fmt" "$tool/clippy-driver" "$tool/cargo-clippy"
"$tool/rustfmt" --version
"$tool/clippy-driver" --version
"$tool/cargo" fetch --locked --manifest-path "$SOURCE_DIR/Cargo.toml"
"$tool/cargo" fetch --locked --manifest-path "$SOURCE_DIR/scratch/native-offline-candidate/Cargo.toml"

# Separate workspace: bind its committed lockfile before offline pure tests.
"$tool/cargo" fetch --locked --manifest-path "$SOURCE_DIR/scratch/auth-admission-candidate/Cargo.toml"
"$tool/cargo" fetch --locked --manifest-path "$SOURCE_DIR/scratch/cipher-cutover-candidate/Cargo.toml"
