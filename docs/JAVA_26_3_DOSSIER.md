# Java 26.3 release dossier, revision 1

## Established public facts

The [official Java 26.3 release article](https://www.minecraft.net/en-us/article/minecraft-java-edition-26-3)
identifies the release and gives publication date September 15, 2026. Retrieved
2026-10-11. Its technical changes report Data Pack 121.0 and Resource Pack 97.1,
a default enabled whitelist, and version-history information in level.dat.
These observations anchor the target and identify specification work; they do
not supply the multiplayer wire protocol number or packet schemas.

Release identity is therefore anchored to a public official announcement, while
protocol number, registries, wire limits and behavioral details remain unresolved.
No game artifact was downloaded. The official version manifest was inaccessible
through the web reader; a later read-only JSON request succeeded through the
authorized executor.

## Official metadata, retrieved during M1

[Mojang version manifest](https://piston-meta.mojang.com/mc/game/version_manifest_v2.json)
identifies `26.3` as a release, released at `2026-09-15T07:23:02-04:00`, and links
[the version JSON metadata](https://piston-meta.mojang.com/v1/packages/702fe59163c6ee6578607daa85811d9bc9c7cc40/26.3.json).
The metadata SHA-1 is `702fe59163c6ee6578607daa85811d9bc9c7cc40`.
Its server download descriptor has SHA-1
`33680f5f2ac32864d6d7cf5e56a705fdb3e05f4c` and size 62,294,556 bytes.
These are published artifact descriptors, not locally verified artifact bytes.
No server JAR, library, asset index or game data was downloaded. Only the JSON
metadata was read in memory. Its top-level fields include download descriptors
and runtime requirements, but no multiplayer protocol-number field.

Current session code is therefore profile-parameterized and experimental.
schema_for_target(Java26_3) rejects with EvidenceRequired. Caller-supplied numeric
values and synthetic source-test values do not imply verified release support.

## Required evidence before a supported profile

| Fact | Status | Required deliverable |
| --- | --- | --- |
| Target release label | Official announcement retrieved | Keep exact comparator label and release date |
| Protocol number | Unresolved | Cited release-specific public wire specification or user-supplied lawful observation |
| Handshake/status/login/configuration/play schemas | Unresolved | State, direction, ID, fields, limits and transitions dossier |
| Compression/encryption negotiation | Unresolved | State changes, envelope rules, thresholds and quotas |
| Unicode and malformed input acceptance | Unresolved | Release-specific acceptance policy; current strict policies documented as unverified |
| Registries/data packs | Unresolved | Public schema and lawful values provenance; no extracted assets imported |
| Persistent format evolution | Partial release-note context only | Exact versioned NBT/region format contract and crash consistency design |
| Gameplay tick/random/order/side effects | Unresolved | Scoped behavioral specifications and eventual user-run observations |

Do not infer a protocol number from a data/resource pack version or from the
historical protocol mirror. No schema may inherit the old fork's mappings.
The next protocol milestone is the release-specific handshake/status dossier;
world and simulation teams can continue original bounded infrastructure while
that evidence is gathered. Java release-specific implementation is blocked where
required facts are missing; the foundation is not described as compatible.
