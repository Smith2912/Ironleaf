# Ironleaf Project & Agent Rules

This repository is maintained publicly on `main` (`Smith2912/Ironleaf`) as an independently authored Rust rewrite targeting Minecraft: Java Edition `26.3` (`protocol 777`, `world_version 5023`). Follow [LICENSE](LICENSE) (`MIT OR Apache-2.0`), [LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE), [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md), and [CONTRIBUTING.md](CONTRIBUTING.md). Historical governance in `docs/governance` is an excluded archive, not active implementation or review guidance.

- **Clean-room authoring**: Author original implementations and fixtures from approved requirements, public protocol behavior, and cited finite specifications. Never place inherited Pumpkin code, decompiled game source, Mojang JARs/class files, or extracted game assets into the active product or build/runtime graph.
- **Provenance & notices**: Preserve accurate prior attribution, historical grants, and third-party notices. Make no legal clean-room, copyrightability, or clearance guarantee. Do not alter archived or excluded third-party notices under `THIRD_PARTY_NOTICES.md` or `third_party/locked-notices/`.
- **Safety & boundedness**: Enforce Edition `2024`, MSRV `1.85`, `#![forbid(unsafe_code)]`, zero `.unwrap()` / `.expect()` / `panic!()` / `todo!()` in non-test code, and explicit size/depth/memory bounds on all packet, NBT, chunk, and storage paths. Run bounded isolated tests (`--jobs 2`) and distinguish compile-only checks, unit/integration tests, and empirical live runtime verification.
- **No secrets or local paths**: Never commit API tokens, credentials, saves, or local filesystem paths (`C:\Users\...`, etc.).
- **Deployment, releases & saves**: Maintainer approval is required before deploying to Railway, modifying live/production saves, adding third-party crate dependencies, enabling crate publication (`publish = false`), or merging directly to protected branches.
- **Pull requests & attribution**: Human contributors open PRs against `main` using [.github/PULL_REQUEST_TEMPLATE.md](.github/PULL_REQUEST_TEMPLATE.md); agents prepare changes cleanly and disclose AI assistance where applicable.
- **Review discipline**: Review every changed path, resource bound, error-handling boundary, and provenance impact before committing or pushing. State remaining compatibility gaps explicitly.

Earlier archive/reference observations remain recorded in [docs/PROVENANCE.md](docs/PROVENANCE.md); they permit no decompiled source or asset import. Existing explicit task authorizations take precedence where documented.
