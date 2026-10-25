# Native caves shared input context

Corrected source preparation from accepted `36afa14e0f3f02b0cbf4b9b1d345022ec6a75162`,
tree `0c052d1b5c52c159000ad1f42276e5d1c6081195`. Sole Worldgen owner:
`01a1564f-ac4e-74b2-81b5-a62361bb9da4`; ROOT owns integration and resources.
Branch `codex/normal-native-caves-shared-context-20261025`, isolated worktree
`normal-native-caves-shared-context-candidate`. Seven paths, six Rust, three new
files; accepted worktrees and all other owners' files remain intact.

Implemented source joins the accepted native Sloped/Planar/Base3D and Cavern
components through one closed, ordered input context. `surface_input()` returns
the first accepted Sloped fill output; `selector_input()` returns a copy of that
same cache; `cavern_density()` feeds its third cache copy into the existing nine
Cavern operator passes. This is **input integration only**. It does not evaluate
the surface minimum, entrances, underground subtractions, range choice, slides,
final density or actual block generation. It does not activate a default path.

The direct correction parent is `073620972d29434c7410e2f097a0c7b3fcc52828`.
The frozen source/control review
`NORMAL_NATIVE_CAVES_SHARED_CONTEXT_SOURCE_REVIEW-20261025.json` (9,624 bytes,
SHA256 `0f79fbfc4ab102413a02839d0d7a46aaf10ecf0319f61fbe3914972a21d40d7d`)
identified S1 upper-versus-observed accounting, S2 redundant private metadata,
S3 the new phase assertion and C1 import ordering. This child addresses only
those findings. The raw source, controls, census and finding packet remain
frozen; successor execution controls use new versioned paths. No result from
the raw candidate is relabeled as a passing execution.

The source gate is deliberately separate from execution: formatting, compiler,
Clippy, debug tests, optimized tests, actual sizeof values and independent source
review are **not run** in this source-preparation assignment. No Java/reference,
VM, server, capture, provider, save, publication or deployment action occurred.

## Source and reference authority

The exact outer proposal is
`NORMAL_NATIVE_CAVES_SHARED_CONTEXT_PROPOSAL-20261025.json`, 24,132 bytes,
SHA256 `bac0e260e557f95134961d38364449fa351c14c3deea694f185c18306e589201`.
Design PASS0 is
`NORMAL_NATIVE_CAVES_SHARED_CONTEXT_DESIGN_REVIEW-20261025.json`, 9,886 bytes,
SHA256 `9d5e02f905b6ef1ed755fd25203a7b1d9bc701fbf516049759b04b04a60e916b`.
Read the retained server reference index and manifest first. Reference facts are
bound to `NORMAL_NATIVE_SHARED_CAVES_CONSUMER_FACTS-20261025.json`, 8,134 bytes,
SHA256 `18eb100244a1fb8b24d8c7d0d139932f64c8378ddf18d1736a0823a386f80fd6`.
These private coordination files are evidence locators, not product dependencies.

The retained Java 26.3/protocol777 source shows three explicit Sloped edges in
the generic **unpruned** caves graph: surface-left, selector, underground Cavern.
The selected chunk-fill path makes one final-density volume request through one
retained context. Local generic cave children share their volume; the cache
retains one last volume, evaluates on MISS and always copies to the caller.
Compiler interval/constant pruning may remove edges. Optimized survival and the
upstream final-root-to-MAIN geometry are **unproved**. This fixed cold one-round
facade is a qualification envelope, not a universal compiled-graph trace or a
claim about all prewarming, side queries or post-close context lifetime.

Original Ironleaf Rust only. This component reuses accepted original product
code; it adds no reference source bodies, server implementation, registry data,
assets, JAR or build/runtime reference dependency. Prior reference exposure and
provenance remain recorded; no legal clean-room claim is made.

## Handoff and existing behavior

