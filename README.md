# Ironleaf

Ironleaf is a private Rust Minecraft server development baseline derived from
[Pumpkin](https://github.com/Pumpkin-MC/Pumpkin). It centralizes the reviewed source
for future work; it is not a completed vanilla-compatible server.

The imported baseline derives from Pumpkin commit
`1859221e7ad1227f43277f74507f921c0acec83f` and includes the accepted local
binding, save/inventory, and Bedrock discovery-gate changes. Existing Pumpkin
crate names and interfaces are retained. See [PROVENANCE.md](PROVENANCE.md).

**Exact Minecraft Java Edition 26.3 parity is unproven.** Compilation, a successful
join, or isolated tests do not establish parity. Java/Bedrock interoperability,
crash recovery, concurrent saves, and custom Wasm SDK completion also remain
unproven. Prior baseline review is not acceptance of pending gameplay patches.

Development priorities are ordered: exact Java 26.3 world generation first,
entities second, and players/inventory third. Each stage requires comparisons
against the exact vanilla release before it can be called complete. See
[ROADMAP.md](ROADMAP.md) for comparison requirements and
[BRANCH_REVIEW.md](BRANCH_REVIEW.md) for review rules.

## Attribution and licenses

Ironleaf is based on the work of Pumpkin-MC and Pumpkin contributors. The original
[Pumpkin README](README.pumpkin.md), root [GPLv3 license](LICENSE), crate-specific
license files, source notices, and [third-party asset notice](assets/NOTICE.md)
are preserved. Pumpkin server code remains GPLv3. Plugin components retain their
declared licenses, including MIT OR Apache-2.0 where specified in their manifests.
Minecraft assets/data retain the separate attribution and terms recorded in the
asset notice; they are not relicensed as Ironleaf code.

## Repository scope

This repository contains the reviewed source baseline and upstream data/fixtures.
It contains no local executables, Cargo caches, runtime worlds, player data,
keys, operational logs, decompiled Java references, or Minecraft JARs. Pending
worldgen, entity, player/inventory, diagnostic, and SDK work is not imported.

Inherited GitHub workflow definitions and Dependabot configuration are retained
with `.disabled` extensions for reference. Build, publishing, mirroring, and
scheduled dependency-update configurations are inactive. GitHub automatically
started three dependency metadata jobs during the initial upload before the
Dependabot configuration was archived; see [PROVENANCE.md](PROVENANCE.md).
No repository build or server/client launch was performed as part of this import.

For upstream architecture and contribution conventions, see [AGENTS.md](AGENTS.md)
and [CONTRIBUTING.md](CONTRIBUTING.md). Build instructions and upstream feature
claims in the preserved Pumpkin README describe upstream and are not Ironleaf
parity evidence.
