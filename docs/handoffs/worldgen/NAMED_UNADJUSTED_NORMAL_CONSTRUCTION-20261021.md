# Bounded named octave construction

This original source package composes generated octave names with the existing
unadjusted normalization, positional-factory, Xoroshiro, Perlin and sampler
owners. Its base is `bece5bdf96243f020ce4c7165e95e1a0babbd69d`, which preserves
the tested `2ef06760` sampler integration. The package adds two modules and
their tests, this handoff and exactly two public module exports. Every other
product path and dependency remains unchanged.

## Public finite contract

`named_octave_seed::OctaveIndex::new` admits only `-32..=31`. Its private field
prevents unsupported values. `seed_words` hashes the generated ASCII decimal
label, and `child` XORs corresponding raw factory words before invoking the
existing direct child constructor. There is no public string-hashing API.

The label has at most ten UTF-8 bytes, so original MD5 arithmetic processes one
padded block. Digest output serializes four little-endian 32-bit words. Only
afterward are its first eight and second eight bytes read as two big-endian
64-bit words. These operations must not be conflated with `HashCode.asLong`.

`unadjusted_normal_construction::from_plan_xoroshiro` accepts an immutable
`UnadjustedNormalizationPlan`, an explicit mutable `Xoroshiro128PlusPlus` parent
and mutable `ConstructionCredits`. The Copy credit record has independent
remaining `parent_draws`, `child_draws` and `named_hashes` fields. Its completed
`NormalConstruction` owns the existing sampler and a separate Copy
`ConstructionUsage` with actual successful consumption.

All retained record domains are checked before the whole name budget, then the
four-word parent budget. A fallible Vec reservation is capped at 32 pairs.
The first and second positional factories consume four consecutive parent
words before the retained loop, even for an empty plan. Each retained record
hashes its octave label for the first factory and completes that Perlin before
hashing for the second factory and completing the second Perlin. Original source
slots tag the pairs; retained positions and octave indices do not replace them.
Retained zero amplitudes are still constructed.

Child credits include all actual bounded rejections and the final bound-one
draw. The completed sampler, parent and all three credit fields are staged;
caller state is published only after final sampler construction succeeds.
Every error preserves the complete caller parent and credits. Delegate failures
retain their original error under location/side or sampler wrappers. This
rollback and credit policy is original Rust policy, not Java failure parity.

Domain/refusal precedence is: record/domain admission, name budget, parent
budget, fallible allocation, first/second Perlin construction in retained order,
then the existing final sampler. Defensive record, domain and accounting guards
cannot all be reached through the existing immutable validated plan API. Tests
do not forge private plans or introduce an unsafe test bypass.

## Mathematical inputs, reference study and authorship

The MD5 implementation is original fixed-block arithmetic authored from
RFC 1321 sections 3.1 through 3.5, rather than copied or translated implementation
code. Its 64 integer constants were calculated from the sine definition during
the separately authorized standard-library preparation and fixed in the source.
The RFC reference C implementation was not used as implementation input.
After the arithmetic and tests had been authored, a browser search verifying
the standard test literals also returned surrounding RFC appendix C-code
context. That additional exposure is recorded in the outer source manifest;
no implementation was copied or translated from that returned context.

The readiness report records retained Minecraft26.3 source identity and bounded
facts at private reference commit `70d6596173e53d4191e0b815ccc6f1af45bda098`.
It also records exposure to Guava33.6.0-jre documentation and selected adapter
definitions at upstream commit `de1d87eabff93cb4a7fa8e52df5fc46802c95b17`.
Those upstream sources retain their own Apache license notices; none is copied
into this product. Previous exposure/provenance remains recorded. This is not a
clean-room or legal clearance claim.

The original source readiness report is
`WORLDGEN_NAMED_SEED_READINESS-20261021.json`, SHA256
`524afb0b3801490ccb867848bf4d08dd723a9a8b64635813426db1578072f959`.
Version-specific source and documentation facts specify expected behavior; they
do not establish the actual server dependency binary or JVM provider.

## Fixture provenance and qualification

The one authorized offline preparation generated all 64 supported name digests
with Python standard-library `hashlib`, without a product import, Java or
network. Its output is 3,590 bytes, SHA256
`6e79804d53c4f6965125a00b557a56863f03a44ca502cf071db3ca8612e687a6`.
The retained `ORACLE_RUN.json` is 1,391 bytes, SHA256
`eded9d2443516ee7111b1943055ca163d5bb5d1d02f6aade08d38aafacbc9cfb`;
the invocation exited zero in 0.060 seconds under a 30-second/8-KiB bound.
Tests embed only these originally generated expectations. The five standard
short MD5 literals are separate established algorithm vectors.

Authored tests cover all supported labels, byte order/high bits, factory XOR
and zero-child normalization; sparse slots, zero/underflow amplitudes, first and
second child order, empty-plan parent draws, exact/partial credits, late sampler
rollback and the wrong shared-parent route. Original qualified inverse-derived
Perlin fixtures support explicit bound-one and rejected-word accounting tests.
Delegate-based sample equality verifies composition, not independent Java
numeric equivalence. Allocation-failure injection and transitive stack-peak
measurement are not claimed.

This handoff was authored before any Rust compiler, formatter or test ran for
this package. The separate source manifest and reviewed
check plan must bind the exact commit, source bytes and actual future results.
The current package grants no compiler, reference or release execution by itself.

World stream selection, G1 native collection/binary linkage, actual Java named
seed vectors, density, terrain, biomes, surfaces, caves, aquifers, features,
structures and neighboring-chunk behavior remain unproved or unfinished.
The existing custom generator is preserved. Genuine vanilla chunk pairs remain
zero, and mismatches are unmeasured. No capture, deployment, saved-world or
authentication change is made here.
