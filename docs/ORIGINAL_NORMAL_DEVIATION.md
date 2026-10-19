# Original supplied-amplitude deviation ingredient

`DeviationEstimate::from_amplitudes(&[f64])` constructs immutable scalar
metadata from supplied amplitudes. It implements the bounded ordered deviation
ingredient of the admitted modern noise formula. It does not derive a target
amplitude sum, normalization factor, initial power or amplitude adjustment.
Genuine vanilla observations and paired generated-chunk comparisons remain
**zero**; the numeric evidence below is independently derived synthetic arithmetic.

## Operation order and original finite domain

The original admission cap is 32 visited amplitudes, including zeros. The cap is
checked before any input inspection or arithmetic. Each original slot is then
processed in source order:

1. Refuse a nonfinite amplitude with its original source index.
2. Map either signed zero to literal positive-zero magnitude; otherwise take
   the precise absolute value of the finite amplitude.
3. Multiply double `0.2702247831245211` by that magnitude in f64.
4. Square that rounded double product by multiplying it by itself.
5. Refuse a nonfinite square, then add the square to the previous f64 sum and
   refuse a nonfinite accumulated result. Publish that sum only after checks.

The coefficient has binary64 bits `3fd14b5ce385aa29` and lies strictly between
zero and one. A finite nonnegative magnitude is at most f64::MAX. Its exact
coefficient product is no larger than that finite magnitude; nearest-even
rounding cannot move it beyond f64::MAX into overflow. Therefore this finite
domain needs no product-overflow error. The subsequent square or accumulation
can overflow and has its own indexed refusal.

The accumulator starts at literal positive zero. Zero amplitudes still perform
the coefficient product, square and addition. Underflow to zero is admitted.
There is no zero filtering, float narrowing, fused operation, reassociation,
compensated reduction, clamping or formula substitution. After all slots, one
correctly rounded f64 square root produces the deviation. Empty input completes
with count zero, positive-zero squared sum and positive-zero deviation.

`AmplitudeLimit`, `NonFiniteAmplitude { source_index }`,
`NonFiniteSquare { source_index }` and
`NonFiniteAccumulation { source_index }` are original finite-domain errors.
Earlier slot arithmetic precedes inspection of later amplitudes. For example,
four amplitudes with bits `6000000000000000` refuse accumulation at index three
before inspecting a later NaN. These policies do not claim universal Java
exception or constructor-input parity.

The completed estimate exposes copied `amplitude_count`, `squared_layer_sum`
and `deviation` values through read-only getters. Fields remain private.
Construction allocates no heap memory and publishes no partial estimate;
caller inputs and previously completed estimates remain unchanged on refusal.
It does not duplicate sampler methods or modify predecessor components.

## Bounded fact and contract provenance

Reference only: private `Smith2912/minecraft-server-reference`, repository ID
1414713690, commit `70d6596173e53d4191e0b815ccc6f1af45bda098`.
The admitted source was
`reference/26.3/src/net/minecraft/world/level/levelgen/synth/NormalNoise.java`,
17,979 bytes, blob SHA-1 `82070f88768d48e1038251f06b28e99ee2a532a8`,
raw SHA-256 `882fe80e15247ff9b7314212ee3a4b3b93800c3a99f99f8acfb5aad0dba42d1c`.
The bounded normalization reread interpreted only lines 45 through 117 after a
new scope, fresh private repository/ref verification and exact local byte/blob
admission. An initial wrong local src prefix failed before body admission;
that failed preflight and the corrected scope remain retained.

| Source span | Finite fact used |
| --- | --- |
| NormalNoise 105-117 | Double positive-zero accumulator, original iterator order, coefficient times magnitude, same product squared at each loop update, then one square root. |
| NormalNoise 349-357, retained earlier observation | The record magnitude accessor delegates to double absolute value. |
| Mth 654-656, independent finite relay only | The double square helper returns direct same-operand double multiplication without narrowing or extra operations. |