Sloped validates the successful first fill's exact metadata/work/length and
canonical provenance before consuming anything. Its final operator already
proved finiteness; handoff adds no N-value scan. The old engine, including its
actual `Vec` allocation, retained CanonicalSource and frame, moves into a sealed
provider. Its first report is frozen in the moved engine's work field. Pointer
identity is checked internally. The first output is returned directly, never
discarded. Handoff has zero vector allocations, zero float copies and zero
redraw/state/table clones. Two new provider reads make two owned cache copies;
the consumed legacy public carrier never receives a third call.

Cold remains owned during the fallible first fill and prepare validation, so its
failure ledger survives. Only after those checks does an infallible move publish
Warm. The temporary Cold(None) slot cannot escape that transition; fixed source
seed/position/binding metadata remains available even in that internal state.
Every error poisons the outer context; terminal calls perform no further work.
Already returned outputs are independent owned values.

Cavern Source/Input/Engine/clamp remain module-private. Only its closed bridge
constructs the private const-generic shared profile. The existing public path
selects the default false profile: two requests, 90,100 layers, 55 vectors,
65,880 float bytes and the unchanged resident guard. No public flags or generic
Source/Engine access were added. Its stored source fields are unchanged. The
leaf bookkeeping branch is extracted into one borrowed-counter helper: increment
attempt and failure bounds before call, validate the same exact leaf work, then
accumulate successful fields/HIT and clear failure bounds. Both sources use the
same accepted zero-credit owner leaf helper. All nine density pass bodies and
clamp math remain single definitions.

## Finite work and memory census

N=1,225, N bytes=4,900. Fixed MAIN5x49x5, steps4/8/4, existing Y-fast indexing.
The first Sloped fill uses at most 50,900 native layer points (1,900 Planar +49,000 Base).
One Cavern Layer/Cheese pair costs 19,600. Whole round: at most **70,500** layers.
Cavern-stage fresh work is exactly 19,600; the actual whole layer count is the
retained Sloped report plus19,600, bounded by70,500. Dependency and fresh work
are not summed twice. Conditional Planar scratch/sample work can make actual
counts smaller than the accepted upper bounds. Frozen legacy work stays one request/MISS1/HIT0/copyN;
shared work adds HIT2/copy2N. Native cache total is lookup3/MISS1/HIT2/copy3N.

Sloped7N math +3N copies =10N; Cavern9N operators +2N leaf copies=11N;
whole21N=**25,725** semantic values. The vector bound is retained fields/caches43
+Sloped outputs3 +leaf outputs2 +Cavern root/work3 =**51**. Actual first legacy
fill attempts are <=44 and include SurfaceLeft. Exactly seven additional vector
attempts follow, so the actual whole count is legacy attempts+7 <=51. Neither
handoff nor completion requires optional work to consume its entire bound.
Three external outputs (Sloped,Sloped,Cavern) total3N; the Cavern Sloped cache
copy is internal and charged. There is no extra Sloped-to-work copy.

Existing peak40,100/cold36,608 remain charged. After three Sloped outputs,
15,600 Planar residual +4,900 cache +14,700 outputs=35,200 <=40,100.
Conservative Cavern liveness40,100+4Nbytes+1,280 coefficient scratch=60,980;
charged float bound stays65,880, with4,900 explicit slack. No early refund.

Actual sizeof expressions derive metadata H from accepted Cavern H minus its
embedded bound, plus the new public bound, two external Sloped handles, pending
shared-provider handoff value and borrowed leaf-counter handle. The new bound
already embeds bridge/Cold-Warm/source/header; they are not added a second time.
All other prior conservative metadata terms remain. H<=32,768 is enforced.
R=existing owner+H+max(cold36,608,float65,880). Owner profile is obtained from
the accepted memory plan (production654,304; cfg(test)654,360); no new owner
constant/exemption is introduced. New context hard guard is owner+32,768+65,880;
existing Cavern resident guard752,952 remains unchanged. Exact H/R values await
admitted execution; source expressions and guards are not measured values.

Twelve full-round caps are checked before canonical binding: consumers3,
external values3N, lookups3, fills1, copied values3N, Cavern fills1, layers70,500,
semantic25,725, vectors51, float65,880, actualH and actualR. Each minimum equals
its hard maximum. The complete round is reserved before first sampling; attempts,
completion, dependency/fresh work and errors are distinct counters.

