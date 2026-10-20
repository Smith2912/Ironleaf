# Normal Overworld output boundary

This is a proposed original output contract for ROOT review, not an allocated generator implementation or a native algorithm specification. It connects the constructor milestone to a future complete generated-chunk owner while keeping current storage, observation, comparison and wire-payload guarantees distinct. The numeric owner retains G1/G2 implementation; ROOT retains integration, compiler allocation, release and save custody.

## Baseline and allocation relay

ROOT resolved the numeric baseline by comparing actual source: clean `e69d572b87ef2df8d1b5c5fac9ccecabb67546f8` lacks `compensated_sum`, while qualified integration `405f4c2c92b8c78ef65086bbf79cde3f457f1f9a` contains all five reviewed helpers; the other four helper paths match. Preserve e69 unchanged. ROOT's exact source-only allocation is to the EXISTING numeric owner on NEW isolated `codex/g2-unadjusted-normalization-20261020` from qualified405, touching only `crates/ironleaf-world/src/unadjusted_normalization.rs`, `crates/ironleaf-world/tests/unadjusted_normalization.rs`, and the minimal export in `crates/ironleaf-world/src/lib.rs`. Reuse the four-argument bounded parameter API, fixed32 buffers, original sum/deviation/factor, no caller target/mode and target → deviation → factor errors. Compiler allocation remains zero until ROOT explicitly releases/assigns a slot. This is the parent relay of ROOT's allocation; numeric receipt/acceptance and branch creation are not independently verified here. No replacement worker is requested.

This document's source reads are pinned to received handoff `76bf16959fc508d96348ce31a610e6bf6bf968a8`; the existing [G2 contract](G2_CONSTRUCTOR_TEST_CONTRACT-20261020.md) and [case matrix](G2_CONSTRUCTOR_CASES-20261020.json) are committed in `34fc1d5a9de5792cca73f88027fd62e455664792`. The retained [route inventory](20261020/original-worldgen-route-inventory-405-20261020.json) is 6426 bytes, SHA-256 `a0aafff6c48d1460d2e858d47fefc7ce4e279fe7d9965c9a6122e122ff612c2c`; its bytes were rechecked. Reference version/authority remains in the [canonical index](../../SERVER_REFERENCE_INDEX.md) and [manifest](../../SERVER_REFERENCE_MANIFEST.json). No new foreign-source study was performed.

## Current interfaces and their limits

| Existing interface | Established behavior | Boundary still missing |
| --- | --- | --- |
| `ChunkSnapshot`, ILCS v1 codec | Chunk position, u32 default state, canonical sparse local x/z and signed y entries; full validation before fallible decoding allocation | No generation identity, biome, stage, heightmaps, dependency history or semantic registry |
| `export_snapshot_observation` | Original numeric snapshot view only; 131072 entries, 1310744 input bytes, 16 MiB output, exclusive output creation | No generator or semantic/phase interpretation; no proof raw/view custody |
| Candidate observation adapter | Qualified sparse defaults only within an explicit frozen vertical scope; absent chunks remain missing, biomes unmeasured | Cannot manufacture complete fixture coverage or label an authored yard as normal generation |
| `WorldSession::create_snapshot` | Validates one complete block snapshot, capacity, then existing-store absence before resident insertion; no implicit replacement | No atomic multi-domain generated owner, batch neighbor transaction or identity/status binding |
| `StateRegistryMap` / section projection | Explicit nonnegative opaque destination IDs, at most4096 mappings, source uniqueness; destination aliases allowed | Not registry membership or injective semantic identity proof |
| `render_candidate_chunk_with_fill_id` | Fixed24-section geometry [-64,320), air plus stone1/cobblestone14, bounded <=4096-entry source copy; debit caller projection credits only after successful staging | Fixed biome0, uniform light, air/solid shared heightmap semantics; no arbitrary terrain-state adapter |
| Section and heightmap codecs | Section input4096 blocks/64 biomes; finite palette/work/byte rules; normalized heightmap values and geometry helpers | Structural encoding does not establish generation semantics, arbitrary state support, physical light or delivery |
| Complete fixture comparator / reference admission | Finite complete domain and exact identity checks; primary neighbor digests checked against exported chunks by separate admission | Neither source-only hashes nor caller receipts prove execution, zero ticks, stage causality or native parity |

