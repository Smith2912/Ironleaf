# M0 integration evidence

Candidate: the authored tree on rewrite/ironleaf-original-foundation-20261011.
Remote ancestry baseline: reviewed main 6b553ead0b476cd25d76955b0638b362c6035997.
First remote checkpoint: 4fc38ded80172e68c9f77f6c100f1fee6af960c0, tree
0c50c571c4d781ecd4dee9537762547fdb5ec2b9 matched the staged local tree exactly.
The later documentation checkpoint records post-publication synchronization.
Toolchain already installed: rustc 1.97.1 (8bab26f4f 2026-07-14), cargo 1.97.1.
No external dependencies or software were installed.

## Compile-only commands

Final integrated source on 2026-10-11 passed:

```text
cargo fmt --all -- --check
cargo check --workspace --all-targets --offline -j 2
cargo test --workspace --no-run --offline -j 2
cargo clippy --workspace --all-targets --offline -j 2 -- -D warnings
```

Five local crates compiled. Thirty-one test functions were authored and their
test executables compiled/linked, but no test body executed. The vertical slice
test source connects actual wire, simulation and world implementations. Formatting
and clippy initially hit sandbox ancestor-access errors; authorized escalated
format/lint/compile checks succeeded. Early compile cache hard-link warnings did
not recur in final checks. Compilation/lints do not prove test assertions or
runtime behavior. No server, oracle, client, automated join or gameplay ran.

## Review and preservation

Integration reviewed all new Rust source and test source. Wire reviewed internal
envelope validation; world reviewed simulation/inventory and internal envelope
atomicity/order; simulation reviewed world coordinates, bounds and snapshots.
No blocking interface finding remained. World test unwrap calls were corrected
before final lint compilation. Read-only reviewers noted the internal envelope
states cover only 0..=i32::MAX; the limitation is documented. Per-command atomicity
is distinct from whole-batch rollback. Sparse BTreeMap allocation and snapshot
cloning retain Rust allocator exhaustion behavior, despite logical policy caps.

Existing integration checkout had three modified Pumpkin storage paths. Only
Git metadata/status and governance were inspected; no old source was copied,
changed, staged or committed. The blank rewrite workspace imports no old source.
Remote publication uses a new tree with reviewed-main ancestry and updates only
the isolated rewrite branch. Removing all inherited runtime/build/deployment
files from that tree is intentional; old behavior is retained on old branches,
not ported into this library. No Railway or main change is authorized here.

Only project text, source, Cargo metadata, license and retained governance are
eligible for publication. No target binaries, machine logs, credentials, runtime
worlds, extracted assets, decompiled references or third-party implementations.
No open PR was returned by the repository query during preparation. Human opens
any PR using PR_DRAFT.md; this non-runnable library milestone has no player-visible
surface requiring a capture. Future gameplay slices require user play testing.

## Remaining acceptance and next task

No Minecraft version supported; 26.3 wire schemas and protocol number unresolved.
The official release article establishes the release label only. See
JAVA_26_3_DOSSIER.md and COMPLETENESS.md. Next authorized milestone: obtain cited
release-specific handshake/status packet contracts, then independently implement
that bounded session slice. Keep unknown facts blocked rather than guessing IDs.
Runtime acceptance stays with the user after a runnable candidate exists.

## M1 experimental session and queued restore evidence

On 2026-10-11, the same four-team arrangement completed a schema-parameterized
handshake/status session, atomic resident snapshot restore, bounded command FIFO,
and an integrated decoded-command/restore slice. Java 26.3 remains unsupported.
Official release metadata identifies the release and artifact descriptors but
does not supply a protocol number. Historical public protocol documents informed
the experimental field layout; their applicability to 26.3 is unverified.

Final formatting, workspace/all-target check, test compilation/linking with
`--no-run`, and clippy with warnings denied all passed using the commands above.
`CARGO_INCREMENTAL=0` and two build jobs bounded build concurrency. Six crates and
50 authored test functions compiled; none executed. No external dependencies,
downloads of game artifacts, software installs, servers or automated joins.

World reviewed the simulation FIFO, simulation reviewed session transitions and
schema validation, and protocol reviewed snapshot restore. Integration reviewed
all changed source and test source. Its status-response allocation finding was
fixed: a count-only JSON pass checks string, frame body and frame prefix budgets
before allocation; phase changes occur only after output construction succeeds.
No blocking source-review finding remains. Logical world bounds still do not
turn BTreeMap allocator exhaustion into a recoverable error.

Strict protocol matching, status player-count validation, disabled login and
unsupported release profiles are explicit independent policies, not verified
Minecraft behavior. This milestone supplies no sockets, compression,
authentication, persistence format, Minecraft registries or gameplay rules.
Next bounded task: independently design versioned snapshot serialization from
public format requirements while continuing release-specific schema research.

## M2 internal codec and metadata evidence

On 2026-10-11, original snapshot v1 encode/decode and integration's atomic
decode/restore boundary were source reviewed. World reviewed integration;
simulation and protocol reviewed codec bounds/order; protocol reviewed the
separate ReleaseIdentity API. Lead inspected changed source and test source.
No blocking source-review finding remained. Decoder tuple storage exceeds the
encoded entry width, bounded separately by entry cap; resident BTreeMap OOM
behavior remains a caveat. No claim of crash consistency or vanilla storage.

Final commands listed above all passed with CARGO_INCREMENTAL=0, offline and
two jobs. Six crates and 60 authored test functions compiled/linked, none ran.
Ten M2 test bodies cover codec corruption/limits/extrema, integrated restore
failure/state flow, and metadata identity without enabling release support.
No software installs, external dependencies or game artifact downloads.

Owner-authorized metadata reading independently verified the existing official
archive SHA-1/size against a fresh official descriptor and read only version.json
in bounded in-memory ZIP streams. Protocol 777/world version 5023 established;
packet schemas unresolved. Exact hashes are in JAVA_26_3_DOSSIER.md. No Java,
server, oracle, gameplay, automated joins, or test executable was launched.

Next bounded task: original NBT parsing from cited public format contracts with
explicit type, depth, byte and collection budgets, while obtaining the missing
release-specific handshake/status facts. User owns later runtime acceptance.