## New verification source

Exactly two new private and two integration cases, intended in debug and
optimized profiles (four unique/eight executions); 20 old library cases filtered.
No accepted old test namespace rerun is proposed.

Private fixtures total36/profile: two successes +baseline1 +24 cap variants
(12xzero/one-less) +eight order/source/identity/length faults +terminal1. Only12
Fake controller constructors (cap rejections precede Source construction), zero
canonical owner/real Perlin. At most132,300 returned values and926,100 modeled
semantic values. Fake buffers are a separate private associated type and cannot
manufacture canonical providers or exercise copied density math. Trace is a
fixed64x8=512 bytes embedded once in Fake. The controller retains compact call
counters instead of a permanently blank full input report; Fake retains only
scalar modeled counters and shared-copy work, constructing reports on demand.
Fixture metadata charges Controller<Fake>, three buffer handles, two full work
snapshots and one temporary source report; its actual sizeof guard remains8,192.
No extra trace term is added. Auxiliary upper
65,880+32,768+9,800+8,192=116,640 <131,072. Baseline controller drops before fault
fixtures; first snapshot leaves scope before later stages. The successful helper
retains one named terminal snapshot plus a comparison temporary: it verifies the
complete expected post-error work with only attempted_calls incremented, then
verifies full snapshot equality on subsequent terminal calls. No custody or
terminal assertion is removed; no compiler stack reuse is assumed.

Canonical first case: seeds0,-42,i64MIN x positions(-1,-1),(0,0), six shared
contexts. After each shared provider drops, reuse the **same warm owner** for two
old Sloped fills and two old Cavern fills. Compare exact bits/metadata; verify
both old third calls refuse without new samples and subsequent calls freeze.
No expected state/noise/table/Perlin constructor and no duplicated math oracle.
The fourth owner supplies two actual shared contexts for scope/terminal/prior
output custody. Four owners total; Normal Perlin upper5,888, Base160/profile.
Twenty native Sloped field contexts and20 Layer/Cheese sets:
8x70,500 +6x90,100 +6x50,900=**1,410,000** layer upper/profile,
at most2,820,000 across both profiles. First case upper1,269,000 +second141,000.
Tests reconcile actual shared/legacy work and assert these as uppers, never
fabricate maximum consumption. The phase assertion uses the unchanged Sloped
associated API against its explicit literal. New test imports are sorted before
freeze, preserving the existing rustfmt flags and lexical preservation guard.

Providers are sequential, outputs dropped per frame. External actual output24N
plus expected legacy output12N+12N are produced over the matrix, not retained
together. Conservative auxiliary max(sharedR,legacyR)+32Nfloat156,800+32,768
metadata<=942,576 using the new cfgtest hard guard, below2MiB. Scope test retains
only the previous frame's three outputs plus current frame's three. Source
census and runtime guards are separate from genuine vanilla acceptance.

ROOT must first review the exact seven-path source, immutable commit/tree and
old-body reconstruction. Then separately admit changed-path formatting, strict
world all-target Clippy and the exact new cases in debug/optimized under the
existing supervisor/cache/lease/time/log/storage controls. Actual measured
layout and test results must be recorded without replacing earlier failures or
relaxing caps. No project execution is authorized by this document.

## Genuine comparison status and next dependency

Zero new genuine vanilla numeric/chunk pairs for this component. Historical V19
old86017 origin seed0:98,304 cells/48,187 name mismatches/50,117 unqualified/
0 certified equal remains bound to that old generator/phase/settings. It cannot
qualify this work. Full caves, final density, interpolation, aquifers, biome and
surface/material generation, ores/features/vegetation/structures and actual
chunk/session/export integration remain unfinished. Preserve current playable
server, authentication and saved worlds. First reuse retained fixtures whose
metadata/settings/domain match the eventual actual source path; a new capture
needs its existing owner and exact fresh admission. No default merge/deploy.