Current gameplay ResourceYard calls the flat `host()` construction. The random-column `generate_chunk` is a separately staged custom prototype, not the normal generator. Numeric constructor completion changes neither selection. Wire biome0 can be correctly encoded for the authored model without being independently generated climate/biome output. These are source contracts; this read does not establish live binary linkage or inspect current deployed biome bytes.

## Proposed generated owner and exact identity

Proposed logical `NormalGeneratedChunk` owns an immutable identity, bounded payload, stage witness and dependency receipt. These names describe a future contract; no Rust type is added here. Private construction completes and validates every required field before returning an owner. A block-only snapshot or a well-formed wire payload cannot be coerced into this owner.

Freeze identity BEFORE outputs: version26.3, protocol777, data_version5023; signed i64 effective seed; actual dimension `minecraft:overworld`; actual generator `minecraft:noise`; settings_sha256 and registry_sha256; structures and bonus_chest booleans; canonical unique feature_flags and enabled_packs. Freeze exact effective settings and registry material plus qualification provenance outside the product before assigning their hashes; no dataset/source import is authorized. The generator names describe admission requirements, not permission to relabel an implementation. The currently unimplemented pipeline cannot satisfy that claim.

The complete comparator's identity has exactly `version, protocol, data_version, seed, dimension, generator, settings_sha256, generation_flags, registry_sha256`. Its generation_flags has exactly `structures, bonus_chest, feature_flags, enabled_packs`; each list is sorted unique, at most64 strings. A separately pinned settings contract must bind the bytes/canonicalization and actual effective settings behind the digest. Hash equality alone is insufficient.

Partial observations have a DIFFERENT exact identity: `version, protocol, data_version, seed, dimension, generator, settings_sha256, packs_sha256`. Do not add registry/generation_flags to its frozen schema or substitute packs_sha256 for complete generation_flags. A reviewed adapter must bind both identities to the same effective configuration, preserving distinct hashes and phase receipts. Unknown partial identity may be diagnostic data; it cannot enter a frozen comparison domain with unresolved fields.

## Payload envelope

The proposed initial full-height output scope is [-64,320), half-open, 384 block layers, one signed chunk position. This deliberately matches current host geometry; it is not evidence that terrain is implemented. Existing complete fixture validation permits a broader aligned envelope, not a grant to expand this initial scope or runtime resources. Every multiplicative byte/cell allocation needs checked arithmetic and an independently frozen work/memory policy before implementation.

| Domain | Exact proposed initial payload | Existing outer admission limits and distinctions |
| --- | --- | --- |
| Position | Signed chunk x/z in [-2^27,2^27); checked world-coordinate multiplication/addition | This finite range fits full local-block expansion into signed i32 coordinates; preserve Euclidean negative partitioning |
| Blocks | Every (local x0..15, global y-64..319, local z0..15): 98304 semantic cells, each known in the pinned state map | Runtime may own canonical sparse defaults ONLY with complete default semantics for the whole interval; complete fixture exports explicit sorted unique [x,y,z,state-key] rows. ILCS24+10*N bytes does not carry those semantics |
| Biomes | Native quart x/z0..3, global quart y-16..79: 1536 semantic cells | No block-grid replication or biome0 fill. Complete fixture rows are sorted unique [qx,qy,qz,biome-key]. Each section uses64 samples; mappings must be qualified independently |
| Heightmaps | Frozen sorted unique set of1..8 names; exactly256 signed absolute first-available heights each in [-64,320] inclusive | Preserve canonical column index x+16*z. Wire adapter converts to normalized h-minY only after semantics are established. Three currently equal air/solid maps cannot stand in for arbitrary named maps |
| Metadata | Exactly seven complete lists: structure_starts, structure_references, feature_results, block_entities, block_ticks, fluid_ticks, lighting; each <=1024 items | Empty requires qualified actual-empty meaning, never unknown/unimplemented. Existing JSON tree accepts strings/ints/bools/null/containers; no float or NBT losslessness is assumed |
| Neighbors | Eight lexicographically ordered offsets (-1,-1)..(1,1), excluding(0,0); exact stage plus semantic_sha256 | Bind to actual exported neighbor chunks and receipts, not eight caller-invented digests; semantic hash excludes neighbors to avoid circular links |
| Complete serialized fixture | Existing fixture-v1 exact fields; <=16 MiB each, <=2000000 tree nodes, depth<=20, strings<=4096 Unicode code points as enforced by the existing Python string length check | Existing registry maps1..4096 entries, unique values; up to4 primary chunks/fixture; broader vertical validator [-2048,2048], extent<=512 and quart alignment is not this proposed output's default |
| Bundle/matrix | At most36 exported chunks for up to4 primaries with full3x3 coverage around each; aggregate <=128 MiB | Existing matrix:1..32 cases, control<=256 KiB, report<=4 MiB, first128 difference details with exhaustive digest. Overlapping cases are workload, not unique world coverage |

