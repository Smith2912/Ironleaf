# M35 body-motion review

Read-only source review covers body_sweep.rs, body_motion.rs, Actors position
preparation/commit and the two new private position-boundary source bodies.
No required production correction was found. Checked admitted offsets/cell
coordinates fit i64 arithmetic; exact rational interval comparisons use i128 and
clipped nonnegative fractions are reduced. Candidate volume and conservative
body/world-box pairs are independently bounded and credited before any sweep
queries. Manhattan motion distance is capped at 64, region at 4096 and pairs at
262144. Two residency anchors are credited separately from candidate volume.

The complete candidate mapping pass precedes geometry, so a closer obstacle cannot
bypass missing evidence later in the region. All region cells count, including
gaps between body boxes. The second scan and catalog lookup cost are not refunded
or represented as a CPU quota by logical cell credits. Empty body requires both
anchors but no state mappings outside its zero-sized candidate region. Only the
moving actor's host body participates; actor-vs-actor motion remains separate.

Exact interval intersection distinguishes positive-duration overlap from isolated
contact. Blocks includes contact; Allows permits isolated contact and reports
the entry infimum of actual blocking intervals, not a permitted clipped endpoint.
Earliest exact time wins, then lexicographic cell/body/world index by deterministic
scan order. Starting positive overlap blocks zero motion. Clear zero motion is
accepted with actor revision/dirty effects, as documented original policy.

The private wrapper captures world identity/step and actor aggregate revision.
Apply rejects stale evidence before charging new work, then re-resolves binding
and current actor revision/start, repeats the full readonly sweep and prepares
checked position successors. Infallible commit directly writes prepared actor
position/counters/dirty fields; inventory/world metadata remain unchanged. Inline
rejection custody avoids fallible allocation. Source-level value ceilings for
proposal/failure/report (512/768/128 bytes) guard growth but do not establish actual
compiler stack frames, heap usage, timing or process-abort safety.

Nine independent source bodies in tests/body_motion.rs cover readonly capture and
inventory-preserving commit with stale actor/valid world tokens; tunneling past
an intervening block despite clear end and duplicate physical-index ties;
diagonal isolated grazing, starting overlap and contact policies; missing mover
body/state/resident evidence; independent preflight bounds/credits; signed extreme
cells; stale owner/actor/world capture; revoked authority and explicit work retry;
and empty-body anchors plus accepted zero-motion policy. Literal refusal times
1/3, 1/2 and 0/1 are manually derived. The inner quarter-to-three-quarter body
moving one cell scans two candidate cells plus two anchors per inspection, so
capture/apply spend eight cells and four pairs. No fixture/helper is executed.

Source review caught a helper shadowed by a local session binding; it was renamed
make_session before freeze.
Simulation independently reviewed all nine final connected bodies with no required
correction, including the manually derived times and exact credited clear sweep.
The two position-private bodies separately cover
counter exhaustion, position mismatch, dropped guard, successful/zero commit and
checkpoint custody. Total M35 authored scope is eleven new source bodies (9+2).
Compile-only evidence and publication belong to the lead. This reviewer executes
no geometry, helper, fixture, filesystem scenario, provider, callback, compiler,
runtime or external research. No imported game data/source, auth activation,
vanilla physics, clipping, cross-actor collision or disk atomicity is claimed.