The exact normalization finite relay is 12,305 bytes, SHA-256
`40027d4bfeddc21aaf59897bff3e44cec0f776ba40c12c9a943b4f9e55b71c7d`.
The independent square relay is 7,469 bytes, SHA-256
`cca6998ac6a62ab84c6a82037769e2803430ae9df57c8f433d0fea950992fc24`.
The square source identity retained by its reader is Mth blob
`796921f1122e47d2327a34f973c305b3a87576dc`, raw SHA-256
`9fb5c751e4e199208b9e235f5a5c96886e757110cbdb1b644b6005d9a2e3a77c`.
Only that finite relay was consumed here; no additional Mth body was read.

The official [Java SE 25 Math contract](https://docs.oracle.com/en/java/javase/25/docs/api/java.base/java/lang/Math.html#sqrt(double))
qualifies finite absolute value and correctly rounded square root. The official
[Rust 1.99.0 f64 contract](https://doc.rust-lang.org/1.99.0/std/primitive.f64.html#method.sqrt)
qualifies precise absolute value and correctly rounded square root. The API
receipts retain version/canonical/status and UTC retrieval metadata; they are
contracts, not inspection of the prepared Temurin implementation. Java receipt:
10,218 bytes, SHA-256
`988722aa081efe44b537188b1f2946966adbae60914f273aea335ea362d5bb92`.
Rust receipt: 6,991 bytes, SHA-256
`1873d09705ed10ddb43f619bbae1ef54f0d12361c4860bb56ad41457a6e7b082`.
The Rust receipt honestly retains two retrieval calls of the same exact page:
the first captured signatures only, the second captured the requested contract.

The integration owner froze the finite API and arithmetic order before original
implementation. No new foreign body or documentation lookup was needed. No
foreign body, worksheet, full dataset or generated Java output enters the
product/build graph. Earlier exposure history remains preserved in predecessor
provenance; this component makes no legal or clean-room assurance.

## Independent arithmetic evidence and remaining boundaries

Selected literal tests come from the separately authored exact-rational receipt
`normal-deviation-independent-vectors-20261019.json`, 55,199 bytes, SHA-256
`eed755e924b408671107da240d747812623c2a821b44b0ed770550280e378b4a`.
Its author read neither this product implementation nor foreign source bodies.
The original worksheet uses integer/Fraction binary64 nearest-even rounding and
an exact midpoint-square square-root search, with 16 dyadic/tie/root controls.
It does not use Rust output or host floating square root as its oracle. The
outside-product worksheet SHA-256 is
`28c605a236df207d14c8816817b89795e4436c255a8cf70878d40e1eaa7be4c3`;
its one bounded process exited zero and stopped. Only a small literal selection
is authored into these tests; no worksheet algorithm or bulk vector import is
used as test code.

The selection distinguishes source-order accumulation in both squared-sum and
sqrt bits, rounded-product-before-square association, underflow, subnormal
variance and correctly rounded roots. It includes ordinary magnitudes, full
capacity, signed zeros, separate square/accumulation overflow and first-error
order. The reassociation witness does not claim to distinguish FMA behavior.
Additional tests exercise the original cap and transactional refusal policies.

Qualification uses only the approved standalone std-only test harness through a
path import. Unoptimized and opt-level=3 executions each pass 15/15 tests, and
rustfmt check passes. The two compiler jobs, two harness executions and two
formatting jobs exited zero and stopped. They used owned hidden processes with
1,200-second limits and retained exact commands, source/executable hashes,
stdout/stderr and process receipts. Shared library exports, Cargo caches,
installed dependencies and settings remain under their existing owners.
Immutable check identities are sealed separately. Root-owned full Cargo
integration, Clippy and independent source review follow this component handoff.

Exact target DoubleStream.sum order and base-half Math.pow implementation
remain unfinished. This deviation ingredient does not compute target amplitude,
normalization factor, optional amplitude adjustment or initial power/frequency.
It does not construct RNG/seed/named/default streams, sampler states or a default
world graph. Legacy, codecs, ranges, volume, biome/terrain/surfaces/caves/aquifers,
structures/features and neighboring chunks remain excluded. No generation-parity
or actual Minecraft-output claim follows from these synthetic tests.