Use precise canonicalization: complete fixture block/biome rows sort by full row lexicographic order; current section buffers are x-fastest, then z, then y. An adapter must explicitly transpose/index these representations, never reinterpret one as the other. Complete registry keys point to qualified semantic state/property or biome strings; full coverage includes the sparse default and every explicit state. Destination aliases admitted by `StateRegistryMap` are not admitted by the semantic comparator's injective registry requirement.

These are logical payload/serialization ceilings. They are not peak RSS promises, allocator reservations, native resource adjustments or permission to raise resident/staged bounds. A dense98304-entry snapshot may fit the offline ILCS exporter cap but fails the current candidate renderer's4096-entry source-copy limit. The future complete owner must remain separate until ROOT reviews a compatible bounded staging/projection design. Physical lighting and fluid semantics are still independent prerequisites.

## Stage and neighbor admission

A proposed stage witness binds source commit, effective identity, chunk position, completed phase, dependency input positions/stages/digests, observed generation order and capture/export custody. Distinguish internally named partial phases from the ONLY complete fixture stage string `full-frozen-before-ticks`. Do not invent a native status enum or imply this proposal establishes vanilla stage order.

The complete lane requires generation-complete-zero-game-ticks scope and a reviewed actual stage witness, complete required payloads, and all eight same-stage neighbor links. Existing reference admission requires each primary's3x3 exported neighborhood; exported positions occur exactly once in generation_order, and actual neighbor semantic digests match. This proves declared exported coverage and custody, not that every true terrain dependency fits3x3. A future generator's status/dependency specification may require additional halo or earlier-stage inputs; unresolved dependencies block completion. No recursive auto-generation or expanded capture is authorized by this contract.

The partial lane keeps candidate `generation-snapshot` versus reference `post-stop-saved-state`, with `generation-versus-saved` relation. It does not claim zero-tick equivalence. Saved-state ticks, edits, absent domains and unmeasured biomes stay explicit. A V6 saved-state result, if separately authorized and successful, must not be relabeled a complete pre-tick fixture. No receipt here authorizes V6 execution.

## Publication and refusal semantics

Proposed single-owner transaction: validate identity/geometry/caps and complete domains; resolve the frozen dependency set without mutation; stage all owned buffers with fallible bounded allocations; validate canonical state/biome mappings and hashes; seal a completed owner; then publish exactly once under an absent-record admission guard. All refusal paths leave prior resident chunks, caller credits, generation/revision tokens and every prior completed owner unchanged. Missing or stale dependencies cause refusal, not default-fill or partial publication.

Existing `creation_entry_capacity` is read-only capacity, NOT proof of disk absence. Existing `create_snapshot` performs its own later absence read and inserts blocks only; a future multi-domain owner needs a reviewed single custody point rather than sequential block/biome/metadata insertion. No disk write or live-save migration follows from in-memory publication. Replaying a prepared output into an existing resident/store record must refuse or use a separately specified idempotency contract; never overwrite implicitly.

Artifact publication is a separate boundary. Existing Rust exporter validates before exclusive output creation, but write failure can leave a partial newly created file. Existing two-file observation/receipt writing is not an atomic durable transaction. Future consumers require all artifacts plus matching raw size/hash receipt before admission; incomplete files remain invalid and cannot replace a prior accepted bundle. Proposed sealed in-memory publication does not upgrade these filesystem guarantees or claim crash durability.

## Sixteen review cases

These are future acceptance/rejection specifications, NOT executed generator/codec/comparator tests. Acceptance always means only the named boundary; even a fully admitted complete fixture needs independent provenance and finite comparisons. Outcomes use descriptive admission categories, not newly allocated Rust error variants.

