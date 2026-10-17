# Original first-slice connection integration

Historical6f60742 checkpoint. The subsequent settings gap and workspace resolution
blocker are resolved in [the follow-up](JAVA_26_3_PLAY_SETTINGS_20261017.md).

Canonical original rewrite remote tip:1427b04040af77c35c10e3c016ed60e4127bc0c7.
The published M93 wrapper80c6311c contains an exact Git source handoff, not the
latest source tree itself. Its119281-byte bundle SHA256 is
999cfebcf1ef8b42a402781e7f384a0ba676d00fccda1fcc86774d8c511300f2;
verified bundle tip c80ee0d0f8059b6a0da545805a64f8a849b9b4f0 is this work's base.
It retains the newer same-socket Login ACK tail correction and original
configuration/bootstrap/gameplay/world-only checkpoint integration. The old
configured5c30cbe7 game snapshot was not used as the implementation base.

## Changed behavior

A complete protocol777 Play0x16 CustomPayload now routes at the connection layer
through Ironleaf's existing bounded Configuration payload decoder. It can arrive
before loading controls or among ordinary movement frames without disconnecting
the player. A finite namespace:path channel is validated and its borrowed payload
discarded. No plugin/channel behavior, registry mutation, output, model edit or
loading/correction progress is implied. Settings support is still missing; see the
specific reference discrepancy in PROVENANCE.md.

Original policy bounds are explicit: maximum4096-byte framed body,4095-byte
payload,128-byte channel with nonempty lowercase ASCII namespace/path; namespace
permits letters/digits/underscore/dot/hyphen, path additionally permits slash.
Unknown packet kinds remain refused. Active Play extension frames spend the
same16-envelope allowance; loading extensions spend the existing cumulative host
frame/byte/poll/deadline budgets. Configuration phase cannot route this Play ID.
No quota or deadline is reset, and auth/native/admission gates are unchanged.

The focused regression exercises every split of an extension followed by actual
movement, preloading nonprogress, opaque non-UTF8 data, malformed identifiers and
UTF8/truncation, and refusal of a seventeenth active Play envelope without model
mutation. Existing connection tests cover phase/output ordering, retained Login
tails, partial writes, correction, KeepAlive and terminal world handback.

## Remaining path to a playable starting point

This original source has authenticated same-socket/configuration/bootstrap and
movement integration, but no successful real-client receipt is established here.
The current launcher remains a single accepted connection with<=30-second whole
budget and16 active Play envelopes; ordinary sustained play/rejoin within one
running process is not implemented. Rejoin currently requires a subsequent
explicit world-only resume with the exact saved epoch; player state is disposable.
Settings0x0e support needs an exact26.3 field contract (particles discrepancy), and
other routine client packets are unsupported unless already explicitly routed.
Native/TLS/session/runtime and containment qualification remain unrun in this
workspace; no listener, live authentication, game/reference runtime, Docker,
Windows execution, push or deployment was performed. The helper checkpoint stays
paused and separate.

## Offline validation in this workspace

Rust1.99.0, at most2 compiler jobs:74 ironleaf-host tests passed across12
nonempty test binaries (plus empty doc-tests); the connection binary includes
25 passing tests. Host all-target Clippy with `-D warnings`, Rustfmt and
`git diff --check` passed.

The direct product-workspace command
`cargo test --offline --locked -p ironleaf-host --test diagnostic_connection`
stopped at resolution of uncached optional `getrandom` from playtest-host; no
full-workspace/native build success is claimed. Validation instead copied the
nine dependency-only original crates wire/model/world/sim/integration/java/nbt/
storage/host into `/workspace/ironleaf-original-tests-99iosv6w`, with the same root
package/lint settings and a workspace member list limited to those crates. All261
copied crate files were byte-compared to this product worktree after the tests.
The isolated workspace generated its own internal-only lock; the product lock and
manifests were unchanged. No dependency download/substitution was performed.

With the installed Rust toolchain on PATH, CARGO_HOME=/workspace/tooling/cargo,
RUSTUP_HOME=/workspace/tooling/rustup and CARGO_BUILD_JOBS=2, the successful commands
in that isolated root were:

```sh
cargo test --offline -p ironleaf-host --test diagnostic_connection
cargo clippy --offline -p ironleaf-host --all-targets -- -D warnings
cargo test --offline -p ironleaf-host
```

Full host output is retained locally at `/workspace/original-host-tests.log`.
This is pure scripted/offline source validation, not authentication or native
runtime qualification, process containment, client compatibility or a launch
receipt.
