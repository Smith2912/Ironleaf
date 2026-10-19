# Original scalar Perlin foundation

This milestone implements one explicit-state scalar sampler. It does not select
a seed, PRNG, octave stack, density graph or terrain pipeline. The current
original column generator and gameplay world remain separate. Genuine vanilla
chunk comparisons remain **zero**; numerical regression vectors are synthetic.

## Contract

`PerlinNoise::from_parts([u8; 256], [f64; 3])` validates a permutation bijection
and finite offsets in `[0, 256)`. Negative-zero offsets are rejected by explicit
original policy. This restriction is not a claim about every possible
`RandomSource` provider. Negative-zero coordinates are accepted.

`sample([f64; 3]) -> Result<f32, NoiseError>` and
`sample_xz(f64, f64) -> Result<f32, NoiseError>` validate the original inputs
before wrapping: each coordinate must be finite and have absolute value at most
2^40. This is an original bounded interface, not a reproduction of arbitrary
Java narrowing/NaN/saturation behavior. Construction and sampling allocate no
heap memory, mutate no caller state and consume no random draws.

Normal debug-disabled wrapping has period 2^25. Its fast interval includes the
negative threshold and excludes the positive threshold, with threshold equal to
the f64 immediately below 2^24. Outside that interval the operation is
`v - floor(v / 2^25 + 0.5) * 2^25`, with separate f64 operations. After wrapping,
offset addition, floor and subtraction occur in f64. Each resulting fraction is
cast separately to f32. The admitted inputs and offsets keep integer floors
within i32; behavior outside this domain is refused.

All gradient products, including zero terms, use f32. Their additions group X
and Y before Z. Smoothing preserves each f32 multiplication/addition, and
trilinear interpolation blends X, then Y, then Z. No explicit FMA or reassociated
polynomial is used. Keep normal Rust floating-point semantics; enabling relaxed
floating-point transformations would invalidate this contract.

The 2D entry point maps its second argument to Z, applies an initial wrap to X
and Z, then invokes the scalar 3D path, which wraps again. Input Y is zero but
the injected Y offset remains active.

Errors distinguish duplicate permutation entries, invalid or negative-zero
offsets, nonfinite coordinates and the coordinate bound. Sampling is stateless.

## Finite reference facts and exposure

Reference only: private `Smith2912/minecraft-server-reference`, repository ID
1414713690, commit `70d6596173e53d4191e0b815ccc6f1af45bda098`.
No foreign implementation, source body, assets, registry data or generated world
fixtures were imported into the product/build graph. The implementation is
original Rust authored against the finite facts below.

| Reference path under `reference/26.3/src/net/minecraft/` | Relevant lines | Blob SHA-1 | Raw SHA-256 |
| --- | --- | --- | --- |
| `world/level/levelgen/synth/GradientNoise.java` | 8–10, 18–24, 42–56, 64–66 | `b2424fb4b983d0b5dbd61ca09040f0a608efa122` | `6c5f5d2206e0b3873df1340bfec45976bef055baf56187a4ad5ab6079bae8a2e` |
| `world/level/levelgen/synth/PerlinNoise.java` | 25–41, 58–77 | `3ad7e73b288f4f3e4ee1d4592a13c79f6cb927e0` | `32f898c412b407c44d1256f6c3e2f5e1d421974a0e4ee8f912bf502275472943` |
| `util/Mth.java` | 68–70, 576–585, 608–610 | `796921f1122e47d2327a34f973c305b3a87576dc` | `9fb5c751e4e199208b9e235f5a5c96886e757110cbdb1b644b6005d9a2e3a77c` |

The exact 16 gradient coefficient triples were frozen with explicit hash indices;
the first 12 entries enumerate signed XY, XZ and YZ pairs in that order. The last
four are `(1,1,0)`, `(0,-1,1)`, `(-1,1,0)`, `(0,-1,-1)`. Permutation lookup masks
indices to their low eight bits and returns unsigned bytes. Corner hashing
composes permutation lookups in X/Y/Z order. The implementation does not infer a
different historical gradient table.

Source-admission deviation is retained: initial bounded local body reads of
GradientNoise, Noise, PerlinNoise and SmearedPerlinNoise, and selected Mth helper
snippets, occurred before the fresh private identity/ref preflight. Subsequent
blob/size/raw-hash checks matched the pinned immutable tree. The corrective
GradientNoise line-8 reread followed fresh repository/ref and blob/hash checks.
This does not retroactively correct the original ordering.

Outside-product evidence in the worker's `evidence/` directory preserves the
original admission and fact records. The owner approved
`perlin-finite-facts-v2.json`, 9,058 bytes, SHA-256
`e44ca15e7ec0ba11afdd8f4b9ad0e972fdd6634a0b6ef8024cc97e6cab6e434f`.
The earlier record remains unchanged. Negative-zero provider reachability wording
is narrowed here to the explicit original admission policy.
The additive `perlin-finite-facts-v3.json` restores the explicit hash-low-four-bit
mapping from retained v1 P04 and GradientNoise lines 50–52, without another source
read. The implementation masks the unsigned hash with 15 before gradient choice.

## Evidence and exclusions

Tests use injected authored permutations/offsets, exact dyadic checks and an
independent offline Python f32 arithmetic worksheet. They check finite arithmetic
and error policy; they are not Java runtime or Minecraft output observations.
There are 28 worksheet bit vectors plus four exact rational and two staged-f32
fixtures supplied by an independent analyst who did not read this implementation
or its tests. The independent sealed receipt is 44,281 bytes, SHA-256
`9da08795e2f822ca59b7bac320fe98852465e87dc0c66f0afc24f1e6904a04df`.
The staged-f32 fixtures distinguish rounding only once after coordinate casts;
they do not distinguish fused lerps. Optimized-build checks are separate evidence.
The component was first tested through a standalone `#[path]` import. This
combined candidate exports the public module and tests it through
`ironleaf_world::perlin_noise`; its shared export and provenance integration are
owned and reviewed separately from the frozen worker component.

Derivative evaluation, optimized volume accumulation and its different rounding
grouping, smeared noise, debug Farlands, RNG routing, seed allocation, octaves,
density interpolation, biomes, surfaces, caves, aquifers, structures, features
and neighboring chunk generation remain excluded. No default generator changes,
release fixture qualification or world-generation parity follow from this work.
