# Java 26.3 online login verification

## Live Railway login

On **2026-12-13 at 15:33:07 UTC**, the Railway multiplayer worker running
[`b084eb1b`](https://github.com/Smith2912/Ironleaf/commit/b084eb1b56e6f4cbdbe33fd93aa71650e65f418d)
logged `Original Ironleaf multiplayer client entered Play`. This confirms one
successful online login using Java 26.3 protocol 777 and OpenSSL 3.5.9.

The [login parser](../scratch/auth-admission-candidate/src/intro.rs) requires
protocol 777. The [session service](../scratch/session-service-candidate/src/lib.rs)
checks the username and server hash against Mojang's
[`hasJoined` endpoint](../scratch/http-candidate/src/auth_destination.rs).
The [multiplayer handler](https://github.com/Smith2912/Ironleaf/blob/b084eb1b56e6f4cbdbe33fd93aa71650e65f418d/crates/ironleaf-playtest-host/src/multiplayer_server.rs#L11057-L11168)
requires a verified profile, an encrypted Login Acknowledged packet and
completed configuration before it logs Play admission.

A status ping or login classification alone cannot establish authentication.
The Play entry confirms server-side admission. It does not identify the client
software or establish [gameplay acceptance](QUALIFICATION.md). The separate
loopback test below stops before configuration.

## Build and platform

The `railway-playtest` feature requires the Linux `x86_64-unknown-linux-gnu`
ABI and shared OpenSSL 3.5.9. The [native build script](../scratch/native-offline-candidate/build.rs)
checks the target, absolute prefix, header and library. The native runtime
also checks the loaded library and provider. Installing OpenSSL for Windows
or pointing Cargo at a Windows DLL cannot satisfy this ABI. On Windows, use
an x86-64 GNU/Linux distribution in WSL2 and run Cargo inside it. Native
Windows and WSL2 have not been qualified.

Use the [pinned archive and checksum](../deploy/railway-original/Dockerfile)
and an isolated installation. The following commands assume a fresh directory
outside the checkout with the verified source extracted into `openssl-3.5.9`,
a C toolchain, Perl, Make, Python 3 and the OpenSSL CLI.

```sh
export IRONLEAF_OPENSSL_359_PREFIX="$PWD/prefix"
export OPENSSL_DIR="$IRONLEAF_OPENSSL_359_PREFIX" OPENSSL_NO_VENDOR=1
(
  cd openssl-3.5.9 &&
  ./Configure linux-x86_64 shared no-afalgeng --prefix="$OPENSSL_DIR" \
    --openssldir="$OPENSSL_DIR/ssl" --libdir=lib &&
  make -j2 build_libs && make -j2 install_dev
)
export LD_LIBRARY_PATH="$OPENSSL_DIR/lib"
export OPENSSL_CONF=/dev/null OPENSSL_MODULES="$OPENSSL_DIR/lib/ossl-modules"
openssl version
```

Keep these settings local to the test shell. Check the **library** version
in the output, then return to the repository root.

## Offline checks

```sh
cargo test --locked --jobs 2 -p ironleaf-playtest-host --features railway-playtest --test online_login
cargo test --locked --jobs 2 --manifest-path scratch/http-candidate/Cargo.toml
cargo test --locked --jobs 2 --manifest-path scratch/auth-json-candidate/Cargo.toml
cargo test --locked --jobs 2 --manifest-path scratch/session-service-candidate/Cargo.toml --features http
```

The [independent test peer](../crates/ironleaf-playtest-host/tests/login_client.py)
uses Python's standard library and the OpenSSL CLI. It checks the online-mode
Encryption Request and generates RSA-1024 PKCS#1 v1.5 responses for the
ephemeral server key. The [Rust test](../crates/ironleaf-playtest-host/tests/online_login.rs)
checks rejection of a mismatched challenge, a fragmented KEY followed by
encrypted bytes, independent AES-128-CFB8 streams with key equal to IV,
partial writes, and the signed SHA-1 server ID. A loopback connection exercises
encrypted refusal before admission. Separate HTTP, discovery, profile and
session tests cover response handling with fixtures. These tests make no
claim about a live player's identity.

## Live account check

Use an authorized, signed-in Java 26.3 client on the same computer. The server
requires direct HTTPS access to `discovery.minecraftservices.com` and
`sessionserver.mojang.com` with working DNS and trusted certificates. Run the
test alone in a fresh process because the native library initializes once.

```sh
cargo test --locked --jobs 2 -p ironleaf-playtest-host --features railway-playtest --lib -- \
  --ignored --exact multiplayer_server::runtime_server::live_mojang_login --nocapture
```

Use **Direct Connection** with the printed loopback address within 120 seconds.
The test accepts one login. It uses the server's real key exchange, discovery,
`hasJoined` verification, compression and Login Finished path. Success requires
the authenticated session's UUID, an encrypted Login Acknowledged reply and
a matching close receipt. The client disconnects before configuration. The
test opens no world and writes no saves. A connection error, refused profile,
timeout, zero tests run or skipped test cannot verify a login in that run.

Record the library version and the test result. Keep usernames, UUIDs, session
hashes, response bodies and account credentials out of logs and commits.
