# Original Product Review Boundary

`main` hosts the active, independently authored Rust rewrite targeting Minecraft: Java Edition `26.3` (`protocol 777`). Shared Git history with older baselines is never permission to re-import legacy Pumpkin code or decompiled third-party implementations.

Before approving or merging any PR or commit:

1. **Scope & Provenance**: Review every modified source, fixture, manifest, workflow, and doc. Confirm original authoring with zero decompiled game source, Mojang JARs/assets, inherited Pumpkin code, secrets, or local machine paths.
2. **Bounds & Error Handling**: Confirm `#![forbid(unsafe_code)]`, zero `unwrap`/`expect`/`panic!`/`todo!` in non-test code, explicit bounds on allocations/packets/queues, and clean failure handling on malformed input.
3. **Verification Honesty**: Record executed `cargo fmt`, `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings`, and `cargo test` results separately from compile-only checks or untested live gameplay/vanilla `.mca` parity claims.
4. **Licensing & Dependencies**: Check [LICENSE](LICENSE) (`MIT OR Apache-2.0`), [LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE), [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md), [CONTRIBUTING.md](CONTRIBUTING.md), and `Cargo.lock`; do not add third-party crates or modify locked notices without explicit maintainer review and license verification.
5. **Release Boundaries**: Passing code review or CI does not implicitly authorize Railway deployment, save mutations, tag/release publication, or crate registry publishing (`publish = false` remains in force).
