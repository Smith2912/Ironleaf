# Original opt-in development host

This source adds `ironleaf-dev-host` behind the nondefault `dev-host` feature.
It is a development entry point for the original Ironleaf implementation, not
qualification evidence or an alteration of the protected launch gate. The
protected entry point still requires its original permit; controller, supervisor,
guarded startup, protocol modules, native backend and Cargo.lock are unchanged.
The accepted-socket authentication/session loop was moved from runtime.rs to the
private shared session_loop.rs. Protected launch calls it without development
stop control and retains its original world/checkpoint and supervision policy.

Development mode binds only literal IPv4 127.0.0.1, accepts one physical connection,
then drops its listener. The mandatory UUID config is checked only against the
actual sealed session-service UUID. It reuses the real native challenge, encrypted
socket, service verification, Login ACK/configuration tail, core configuration,
bootstrap and gameplay modules. There is no offline-auth mode, identity/receipt
factory, endpoint override, remote-bind flag or quota override. Its world exists
only in memory and is discarded on exit; no installation/world/storage path,
checkpoint, saved player or resume owner is used.

Existing bounds remain10 seconds for authentication and30 seconds whole, with
16 active Play envelopes, existing4096-poll stage/connection ceilings and cumulative frame/byte budgets,
64 cipher updates/256KiB per direction and the reserved terminal segment. Bounds
are installed before native work; progress and stop requests never renew them.
The server exits its play loop before the original three-second terminal reserve.
Settings, End Tick and other accepted controls spend the same Play allowance.

Enter, any input byte, EOF or console-input error requests stop through the existing
Cancellation watch channel. One console reader thread uses a single-byte buffer;
it can remain blocked until process exit and is not joined on the shutdown path.
Stop before/during authentication cancels/drops the bounded future/owners. During
Configuration it closes without fabricating a Play disconnect. During active Play
it uses the original bounded output quiescence/final disconnect then closes.
Earlier protocol failures are retained. Ctrl+C/SIGTERM are ordinary OS termination,
not graceful shutdown. There is no new signal dependency. Native calls, resolver
work and runtime teardown remain cooperative: an external owned-process timeout
is needed for a hard wall-clock stop. No cleanup/peer-receipt/durability claim is
inferred from process exit or actual write counts.

## Prospective build and invocation

The following are instructions for a later approved execution owner; no server
invocation, listener, live native crypto or authentication was run in this task.
Build here uses the existing Linux x86-64 GNU toolchain and OpenSSL3.5.9 prefix:

```sh
cd /workspace/Ironleaf-original-mvp
env PATH=/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin:/usr/bin:/bin \
RUSTUP_HOME=/workspace/tooling/rustup CARGO_HOME=/workspace/tooling/cargo \
IRONLEAF_OPENSSL_359_PREFIX=/workspace/tooling/openssl-3.5.9 \
OPENSSL_DIR=/workspace/tooling/openssl-3.5.9 OPENSSL_NO_VENDOR=1 \
CARGO_BUILD_JOBS=2 \
RUSTFLAGS='-C link-arg=-Wl,-rpath,/workspace/tooling/openssl-3.5.9/lib' \
cargo build --offline --locked -p ironleaf-playtest-host \
  --features dev-host --bin ironleaf-dev-host
```

With the same checkout/build on the execution host, the prospective bounded
invocation is below. Replace the UUID placeholder with the eligible actual service
UUID; it is membership configuration, never authentication. Keep interactive stdin
open: EOF requests cancellation. These per-process limits/timeout are proposed
ceilings and have not been runtime-validated; they may reject initialization and
are not automatically increased. The binary enforces cooperative/protocol limits;
the wrapper supplies address-space, CPU/descriptor/core limits and a hard stop.
It requests TERM at33 seconds and KILL two seconds later if needed.

