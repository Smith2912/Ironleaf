# Existing unadjusted normal sampler integration

This isolated successor of `727c45381a9130788d44772f0947ba94097757d4`
restores the existing original derived-target normalization and supplied-state
sampler into the current world crate. It adds their two module exports. No
arithmetic, dependency, generator setting or playable generation policy changes.

## Original code and ownership

The normalization source and its 22 tests were implemented by the existing numeric
owner in `61442015ab83d82e3a34df51364a4e9ebee38459`. The sampler source and its
16 tests were implemented in `958b004fdb7f1b0c26d972007cab38b0e1d13e6c`.
The four restored files use their exact original Git blobs, also retained by
`088e00c1ffae54a1e4e2438c65c90545cb69be08` and
`361e051a3e1d8149776323a57e6c950b9fe4093c`:

| Path under `crates/ironleaf-world/` | Original Git blob |
| --- | --- |
| `src/unadjusted_normalization.rs` | `6c6c8aabf640eeef7f61bc8d91d78674ced47ce5` |
| `tests/unadjusted_normalization.rs` | `fec9821a83ff0a372c006eeeb2d1c53d5a62acfb` |
| `src/unadjusted_normal_sampler.rs` | `c229de45f775547d5bcd605f1b8b7debeb4652ae` |
| `tests/unadjusted_normal_sampler.rs` | `97468f1b623fbf13698128054adf315ebf3e07e2` |

All twelve supporting numeric/noise modules have identical Git blobs in this
base, qualified `bcaa2262d0f532fc833557f0162990be2cc2c796`, and `088e00c1`.
The previous implementations and qualification receipts remain preserved.

## Integrated contract

`UnadjustedNormalizationPlan::from_bounded_parameters` derives its target from
its own retained amplitude records through the existing compensated sum,
deviation and factor owners. Its unadjusted domain retains the original base
octave range `-32..=0` and maximum of 32 original slots.

`UnadjustedNormalSampler::from_plan` checks the exact retained pair count and
original source-slot order before capped, fallible temporary allocation. It
delegates to the existing normal sampler and preserves operation order, float
casts, layer order and errors. Supplied Perlin states retain caller provenance;
their tags certify ordering only. The existing tests and two normalization
compile-fail API contracts are reused without modification.

## Reference and qualification boundary

The reference-first index and manifest were read before review. The retained
26.3/protocol 777/data 5023 `NormalNoise.java` identity is 17,979 bytes, SHA256
`882fe80e15247ff9b7314212ee3a4b3b93800c3a99f99f8acfb5aad0dba42d1c`.
Bounded lines 183–201 and 349–357 reaffirm two positional factories before
iteration and separate named child providers for each octave's Perlin pair.
This integration does not implement those named-provider constructors.

Concrete G1 collection/stream and binary linkage, named MD5/ASCII/digest-word
contracts, world stream selection, density, terrain, biomes, surfaces, caves,
aquifers, features, structures and actual native generation remain unfinished.
The custom column generator and `d9391f05` admitted-export package are preserved.
No reference source, archive, registry dataset or foreign implementation is
included in this change.

The source commit containing this document is prepared before new checks.
Historical component passes do not qualify this successor. Its exact commit,
source pins, approved bounded check plan, results and independent review belong
in the separate local qualification record. No compiler or formatter had run
for this successor when this handoff was authored.

Genuine vanilla fixture pairs remain zero and mismatches remain unmeasured.
This is a finite noise integration milestone, with no terrain or vanilla parity
claim. Capture custody, publication, deployment and saved worlds stay with the
existing owners.
