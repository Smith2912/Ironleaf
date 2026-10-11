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
