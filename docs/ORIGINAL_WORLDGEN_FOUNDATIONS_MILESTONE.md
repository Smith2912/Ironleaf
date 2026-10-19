# Original world-generation foundations

This candidate brings the original deterministic random owner and explicit-state
scalar noise sampler into the existing world crate. It adds bounded construction
from a supplied random owner, explicit positional-factory arithmetic, an ordered
scalar noise stack and modern pair assembly with a supplied normalization factor.
It retains a separate offline partial-observation comparison tool. It changes no default world
generation settings or gameplay world. The authored digging yard is still a test
fixture, not a vanilla-generated chunk.

## Implemented contracts

`xoroshiro::Xoroshiro128PlusPlus` owns explicit low/high words, signed seed-bit
expansion, primitive draws, bounded unsigned rejection and direct forks. Invalid
or exhausted bounded draws preserve the complete caller state. The finite draw
budget is original policy. Existing JavaRandom48 and its callers remain intact.
See ORIGINAL_XOROSHIRO_FOUNDATION.md for the exact arithmetic and omissions.

`perlin_noise::PerlinNoise` accepts a supplied permutation bijection and offsets.
It implements the qualified normal scalar float arithmetic and X/Z entry point,
with original finite-coordinate and negative-zero-offset admission rules. It
does not allocate a seeded permutation, select a random stream or create octaves.
See ORIGINAL_PERLIN_NOISE.md for rounding, wrapping, source facts and limits.

`perlin_construction::from_xoroshiro` stages a supplied original random owner,
creates offsets and the complete suffix-shuffled permutation, then publishes
only after sampler validation. A shared finite word budget includes rejected
draws and the final bound-one call. It does not choose the world's random stream.
See ORIGINAL_PERLIN_CONSTRUCTION.md for its original rollback contract.

`noise_octaves::NoiseOctaves` owns at most 64 explicitly provided Perlin layers.
It preserves double coordinate scaling, separate float weighting and ordered
float accumulation. Atomic scaled append preserves each stored multiplication;
there is no automatic octave recipe, normalization or zero-amplitude skip.
See ORIGINAL_NOISE_OCTAVES.md for its finite policies and exclusions.

`normal_noise::SuppliedNormalNoise` interleaves two supplied samplers for each
supplied octave. The pair shares a weight cast once from the double factor and
amplitude product; the second frequency is stored after its double multiplier.
It reuses the original ordered stack. It does not derive the normalization factor
or a parameter/octave recipe. See ORIGINAL_NORMAL_NOISE.md.

`positional_random::PositionalXoroshiro` preserves raw factory words, derives
coordinate children and explicit-seed children, and consumes exactly two parent
words for a positional fork. Its integer coordinate function preserves the
distinct32-bit X and64-bit Z operations and signed final shift. Name/string
hashing and caller/world stream selection remain absent. See
ORIGINAL_POSITIONAL_RANDOM.md for source facts and original ownership boundaries.

The partial comparator under `scratch/vanilla-observation-compare/` requires an
explicit domain, effective identity, semantic qualification and phase relation.
Missing or unqualified samples remain unavailable; they never become air or a
default biome. Its measured mismatch count and digest are diagnostic results,
not proof of a reference run or universal generation parity.

## Evidence boundary

Numeric tests use original mathematical fixtures. A separate reviewer derived
exact rational examples and cases that distinguish staged float rounding from a
single-rounded polynomial. Those selected cases do not distinguish fused lerps.
Debug and optimized numeric checks, source review and final integrated checks
must be recorded against their exact immutable source. Earlier component passes
do not qualify later edits or automatically qualify this combined candidate.

The comparison tests use synthetic observations. Genuine official saved fixtures
and paired original/vanilla generated-chunk comparisons remain zero. Exact
generation mismatches are unmeasured, rather than zero.

## First genuine comparison and remaining generation work

The intended first reference sample is the pinned official Minecraft 26.3 server,
seed 0, normal Overworld, under the separately bounded run proposal. The earlier
approved attempt stopped before reference startup. The corrected one-attempt
runner has its own specific approval, fresh admission and sole-executor gates;
this candidate does not execute, rearm or retry it. Source qualification never
substitutes for the actual capture and export evidence.

A saved-state observation must retain the exact artifact, settings and pack
identity, raw source hashes, ordinary save/stop and writer-quiescence evidence.
Its selected storage and complete semantic block states must be qualified before
comparison. Generation snapshots and later saved state remain different phases.
Unknown effective settings or opaque numeric IDs cannot be silently converted
into a normal-Overworld claim.

World and named random-stream allocation, release-specific octave scheduling,
density and interpolation, terrain, biomes, surfaces, caves, aquifers, structures,
features and neighboring-chunk behavior remain unfinished or unverified. The
existing original column generator is not the normal vanilla generation graph.
No sample result can establish coverage beyond the measured domain and phase.

## Authorship and preservation

Original Rust and Python work was authored from the existing original owners,
approved requirements and pinned finite mathematical relays. No foreign source
body, generated registry dataset, asset, archive or reference executable enters
the active product or build/runtime graph. The noise fact reader's initial
preflight-ordering deviation remains documented; later matching does not erase
it. Existing exposure and notices are preserved, without a legal clean-room,
copyrightability or clearance guarantee.

All work stays on a non-default integration branch. Existing frozen branches,
main, live test-service settings and save data remain separate. This candidate
does not merge, deploy, replace a live save or activate a new gameplay policy.
