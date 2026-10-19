# Original unadjusted amplitude-record plan

`AmplitudePlan` produces immutable double metadata from a supplied initial
frequency, initial amplitude, checked base index, bounded original slot count
and modifiers. It implements the admitted unadjusted progression only. It does
not construct samplers, derive a normalization factor or imply that the supplied
frequency equals a power of the base index. Genuine vanilla observations and
paired generated-chunk comparisons remain **zero**.

## Contract and original admission boundaries

`from_unadjusted(initial_frequency, initial_amplitude, base_index,
original_count, modifiers)` validates in this order:

1. Finite initial frequency, then finite initial amplitude, even for zero slots.
2. Original count at most 32. This is an original fixed resource limit.
3. Modifiers are empty or have exactly the original count entries.
4. The last original octave index fits i32. Empty plans have no last index.
5. Original slots in order: finite modifier, finite modified-amplitude product
   if the modifier is nonzero, then a finite frequency advance if another
   original slot remains.

The index-domain check precedes iteration even when modifiers would omit every
record. This original checked domain avoids index overflow; it is not Java
overflow emulation or a claim about complete vanilla parameter validation.
Finite negative coefficients and signed zeros are admitted. An empty modifier
array supplies double one at each slot. A nonempty short array is refused,
without padding or an inferred missing-index default.

Only a modifier numerically equal to zero omits a record, including either
signed zero. A nonzero modifier multiplies the current amplitude in f64; a zero
or underflowed product is retained. Each record holds its original slot index,
checked base-plus-slot octave index, current double frequency and modified
double amplitude. The retained position never replaces the original index.

After every original slot, including omissions and the final slot, frequency is
multiplied by double two and the unmodified current amplitude by double one half.
These remain separate operations. A modifier's product does not feed back into
the amplitude progression. Finite halving may underflow with its sign retained.
There is no float cast, sorting, rescaling regroup, normalization or zero-amplitude
filter.

An advance needed by a subsequent original slot must stay finite, even if that
subsequent modifier would omit its record. Final unused frequency overflow is
accepted: frequency f64::MAX with count one produces a finite completed record;
count two refuses the first advance. Both final updates are expressed, but their
unused results are not stored or used to reject a completed plan. The earlier
proposal's stricter final-advance refusal was rejected during API review and is
preserved only in outside-product proposal history.

Errors identify original slots. Earlier slot arithmetic is checked before later
modifiers; modifiers are not prevalidated out of order. Fixed private storage
stages all retained records before publishing a completed plan. Caller inputs
and existing plans remain unchanged on refusal; no partial output escapes.

`original_count`, `record_count` and bounded `record(retained_index)` inspect
copied metadata. Out-of-range access returns None. Records expose source index,
octave index and copied double coefficients only. Construction and inspection
allocate no heap memory or dependency.

## Reuse and finite fact provenance

The existing original `NormalOctave` already accepts independently supplied
Perlin states and double coefficients. `SuppliedNormalNoise` already applies a
supplied factor and assembles the first/second pairs. `NoiseOctaves` already
evaluates ordered layers. This metadata plan duplicates none of those methods;
all predecessor files remain unchanged. Callers can combine copied plan records
with independently qualified sampler states and factor metadata through those
existing APIs. Shared exports and provenance remain with the integration owner.

Reference only: private `Smith2912/minecraft-server-reference`, repository ID
1414713690, commit `70d6596173e53d4191e0b815ccc6f1af45bda098`.
The admitted source is
`reference/26.3/src/net/minecraft/world/level/levelgen/synth/NormalNoise.java`,
17,979 bytes, blob SHA-1 `82070f88768d48e1038251f06b28e99ee2a532a8`,
raw SHA-256 `882fe80e15247ff9b7314212ee3a4b3b93800c3a99f99f8acfb5aad0dba42d1c`.
The bounded normalization reread interpreted only lines 45 through 117 after
fresh private identity/ref and exact local byte/blob checks and a new admission.
An initial wrong local src prefix stopped preflight before admission or body
interpretation; its failed record and corrected scope remain retained.

| Lines | Finite fact used |
| --- | --- |
| 62-64 | Initial amplitude is supplied before optional adjustment; frequency is separate state. |
| 72-78 | Original index order, modifier comparison, double product and record insertion. |
| 81-82 | Frequency times two, then amplitude times one half on every original index. |
| 88-89 | Empty modifiers supply one; nonempty modifiers use the original index. |

The outside-product exact finite relay is 12,305 bytes, SHA-256
`40027d4bfeddc21aaf59897bff3e44cec0f776ba40c12c9a943b4f9e55b71c7d`.
The original inventory/API proposal is 9,156 bytes, SHA-256
`16cf5c1eb364d76a7b56858c247325aa4996af9009f824ae4a46f0e315364e31`.
The integration owner froze the three-path contract with the final-overflow
correction before original implementation. No further foreign body or
documentation read was needed. No source body or generated dataset enters the
product or build graph. Earlier Perlin exposure ordering deviations remain
recorded in predecessor provenance and are not relabeled here.

## Evidence and unfinished work

Literal fixtures cover sparse progression, empty/default modifiers, checked
indices/capacity, double precision, signed zeros, underflow, first-error order,
caller immutability, all-zero omissions and the final-unused-overflow boundary.
Standalone path imports exercise only this original std-only component without
changing shared library exports or Cargo caches. These are synthetic unit
contracts, not Java/Minecraft output observations or a client playtest.

The installed Rust toolchain compiled the standalone std-only test harness in
unoptimized and opt-level=3 modes; both runs pass 15/15. Only those explicitly
approved unit-test executables were run. Compilation and execution used owned
hidden processes with finite 1,200-second limits and retained source hashes,
stdout/stderr, executable identities, exit codes and stopped-process receipts.
Cargo, shared target caches, library exports, dependencies and environment
settings were not changed. Full Cargo integration and all-target Clippy remain
with the integration owner after independent source review.

Exact normalization-factor derivation remains unfinished. The official Java SE
25 API contract leaves DoubleStream.sum addition order open, and the base-half
power calls lack the specific integral-base exactness guarantee. This component
does not substitute a summation scheme or power implementation. The separately
qualified direct Mth double square helper is not used here.

Optional initial-amplitude adjustment, pow/frequency derivation, target sum,
deviation/square/sqrt, factor generation, RNG/seed/named/default streams, legacy,
codecs, range, volume, density graph, biome/terrain/surface/cave/aquifer,
structures/features and neighboring chunks remain excluded. No default generator
or frozen sampler/assembly file is changed.