| Case | Input or event | Required result | Existing evidence or missing prerequisite | Accountable review owner |
| --- | --- | --- | --- | --- |
| N01 | Qualified full-height normal output, exact frozen identity, all domains and dependency receipts complete | Accept proposed generated owner; no network/save action | Actual normal pipeline and multi-domain owner are missing | ROOT integration; future generator owner unallocated |
| N02 | Same valid envelope at negative chunk coordinates within bounds | Accept after checked coordinate/index conversion; preserve semantic positions | Existing Euclidean snapshot/projection interfaces; adapter verification pending | Future output adapter owner, ROOT allocation |
| N03 | Valid frozen partial candidate blocks with supplied snapshots and explicit vertical semantics | Accept partial observation only; biome samples remain unmeasured | Existing candidate observation adapter; source/export custody still separately qualified | Existing exporter lineage; ROOT allocates modifications |
| N04 | Valid complete fixtures and independently admitted same-identity neighbor bundle | Accept comparator input only; measured equality/difference must come from later comparison | Existing fixture validator, reference admission and matrix; genuine inputs currently absent | ROOT qualification/reference custodian |
| N05 | Flat yard or random-column output claims minecraft:noise | Reject normal output/identity admission even if cells match | Current source selects authored yard/custom prototype | Worldgen coordinator review; ROOT integration |
| N06 | Seed, dimension, settings, registry, flags or packs differ/unresolved | Reject frozen pair; do not normalize away differences or conflate identity schemas | Existing exact identity gates plus reviewed effective-settings linkage needed | ROOT identity reviewer |
| N07 | One missing, duplicated, out-of-range or unsorted complete block/biome row | Reject complete lane; never fill omitted cells/default biomes | Existing complete validator | Future output adapter owner |
| N08 | Numeric state known locally but semantic mapping absent/aliased, or biome uses block coordinates | Reject semantic admission; wire/opaque ID validity is insufficient | Existing semantic registry injectivity and native-quart completeness | ROOT registry/projection reviewer |
| N09 | Named heightmap missing,255 columns, value321, or normalized values supplied as absolute | Reject payload; no sharing maps merely because current air/solid renderer does | Existing fixture shape/bounds; name-specific semantics still require qualification | Future heightmap adapter owner |
| N10 | Metadata unknown but emitted as empty, or a required list exceeds1024 | Reject complete owner; shape-valid empty alone cannot prove known-empty | Validator bounds plus external semantic/custody qualification | Future stage/output owner |
| N11 | Post-stop saved observation relabeled full-frozen-before-ticks | Reject complete phase; retain its truthful partial lane if qualified | Existing distinct observation/reference contracts | Sole Linux reference custodian; ROOT |
| N12 | Primary lacks one exported neighbor, digest/stage differs, or true dependency is unresolved | Reject completion;8 strings are not8 proved dependencies | Existing3x3 admission and semantic hashes; actual native dependency graph unresolved | Future generator owner; ROOT reference reviewer |
| N13 | Position expansion overflows, geometry misaligns, serialized byte/node/cell/work bound exceeds its frozen limit | Refuse before publication; no runtime/resource expansion | Existing checked coordinate/codec limits; future aggregate work/memory policy missing | ROOT bounds reviewer |
| N14 | Future98304-entry terrain output is handed directly to current4096-entry two-state renderer | Refuse current host route; do not truncate/substitute states, biome0, light or maps | Current CandidateChunk contracts; normal projection unimplemented | ROOT host owner, separate allocation required |
| N15 | Allocation/hash/dependency failure occurs after some domains staged | Refuse whole owner, preserve prior bytes/revisions/credits and all resident domains | Current single-snapshot/credit staging patterns; multi-domain transaction missing | Future publication owner; ROOT review |
| N16 | Resident/store record appears before publish, replay occurs, or export pair is partial/stale | Refuse replacement/admission; keep earlier accepted owner/bundle intact | Existing create_snapshot absence recheck and exclusive output; no durable pair transaction | ROOT custody/export reviewer |

## Remaining work and ownership

| Deliverable | Current status | Owner and next step |
| --- | --- | --- |
| Bounded unadjusted constructor | All five helpers present in qualified405; concrete G1 collection/Head/map/traversal route still open | Existing numeric owner under ROOT's three-path source-only allocation; compiler0 |
| Effective settings, named RNG routes, required modes and sampler construction | Not supplied by bounded constructor or arbitrary helper inputs | ROOT must allocate a finite original contract using admitted facts; no new foreign study here |
| Density/climate/biome/terrain and remaining generation stages | Normal pipeline unfinished; actual playable route is flat | ROOT allocates original implementation packages and qualified dependency/status facts |
| Generated owner/schema and stage witnesses | This document is the proposal; no runtime type or algorithm exists | ROOT freezes fields, total bounds, canonicalization and a nonoverlapping implementation owner |
| Blocks/biomes/heightmaps/metadata exporter | ILCS exporter exists for numeric blocks only; full-domain adapter missing | Reuse existing exporter/comparator; ROOT allocates explicit schema-preserving work |
| Session/host integration | Current block-only staging and authored two-state wire model | Separate ROOT-owned identity/custody/projection package; no live-save adaptation authorized |
| Reference fixture and comparison | Genuine fixtures0; paired comparisons0; mismatches unmeasured | Sole Linux reference owner retains V5/V6 limits; ROOT allocates qualification only after actual approved evidence |

