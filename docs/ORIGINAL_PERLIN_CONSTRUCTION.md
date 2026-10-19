# Original construction from an explicit random owner

`perlin_construction::from_xoroshiro` connects the original word owner to the
original scalar sampler. The caller supplies its existing Xoroshiro128PlusPlus
state and a finite whole-construction core-word budget. No seed expansion,
world/dimension stream selection or default generator change occurs here.

Construction stages the complete random owner. It takes three consecutive double
draws in X/Y/Z order, multiplying each by 256.0 in f64. It then initializes all
256 permutation byte patterns and visits suffixes in ascending index order.
The bounded calls use 256, 255, through 1; the last self-swap still consumes the
qualified provider's bound-one draw. Rejection attempts count against the same
remaining budget as the offset draws and successful shuffle choices.

Success validates the completed parts with the existing sampler, publishes the
staged random owner and reports the exact consumed core-word count. Any failure
preserves both original state words. Shared finite credits and complete rollback
are original failure policies, not guarantees about the reference constructor's
exceptions or arbitrary RandomSource providers. The explicit supplied provider's
separately qualified primitive and rejection rules determine actual draw counts.

`PerlinNoise::parts` returns copies for deterministic state inspection. It does
not expose mutable storage or introduce a save format. The sampler's finite
input, offset, wrapping and float-rounding contracts remain unchanged.

## Finite facts and provenance

Three outside-product records qualify only the required constructor facts in
private reference repository 1414713690 at immutable commit
70d6596173e53d4191e0b815ccc6f1af45bda098:

| Record | Bytes | SHA256 |
| --- | --- | --- |
| seeded-perlin-constructor-facts-70d65961.json | 7432 | 695bba51d2dae7fb20d4a8f530477366353377fafd5f652a21236be538ed9f82 |
| seeded-perlin-default-caller-facts-70d65961.json | 6529 | 96cf15dbd298f3c85a2e9f6d280617a54104259e568af49ea21bec54304c79ef |
| seeded-perlin-hierarchy-fact-70d65961.json | 3452 | 887d62fd45dc0ca97e9cb133295effc8bf382ca88f3e74e482290f7787a46e7c |

Fresh private repository/ref and exact file identities preceded each bounded
rendering. GradientNoise lines 18–40 establish the offset/shuffle order, lines
11–17 establish its default scale, and PerlinNoise lines 15–24 plus its single
class declaration establish the visible ordinary delegation. No provider or
world-stream delegate body was opened. The earlier noise-source admission
ordering deviation remains preserved; these later reads do not repair history.

ROOT authored this original composition from those finite mathematical facts
and existing original owners. A separate specialist derives original literal
fixtures without reading this implementation. No foreign body, asset, archive,
generated registry dataset or reference executable enters the product/build
graph. Existing notices/exposure remain, without legal clean-room, copyrightability
or rights-clearance guarantees.

## Qualification and limits

Independent fixtures must cover complete permutation and offset bits, exact
provider state/draw counts, rejection credits and late failure rollback. Full
checks and source review must qualify the final immutable candidate; earlier
random, scalar and integration passes do not qualify these new edits.

The supplied state is not evidence of the stream that vanilla assigns to any
world seed, dimension, noise key or octave. Positional/string hashing, actual
stream allocation, ordinary octave recipes, density, terrain, biomes, surfaces,
caves, aquifers, structures, features and neighbors remain separate work.
No Java/Minecraft execution or genuine comparison follows from arithmetic tests.
Genuine official saved fixtures and paired generated-chunk comparisons remain
zero; exact world-generation mismatches are still unmeasured.
