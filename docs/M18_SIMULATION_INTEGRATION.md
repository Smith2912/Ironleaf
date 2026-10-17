# M18 original generation custody and simulation seam

Generation jobs stage internal snapshots synchronously under caller credits. A
queued or staged job is not a resident chunk: session block queries remain
unavailable and point movement preserves its actor on that error. Only a
successful `commit` transfers a validated snapshot into a dirty resident editor.
Commit itself produces no simulation step, compare-set event, movement, checkpoint
or persisted generation. The generated block-state IDs remain opaque; callers
choose the solid-state policy.

The scheduler owns the session and exposes it read-only. Before obtaining mutable
session access, callers explicitly use `cancel_all_and_session`; this invalidates
all pending and staged job tokens and reports released staged custody before the
mutable reference is returned. Resident chunks already committed remain intact.
Cancellation of a stale committed job cannot undo its resident, accepted commands
or persisted data. Constructor failure and blocked finish return the complete
owner so dirty residents and pending intent can be resolved explicitly.

The next connected simulation seam is the bounded caller-command FIFO in
`SessionCommandQueue`. Commands are original local intent, not network packets or
game rules. After commit and explicit mutable access, an accepted queue advances
one session step and consumes its ordered batch, including per-command conflicts,
unloaded targets and capacity errors. Whole-step preflight rejection preserves
both the queue and session. A compare-set conflict has no dirty/revision change;
an actual changed Applied event advances the editor revision and affects future
point queries. Discarding pending commands never reverses accepted effects.

Staging credits and resident capacity serve different purposes. Stage reserves
256 samples and the configured maximum draw count before generation and does not
refund unused reservation. Generation failures after reservation leave the job
pending; preflight WorkLimit does not change credits. AlreadyStaged preserves its
existing stage. The scheduler bounds aggregate staged entries, but stages do not
reserve final session aggregate or resident slots. Commit rechecks current session
and disk conditions. A competing commit can therefore fail while keeping its
staged snapshot and prior committed residents unchanged. The staged copy used by
consuming admission is fallibly reserved; existing world-map/snapshot allocator
scope remains inherited.

Nine independently authored source fixture bodies in
`integration/tests/generation_jobs.rs` cover returned constructor/finish custody,
duplicate/job caps, pending/staged cancellation, global foreign/stale tokens,
budget preflight and conservative charging, staging aggregate release, unavailable
movement before commit, failed host commit preservation, mutation-access token
invalidation, commit/collision/CAS/checkpoint/reload, and competing staged commits.
The competing fixture uses a session cap equal to the larger individual generated
entry count, so each stage fits independently and their positive sum cannot fit.
For the negative chunk, seed496 plus global x=-16 times31 equals0, guaranteeing
the same original origin mix and a positive first column. This is original seed
policy arithmetic, not a vanilla terrain expectation.

Five lead-owned queue fixture bodies and the internal frame-enqueue helper were
reviewed read-only without a finding:
whole-step rejection, ordered changed/conflict dependencies, accepted unloaded
failure and empty step, and generated commit followed by explicit cancellation
and queued resident mutation, plus incomplete/malformed/backpressured input
preserving pending intent. The original internal frame is decoded completely
before admission, and enqueueing does not itself advance a session or generator.
Together the milestone contains fourteen connected fixture bodies.
Checkpoint directory uncertainty preserves dirty
state and requires explicit unload policy; reload reads visible stored generation
as clean. Filesystem fixtures use bounded32 exclusive root-acquisition attempts
and cleanup only successfully owned paths. They were never executed by this team.

No compiler, test, filesystem fixture, scheduler/runtime callback, client/server,
network, authentication or crypto was executed here. Lead owns compile-only
validation and publication. Source consistency does not prove game generation,
physics, tick timing, asynchronous scheduling or release interoperability. The
implementation and fixtures use original frozen contracts and authored APIs;
no external implementation, decompiled code, full schema data or game assets were
read or imported. Existing project provenance and GPL-3.0-only apply.
