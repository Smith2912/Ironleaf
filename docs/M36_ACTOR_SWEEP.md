# M36 stationary actor-body sweep

The original outside-Cargo draft was promoted to
`crates/ironleaf-integration/src/actor_sweep.rs` after separate M35 publication;
the parent wired the existing exact interval kernel. This independently authored
original host policy is not gameplay compatibility or executed collision evidence.
No external game code,
registries, body data, archives or runtime oracle was read/imported.

`inspect_actor_sweep` borrows Actors and the validated immutable BodyCatalog. It
checks the supplied full mover handle, uses its current actor-cell-corner position
and body mapping, and examines every other live actor as stationary. Only the
mover itself is excluded. There is no pushing, relative velocity, rotation,
sliding, clipping, world query, allocation, callback or live mutation. World-shape
sweep and actor-position commit are separate connected-wrapper operations.

Distance is Manhattan integer-cell translation, independently capped at 64;
end coordinates use checked i32 addition. Physical slots include vacancies and
exhausted slots, capped at 4096; live actors are capped at 256. Pair allowance is
(live-1) times actual mover box count times actual catalog maximum boxes per actor,
checked against the caller limit and hard 16384 bound. The validated catalog
already enforces eight nondegenerate boxes and +/-65536 local ticks per actor.

MOVER lookup, body lookup and numerical/policy/work preflight precede charging.
These are readonly authoritative anchor/catalog observations needed to compute
the endpoint and allowance. Insufficient credits spend nothing. The entire
physical-slot and conservative comparison allowance is then deducted before the
two bounded scans, with no refund for accepted missing/blocking errors. Every live
mapping is required before overlaps, even with an explicit empty moving body.
Missing mappings are never implicit empty; explicitly empty moving or stationary
lists contribute no comparisons. Old/foreign catalog handles do not retarget live
actors. The allowance does not count every catalog search or two-scan instruction.

Global geometry uses checked i64 cell-corner multiplication/offset addition. The
internal kernel shares M35's exact clipped rational intervals: Blocks
includes isolated contact; Allows requires positive strict-overlap interval and
reports its entry infimum, not a clipped accepted position. Earliest exact time
wins; equal time retains stationary actor slot order then moving/stationary box
indices. Reports have start/end, observed aggregate actor revision, inspected
physical slots and charged pair allowance. A hit rejects the whole proposed move.
There is no persistence or proof that an observation stays valid after return.

The connected wrapper must hold the same immutable geometry, reject stale captured
actor/world observations, repeat actor sweep, then reuse M35's fresh authority/
world sweep and private infallible position guard. It must perform no fallible
operation after the actor commit. Logical quotas are not physical heap/stack or
wall-clock bounds. No compiler, helper, fixture, callback or filesystem/runtime
scenario was executed by this worker. Promoted source and additive internal kernel
were read independently without a required correction. All eight independent
fixture bodies/helper source were also read without a required correction, with
literal 1/3 tunneling, 1/2 isolated-contact and 0/1 starting-overlap vectors and
separate actor/world work accounting. The original M35 world sweep algorithm
remains unchanged; those assertions and scenarios were not executed.
