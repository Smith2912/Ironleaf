# Original deterministic xoroshiro numeric foundation

This original Rust numeric owner implements a bounded, explicit subset of the
pinned 26.3 random arithmetic. It complements the existing JavaRandom48 owner;
it does not replace that owner, the original column generator, any generator
settings, native startup, protocol or saved-record schema. A seed on the login
wire does not select a particular worldgen random stream.

## Finite reference facts and provenance

The separate fact reader verified private Smith2912/minecraft-server-reference,
numeric repository 1414713690, at 70d6596173e53d4191e0b815ccc6f1af45bda098,
then read exactly three bounded files totaling 9154 bytes: Xoroshiro128PlusPlus,
RandomSupport and XoroshiroRandomSource. Exact blob, byte count, raw SHA256,
line spans, finite prose observations and limits are sealed outside the product
in xoroshiro-facts-70d65961.json, 23817 bytes, SHA256
4e32893d1e4a19b85fe7189159d35169d156db25c76ea2e0a9ec37b04592f519.
The local reference directory is a pinned file snapshot, not a Git checkout;
no local HEAD or clean-worktree claim follows from matching those file bytes.

ROOT authored the Rust implementation from that finite mathematical relay and
existing original ownership conventions. A separate specialist authored literal
tests and finite arithmetic worksheets without reading the foreign bodies.
No foreign source, generated registry dataset, asset, archive or executable is
imported into the active product or build/runtime graph. No reference software
runs to produce these test expectations. Exposure and existing notices remain;
there is no legal clean-room, copyrightability or clearance guarantee.

## Explicit arithmetic contract

State is two unsigned 64-bit patterns in low/high order. Direct construction
normalizes only the all-zero pair to the qualified golden/silver pair. A core
draw uses the original words to produce the wrapping/rotate 17/wrapping result,
then applies the qualified rotate 49, shift 21 and rotate 28 state transition.
No signed overflow or platform-dependent right shift is used.

The supplied signed 64-bit seed is a bit pattern. Mixed seed expansion first
XORs that pattern with the silver word, derives unmixed high by wrapping golden
addition to unmixed low, then independently applies Stafford13 to both words.
This is distinct from constructing a state directly from two core words.

Each long, unbounded int, boolean, float or double consumes exactly one core
word. Int keeps low 32 bits; boolean tests the low bit; float takes high 24 bits
and scales by 2^-24; double takes high 53 bits and scales by 2^-53. The floats are
half-open at 1 and each retained integer is exactly representable in its target
floating type. In particular, double does not inherit JavaRandom48's two-draw
composition. Fork consumes two parent words in order for direct child low/high;
it does not run the 64-bit seed upgrade again.

Bounded int accepts positive signed bounds 1..2147483647, interprets a drawn
low 32-bit pattern unsigned, multiplies by the bound and uses its upper product
word. Samples whose low product word falls below the qualified unsigned
negated-bound remainder are rejected. Bound1 still consumes one full word.

The reference rejection loop has no explicit retry cap. This original API adds
the same caller-supplied finite draw credit and staged rollback policy already
used by JavaRandom48. Invalid bounds and exhausted credits leave both state words
unchanged; success publishes exactly the accepted prefix and reports core-word
draw count. This finite resource policy is not claimed to be a reference failure
contract. The owner never caches spare int/boolean/float bits between calls.

## Qualification and remaining work

Independent tests cover exact output/state literals, zero normalization, signed
patterns and wrapping rotations, seed expansion, primitive bit selection and
draw count, rejection/credit rollback, bound 1 and direct fork ordering. Finite
original arithmetic worksheets and static-source consistency are not official
executed reference outputs. Final immutable tests, lint, build and independent
review must qualify this source; earlier ca7/c985 passes do not qualify it.

Gaussian generation/cache/reset, nondeterministic seed uniquifiers, complete
string hashing, consume-count/skip APIs, external
codec behavior, world/dimension seed routing and the generator's choice of stream
remain unimplemented or unqualified. No random-source framework compatibility is
claimed for those omitted methods. The existing generation algorithm and defaults
remain unchanged, and no constructor is selected on a native or packet path.

The separate original positional_random module now supplies qualified integer
coordinate hashing and explicit factory composition without adding world routing
to this owner. The integrated original noise modules supply explicit-state scalar
sampling, bounded supplied-Xoroshiro permutation construction, ordered layers and
modern supplied-factor pair assembly. See the combined foundations milestone for
their exact policies and independent qualification. World/named stream selection,
parameter recipes, normalization-factor derivation, density, terrain, biomes,
surfaces, caves, aquifers, structures, features and neighbors remain unfinished or
unverified. None follows from this numeric owner's primitive compatibility.

Genuine official saved observations and paired original/vanilla generated-chunk
comparisons remain zero. The separately versioned typed-storage adapter's 51
tests are synthetic; caller packing assertions do not qualify the actual writer.
The first genuine seed 0 normal-Overworld comparison remains the priority. It
requires the specifically approved bounded reference attempt and trustworthy
settings/state/coverage contracts; this numeric component cannot establish 1:1
generation or erase unsupported/uncomparable coverage.
