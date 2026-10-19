# Original factor from a supplied target amplitude

`SuppliedTargetFactor::from_estimate(&DeviationEstimate, target_amplitude)`
derives the modern scalar factor from an already completed original deviation
estimate and an explicitly supplied double target amplitude. It preserves the
admitted multiply/sqrt/divide branch. The target amplitude itself is not derived
from the amplitude records or a stream reduction. Complete constructor
normalization and the adjusted parameter recipe remain unfinished. Genuine
vanilla observations and paired generated-chunk comparisons remain **zero**.

## API, operation order and original admission

The supplied target must be finite, checked before even the zero-deviation
branch. This is an explicit original admission rule. Finite negative targets
and signed zeros are accepted without claiming they are vanilla reachable.
`NonFiniteTargetAmplitude` refuses other inputs. The completed typed estimate
already guarantees finite nonnegative deviation; no raw unchecked deviation or
new amplitude list is accepted.

If the estimate's copied deviation equals zero, the result factor is literal
positive zero. This branch does not perform the nonzero arithmetic. The
original finite-target check is stricter than the source branch for a caller's
nonfinite supplied target; it is not universal Java exception parity.

For nonzero deviation, the operations are separate f64 steps in this order:

1. Evaluate the correctly rounded square root of literal double two and
   multiply the copied input deviation by it, forming the denominator.
2. Multiply the supplied target amplitude by literal double
   `0.3333333333333333`, forming the numerator.
3. Divide the numerator by the denominator. Refuse a nonfinite result with
   `NonFiniteFactor` before publishing a completed value.

There is no substitution of exact rational one third, division of the target by
three, regrouped denominator, FMA, float cast, clamping or post-sample factor.
Underflow and signed-zero factors are admitted. For nonzero deviation, a
negative-zero target produces negative zero; zero deviation returns positive
zero regardless of the finite target sign. Copied getters preserve the input
deviation, supplied target and final factor bits.

A nonzero completed estimate comes from a positive finite accumulated square
sum. Its deviation is at least the square root of the smallest positive
subnormal and is bounded by the square root of f64::MAX. Multiplying it by
sqrt(two), which is between one and two, leaves a positive finite denominator
below two to the power 513. No denominator overflow or underflow error is
needed. The numerator coefficient is positive and below one, so its product
with any finite target cannot overflow. The final quotient can overflow for
a tiny admitted deviation and extreme finite target; that refusal is original
finite-domain policy. The result can also underflow to signed zero.

Private copied immutable fields expose `input_deviation()`,
`target_amplitude()` and `factor()`. Construction allocates no heap, mutates no
caller or estimate, and returns no partial value. It owns no sampler or random
state. Root integration may later pass the copied factor to the unchanged
original `SuppliedNormalNoise`; this component changes no shared export or
existing amplitude/deviation/sampler method.

## Retained finite facts and exposure

Reference only: private `Smith2912/minecraft-server-reference`, repository ID
1414713690, commit `70d6596173e53d4191e0b815ccc6f1af45bda098`.
The admitted source is
`reference/26.3/src/net/minecraft/world/level/levelgen/synth/NormalNoise.java`,
17,979 bytes, blob SHA-1 `82070f88768d48e1038251f06b28e99ee2a532a8`,
raw SHA-256 `882fe80e15247ff9b7314212ee3a4b3b93800c3a99f99f8acfb5aad0dba42d1c`.
Only retained finite fact R08, source lines 92 through 101, is used for this
factor branch. It establishes the prior estimate, zero branch, sqrt(two)
denominator product, decimal-literal numerator product and division in that
order, without an f32 cast. The finite relay is 12,305 bytes, SHA-256
`40027d4bfeddc21aaf59897bff3e44cec0f776ba40c12c9a943b4f9e55b71c7d`.

That relay came from the bounded lines 45 through 117 reread, admitted after
fresh private repository/ref and exact local byte/blob checks. A wrong local
src-prefix preflight failed before body admission; the failure and corrected
scope remain retained. This factor assignment performed no new foreign body,
delegate, archive, documentation or source lookup. Earlier predecessor exposure
history remains preserved; no legal or clean-room assurance is made here.

