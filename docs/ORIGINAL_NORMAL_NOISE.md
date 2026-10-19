# Original supplied-state modern normal-noise assembly

This milestone assembles explicit pairs of the existing original Perlin sampler
into the existing original NoiseOctaves scalar stack. It implements the admitted
modern pair ordering and coefficient boundaries. Callers supply both samplers,
each record's double frequency/amplitude, and the normalization factor. The
factor's derivation, octave recipe and random routes remain unimplemented.
Genuine vanilla observations and paired generated-chunk comparisons remain
**zero**; synthetic numeric agreement is not world-generation parity.

## API and original admission policies

`NormalOctave::new(first, second, frequency: f64, amplitude: f64)` checks finite
frequency before finite amplitude, storing private validated fields. Copied
`coefficients()` exposes the two doubles. Finite negative values and signed zeros
are admitted; an amplitude exceeding f32 range can still be a valid input record.
This supplied-input domain does not assert that all combinations are reachable
through the unread vanilla builder or arbitrary random providers.

`SuppliedNormalNoise::from_octaves(normalization_factor: f64, &[NormalOctave])`
checks these conditions in order:

1. The supplied normalization factor is finite, even for empty input.
2. At most 32 pairs are supplied, before inspecting their arithmetic. This
   original storage cap fits the predecessor's fixed 64-layer storage.
3. For each record in supplied order: multiply factor by amplitude in f64 and
   refuse a nonfinite product; cast that product once to f32 and refuse a
   nonfinite cast; multiply frequency by the f64 literal `1.0181268882175227`
   and refuse a nonfinite second frequency. Each refusal identifies its octave.

Each accepted record produces a first layer at the original double frequency,
then a second layer at the already-multiplied double frequency. Both receive the
same already-cast f32 weight. The next pair follows immediately. No record is
filtered for a zero factor, amplitude or converted weight. There is no final
normalization multiplication after evaluation and no regrouping into two stacks.
Coordinate multiplication occurs later through each stored frequency, preserving
the second-frequency product's separate f64 rounding.

Construction uses private fixed storage and the unchanged predecessor's append
with unity scales. Multiplication by positive one preserves each finite stored
coefficient, including signed zeros and subnormals. A completed object is
returned only after all pairs pass; errors publish no partially assembled value
and never mutate the caller's records. There are no heap allocations, new
dependencies or shared source changes. Underflow is admitted and stored bits are
retained. Starting scalar accumulation at positive zero does not promise a final
negative-zero sample.

`octave_count`, `layer_count` and bounded `layer_coefficients(index)` expose only
copied metadata; an out-of-range index returns None. Flat layer `2*i` is the first
member of pair `i`, and `2*i+1` is its second member.

`sample([f64;3])` and `sample_xz(x,z)` delegate unchanged to NoiseOctaves, preserving
its original-coordinate admission before any loop, including empty stacks.
Coordinates must be finite with absolute value at most 2^40. Each zero-weight
layer still validates and samples its scaled inputs. Planar sampling retains the
Perlin X/Z mapping, injected Y offset and both wrapping stages. `Stack(error)`
preserves the predecessor's flat layer index and underlying noise error, and its
separate nonfinite-contribution versus nonfinite-accumulation refusals. No numeric
policy is bypassed. Sampling does not mutate the object or return partial sums.

## Admitted finite facts and exposure

Reference only: private `Smith2912/minecraft-server-reference`, repository ID
1414713690, commit `70d6596173e53d4191e0b815ccc6f1af45bda098`.
The sole new body admission was lines 1 through 360 of
`reference/26.3/src/net/minecraft/world/level/levelgen/synth/NormalNoise.java`:
17,979 bytes, blob SHA-1 `82070f88768d48e1038251f06b28e99ee2a532a8`,
raw SHA-256 `882fe80e15247ff9b7314212ee3a4b3b93800c3a99f99f8acfb5aad0dba42d1c`.
Fresh private identity/ref and exact local byte/blob/hash verification preceded
the recorded admission and body interpretation. Builder content after line 360
and all delegates remain unread under this scope.

| Lines | Finite fact used |
| --- | --- |
| 26, 40-43, 183-200 | The class is a factory; modern create returns a built NoiseStack. |
| 29, 349-357 | The input multiplier is double 1.0181268882175227; records hold double frequency/amplitude. |
| 183-198 | Each existing octave is visited in order; its first then second layer precede the next octave. |
| 194 | One double factor-times-amplitude product is cast to float before insertion. |
| 196-197 | First frequency is unchanged; second is multiplied in double before insertion; weights are identical. |
| 189-200 | There is no additional zero-weight filter or post-evaluation normalization. |

The outside-product `normal-noise-scope-v1.json` and
`normal-noise-admission-v1.json` retain scope and admission evidence.
`normal-noise-finite-facts-v1.json` is 8,096 bytes, SHA-256
`06f658c96abc7f59fe703fb9d58ddec13db3de4706b6f1c80b03afc5934b9204`.
The integration owner accepted that finite-fact/API freeze before implementation.
Only original code and literal numeric fixtures enter the three allocated files;
no reference body, generated dataset or implementation is imported into the
product or build graph. Shared exports and provenance stay with the integration
owner. The integration candidate exports the original module and tests the same
literal fixtures through the public world-crate API; the component source and
sampler/stack arithmetic are retained unchanged.

Earlier Perlin body reads preceded fresh repository identity verification; that
procedural deviation remains recorded in the predecessor's provenance and
outside-product evidence. This new admission does not erase or relabel it.

## Numeric evidence and remaining gaps

The independent analyst used the finite facts and predecessor numeric contracts
without reading this implementation or tests. Its original exact-rational/IEEE
worksheet ran once in the existing offline runtime. The finite receipt is
20,938 bytes, SHA-256
`0a9e98e4e7e942ca6273905ac57c5eaf4c14b1b7cc5975346ed8b5d0c1cd7653`;
worksheet SHA-256
`a2f0f8bfcba5a1901265c23c4aa3ea2ee989a8c78e74de4ff7b280e95b7c0e5f`.
No additional worksheet is run by this worker.

Literal regressions distinguish per-pair interleaving from two whole stacks,
early shared-weight casting from late normalization, and stored second frequency
from regrouped coordinate arithmetic. Independent scalar/planar values and a
minimum-subnormal contribution fixture accompany original capacity, signed-zero,
underflow, constructor/factory precedence, indexed refusal, immutable input and
zero-weight sampling tests. These are synthetic observations. They provide no new
FMA discriminator or actual Java/Minecraft output comparison.

Focused original tests pass 17/17 in debug and 17/17 with release optimization;
world all-target Clippy passes with warnings denied. Commands used the existing
Windows target cache sequentially with one compiler job, locked offline inputs,
finite owned time limits and retained stdout/stderr/process receipts. Before
reuse, the older own library timestamp was refreshed without changing its bytes;
Cargo's retained Dirty/Compiling output confirms current-source reconstruction.
No cache deletion or settings change was used.

Normalization-factor derivation at lines 45-59 and 92-117 uses a stream sum,
deviation estimates and unread helper semantics; it remains a required caller
input. The parameter recipe at lines 62-86, legacy parity at 149-181, legacy
Nether route at 205-216, and range/codecs/builders remain excluded. Observed
random fork/hash calls at 184-193 do not qualify their delegated algorithms.
There is no RNG or seed selection, default/named density routing, interval/range,
volume, derivative, smear, biome/terrain/surface/cave/aquifer, structure, feature
or neighboring-chunk generation claim. No default generator is changed.
