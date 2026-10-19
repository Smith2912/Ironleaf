# Ironleaf

Ironleaf is a private, independently authored Rust server project. The active
implementation, tests and project-authored docs use the proprietary notice in
[LICENSE](LICENSE), with explicit exclusions in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). Historical grants and third-party
notices remain; no copyrightability or legal-clearance guarantee is claimed.

This rewrite targets Java 26.3 first. Its controlled test host connects the
original online authentication, configuration, loading, bounded Play, inventory
and checkpoint owners. The published `c4279997` milestone includes a synthetic
digging yard, cursor sequencing repairs, left/right dragging and authoritative
storage/hotbar shift-click. The human client retest reported shift-click working
and crafting-input/offhand transfers unavailable. Earlier stone removal without
item drops does not verify complete survival mining.

The current isolated source followup adds four crafting-input custody slots and
offhand storage through the existing transaction owner, with explicit legacy-save
migration and atomic close return. See [the slot-custody milestone](docs/INVENTORY_SLOT_CUSTODY_MILESTONE.md)
for exact policies and verification gates. It requires final checks, independent
review and separate merge/deploy approval. Recipes, crafting results, armor,
offhand use effects, jumping, general physics, mining tools, drops and hardness
remain unfinished. Exact vanilla world generation is tracked separately; the
artificial yard establishes no parity.

Read [current status](docs/DEVELOPER_STATUS.md),
[the playable critical path](docs/PLAYABLE_SLICE_CRITICAL_PATH.md),
[architecture](docs/ARCHITECTURE.md) and [provenance](docs/PROVENANCE.md).
See [the license transition evidence](docs/M58_PROPRIETARY_SCOPE_TRANSITION.md).
See [configuration preamble evidence](docs/M59_CONFIGURATION_PREAMBLE.md) for
the finite observation, original policy and executed validation.
See [the authentication adapter plan](docs/M60_AUTH_ADAPTER_IMPLEMENTATION_PLAN.md)
for implementation order and the native/provider/service gates.
Historical milestone records state what was known and authorized at their time;
current guidance is [AGENTS.md](AGENTS.md) and [BRANCH_REVIEW.md](BRANCH_REVIEW.md).
Archived baseline governance is not active product guidance or deployment input.

## Build and validation

Use an installed Rust toolchain supporting edition 2024/MSRV 1.85. The workspace
reuses its original path crates; optional native authentication/runtime features
also use the exact dependencies in Cargo.lock. Offline checks require their
existing cache and platform prerequisites.

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --offline --locked -j 2
cargo test --workspace --no-run --offline --locked -j 2
cargo clippy --workspace --all-targets --offline --locked -j 2 -- -D warnings
```

Original runtime tests require task-authorized bounded offline execution, a fresh
owned temporary root and finite time/memory/file limits. Compile-only checks do
not establish runtime behavior. These commands do not authorize server/reference
launch, account operations, native installation or deployment.

All crates disable registry publication. Source and artifacts remain private.
The separate main/review legacy baseline, Git history and Railway deployment are
preserved while the original product is developed on its rewrite branch.