The version-specific official
[Java SE 25 Math contract](https://docs.oracle.com/en/java/javase/25/docs/api/java.base/java/lang/Math.html#sqrt(double))
and [Rust 1.99.0 f64 contract](https://doc.rust-lang.org/1.99.0/std/primitive.f64.html#method.sqrt)
qualify the required correctly rounded square root. Their original finite
receipts have SHA-256
`988722aa081efe44b537188b1f2946966adbae60914f273aea335ea362d5bb92`
and `1873d09705ed10ddb43f619bbae1ef54f0d12361c4860bb56ad41457a6e7b082`.
They retain version/canonical/status/UTC identities and the two honest same-page
Rust retrievals. They are API contracts, not inspection of the prepared JDK's
binary or helper route.

The integration owner reviewed proposal SHA-256
`8678f2d22e70e05e95fc7e40521f8f493798dd0e77ff0fcb26ea57d4b7b00c29`
and froze the exact three-path API/order/error scope in the original allocation
artifact, 4,160 bytes, SHA-256
`e6def8c2a43ee9b16d99cc08237d51c73b941f5807230d8ad8c5a6371bb1c1c6`.
Two app deliveries had failed before a new turn. The parent resumed this same
executor; reading that finite local allocation recovered the exact scope.
Physical Windows/worktree/Git identities and frozen deviation source were
reconfirmed. No replacement environment, duplicate implementation or settings
workaround was created.

## Independent arithmetic evidence and unfinished normalization

Selected test literals come from
`supplied-target-factor-independent-vectors-20261019.json`, 57,727 bytes,
SHA-256 `74575120d6947519cab300491f879ed35fcd7fd4deb09c85c7fb8c8af7cc4db7`.
Its separate author read no product or foreign source. The original exact
integer/Fraction nearest-even arithmetic and midpoint-square sqrt oracle has
17 controls and 97 bounded synthetic vectors. One bounded worksheet invocation
produced that receipt; this worker ran no worksheet. Only a small meaningful
literal selection is authored into the tests; the worksheet algorithm and bulk
dataset are not imported into the product or build graph.

The selection checks the decimal product against target/three and a regrouped
denominator, order-sensitive deviation reuse, tiny and large completed
estimates, signed zeros, numerator versus quotient underflow, finite maximum
targets and final division overflow. Those association witnesses do not claim
to distinguish FMA behavior. Original finite-target admission and immutable
refusal policies have separate tests. These are synthetic arithmetic contracts,
not actual Minecraft output, runtime observations or proof for all inputs.

Qualification uses the approved standalone std-only path-import harness with
the unchanged original deviation source and the new factor module. Debug and
opt-level=3 executions each pass 15/15 tests, and scoped rustfmt check passes.
The final v3 round's six owned formatting/compiler/harness processes exited zero
and stopped; the initial round's six receipts remain preserved too. Exact
source/executable hashes, exact commands, stdout/stderr and 1,200-second
process limits are retained outside the product. No Cargo target, temporary
library export, dependency, environment or installed setting changes were
required. Root owns independent review, full Cargo/Clippy checks and later
integration.

The first formatting runner accidentally named the already formatted frozen
deviation source as well as the two new Rust files. Its bytes remained exactly
2,641 bytes with SHA-256
`90d5be68fff15ab80e38bc87ea36a7c4f9061469668c66a2a9eca120cf8cf6e9`.
That original runner and format-v1 process/log receipt are preserved. Before
compilation, a new v2 runner restricted formatting to the two new factor Rust
files while retaining read-only prerequisite hashing. The initial source-bound
compiler, harness and formatting-check receipts use unique v2 identities.
No retained component content changed; this scope correction is not hidden or
retrospectively described as a correctly scoped first invocation.

Initial commit `35bfea0a` and its successful initial 15/15 debug and optimized
receipts remain immutable. Before final handoff, the integration owner reported
that workspace Clippy denies test unwrap calls. Only the new factor tests were
adapted to explicit `Result<(), String>` helpers and `.err()`/`Some` assertions,
without lint suppression. All 15 test names, literal bit values and assertion
counts remain unchanged; production factor and deviation bytes are unchanged.
That compatibility revision was recompiled and rerun under separate v3 logs and
executables. This standalone scope does not claim workspace Clippy qualification.

The actual target DoubleStream.sum order/compensation/helpers remain
unqualified. The prepared-JDK metadata location of DoublePipeline.java and
Math.java gives no source-body or executed-route admission. Base-half Math.pow
precision and optional initial-amplitude adjustment remain unfinished too;
the public pow tolerance is not a bit-exact implementation for arbitrary
inputs. This supplied-target component fills none of those gaps by inference.

Target-sum derivation, initial power/frequency, adjusted parameter construction,
legacy, codecs/ranges, RNG/seed/named/default streams, sampler creation, density
graphs, terrain/biomes/surfaces/caves/aquifers, structures/features and neighboring
chunks remain excluded. No generation-parity or complete-normalization claim
follows from a supplied factor or its synthetic tests.
