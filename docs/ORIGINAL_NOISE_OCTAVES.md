# Original explicit Perlin layer accumulation

This milestone adds bounded ordered accumulation over the existing original
scalar Perlin sampler. It does not construct a release octave recipe or choose
seeds, random streams, default weights, density functions or terrain. Genuine
vanilla observations and paired generated-chunk comparisons remain **zero**.

## API and original boundaries

`PerlinLayer::new(noise, frequency: f64, amplitude: f32)` checks that frequency is
finite first, then amplitude. Finite negative values, underflowed coefficients
and both signed zeros are admitted and retained. Coefficients are private;
`coefficients()` returns a copied pair.

`NoiseOctaves::from_layers(&[PerlinLayer])` checks the original cap of 64 layers
before copying. Fixed owned storage has no heap allocation. It preserves every
supplied layer, including zero amplitudes. An empty stack is valid. `layer_count`
and bounded `layer_coefficients(index)` expose copied metadata only. The cap is
an original resource policy, not a vanilla octave maximum.

`append_scaled(&mut self, source, frequency, amplitude)` checks:

1. Argument frequency, then amplitude, including an empty source.
2. Combined layer count, before computing products.
3. Source layers in order: stored frequency times argument frequency in f64,
   then stored amplitude times argument amplitude in f32. Each product must be
   finite; errors identify the source layer index.

All source layers are staged before receiver mutation. Any refusal preserves
the receiver completely. Successful append keeps source order and sampler state.
Underflow and signed zeros are preserved; repeated rescalings retain their
individual rounding history. Scales must not be regrouped across appends.

`sample([f64;3])` and `sample_xz(f64,f64)` check original input coordinates before
the layer loop, including empty and zero-amplitude stacks. Each coordinate must
be finite and have absolute value at most 2^40. Admission follows X/Y/Z order,
checking finiteness before the bound at each coordinate; planar input is X/0/Z.
These are explicit original admission/error policies.

Each layer multiplies coordinates by its stored f64 frequency and delegates
validation and sampling to the admitted Perlin API. A layer error preserves its
stack index and underlying `NoiseError`. Explicit zero amplitudes still validate
and sample. The planar method delegates to Perlin `sample_xz`, retaining both
wrapping stages, the X/Z mapping and the injected Y offset.

The total starts at positive f32 zero. Each layer computes a separate f32
amplitude product, checks it for finiteness, then computes/checks the next f32
sum. Errors distinguish nonfinite contributions from nonfinite accumulated sums,
with the failing layer index. No FMA, reassociation, normalization, automatic
frequency progression, compensation or zero-amplitude skip is used. Starting at
positive zero does not promise a final negative-zero sample.

Sampling is stateless; no partial result or caller mutation escapes an error.
The finite-output restriction is an original policy; arbitrary Java providers
and nonfinite behavior are not claimed compatible. Private populated-layer
invariants are guarded with an explicit error instead of invented missing noise.

## Admitted finite facts

Reference only: private `Smith2912/minecraft-server-reference`, repository ID
1414713690, commit `70d6596173e53d4191e0b815ccc6f1af45bda098`.
Only `reference/26.3/src/net/minecraft/world/level/levelgen/synth/NoiseStack.java`
was interpreted for this milestone: 7,009 bytes, blob SHA-1
`420646be2dec92773aed16fb771ba7def85783e6`, raw SHA-256
`b46103fc2b61439e65dbd8a91c322d4044da4c31005c55fda940b600a41162f0`.
Fresh private identity/ref and exact local blob/size/hash checks preceded the
recorded narrower scope and body interpretation. The earlier two-file metadata
proposal was retained; BlendedNoise and other candidate bodies were not read.

| Lines | Finite fact used |
| --- | --- |
| 12–16, 91–93 | Ordered layers store a Noise object, double frequency and float amplitude. |
| 41–54, 175–188 | 3D scalar loop starts at float zero, scales coordinates in double and accumulates float products in order. |
| 57–70 | 2D scalar loop delegates to each noise's 2D API with double-scaled arguments. |
| 41–69 | Empty arrays return positive zero; zero amplitudes do not bypass the layer call. No scalar normalization occurs. |
| 101–104 | Builder add appends supplied coefficients without constructing an octave recipe. |
| 106–117 | Builder addStack flattens in order, multiplying stored double frequencies and float amplitudes before append. |
| 119–129 | Exact-class specializations exist; this milestone supports the already admitted original Perlin sampler only. |

Interval/range operations at lines 15–28 and volume delegation at lines 73–84
and 191–203 remain unqualified. No delegated class was opened to fill those gaps.
No seed allocation, PRNG selection or normal octave recipe follows from this
class. Those routes remain separate work.

The outside-product `noise-octaves-scope-v2.json` and
`noise-octaves-finite-facts-v1.json` retain admission and fact/API review evidence.
The latter is 7,072 bytes, SHA-256
`48ae48687e25c2f640b166b68993e208d3055d225aeb10e82791a678b56cd9e8`.
The integration owner and independent finite-fact reviewer approved the scalar
contract and the explicit original precedence policies before implementation.

No foreign source body, generated registry/world data or implementation was
imported into the product or build graph. The existing original Perlin sampling
arithmetic is retained. The frozen component used standalone imports; this
combined candidate tests the public world-crate modules. Its public exports and
shared provenance are owned and reviewed by the integration owner.

## Evidence and exclusions

Authored tests cover insertion order, cancellation, signed-zero coefficients,
subnormal and normal-magnitude FMA discriminators, double coordinate scaling,
planar delegation, capacity, error precedence, repeated stored rescaling and
complete append rollback after later failure. One bounded offline original
Python worksheet supplies explicit arithmetic and overflow witnesses. A separate
analyst derived additional literal fixtures without reading this implementation.
These are synthetic numeric tests, not Java or Minecraft output comparisons.

The independent analytic receipt is 12,713 bytes, SHA-256
`1ecb57328bc0142363264a20349e3f709521f27ff49b467e6ad3e8bfed432597`.
The stack FMA fixtures discriminate its separate weighting/addition; they do not
qualify fused operations inside the underlying sampler.

Generic providers, interval/range semantics, optimized volume accumulation,
derivatives, smear, RNG/seed routing, release octave recipes, normal-noise
composition, density/biome/surface/cave/aquifer stages, structures, features and
neighbor-generation dependencies remain excluded. No default generator changed.
