# Ironleaf

Ironleaf is a private, independently authored Rust server project. The active
implementation, tests and project-authored docs use the proprietary notice in
[LICENSE](LICENSE), with explicit exclusions in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). Historical grants and third-party
notices remain; no copyrightability or legal-clearance guarantee is claimed.

This rewrite targets Java 26.3 first. It provides bounded library contracts,
original simulation and persistence, configuration candidates and an opt-in
experimental status-only host. It is not yet a playable or authenticated server.
The latest implementation milestone is M60, which adds bounded response-body
staging and a gated native/HTTPS authentication plan. The explicit configuration
preamble and original offer-first constructor remain available.
All 636 original tests passed across 104 nonempty binaries.
Offline reference progression is separate parent-reported evidence,
not online authentication or client compatibility.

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

Use an installed Rust toolchain supporting edition 2024/MSRV 1.85. The Cargo graph
contains only ten internal path crates; no registry dependencies need downloading.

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
