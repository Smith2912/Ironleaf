# Cached native spaghetti roughness input context

Source preparation from accepted shared-input component
`c19920521608a9d31f055af41575c4b883149605`, tree
`114ed4372ea744e301c4227ba299e1bd5ba937b1`. Worldgen owner:
`01a1564f-ac4e-74b2-81b5-a62361bb9da4`; ROOT owns integration/resources/saves.
Branch `codex/normal-native-spaghetti-roughness-20261025`, isolated worktree
`normal-native-spaghetti-roughness-candidate`. Exactly nine paths, eight Rust,
three new files; 1,447 tracked files expected. All accepted worktrees remain frozen.

The new context joins a complete cached native roughness subtree to the accepted
retained Sloped/Cavern context. Its five services are Surface input, entrance
roughness, selector input, Cavern density, underground roughness. This is a
closed input-subsequence qualification envelope, **not complete entrances,
SurfaceWithEntrances, final density or chunk generation**. Compilation pruning,
side-query/prewarming behavior and upstream final-root-to-MAIN geometry remain
unqualified. No default/playable generator or saved world is changed.

No formatter, compiler, tests, layout probe, runtime, reference execution or
capture has run in this source-preparation assignment. Source review and exact
ROOT resource/control admission precede execution. Prior c199 evidence is reused;
passing old components is not a genuine comparison for this new field.

## Reference and source reuse

Read the existing server reference index/manifest first. Retained target is
Java26.3/protocol777/DV5023/Java25. Proposal
`NORMAL_NATIVE_CAVES_NEXT_STAGE_PROPOSAL-20261025.json` is 24,157 bytes,
SHA256 `c4156ec468258397c0ca97a3dd6a38b0904537292245c4b50a62e4856538dcfe`.
Design review `NORMAL_NATIVE_CAVES_ROUGHNESS_DESIGN_REVIEW-20261025.json`
is 11,588 bytes, SHA256
`1d3026464aee46d2428c500d2aff912f87b43d94e65349b8ff5006608666ef69`.
Private coordination records are locators, not product build dependencies.

Retained finite facts: NoiseRouterData170-187/231-243, 36,447 bytes,
SHA256 `4685165d309bc7283043d740b0102441d9e6d600772d9e9d9828ac49fc4dc470`;
DensityFunctions216-229/394-399, 18,824 bytes,
`8800f71812ca6039e33abba9bc88834a2e93a0d117b13ae72f65e2eca6ba4752`;
NoiseFunction79-89, 10,134 bytes,
`ea998a476624fa31a9eb253d4d9d49c0a25bb72eb8d4c10d5693fc08de6a000d`;
BinaryFunction409-421/501-531, 27,854 bytes,
`fd2c0f52825f13838de6fa2a04298d20ba566afa195fcac95a037e920fb80bea`.
Existing c199 consumer/cache-context facts remain bound to the accepted 18eb packet.

Mapped modulator is the left multiplication input. It uses fixed1/1 native
noise, then f32 multiply and nonzero bias from the existing descending remap
helper (selected coefficients -.05/-.05). Raw roughness is the right input:
fixed1/1 native noise, absolute value, then add-.4. The final product is f32.
Five distinct passes preserve this order without fusion, reassociation or a clamp.
All native sampler/RNG/noise/table bodies remain unchanged original Ironleaf code.

In the generic unpruned selected graph, Surface first consumes Sloped then cached
Entrances. A cold Entrances MISS computes bigEntrance-left before roughness and
3D spaghetti on its right. Selector follows; underground evaluates Cavern and a
repeated Entrances cache HIT, which does not revisit roughness. Spaghetti2D then
precedes the second explicit roughness reference. This supplies two cold same-V
roughness roles, **not a universal optimized call count or two overall roots**.
Missing bigEntrance/3D/2D siblings are not evaluated by this facade; eventual
composition must place those siblings correctly around the provided subtree.

Original scalar entrances and its canonical noise factories/mapping helper are
reused as specifications/construction helpers. No scalar DensityProgram or
per-point sampler is replayed to produce the native candidate. Native3D rarity
still needs a proper varying-coordinate volume backend. No reference bodies,
assets, JARs, datasets or third-party server implementation enter product/build/
runtime. Prior exposure remains accurate; no legal clean-room claim is made.

## Ownership, cache and errors

The new bound owns the accepted c199 bound; it never rebinds/draws Sloped or
clones owner/state/tables. Its fixed-key leaf bridge passes through the existing
SharedSlopedCache, SharedCavernBridge and phase-checked c199 context into the
already populated 23-entry owner state. The bridge admits sampling only after
Surface succeeds, before selector. Both supplied native samplers must have two
layers; zero WorkCredits and unchanged seed/cache-count are verified around each
lookup/sample. No arbitrary float/source/state/seed interface is public.

Old c199 three-service API, public two-request legacy Sloped/Cavern contracts,
limits, cache identities, fields/layouts and nine-pass Cavern body are unchanged.
All six old file changes are append-only helpers, binding or module export.
The new semantic roughness cache is separate from the 23 noise entries. It holds
one fixed MAIN Vec and returns independent copies on MISS and HIT.

The whole round preflight fixes thirteen dimensions and reserves before first
source work. A leaf attempt and conservative failure layer/lookup bounds are
recorded before calling the fallible source. Candidate cache publication follows
successful native leaves and all five finite passes; no extra N-value scan.
Every error poisons the outer owner, with all prior owned results preserved;
subsequent calls refuse without sampling. The inner c199 report is summarized
compactly, not copied into persistent blank report storage. A full child report
is available separately and its temporary handle is charged.

## Work census

