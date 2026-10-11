# Java 26.3 release dossier, revision 1

## Established public facts

The [official Java 26.3 release article](https://www.minecraft.net/en-us/article/minecraft-java-edition-26-3)
identifies the release and gives publication date September 15, 2026. Retrieved
2026-10-11. Its technical changes report Data Pack 121.0 and Resource Pack 97.1,
a default enabled whitelist, and version-history information in level.dat.
These observations anchor the target and identify specification work; they do
not supply the multiplayer wire protocol number or packet schemas.

Release identity is anchored to the announcement and now independently verified
official archive metadata. Registries, wire limits and behavior remain unresolved.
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
| Protocol number | Verified official embedded metadata: 777 | Identity only; no inferred packet mappings |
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

## M2 metadata-only verification, 2026-10-11

The owner authorized reading non-code version metadata from the existing official
server archive. A fresh read of the official index and linked release JSON above
was compared against the user-owned bundler's actual bytes: size 62,294,556 and
SHA-1 `33680f5f2ac32864d6d7cf5e56a705fdb3e05f4c` match its download descriptor.
Actual SHA-256: `d052f14d7a173734fba553711e5b570162e2f2a313267ee31a21b975a679be64`.
Artifact provenance: [official server descriptor URL](https://piston-data.mojang.com/v1/objects/33680f5f2ac32864d6d7cf5e56a705fdb3e05f4c/server.jar).
This link identifies provenance; this rewrite did not download the archive.

Only `version.json` within ZIP entry
`META-INF/versions/26.3/server-26.3.jar` was read as metadata, using bounded
in-memory ZIP streams. Metadata entry SHA-256:
`70444a856374443fbd57e4b23e9acfdd50309b25906ced3e3cf658abf25dd3ae`.
Fields: id/name `26.3`, protocol_version `777`, world_version `5023`, java_version
`25`, stable `true`, series_id `main`, build_time `2026-09-15T07:20:48-04:00`.
Pack version: resource 97.1, data 121.0. No classes, assets or implementation
were inspected, no files extracted, and no Java program ran. The archive remains
outside this tree. Prior metadata-only baseline evidence agreed with these facts.

`release_identity(Target::Java26_3)` now exposes the verified protocol/world
numbers separately. `resolve` and `schema_for_target` still fail closed: identity
does not prove packet layout, framing limits, transition or malformed-input policy.
See M2_PROTOCOL_RESEARCH.md for remaining release-specific schema gates.

## M10 bounded reference candidate

Parent-approved small factual schema lookup produced a pinned, generated reference candidate rather than an official complete contract. PACKET_EVIDENCE_LEDGER.md records exact revisions, accessible prose, missing handshake/status field-level evidence, bytecode/data derivation and incidental exposure. Metadata identity remains777/5023; no packetprofile is activated. Next narrow Java adapter must review permitted bounded excerpts and error/limit/transition policies, keeping runtime acceptance pending.

## M11 opt-in candidate implementation

Bounded parent-provided pinned field and encoding facts now back an explicit Java26_3StatusCandidate constructor. Official identity777 is separate from reference-derived layouts. Handshake/status-only code has no sockets/login/configuration/play; both general Target resolvers remain EvidenceRequired. M11_HANDSHAKE_STATUS.md and PACKET_EVIDENCE_LEDGER.md pin exact source/revision/confidence and original policy deviations. User acceptance remains absent; compilation cannot establish client/server compatibility. Legacy/echo timestampmeaning/compression/encryption/recovery notproven.
