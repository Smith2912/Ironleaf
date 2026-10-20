# G2 constructor implementation and test contract

Proposed contract for the existing numeric owner, `01a1558d-c6f4-70d6-a955-fd5638842036`. Implement one bounded `UnadjustedNormalizationPlan` from parameters, deriving the target from its own retained amplitude records. ROOT must freeze the combined baseline, exact API, errors, three paths and checks before implementation. This packet allocates no product edits or compiler slot.

The [26-case matrix](G2_CONSTRUCTOR_CASES-20261020.json) is an original specification, not an executed test receipt. It separates future constructor cases, API compile-fail cases, a source-review invariant and an existing helper-only cancellation witness. Expected literals reuse named qualified-source tests; no constructor, JVM or vanilla comparison was run here.

## Source and evidence pins

The receiving source is private handoff commit `76bf16959fc508d96348ce31a610e6bf6bf968a8`, based on integration `405f4c2c92b8c78ef65086bbf79cde3f457f1f9a`. The numeric owner's separate clean checkpoint is `e69d572b87ef2df8d1b5c5fac9ccecabb67546f8`. A combined reviewed dependency/public-API baseline is still pending. Do not merge these lineages or assume the handoff contains every numeric-owner change. The matrix pins raw byte counts, SHA-256 and Git blobs for the five receiving interfaces and five original test files.

Verified received packets:

