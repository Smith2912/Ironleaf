# World-generation work packages and acceptance gates

Audit date: 2026-10-19. Baseline inspected:
`b620bec221b62d2373c144732026fa3bc603aa6c`.

**PASS: current reference-file identity and existing fixture-contract audit.**
**BLOCKED: actual vanilla goldens, a reviewed original exporter, authorized
reference execution, release-specific generator implementation, and full-height
runtime capacity qualification.** No generation parity is claimed. This work
changes only this next-step document; the existing inventory, comparator and
six synthetic tests remain intact.

## Available inputs and tooling

These bytes were rehashed from existing files, not downloaded or executed:

| Local input | Bytes | SHA256 |
| --- | ---: | --- |
| `/workspace/ironleaf-reference-inputs/server-26.3.jar` (outer archive) | 62,294,556 | `d052f14d7a173734fba553711e5b570162e2f2a313267ee31a21b975a679be64` |
| `/workspace/ironleaf-reference-inputs/client-26.3.jar` | 41,483,720 | `4508d006323f24fa02876310c192d739af56516eb259000ac50f0909a68c9a2d` |
| `/workspace/ironleaf-reference-inputs/26.3.json` | 44,992 | `5998ba33a2f9d2424b4b0c78ea3f46759ba3f411ff9b92191ff6b8f679ccfd54` |

The local version manifest identifies 26.3 and Java major 25, and records matching
client/server byte sizes. This audit verifies these local identities; it does not
establish reference runtime success, trust of generated outputs, or permission to
incorporate archive resources into the product.

Read-only tooling checks found:

- `/workspace/tooling/temurin25/bin/java` exists and is executable. Its `release`
  metadata declares Temurin 25.0.4.1+1-LTS, Linux x86_64. No Java command ran.
- `/workspace/tooling/ironleaf-reference-run.sh` exists, SHA256
  `1d59bb116a8be7d8a6914d1daa6d7aee8b6fbf416b4d563cca977a539bc74d20`.
  Static inspection shows a pinned image, network disabled, read-only reference
  mounts, disposable writable scratch, non-root user, dropped capabilities and
  process/memory/CPU limits. This wrapper supplies neither a reviewed exporter nor
  a task-specific wall-clock/output limit. Its presence is not launch authority.
- `/workspace/tooling/ironleaf-isolation-check.py` exists, SHA256
  `3c55421cde0fc0707c44d0af60b0513d2e2d85957a7252bc89e1d04df84de61c`.
  Docker CLI `/usr/local/bin/docker` and `/var/run/docker.sock` exist. Daemon access,
  cached image availability and effective isolation were not exercised.
- Reference input directory contains only the two archives and version manifest.
  Two scratch directories exist under `/workspace/ironleaf-reference-results`,
  with no regular files found by the scoped file inventory. No world-generation
  exporter or golden corpus was found in the scoped repository/tooling/results
  search. This is an availability finding, not a claim about unavailable work.

M16 original random-column generation, M17 session admission and M18 bounded jobs
are already present. They can supply numeric/custody plumbing; there is no missing
cherry-pick that turns them into vanilla terrain. The active synthetic slab and
empty loading neighbors remain controlled-playtest infrastructure.

## Concrete packages

| Package and owner role | Required artifact and completion check | Gate/status |
| --- | --- | --- |
| WG1: integration owner freezes scope | Immutable Overworld qualification manifest: exact server pin above, release/protocol/data identities, signed seeds and seed conversion, preset/dimension, full vertical domain, complete settings, packs/feature flags, structure/bonus-chest flags, canonical state/biome mapping identities, requested chunks/stages and neighbor order. Independent reviewer verifies every field and manifest hash. | Ready to prepare; seed set and complete authoritative settings/mappings are not frozen. Do not silently choose a new preset or incomplete registry. |
| WG2: reference owner plus original exporter author | Reviewed original exporter source, hash and build provenance, invocation contract, canonical record schema, stage-completion/freeze mechanism and bounded output inventory. Specify how generation completes before the freeze, and how later ticks, player edits and random simulation are excluded. Prove coverage/counts before producing any golden. | Blocked on exporter and exact reference execution handoff. Existing wrapper is not an exporter. |
| WG3: independent fixture custodian | Immutable expected artifacts generated under WG1/WG2, with server/JVM/settings/exporter hashes, timestamps, invocation and isolation receipts, seeds/coordinates/order/stage, normalization schema and per-file size/hash. Preserve them separately from Ironleaf outputs and the product graph. Reviewer validates artifact completeness and origin. | Blocked on WG2 and authorization. No synthetic fixture may be relabeled vanilla. |
| WG4: original generator implementers | Stage APIs and implementation checklist below, with independently authored unit/boundary tests and provenance for every admitted specification/data input. Compare each stage against separately held expected outputs where available. | Missing release-specific stages; M16 column policy is not a substitute. |
| WG5: parity reviewer | Run existing strict comparator on admitted expected/actual artifacts; independently audit exporter normalization, full-domain coverage and type/identity handling. Retain failing coordinates/domains and bounded diffs; mutation-test each semantic domain. | Comparator candidate exists; actual differential comparison is blocked by WG3/WG4. |
| WG6: runtime integration owner | Reviewed capacity/neighbor/storage/scheduling design and bounded end-to-end generated-chunk admission, checkpoint/resume and packet projection. Obtain exact candidate approval before deployment. | New full-height/multi-neighbor capacity scope required; preserve present railway60 and movement/authentication controls. |

