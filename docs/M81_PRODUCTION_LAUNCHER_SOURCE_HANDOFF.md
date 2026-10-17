# M81 normal production launcher, admission closed

M80's application gap is addressed in ordinary source, not an ignored test:
`crates/ironleaf-playtest-host` is a root workspace package and executable.
`native-http` compiles the original native admission, completed-auth transfer,
configuration/bootstrap and bounded encrypted session libraries under the root
lock. There are no new third-party versions relative to the M80 auth lock.
Read root AGENTS and M80 source handoff first; older Java25/Mojang setup prompts
remain superseded. This milestone is source/build evidence, not gameplay readiness.

## Executable contract

- No arguments and `--serve --bind IP:PORT --fresh-world
  /var/lib/ironleaf-playtest/RUN_ID` exit 78 through the closed qualification gate.
  No native operation, authentication, runtime, world creation or bind precedes it.
- `--help` exits 0. `--check-config` performs pure literal configuration and fixed
  original core/26.3 assembly validation, exits 0 on success and explicitly reports
  admission closed. It is not a service healthcheck or freshness observation.
- Unknown, excessive, non-UTF8 or oversized arguments, hostnames, zero ports,
  nonliteral/nested/legacy roots and budget/admission overrides fail closed.
- There is no environment admission switch or externally fabricated permit.
  The source permit is uninhabited pending actual host/runtime cleanup integration.

Ordinary `runtime::serve_once` compiles behind that gate: one original start clock,
predeclared auth<=10s/whole<=30s policy, fixed assembly and stage reservations,
exclusive fresh-directory creation and read-only storage validation, one native
key, one current-thread runtime, one literal listener and accepted socket, then
listener drop, original same-socket auth and sealed profile/session transfer.
The production transport writes Finished once across partial writes, accepts the
canonical uncompressed ACK only after actual drain, and drives the existing core
configuration and sixteen bootstrap roles. Cipher usage remains cumulative;
no compression is enabled. These calls have not executed in this milestone.

Pure scheduler timestamps share that original clock. Polling is finite (4096),
missed ticks are dropped with catch-up capped at one, and expiry precedes ticks.
Action-ready/bootstrap-output/gameplay-output gates must all clear before ticks.
The diagnostic policy remains sixteen complete Play envelopes, **not sixteen
semantic actions** and not evidence of ordinary thirty-second gameplay.
Runtime drop is not a supervisor cleanup receipt. It is still externally charged.

## Supporting source changes

The reviewed same-cell movement fix preserves break custody after all model checks;
cell crossings and inventory changes still invalidate custody. Host regressions
now distinguish fractional same-cell movement from actual cross-cell invalidation.
Three finite codec tests cover existing KeepAlive signed big-endian payloads;
no challenge/response lifecycle or Pong IDs are invented or admitted.
The storage validator rejects nonempty, legacy, overlapping or symlinked roots;
its observation is not a reservation or proof against mount aliases/concurrent
replacement. The runtime exclusively creates the final directory and never
clears/reuses stale roots or reads the legacy `/pumpkin` path.

## Independent packaging contract

`deploy/original/Dockerfile`, entrypoint, offline native stager and proposed
Railway TOML are source only. GNU x86_64 Rust1.99.0/trixie and Debian trixie-slim
base manifests are digest pinned. Supplied OpenSSL3.5.9 requires GLIBC_2.38, so
Bookworm2.36 is rejected; Trixie2.41 compatibility is metadata only.
Allowlisted installed headers/shared libraries/license are materialized with
hashes and nonroot-readable modes. No system3.5.7, alternate provider, OpenSSL
CLI, OpenSSL rebuild, game asset, old source, fixture CA, credential or world is
packaged. Loader hooks, alternate argv, admission overrides and the legacy
Railway volume mount are refused. Numeric USER2626 owns only a fresh parent root.

The optimized closed binary may remove unreachable native runtime linkage.
Compilation of native feature source does not prove DT_NEEDED/native provider
loading. No Docker build/run or image distribution occurred. Complete actual
third-party notice bundles before any image distribution; root inventory records
exact cached license declarations and does not establish legal clearance.

## Remaining acceptance gates

Public/private network admission remains closed. Platform-blocked M77 qualification
is not recreated here. Native/TCP/TLS same-session runtime, residual dispatchers,
whole-worker cleanup/capacity and whole thirty-second watchdog containment remain
unqualified. No host capability is inferred from Dockerfile or compile success.
No live auth, listener exposure, real client join, Docker app execution or Railway
mutation has occurred. Parent owns host gates and user owns interactive gameplay.

Protocol compatibility remains unresolved: KeepAlive dispatch/lifecycle, brand
CustomPayload timing, coalesced KnownPacks/ClientInformation, movement during
loading/correction ACK, and the sixteen-envelope budget need reviewed client
contracts. Ground-height/model restrictions remain bounded. The first slice is
in-memory/ephemeral: durable checkpoint/recovery ownership is not integrated.
Fresh-root validation does not convert Anvil or prove a backup.

Keep the existing staging service, legacy source/config/image and `/pumpkin`
volume untouched. Read-only rollback inputs remain deployment
`2b4dc527-6e1c-4fdc-8be6-8d936c185939` and legacy source
`e699c53d1b466ac1501791ba724ef8d95f5029c5`; a consistent legacy-world backup and
restore evidence must precede any future cutover. Private source publication is
not deployment or ordinary Java26.3 playability.

## Validation receipt (2026-10-12)

Rust1.99.0, at most two compiler jobs. Default root workspace format/check,
805 original workspace tests and workspace all-target Clippy `-D warnings` passed.
This count excludes separately owned standalone/native fixtures and is not the
M80 cross-target test total. Native launcher all-target Clippy, `cargo test
--no-run`, and release build with explicit supplied3.5.9 prefix and no vendoring
passed. No native-feature tests or binaries were executed. Readelf inspected the
release ELF/interpreter and confirmed native DT_NEEDED entries were eliminated
by the closed gate; this is not a native linkage/runtime receipt.

Shell/Python/TOML packaging syntax and offline declared native staging/hash
verification passed. Staging normalized regular-file/directory modes and refused
input escapes/overwrites in isolated checks. Docker recipe has not been built
or run. Primary logs: `/tmp/ironleaf-m81-{default-check,workspace-tests,
workspace-clippy,native-clippy,native-no-run,native-release,fmt}.log` and
`/tmp/ironleaf-m81-native-package-sha.log`. Generated native inputs and compiler
outputs remain outside Git. No system OpenSSL substitution or native installation.

Deferred support handoffs (not part of this commit): standalone configurable
server policy, UUID membership helper, native/package/container audit tooling,
dependency inventory tooling and optional Library release-evidence artifact.
The launcher uses stricter fixed one-connection/one-attempt policy. UUID membership
alone would not supply authentication; it must consume the retained sealed owner
before future launch admission. Optional tools do not replace acceptance gates.