| Packet | Immutable source | Bytes | SHA-256 |
| --- | --- | ---: | --- |
| [Constructor facts](20261020/normalization-G1-local-reference-facts-20261020.json) | `76bf16959fc508d96348ce31a610e6bf6bf968a8` | 8132 | `e20e8f855765ee0968847b60144298bfa8ebbb10e2bec93a25460a4164642e39` |
| [Retained JDK stream facts](https://github.com/Smith2912/Ironleaf/blob/d6f9e6215f13c33ccc7f6d81c1ca5135aa65eca4/docs/handoffs/shared/normalization-G1-retained-JDK-stream-facts-20261020.json) | `d6f9e6215f13c33ccc7f6d81c1ca5135aa65eca4` | 7787 | `9fd8d4e9b08fde9151191002f292ef5686885b90910e7c0797469344fc3d6626` |

The [canonical index](../../SERVER_REFERENCE_INDEX.md) and [manifest](../../SERVER_REFERENCE_MANIFEST.json) identify Minecraft 26.3, protocol 777, world version 5023 and Java 25. Existing private reference commit is `70d6596173e53d4191e0b815ccc6f1af45bda098`. Selected NormalNoise path is `reference/26.3/src/net/minecraft/world/level/levelgen/synth/NormalNoise.java`, 17979 bytes, SHA-256 `882fe80e15247ff9b7314212ee3a4b3b93800c3a99f99f8acfb5aad0dba42d1c`; cloud connector bytes were verified during readiness. No reference source is included here.

Numeric owner reports a sealed original proposal of 11431 bytes, SHA-256 `fe7f90e3341129bfdec690c7b05c1fde92a177d132fa3ab1a380e15fdc5d9693`. Its body is not received in this cloud checkout; use the owner's delivered coordination facts without claiming byte verification of that separate seal. Owner-retained `40027d4b…` R05–R07/R09 cover materialization and final square root; obtain their source-free exact identities through ROOT if required for the baseline, rather than rereading those methods.

## Proposed three implementation paths

| Path | Change | Owner |
| --- | --- | --- |
| `crates/ironleaf-world/src/unadjusted_normalization.rs` | New original fixed-storage composition and bounded metadata API; module compile-fail examples exclude mode arguments | Existing numeric owner after ROOT freeze |
| `crates/ironleaf-world/tests/unadjusted_normalization.rs` | Public API regression cases from the matrix; no duplicate helper implementation | Same owner after ROOT freeze |
| `crates/ironleaf-world/src/lib.rs` | Minimal module export only | Same owner after ROOT freeze |

The first two paths are proposed new files; `lib.rs` already exists. No changes to the five helper modules, Cargo files, gameplay, save handling, exporter or comparator are part of this package. Exact identifiers below are proposed, not existing public APIs.

## Supported parameters and exclusions

Proposed entry point: `UnadjustedNormalizationPlan::from_bounded_parameters(initial_amplitude: f64, base_octave: i32, original_count: usize, modifiers: &[f64]) -> Result<Self, UnadjustedNormalizationError>`.

Accept exactly the existing bounded parameter domain: finite initial amplitude, base octave -32 through 0, count 0 through 32, and either empty modifiers or exactly count modifiers. Retain each existing finite modifier/product check. Empty modifiers mean the existing unit-modifier default. Each zero modifier, including negative zero, omits its original slot; a nonzero modifier whose product is zero still retains a record. Original source indices, octave indices and signed stored amplitudes remain unchanged.

This is the fixed unadjusted numeric branch corresponding to DISABLED octave pre-adjustment. DISABLED here does not mean skipping the factor computation. There is no mode selector, caller target, caller factor, supplied amplitude list, supplied deviation, mutable destination or arbitrary external plan parameter. Reject LEGACY and adjusted-modern requests at the API boundary: future compile-fail doctests pass an extra fifth mode argument to the four-argument entry point. Do not invent a runtime `UnsupportedMode` error or a new dispatcher for these documentation cases.

Legacy adjustment, optional half-power amplitude normalization, range conversion, sampler pairs, RNG/seed/name routing, settings selection, density and terrain integration remain excluded. Valid retained adjustments in cases G2-02/G2-06 mean existing per-slot amplitude modifiers, not the excluded half-power recipe. Their success cannot establish adjusted-modern or legacy support.

## Construction and publication

1. Call unchanged `from_bounded_base_octave` and fully complete its `AmplitudePlan`. Never interleave deviation arithmetic with partial plan admission.
2. Visit retained indices 0 through `record_count - 1` exactly once to materialize fixed-capacity signed amplitude and magnitude buffers. Use `record(i)` and explicitly return proposed `MissingRecord { retained_index: i }` if it unexpectedly returns None. Never skip, default or unwrap a missing record. Map absolute value after preserving each signed amplitude; omit no retained zero. Derive no values from unused buffer slots.
3. Call unchanged `CompensatedSum::from_values` on the exact retained magnitude prefix. Keep its completed diagnostic fields, including nonfinite intermediate/final arithmetic outcomes. Do not sort, pairwise-reduce, accumulate in f32, replace compensation with an exact real sum, or pre-reject its nonfinite result.
4. Call unchanged `DeviationEstimate::from_amplitudes` on the same retained signed amplitude prefix, preserving order and count.
5. Call unchanged `SuppliedTargetFactor::from_estimate` using that completed estimate and the actual `CompensatedSum::value()`. This internal reuse of a supplied-target helper is valid composition; a caller-supplied target would violate the contract.
6. Publish only a completed owned result containing the original plan, target diagnostics, deviation estimate and factor result. Expose read-only getters; require no heap storage, global cache or retained caller borrow. A refused call cannot alter caller modifier bits or any earlier completed plan.

The buffers have capacity 32, matching all three existing caps; the numeric owner should freeze a source-level cap consistency check. Existing immutable `AmplitudePlan` construction makes `MissingRecord` unreachable through valid public inputs. G2-25 is a source-review obligation, not permission to add malformed-plan injection or expose private fields solely for a test.

## Error precedence and index semantics

Proposed outer variants are `Parameters(ParameterPlanError)`, `MissingRecord { retained_index }`, `Target(CompensatedSumError)`, `Deviation(DeviationError)` and `Factor(FactorError)`. Preserve nested variants and values verbatim. ROOT/numeric must acknowledge these wrapper names and ordering before edits.

Within parameter construction the existing order is base range; finite initial frequency (proved by the bounded base, not caller supplied); finite initial amplitude; count cap; modifier length; octave-index overflow; then each original slot's finite modifier, finite modified amplitude and frequency-advance checks in source order. Base bounds/count make index/frequency overflow unreachable through this entry point. Keep delegation instead of manufacturing new validation paths.

After complete plan admission and invariant checks, error phases are target, then deviation, then factor. Thus an invalid later modifier wins over arithmetic on an earlier retained record. A successful target reduction that produces infinity is diagnostic output: if deviation subsequently refuses a squared layer, return the deviation error before ever calling the factor helper. Do not hoist the factor's finite-target admission into target construction.

Parameter errors use original source-slot indices. Target and deviation helpers enumerate the retained prefix: their existing field named `source_index` or `index` means retained position at this composition boundary. In G2-19, retained index 0 corresponds to original source index 1; return nested `NonFiniteSquare { source_index: 0 }` unchanged. Any diagnostic mapping to original slots must be a separate explicit getter, not a relabeling of the nested error.

Factor admission remains finite target first, even for zero deviation, then positive-zero factor for zero deviation, otherwise existing arithmetic and finite-factor admission. Some helper error variants may be unreachable for valid bounded constructor inputs; do not invent parameter vectors to claim they were exercised through the constructor.

## Case matrix and expected outcomes

Each JSON row provides exact inputs, expected result/error, basis and unproved fields. Strings encode floating values without lossy JSON numeric conversion. At least these independent dimensions must survive implementation review:

- Empty plans; all omitted plans; 32 retained slots; both admitted base endpoints and count overflow.
- Omitted positive/negative-zero modifiers versus retained signed-zero products and underflowed products.
- Negative amplitudes/modifiers, unit defaults and valid sparse modifier adjustments.
- Positive rounding-sensitive sum G2-07 and its signed-amplitude counterpart G2-08. Magnitudes must be formed before reduction. Genuine signed cancellation cannot occur among target magnitudes; G2-26 retains the established signed cancellation vector as a helper-only witness.
- Parameter/error precedence, original versus retained indices, target diagnostics before deviation failure, and failure atomicity.
- Compile-time exclusion of legacy/adjusted modes and explicit missing-record invariant handling.

Exact existing nonzero bit expectations are taken from the pinned original tests, including unit deviation/factor, the [1,2,3] deviation, and the compensated [1,2^-53,2^-53] target. Do not calculate expected values with the new constructor or rerun its formulas in the test. A compound factor for target 6 is unproved; existing supplied-target 1/10 literals are not substitutes. Source-inferred results that lack a separately qualified literal are explicitly marked, and must not become bit assertions until accepted independent evidence exists. NaN payloads and universal platform reproducibility are unproved.

Future checks need ROOT's compiler allocation and an acknowledged offline dependency route. Preserve all existing tests/security checks; no new dependency or relaxed check is proposed. ROOT’s latest allocation keeps the two global Rust slots with qualifier Windows and the existing cloud survival owner, whose slot was reassigned from C3d to controlled-actions follow-up. This documentation assignment uses zero compiler slots.

## G1 facts and the next bounded study

Constructor facts identify same-list target derivation through stream, absolute-amplitude mapping and DoubleStream.sum before factor calculation. The JDK packet establishes default Collection stream false-mode, source-stage mode retention/selection and the selected sequential supplier/accumulator flow. It preserves the original zero-match selector failure. These facts do not establish the actual concrete constructor traversal.

Four links remain open: (1) actual immutable collection dispatch, including cardinality-dependent spliterator/encounter behavior; (2) ReferencePipeline.Head construction/inheritance bridge; (3) mapToDouble/wrapSink forwarding and mode effects; (4) actual terminal flags, traversal/cancellation selection and sink-get completion. Prepared-source to executed-binary linkage is separately open. G1 remains open even if this original composition's unit cases pass.

The next smallest proposed study is one source-free dispatch receipt from the existing Linux owner under ROOT's bounded allocation: bind the actual retained collection implementation and its stream/spliterator dispatch for empty/single/multiple retained records, or report the precise missing material. The earlier Guava source paths were absent; do not assume the default or launch another broad source search/decompiler/parser. If concrete collection material is unavailable, ROOT may separately allocate only the retained JDK `java.base/java/util/stream/ReferencePipeline.java` Head constructor-to-super bridge, preserving exact archive/entry/span hashes and a finite display budget. This document grants neither study. No duplicate NormalNoise materialization, sum or Collectors read is requested.

## Route from the constructor to normal Overworld generation

The constructor is one prerequisite. Source inspection at the pinned handoff shows the actual ResourceYard path calls `host()` and builds FlatSpec. `ironleaf-world/src/generation.rs` is a custom random-column prototype, and its `ironleaf-integration/src/generation.rs` adapters do not select vanilla generation. `ironleaf-host/src/candidate_chunk.rs` accepts an air/fill mapping, writes fixed biome 0 and shares heightmaps under an air/solid model. Those are separate integration constraints.

After constructor qualification, the smallest engineering sequence is: freeze an effective seed/dimension/settings/registry identity and named RNG routing; qualify noise sampler construction and required normalization modes; implement a coherent density/climate/biome and terrain-output slice; add the required surface/cave/aquifer/ore/feature/structure stages with explicit generation status and neighbor dependencies; stage its complete output through the existing absent-record/capacity admission contracts; then separately adapt gameplay projection for real state/biome/heightmap metadata. This is an engineering dependency proposal, not an established vanilla stage-order specification. It requires separate evidence and allocations.

An immediate independent documentation deliverable after this contract is frozen could specify that output/identity boundary and map the current two-state host assumptions. No host edits are allocated here. Preserve the existing candidate exporter and strict comparison identity gates: flat yard/random columns cannot be stamped `minecraft:noise`. Existing partial snapshots do not measure biomes; full matrix admission requires complete qualified domains. Genuine fixtures and paired comparisons remain 0/0; mismatch count is unmeasured. V5 is consumed and V6 remains source-only pending its separate approvals. ROOT retains deployment and save custody.

## Freeze acknowledgments still required

Numeric owner: acknowledge the exact three paths, fixed four-argument API, exclusions, cap consistency, missing-record handling, stage errors, retained-index semantics and matrix expectations; deliver independent compound literals only where needed. ROOT: identify and review the exact combined dependency/public-API baseline, freeze ownership/checks, and allocate a compiler slot when available. The cloud coordinator owns only these two contract files. Until those acknowledgments, this packet is reviewable proposal evidence, not implementation authority or G1 closure.
