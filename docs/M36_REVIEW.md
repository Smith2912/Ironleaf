# M36 body-collision motion review

Read-only review covers active actor_sweep.rs/body_collision_motion.rs, the
crate-private M35 shared box_translation_time/SweepFraction comparison and
BodyMotionProposal actor_handle getter. No required production correction was
found. The kernel keeps exact finite interval/touch policy and clipped fraction
invariants; actor slot order then moving/stationary physical boxes make ties
stable without a separately allocated sort. Typed handles are never inferred
from a public slot or intent bytes.

Slot/live/distance/endpoint/pair/credit bounds precede actor-sweep inspection.
All live body mappings are required before returning a collision, even when
the mover is empty. The mover is excluded from stationary comparisons. Credits
charge physical reserved slots and conservative other-live times mover-boxes
times actual maximum catalog boxes; two scans and catalog-search cost are outside
this logical allowance. Actor body translations remain bounded i64 offsets and
exact i128 time comparisons. Missing evidence is never treated as empty geometry.

Connected capture performs world sweep then actor sweep under immutable owners.
Apply checks captured world owner/step and aggregate actor revision before new
work, then current authority/start and actor sweep before delegating to M35's
fresh authority/world sweep and private position guard. Successful capture/apply
uses three authority-query credits and two of each sweep. There is no authority,
query, allocation or returned error after position installation. Inventory/world
remain unchanged. Inline rejection retains both private observations/catalogs;
1024-byte proposal/failure compiler ceilings are logical values, not total stack,
heap, lifetime CPU or abort safety.

Eight prospective bodies were authored outside Cargo and are now promoted at
crates/ironleaf-integration/tests/body_collision_motion.rs. They cover actor tunneling with
clear endpoint and slot/box ties; isolated grazing/contact/starting overlap;
complete missing-body mapping despite earlier collision and explicit-empty
policy; independent numeric/slot/live/pair/credit preflight including bounded
257-live rejection and signed endpoint overflow; connected readonly/success
preserving inventory/world token; changed other actor/revoked grant; actor and
delegated-world work failures with retained proposal retry; and world refusal
before actor work. Literal collision times 1/3, 1/2 and 0/1 are manually derived.
Pure actor helpers reserve three slots; connected helpers reserve two. Connected
one-cell INNER motion spends eight world-cell/four world-pair credits, four
actor slots/two actor-pair credits and three authority queries across capture/apply.
World independently reviewed all eight draft bodies/helpers and active production
with no required correction. Lead also reviewed all eight source bodies without
a correction. Compile-only evidence is separately owned by the lead.
Simulation independently reviewed all eight bodies/helpers with no required
correction, including hard live-count precedence and nested work-failure retry.
Lead removed an unused BindingError import from production during compile-only
checking; no behavior changed. The new-body count remains eight. Lead reports
410 authored bodies overall, 409 enabled on Windows plus one Unix-only source
body; this reviewer neither compiles nor executes that evidence.

No helper, geometry, filesystem scenario, provider, callback, compiler, test,
runtime, git or external research is executed by this reviewer. Draft fixture
promotion followed separately verified M35 publication; compile-only evidence
belongs to the lead. No imported game code/data, vanilla dynamics, clipping, concurrent
moving-pair simulation, auth activation or cross-record disk atomicity is claimed.
