## Change

Describe the concrete problem, resulting behavior, affected crates, and any resource bounds.

## Validation

Record source review and executed checks separately from compile-only or untested paths, and list any remaining limitations:

- [ ] `cargo fmt --all -- --check` passed
- [ ] `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings` passed (`0` warnings)
- [ ] `cargo test` passed (list exact crate/workspace scope run)
- [ ] Verified `#![forbid(unsafe_code)]` and zero `unwrap`/`expect`/`panic!`/`todo!` in non-test code

## Checklist & Clean-Room Compliance

- [ ] New implementation and fixtures are original (no decompiled source, JARs, extracted assets, or inherited Pumpkin code)
- [ ] Preserves [LICENSE](../LICENSE) (`MIT OR Apache-2.0`), [LICENSE-MIT](../LICENSE-MIT), [LICENSE-APACHE](../LICENSE-APACHE), [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md), and [docs/PROVENANCE.md](../docs/PROVENANCE.md)
- [ ] No new dependencies added without prior maintainer approval
- [ ] Updated [README.md](../README.md) Project Completion Checklist if a checked item is now test-verified
- [ ] Follows [CONTRIBUTING.md](../CONTRIBUTING.md) and [AGENTS.md](../AGENTS.md)

## AI Attribution

Identify AI assistance if used when authoring or testing this PR.
