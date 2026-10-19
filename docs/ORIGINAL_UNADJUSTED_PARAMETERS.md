# Original bounded unadjusted parameter plan

`from_bounded_base_octave(initial_amplitude, base_octave, original_count,
modifiers)` derives the initial frequency for a bounded base octave and returns
the existing original `AmplitudePlan`. Initial amplitude remains explicitly
supplied and unadjusted. This component adds no record storage, sampler, target
sum, normalization factor or default-world selection. Genuine vanilla
observations and paired generated-chunk comparisons remain **zero**.

## Exact finite subset and reuse

The first check admits only base octaves from -32 through zero, inclusive,
including for empty plans. `ParameterPlanError::BaseOctaveRange` precedes every
other refusal. This is an original finite-domain restriction, not a statement
about the complete vanilla parameter domain.

For each admitted base, the IEEE binary64 biased exponent is 1023 plus that
base, in the range 991 through 1023. Conversion to u64 is exact. Shifting that
bounded exponent into the exponent field with zero sign and fraction bits
constructs the positive normal value two to the supplied base. No approximate
power call, integer-exponent loop, float narrowing or lookup fallback is used.

The resulting frequency, unchanged supplied amplitude, base, original count
and modifier slice are passed directly to the unchanged
`AmplitudePlan::from_unadjusted`. Every plan failure is preserved as
`ParameterPlanError::Plan(AmplitudePlanError)`. No extra validation, record
filtering, modifier reordering, amplitude rescaling or failure publication is
inserted. Signed zeros, negatives and underflow follow the existing plan's
explicit original finite policy. A nonzero modifier retains a zero product.

The delegated plan still checks finite amplitude before count, modifier length
before modifier values, and earlier slot arithmetic before later inputs.
Sparse records retain original positions. Empty modifiers supply one; nonempty
modifiers must match the original count. The original count cap is 32.
The complete immutable plan is returned; inputs and existing plans are untouched
on refusal. This wrapper allocates no heap or new state.

The admitted initial frequency is always finite, so the underlying invalid-
frequency variant cannot arise through this factory. Bounded base and count
also keep all original octave indices in i32 and every needed frequency
advance finite. Thus index/frequency-overflow variants are not fabricated as
reachable cases here. Their existing definitions and general-plan behavior
are unchanged.

## Retained source and mathematical contract

Reference only: private `Smith2912/minecraft-server-reference`, repository ID
1414713690, commit `70d6596173e53d4191e0b815ccc6f1af45bda098`.
Retained R03 from `NormalNoise.java` lines 62 through 64 establishes initial
frequency as `Math.pow` of double two and the base octave converted to double,
with initial amplitude separately supplied. The source identity is
`reference/26.3/src/net/minecraft/world/level/levelgen/synth/NormalNoise.java`,
17,979 bytes, blob SHA-1 `82070f88768d48e1038251f06b28e99ee2a532a8`,
raw SHA-256 `882fe80e15247ff9b7314212ee3a4b3b93800c3a99f99f8acfb5aad0dba42d1c`.
The retained finite relay is 12,305 bytes, SHA-256
`40027d4bfeddc21aaf59897bff3e44cec0f776ba40c12c9a943b4f9e55b71c7d`.
No new foreign source, JDK/archive entry, delegate or documentation was read.

The retained official [Java SE 25 Math.pow API contract](https://docs.oracle.com/en/java/javase/25/docs/api/java.base/java/lang/Math.html#pow(double,double))
guarantees an exact result when both arguments are integers and the mathematical
result is exactly representable as a double. Base two and each bounded integer
exponent satisfy that condition; all 33 results are positive representable
binary64 normals. The API receipt is 10,218 bytes, SHA-256
`988722aa081efe44b537188b1f2946966adbae60914f273aea335ea362d5bb92`.
This exact subset does not extend the API's general pow tolerance into a claim
about arbitrary inputs, base-half calls, or the prepared JDK implementation.

The allocation is 3,464 bytes, SHA-256
`0302d4e901c4fc29226e9c6e3666ef61da0871e6e5b6e1e45bcb5838ba06100f`.
It freezes only this three-path component from `96fa8bae`. The existing
amplitude-plan source remains 4,763 bytes, SHA-256
`d8ca43e5fe30ca419e7660bf0c0093b6f8503646169142bdf20f7ad1b218110d`.
Shared exports/provenance and integration remain with the root owner.
Prior bounded admissions and exposure deviations stay retained in predecessor
provenance; no legal or clean-room assurance follows from this component.

## Independent fixtures and qualification limits

The original independent receipt
`unadjusted-frequency-independent-vectors-20261019.json`, 13,432 bytes,
SHA-256 `945126eac3daea3a2f69ce56ff1a2d794f9891ada79cee00393008ced7f37cdf`,
supplies literal bit expectations for all 33 admitted bases. Its author used
exact rational powers and generic nearest-even binary64 conversion with 14
controls and 32 adjacent-ratio checks. It did not read production/factory code
or generate expected values using the production exponent-field shortcut.
The worksheet was one bounded stopped process; this worker ran no worksheet.
Only the approved frequency table is authored into tests; no complete receipt,
worksheet algorithm or runtime-generated world dataset enters the build graph.

Tests cover that full literal frequency subset, domain extremes and first-error
order, empty and sparse original positions, default modifiers, signed zeros,
underflow, full capacity, existing typed plan failures and caller immutability.
They use explicit Result/String and Option assertions without unwrap calls or
lint suppression. They are synthetic mathematical/unit contracts, not observed
Java or Minecraft output and not proof of world-generation parity.

The authorized checks are standalone std-only path-import harnesses using the
unchanged amplitude-plan source, in debug and opt-level=3 modes, with scoped
rustfmt only for the two new Rust files. Both executions pass 15/15 tests;
rustfmt check passes. All six owned formatting/compiler/harness processes exited
zero and stopped, with 1,200-second limits and exact source/prerequisite,
command, executable, log and process identities sealed outside the product.
No Cargo/shared cache, dependency, setting, temporary library export or shared
file change was required. Root owns independent review and full workspace
integration/Clippy qualification.

Full parameter-domain coverage, optional amplitude adjustment, base-half pow,
actual target DoubleStream.sum, complete normalization and generator routing
remain unfinished. This component does not use the separately assigned
compensated-sum work or infer its runtime behavior. Legacy, codecs/ranges,
RNG/seed/named/default streams, sampler state, density graph, terrain/biomes,
surfaces/caves/aquifers, structures/features and neighboring chunks remain
excluded. Runtime/reference capture and release/save/deployment authority are
separate; no execution permission is inferred from this numeric milestone.
