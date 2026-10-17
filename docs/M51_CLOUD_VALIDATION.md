# M51 original cloud validation and playable-slice primitives

The sole active cloud writer continued from published handoff
`0c292db2ca5678af8712ca2500f83d5047054e9c`, after verifying the refreshed saved
checkout at M50 `5c30cbe7a8687c942c11af979ffa7b7fc7a66d34`. The clean original
rewrite branch was fast-forwarded; setup-owned tooling was preserved. Desktop
writers and the older cloud task stayed paused.

The owner's cloud continuation approval supersedes historical compile-only
restrictions for inspected, bounded isolated original tests. This step permits
no external calls, live world/account interaction, reference/server launch or
software/dependency installation. Interactive playtests remain user-owned.
Reference comparisons await the parent's environment and execution handoff.

## Installed, compiled and executed evidence

Rust1.99.0 (`b940084d7`, 2026-09-28), Cargo1.99.0 (`5f94df478`), target
x86_64-unknown-linux-gnu are installed through setup-owned rustup/cargo homes.
Source `/workspace/tooling/ironleaf-env.sh` first; default shells initially had no
Rust commands on PATH. The inspected setup script uses sh.rustup.rs and stable;
installer/package authenticity was not independently verified. MSRV1.85 remains
untested. Java is Debian OpenJDK21.0.12.1, package21.0.12.1+1-1~deb13u1; no Java25
or javac was found. Native metadata shows libssl-dev/openssl3.5.7-1~deb13u2 and
headers/pkg-config3.5.7, not qualified pinned3.5.9 adapter/provider inputs.

Initial readiness HEAD probes to both official Mojang domains failed at managed
proxy CONNECT with403, before the origin. Published task metadata exposed network
enabled but no domain allowlist. After permission changes started publishing,
no blocked host was retried; earlier evidence does not verify the new policy.

Final source passed the following with CARGO_INCREMENTAL=0, at most two compiler
jobs, existing lockfile and no dependency downloads:

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline -j2
cargo test --workspace --no-run --locked --offline -j2
cargo clippy --workspace --all-targets --locked --offline -j2 -- -D warnings
cargo test --workspace --locked --offline -j2 -- --test-threads=1
```

Timeouts: formatting60s, checking/Clippy/execution180s, linking240s, execution kill
grace5s. Executed tests used distinct owned TMPDIR roots under /tmp, serial tests,
2GiB virtual memory per process,262144 shell file-size blocks and256 descriptors.
Pre-execution review found no test sockets, processes, account/reference calls or
host launches; filesystem fixtures clean only owned roots. The Unix symlink
fixture stays within its root. Machine logs/build products stay outside Git.

Baseline M50/handoff passed545 tests in90 nonempty test binaries, zero failures or
ignored. Final M51 passed562 in93 nonempty binaries, zero failures or ignored.
Six flat, four mapped-flat and seven identity bodies were added. These are Linux
original-behavior observations, separate from compilation/linkage, with no
Minecraft comparison, crash/power-loss, gameplay or performance proof.

Initial compilation/linkage passed with fetch_update deprecations; warnings-denied
Clippy failed. Installed Rust source marks replacement try_update stable since1.95,
beyond declared1.85. Twenty-three exact allocation statements now have narrowly
reasoned deprecation allowances. Atomic ordering, checked increments/exhaustion
and global lint policy are unchanged. Final checking/linkage/Clippy had no warnings.

## Flat initializer and mapping custody

The world primitive stages a fixed16x16 slab, height0..16, at most4096 logical
cells/entries, checked global/Y coordinates and canonical internal x/y/z ordering.
Opaque default/fill aliases omit redundant entries but still consume logical work.
Fallible exact staging precedes atomic credit debit; failures preserve credits.
Admission retains separate owner/capacity checks.

The mapped wrapper retains explicit opaque dimension/biome declarations, inclusive
Y bounds, owned output and immutable StateRegistryMap custody. Both default/fill
mappings are required even for empty slabs; two fixed lookups inspect at most8192
entries before staging/debit. Destination aliases preserve distinct internal
states. This proves no registry membership, biome storage, wire sections/bootstrap.

## Paired stable identity and actor custody

Private paired snapshots hold one original actor record and a complete canonical
table of opaque16-byte trusted-host keys to exact stored slot/revision. Hard cap256
bounds duplicate checks; logical association bytes12+28*n and actor record limits
are independent. Capture requires valid live handles, clean known generation and
a matching FileAndDirectorySynced actor receipt. The receipt is a caller assertion,
not evidence that an identity file was saved or anyone authenticated.

Restore preserves borrowed snapshot custody on errors and creates fresh handles;
reconnect issues revocable grants. Dirty mutations, stale/foreign/duplicate inputs, uncertain
receipts and unknown identities fail closed. Capture conservatively refuses
u64::MAX generation because existing prepare_checkpoint checks the next generation.
The stored pair contains no live handles, binding tokens or auth verdicts.

No identity codec/file owner exists. Coherent restart needs one bounded combined
actor/association envelope and one exclusive atomic-replacement owner, preserving
uncertain-save/dirty refusal; independently saved files cannot establish coherence
after partial save. This result supplies no durable restart or LoginGate activation.

All four teams reviewed complete production, all17 new fixture bodies/helpers,
all23 affected allocation functions/helpers, exports and the crate-private lookup
promotion. Root reviewed and executed the final pipeline. No external/game
implementation, decompiled source, JAR, registry/assets/data, secret, dependency
or license change was imported. Prior exposure remains accurate; no legal
clean-room claim. Remaining playable gates are approved authentication/native
inputs and cipher facts; lawful bootstrap/registry data; compatible sections/light;
fractional Java actions/authoritative outputs; coherent identity file checkpoint;
real host integration and user-run interactive acceptance.
