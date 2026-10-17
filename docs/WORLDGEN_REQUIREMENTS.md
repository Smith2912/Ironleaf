# World-generation requirements and evidence gaps

M9 implements residency/edit ownership, not terrain generation. Current 16-cell
partition, unrestricted signed y, opaque u32 block states and caller-selected default
are original policies. They supply no release-specific height, biome, block registry,
seed equivalence or terrain promise. No terrain code or generated reference data was
imported. Java algorithm compatibility and Minecraft generation compatibility are
separate deliverables; the first cannot establish the second.

## Primary-source ledger (reviewed 2026-10-11)

| Primary source | Verified scope | Limit / access evidence |
| --- | --- | --- |
| [Java SE 25 Random specification](https://docs.oracle.com/en/java/javase/25/docs/api/java.base/java/util/Random.html) | Specifies java.util.Random's 48-bit linear-congruential state and seed/call-sequence determinism; subclasses may differ | Page retrieved. API contract reviewed; no implementation imported. Does not identify a game's generator, call order, seed derivation or newer PRNG selection. |
| [Java SE 25 Math floorDiv/floorMod](https://docs.oracle.com/en/java/javase/25/docs/api/java.base/java/lang/Math.html#floorDiv(int,int)) | Specifies floor division versus truncation and the corresponding remainder relation | Page retrieved. Useful for a future independently authored numeric compatibility primitive; current partition remains its original documented policy. |
| [Java SE 25 language numeric types](https://docs.oracle.com/javase/specs/jls/se25/html/jls-4.html#jls-4.2.2) | Primary language specification for integer/floating value and operation semantics | Page retrieved. A future Java numeric layer must pin widths, overflow, shifts, conversions and rounding against explicit sections rather than assume Rust defaults. |
| [Ken Perlin, Improving Noise, ACM DOI](https://dl.acm.org/doi/10.1145/566654.566636) | Candidate primary research reference for a future original coherent-noise primitive | Retrieval returned Internal Error. Paper content was not verified/read and no algorithm/detail/parity claim relies on it. No alternate implementation search or code import was attempted. |

The consulted public Java specification may display illustrative algorithm snippets;
no source implementation was copied or incorporated. Documentation availability is
not a source/data license grant. This bounded research deliberately did not inspect
game archives, denied source, extracted registries, community implementations or
generated vanilla fixtures. No complete primary release-specific terrain pipeline
was verified in this milestone; absence from this ledger does not prove that no
public document exists.

## Required inputs and sequence

| Priority | Concrete requirement | Original implementation route | Java/game compatibility prerequisite |
| --- | --- | --- | --- |
| 1 | Frozen scope and dimensions | Choose finite y bounds, default/fill semantics, caller seed width and bounded output contract; author small fixtures | Identify exact target release, dimensions and authoritative definitions without guessing vanilla values. |
| 2 | Numeric and randomness contract | Select and document an original PRNG/noise numeric policy with bounded state | For Java primitives, pin numeric semantics, exact PRNG family/seed transform/call order and independent spec-derived boundary fixtures. Random alone is insufficient. |
| 3 | Coherent noise and composition | Choose a reviewed mathematical source; author interpolation, lattice/gradient selection, scales, octaves and overflow/precision rules independently | Verify exact release-specific family, coordinate transforms, random stream allocation, normalization and operation order from authorized evidence. |
| 4 | Terrain sampling to block placement | Author bounded sample grid/density-to-state rule and explicitly original thresholds/heights | Obtain authorized density graph, constants/tables, biome routing, surface rules, aquifers/caves and state mapping; don't infer them from generic noise papers. |
| 5 | Structures/features and order | Define original placement stages, deterministic ownership, neighbor access bounds and failure behavior | Obtain authorized spacing/salts, feature parameters, registry/data definitions, stage order and neighbor dependencies. Geometry alone is insufficient. |
| 6 | Persistence and validation | Stage a complete bounded generated chunk before explicit insertion; preserve existing chunks on failure and verify seams/order using authored test source | Require legally usable independent expected outputs and explicit owner authorization for any future runtime oracle; current runtime prohibition still applies. |

Before admitting any data table/configuration, record creator, source URL/version,
retrieval date, hash if obtained, license/permission, derivation and intended use.
Publicly readable does not mean redistributable. In this milestone no such data
was obtained, no release pipeline or game constants were guessed, and no grant was
asserted. Existing PROVENANCE.md records broader prior exposure; this plan is not
a legal clean-room claim. A future original generator can advance with openly
documented original policies; a game-compatibility claim remains blocked by the
unresolved authorized algorithm/data/evidence inputs above.

## M16 original bounded first generator

M16 now implements a narrow Java SE25 numeric subset (seeded48-bit Random stream,
bounded integer selection with original draw caps, signed-half long construction,
i32 floor division/modulus) from the primary specifications, plus a separately
original coordinate-mixed random-column height generator. M16_GENERATION.md records
API, arithmetic, specification snippet exposure, staging and per-call bounds. The
generator has explicit caller height/default/fill choices and no generic noise/data
table or release-specific world pipeline. Coordinate determinism is not terrain
smoothness or game-parity evidence. Prior ACM paper retrieval failure remains;
no paper contents or implementation were admitted later. The release algorithm/
data/rights gaps in the sequence above remain unresolved, as do any runtime oracle
authorization and game registry mappings. No earlier compatibility gap is closed
merely because a small numeric subset and original terrain policy now exist.