WG1 is the immediate next action: prepare the frozen manifest and resolve its
missing settings/mapping inputs. WG2 source/schema design can proceed in parallel
without launching a reference, followed by independent review. No live reference
command is proposed as already authorized or executable from this audit.

## Exporter and comparator contract to retain

Reuse [WORLDGEN_PARITY_INVENTORY.md](WORLDGEN_PARITY_INVENTORY.md) and
`scratch/worldgen-parity-plan/compare_fixtures.py`; do not rewrite the six existing
original synthetic tests. Their prior passing result validates the comparison
mechanism only. This audit inspected the existing contract and six test bodies;
it did not rerun tests or launch a JVM/container.

The current candidate accepts literal 26.3/protocol777/data5023, an exact i64 seed,
settings/flags and a self-hashed bijective registry manifest. WG1/WG2 must validate
these values against the pinned reference and independently anchor the expected
manifest; a self-hash proves identity only. The existing contract compares all
block coordinates and native biome samples in its declared vertical domain,
heightmap columns, required generated metadata and eight neighbor stage/digests.
It rejects missing/truncated components, aliases and nested scalar-type drift.
Success means equality of those admitted fixtures, never universal 1:1 parity.

WG2 must make the currently opaque metadata records concrete: canonical block
names plus sorted properties, canonical biome identities, named heightmaps,
structure starts/references, feature placements crossing faces/corners, block
entities, block/fluid scheduled data and lighting as applicable. Specify dimension
coordinates, sample indexing, ordering and all permitted volatile exclusions.
Verify every expected count, including air/fluids and empty sections. A narrow
caller-declared vertical slice or invented neighbor digest cannot prove a complete
vanilla chunk; the exporter must substantiate full actual heights and neighbors.

The comparator bounds are 16 MiB/input, four chunks/artifact, 512-block maximum
vertical span, depth20 and two million parsed nodes, plus collection bounds.
Reference qualification may shard a larger fixture family into independently
complete artifacts with an exact corpus manifest. It may not truncate full chunks,
metadata or dependency neighborhoods to fit limits. Review actual serialized sizes
and registry cardinality before admitting fixtures; if limits cannot accommodate
the frozen contract, revise the separate harness through review instead of clipping
input. These limits are not the active service's world capacity.

## Missing original implementation checklist

Implement and review in dependency order, preserving exact stage identities:

1. Java numeric coverage actually required by 26.3: floating operation order,
   conversions/overflow, selected PRNG families, seed derivation and independent
   random streams. Existing JavaRandom48 integer fixtures cover only a subset.
2. Exact noise functions, permutations, coordinate transforms, octave/random
   allocation and interpolation; then the release-specific density graph and
   terrain shaping with authoritative permitted constants/configuration.
3. Climate sampling/biome routing and registry semantics; caves/carvers,
   aquifers/fluid decisions, surface rules and bedrock. Stage comparison must
   locate the first differing sampled/density/state domain, not just a rendered
   terrain difference.
4. Structure eligibility/spacing/salts, starts/references, geometry and generation
   stage order; decorations, ores and other features with their neighbor reads
   and cross-chunk writes. Define exact dependency radii/statuses, not an assumed
   eight-neighbor limit inherited from renderer loading.
5. Full chunk ancillary output, canonical state properties, biome samples,
   heightmaps, generated block entities, scheduled data and lighting where required.
   Review deterministic chunk-order behavior, negative/large coordinates,
   face/corner features, full vertical extremes and repeated/restart generation.
6. Runtime custody and resource accounting for real full-height chunks and all
   necessary neighbors: current 264-entry terminal capacity and one editable slab
   cannot silently expand. Preserve strict absent/occupied/corrupt-record rules,
   retained dirty ownership and explicit checkpoint receipts; separately qualify
   spawn, collision, projection and reload against the generated representation.

Finite matches establish only the matched cases. Broader compatibility requires
complete algorithm/data/stage coverage and independent gap accounting. A missing
stage, unsupported state, unexplained mismatch or unverified output stops parity
qualification.

## Required decision and execution handoff

The parent must freeze the initial Overworld seed/settings/pack scope, designate
an independent reference execution/export custodian, and resolve permitted finite
specification/data inputs. Before any JVM/reference run, obtain the exact task
handoff authorizing the reviewed exporter, fixed artifacts/settings, scratch roots,
no-network isolation, work/time/memory/output caps and cleanup. Root AGENTS grants
bounded original offline tests but explicitly does not grant game/reference
execution. This document leaves that runtime gate closed.

Full-height world and neighbor capacity is a separate implementation/scope review;
it is not permission to raise railway60 quotas, relax movement authority or deploy.
No reference code/archive/resource dataset is imported into the active product or
build/runtime graph. Existing provenance and notices remain, without a clean-room
or clearance claim.