The next independent implementation planning step is to freeze the proposed owner/schema and its atomic publication boundary against N01–N16, then allocate a bounded adapter without changing the current host renderer. That can proceed alongside numeric work. Normal pipeline semantics, native registry facts, status dependencies, physical light and complete comparison provenance remain genuine prerequisites, not completed code.

## Original source pins

These current-interface files were inspected read-only. Each pin is its raw file SHA-256 at handoff `76bf16959fc508d96348ce31a610e6bf6bf968a8`; no code/test execution is claimed.

| Source | SHA-256 |
| --- | --- |
| [crates/ironleaf-world/src/lib.rs](../../../crates/ironleaf-world/src/lib.rs) | `9939086a235a0ea6cb20702c50d9840e2fb63192cc2c83316dd6edda760aa1d5` |
| [crates/ironleaf-world/src/snapshot.rs](../../../crates/ironleaf-world/src/snapshot.rs) | `1d32eeb114db1e8efecc9b3ed1e0b0ae26941072b84408627b727c248ddc80dd` |
| [crates/ironleaf-world/examples/export_snapshot_observation.rs](../../../crates/ironleaf-world/examples/export_snapshot_observation.rs) | `0e88b241a96d6df2eb3c763cd4f27a945710cb72609d919767eb53036103266b` |
| [crates/ironleaf-integration/src/session.rs](../../../crates/ironleaf-integration/src/session.rs) | `aa4fea07393dc51b7c2c2544b88caaf58007d8e2dae2dbc6fd61deb3199d72b9` |
| [crates/ironleaf-integration/src/section_projection.rs](../../../crates/ironleaf-integration/src/section_projection.rs) | `f301598b1d2d3ebde3567b5867efeef503fe23c360499068acc9050b90c207cb` |
| [crates/ironleaf-host/src/candidate_chunk.rs](../../../crates/ironleaf-host/src/candidate_chunk.rs) | `dde2fa7c3ea185082bf932cff65b8aaec21662c0521e949be28349e11d4c116c` |
| [crates/ironleaf-java/src/section_wire.rs](../../../crates/ironleaf-java/src/section_wire.rs) | `565069ba998c3acdf57bb6dcb3ef9b4eeeffea8492604e8c5103cfd94106a6d8` |
| [crates/ironleaf-java/src/chunk_semantics.rs](../../../crates/ironleaf-java/src/chunk_semantics.rs) | `17fd69221eadc72d3b67c9d1302ab9418ad41dcf759fbde912084764f96d1db8` |
| [scratch/candidate-observation-export/export_observation.py](../../../scratch/candidate-observation-export/export_observation.py) | `bdb9734edf94cfecc97f2bcdf5209e18f29923031434ba4b55c437f9b564bfbf` |
| [scratch/vanilla-observation-compare/compare_observations.py](../../../scratch/vanilla-observation-compare/compare_observations.py) | `e49e8a7561cc9d0f73a0d870a66bb012e168e1472a61f287f073f6abd7589002` |
| [scratch/worldgen-parity-plan/compare_fixtures.py](../../../scratch/worldgen-parity-plan/compare_fixtures.py) | `11223c07309db9e41c153b1f29b36181324659d67b15400d3eb5744523b577ee` |
| [scratch/worldgen-reference/admit_bundle.py](../../../scratch/worldgen-reference/admit_bundle.py) | `34f9142ab95c8d8b2286939a2f01c756b0fa552b565ab3dd6ecd5d3d4a9f3a1a` |
| [scratch/worldgen-parity-matrix/run_matrix.py](../../../scratch/worldgen-parity-matrix/run_matrix.py) | `4fb84a42f2f92181099f0a817b4bfc8e61e8e838723ee46160c50703cbdb6751` |