```sh
env -i PATH=/usr/bin:/bin LANG=C \
  /usr/bin/prlimit --as=1073741824:1073741824 --cpu=30:30 \
  --nofile=128:128 --core=0:0 \
  /usr/bin/timeout --signal=TERM --kill-after=2s 33s \
  /workspace/Ironleaf-original-mvp/target/debug/ironleaf-dev-host \
  --serve --allow-uuid 'REPLACE_WITH_YOUR_SERVICE_UUID' --port 25565
```

There is also pure `--check-config --allow-uuid UUID [--port PORT]` and `--help`.
Neither check/config parser enables native, runtime or network work. Build/runtime
paths in this example are workspace-local; no /opt or /usr/local installation,
Docker, cgroups or protected-controller manifest is required. The executable's
RUNPATH points to the explicit workspace OpenSSL library; a copied binary is not
portable to a different directory/host without an appropriate rebuild. Existing
backend version/provider checks and HTTPS certificate verification remain intact.

The existing HTTPS policy uses discovery.minecraftservices.com/minecraft/client
and selected sessionserver.mojang.com/session/minecraft/hasJoined; it has no proxy,
redirect or caller-endpoint fallback. An authenticated client should make its first
connection with protocol777/next-state2 within the auth window; a status ping is
not a login and consumes the sole accepted connection. A Windows client cannot
reach this cloud executor's loopback automatically. Same-host Linux client testing
or a separately approved exact network route must be selected before live testing.
No native Windows backend/executable is produced. Unimplemented ChatSessionUpdate
and PlayerInput still fail closed; client packet timing is unobserved. This is not
a guaranteed ordinary-client join or sustained/reconnectable server.

## Validation and next execution scope

Focused tests use original mock/in-memory scope only: development config rejects
missing/duplicate membership, remote-bind/offline/world/deadline overrides and
invalid ports; byte/EOF/error cancellation is persistent; stop during Configuration
closes without transport I/O or a fabricated final packet, preserves the world
and retains prior refusal. The feature-enabled test harness links libcrypto but
these selected tests do not call native functions, create a Tokio runtime, spawn
the console reader, or open sockets. Existing in-memory connection/production
assembly and protected-gate regressions are also run. Broader workspace validation
for this revision is compilation/linking (`--no-run`), not a full test-suite run.
No new registry dependency or lockfile change was needed.

Build/linking and source tests do not establish native runtime, live HTTP/TLS,
resolver teardown, actual clean shutdown, process-limit compatibility or client
acceptance. The next live scope needs explicit authorization for the owned bounded
Linux process, native crypto, one loopback listener, DNS/HTTPS authentication to
those existing destinations and a same-host authenticated Java26.3 client test.
No credentials are requested by the server. Remote access, new routes, Windows
backend work, changes to quotas and unsupported packet policies remain separate
choices. No helper work, uploads, push or deployment occurred.

Actual checks for this revision (Rust1.99.0, max2 compiler jobs):

- 2 pure configuration tests passed.
- 3 feature-enabled mock stop/deadline tests passed, without native calls or a Tokio runtime.
- 4 protected launch-gate tests passed.
- 1 original production-assembly in-memory session regression passed.
- 28 original diagnostic connection regressions passed.
- Default workspace test compilation/linking `--no-run` passed.
- Default workspace all-target Clippy and combined dev-host/guarded-launch/outer-controller all-target Clippy passed with warnings denied.
- Format and whitespace checks passed; no dependency/lockfile changes.
- The development binary compiled/linked with the explicit workspace OpenSSL RUNPATH; it was not executed.

Artifact: `/workspace/Ironleaf-original-mvp/target/debug/ironleaf-dev-host`,
Linux x86-64 GNU ELF64 debug executable,71490640 bytes, SHA256
`42ceec98fc545d9fcbddecb30e5af30ddf676e23c64aff265fa7334af2ea4459`.
Its RUNPATH is `/workspace/tooling/openssl-3.5.9/lib`; libcrypto.so.3 remains a
dynamic dependency. Metadata identifies these bytes, not runtime qualification.
Logs are `/workspace/original-dev-{config-tests,stop-tests,protected-gate-tests,
session-regression,connection-regression,workspace-compile,default-clippy,clippy,build}.log`.