N=1,225; N bytes=4,900. MAIN5x49x5, steps4/8/4, existing Y-fast indexing.
Each new native leaf produces N values with2,450 layers,2parameter sets,
7,362coordinate admissions and2,450weighted additions. A MISS samples exactly
one modulator and one raw leaf:4,900 layers total. HIT samples neither.

Roughness alone: five operator passes5N plus two leaf copies2N plus two cache
copies2N =9N=11,025 semantic values. Six vector attempts: first caller, candidate
cache, modulator output, work, raw output, second caller. Neither cached noise
state nor existing density fields are reconstructed.

Whole-flow upper: c19970,500+4,900=75,400 layers;21N+9N=30N=36,750 semantic
values;51+6=57 vectors. Actual whole work reconciles to the actual child plus
4,900 layers/six vectors, never equality to an optional-work maximum. Five
external outputs total5N; old Sloped cache3N+roughness2N cache copies=5N, while
old Cavern2N+roughness2N leaf copies=4N. Reports distinguish dependency totals,
new work, attempts, completions, reservations and failure uppers.

Thirteen full-round caps:5services,5Nreturns,2roughlookups,1roughfill,2Nroughcopies,
2leaves,4,900roughlayers,75,400wholelayers,30Nsemantic,57vectors,80,580float,
computedH and computedR. Each minimum equals its hard maximum. Zero/one-less
limits refuse before canonical binding or allocations. Old caps remain intact.

## Memory and liveness

Existing accepted plans supply O654,304 in production/O654,360 for cfg(test),
the latter from the already accepted56-byte fixture only. New H uses the old H
minus its old bound plus the new bound, two roughness output handles, a work
Vec handle, one native leaf handle, one roughness snapshot and one full c199
report scratch. The new bound already embeds inner/source/cache/counters once.
Checked arithmetic enforces H<=24,576 and R=O+H+max(36,608,80,580), with a new
hard R<=759,460production/759,516unit. Old memory guards are unchanged. These
are source-derived guards; new actual sizeof values have not been observed.

During entrance MISS use old Sloped phase40,100 +candidate/caller/work/current
leaf4Nbytes19,600 +coefficient scratch1,280=60,980. Later Cavern phase65,880
+roughness cache/issued first output9,800=75,680. The final rough HIT retains
cache and both roughness outputs: conservative65,880+14,700=80,580. No phase
overlaps roughness MISS with full Cavern peak and no issued-child refund is used.

Private guard8,192 covers Engine<Fake>, three old output handles, two actual
roughness output handles, two work snapshots, compact report, full child report
scratch, candidate/work Vec handles, current leaf handle and prior hash arrays.
Trace64x8 is embedded once. Auxiliary80,580+24,576+9,800+8,192=123,148 <=131,072.
Canonical auxiliary maxR759,516 +conservative expected-state charge654,304
+32Nfloat156,800+32,768testmetadata=1,603,388 <2MiB. No RSS/allocator/compiler
stack-optimization claim follows. Stop on any guard mismatch; do not raise caps.

## Verification source and unproved gates

Exactly two new private and two integration cases; planned debug+optimized
profiles give four unique/eight executions. All22 older library cases filter
out. No old accepted namespace or workspace suite rerun is proposed.

Private44 fixtures/profile: two successes +baseline1 +26cap rejects +14faults
+terminal1;18Fake constructors maximum, zero real Perlin/canonical owners.
The fourteen faults are four skipped-order roles, repeated Surface, Surface
failure, modulator failure, raw failure, selector failure, Cavern failure, final
cache-copy failure, identity mismatch, wrong length and product NonFinite.
All successful earlier buffers remain held across terminal assertions, with full
work snapshots and output hashes unchanged. Success checks actual production
five-pass math with descending/out-of-unit/signed-zero fixtures and exact cache
and source event counts. Aggregate returned/semantic uppers269,500/1,617,000.

Canonical case1: seeds0,-42,i64MIN x positions(-1,-1),(0,0), six actual contexts.
After each wrapper drops, compare all three accepted c199 outputs on the SAME
warm owner. A separate test-only two-key state per seed samples the same native
corner leaves and applies five explicit f32 passes as a decomposition oracle.
It constructs exactly two original definitions per seed, warms them with two
resource hashes/four named hashes, then uses fixed keys and all-zero credits.
No repeated leaf factory or scalar sample is hidden in the expected path.

Canonical case2: fourth owner, two actual contexts, preflight/scope/terminal/
prior-frame custody. Four actual owners total: Normal Perlin upper5,888/Base160;
three test-only two-key states add12 Perlin =>5,900Normal upper/Base160/profile.
Layer upper8x75,400+6x70,500+6x4,900=1,055,600/profile,2,111,200both. Equivalently
14Sloped fills+14Cavern pairs+14roughness pairs. First case904,800 +second150,800
upper. Providers are sequential; expected/actual outputs never exceed32N
deliberately retained data. These internal comparisons do not prove Java parity.

Source review must verify exact nine-path delta, append-only reconstruction,
closed forwarding/phase/owner scope, finite work/layout/custody and constructor
census. ROOT then separately admits scoped formatting/strict world all-target
Clippy/four selected cases in both profiles under the accepted offline locked
j1/thread1/420-390second/32MiBlog/12GiBfloor/exclusive-cache/owned-Job/PID/reader/
Git-env-source-control/exact-lease guards. Preserve all prior failure evidence.

No new genuine vanilla pairs. Historical old V19 source comparison remains
48,187name mismatches/50,117unqualified/0certified equal over98,304cells and cannot
qualify this component. Next dependency is native varying-coordinate3D rarity,
then complete cached Entrances and SurfaceWithEntrances. Remaining caves/slides/
interpolation/aquifers/biomes/surfaces/material/features/structures and actual
chunk/session/export route still precede repeatable genuine fixture comparison.
No world reset, authentication change, deployment, merge or reference capture
is authorized by source preparation.
