# Contributing to Ironleaf

Thank you for your interest in contributing to **Ironleaf** — an independently authored Rust server targeting 1:1 parity with **Minecraft: Java Edition 26.3** (`protocol 777`, `world_version 5023`).

---

## Where to Start

1. Check the **Project Completion Checklist** in [README.md](README.md#project-completion-checklist-mc-java-263-11-parity) and pick a `⏳ **Todo**` parity gap or open issue.
2. Open an issue first (using the **Parity Gap** or **Bug Report** template) before starting large refactors, architectural changes, or new dependency additions.
3. Keep pull requests focused on one subsystem or parity goal with small, reviewable diffs.

---

## Clean-Room & Intellectual Property Rules

All contributions must strictly adhere to our clean-room and provenance standards ([AGENTS.md](AGENTS.md), [BRANCH_REVIEW.md](BRANCH_REVIEW.md), [docs/PROVENANCE.md](docs/PROVENANCE.md)):

- **No copied or decompiled third-party code**: Never commit decompiled Minecraft Java source, Mojang server/client JARs, `.class` files, extracted game assets, or inherited Pumpkin source code.
- **Implement from specifications & finite facts**: Write original Rust implementations derived from documented protocol behavior, public specifications, and approved task requirements.
- **Preserve notices & provenance**: Do not alter or delete existing attributions, [LICENSE](LICENSE), [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md), or `third_party/locked-notices/` without explicit maintainer review.
- **No secrets or machine-specific paths**: Never commit tokens, API keys, credentials, save dumps, or local filesystem paths (`C:\Users\...`, `/home/...`).
- **AI Attribution**: Disclose AI assistance honestly in the pull request description when applicable.

> [!NOTE]
> Ironleaf is dual-licensed under **MIT OR Apache-2.0** ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE), [LICENSE](LICENSE); see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for excluded material). Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in Ironleaf by you, as defined in the Apache-2.0 license, is dual-licensed under MIT / Apache-2.0 without any additional terms or conditions.

---

## Rust Code Standards & Safety Contracts

Root [Cargo.toml](Cargo.toml) enforces strict workspace-wide lints that every PR must satisfy:

- **Rust Toolchain**: Edition `2024`, MSRV `1.89` for standard library file locking. CI exercises the minimum in addition to the [pinned 1.99.0 toolchain](rust-toolchain.toml) used for production and strict lint checks.
- **No `unsafe`**: `#![forbid(unsafe_code)]` across the entire workspace.
- **No panicking shortcuts in non-test code**:
  - `unwrap_used = "deny"`
  - `expect_used = "deny"`
  - `panic = "deny"`
  - `todo = "deny"`
- **Explicit resource bounds**: Enforce hard bounds on packet lengths, NBT recursion/byte limits, chunk caches, entity/tick queues, and memory allocations for all untrusted network or disk inputs.
- **No silent new dependencies**: Do not modify `Cargo.toml`, `crates/*/Cargo.toml`, or `Cargo.lock` without prior issue/PR approval and full license compatibility review. Keep `publish = false` on all workspace crates.

---

## Required Local Validation

Run formatting, strict Clippy, and relevant tests locally before opening or updating a PR:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --jobs 2 -- -D warnings
cargo test --workspace --jobs 2
```

For quick iteration inside a single crate (note crate-scoped runs explicitly in your PR):

```sh
cargo test -p ironleaf-world --jobs 2
cargo test -p ironleaf-integration --lib --jobs 2
```

When reporting verification in your PR:
- Separate **compile-only checks**, **unit/integration tests**, and **live vanilla/client playtests** honestly.
- Only mark items `✅ **Done**` in [README.md](README.md) once the behavior is implemented, compiles cleanly under `clippy -D warnings`, and is backed by passing tests (never mark live `.mca` or client-acceptance items `✅ **Done**` without empirical proof).

---

## Commit & Pull Request Guidelines

- **Commit titles**: Use scoped conventional commit messages such as `feat(world): ...`, `fix(sim): ...`, `test(java): ...`, or `docs: ...`.
- **Target branch**: Open PRs against `main` using [.github/PULL_REQUEST_TEMPLATE.md](.github/PULL_REQUEST_TEMPLATE.md).
- **Security bugs**: Never file public issues for vulnerabilities — see [SECURITY.md](SECURITY.md).
