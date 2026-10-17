# M37 world budget and geometry review

This worker independently read `src/collision_motion_queue.rs`, including its two
private boundary fixture bodies, and all eight connected fixture bodies/helpers
in `tests/collision_motion_queue.rs`, without a required correction. This is source
review, not compile/runtime evidence.
No compiler, helper, callback, fixture, filesystem scenario or runtime executed.

Whole admission must reject excess request counts, step overflow, insufficient
request credits, invalid configured/incoming work accounts and result reservation
failure before changing owners, pending intents or any credits. Pending and
dispatch hard caps are 256. Independent finite batch accounts must cap authority
queries at 768, world cells at 65536, world pairs at 1048576, actor slots at 65536
and actor pairs at 262144. Both configured and incoming accounts require checks;
an arbitrarily large supplied account must not bypass finite aggregate work.

Once admitted, each ordered request must receive the same shared remaining work
accounts, a fresh M36 proposal against current actor/world observations, and its
own explicit apply. Earlier successful position commits remain visible and are
never rolled back by later authority, geometry or work refusal. All results must
retain original indices/intent and action-failure proposal custody without a new
allocation after any earlier live effect. Cancellation discards queued requests
only, retains reserved storage and never reverts actor positions.

Geometry remains M35/M36 exact whole-segment original policy: no sliding, clipping,
relative actor velocity or game physics claim. Every required mapping/residency
must remain fail closed; strict versus inclusive touch and deterministic hit ties
must be preserved by reuse, without a second inconsistent geometry algorithm.
Logical pool bounds are not measured CPU, physical heap/stack or elapsed-time
ceilings. No external game implementation/data or runtime oracle was read/imported.

The implementation satisfies these checks: private stored batch limits are
validated against all five hard caps before queue reservation, incoming work is
checked against every configured allowance on each dispatch, and the actual
result count is reserved before request debit. All nested attempts receive the
same remaining ledger; no attempt can refill it. Reused geometry bounds each
individual preflight/attempt while aggregate finite pools cap admitted batch
charges. Invalid authority and geometry requests can still spend readonly work,
but cannot escape the original finite incoming allowances. The crate-private
attempt helper expects its dispatcher to enforce those aggregate limits; it is
not independently an unbounded public batch API.

Counter overflow/request-credit tests preserve pending custody, step and accounts.
All five above-configured incoming pools are rejected without debit. Explicit
Drain cancellation recovers Copy intents or discards unconsumed requests on drop,
retains reserved capacity and changes no live positions. Error/result width is
statically capped at 1024 bytes, checked full 256-row result payload at 256 KiB and
pending payload at 32 KiB. These compile-time value ceilings add no runtime work,
post-effect allocation or physical stack/heap guarantee.

The connected assertions cover exact same-actor successor revisions with complete
shared-ledger depletion; a later actor collision against an earlier committed
position with exact entry infimum 1/2; stale supplied revisions never rebased;
independent authority/world/actor exhaustion retaining earlier success and a
current action proposal for explicit retry; all five invalid incoming accounts
and whole count/request refusal; configured hard caps and partial/full Drain
cancellation including empty admission; revoke/regrant preserving original row
indices; and zero-motion accepted revisions with empty-body anchor work.

For two valid requests, each fresh capture/apply shares the same actor/world
ledger and consumes three authority credits, eight logical world cells and four
actor slots for the small fixture bodies. Limiting authority to five, world cells
to twelve or actor slots to six lets the second capture exist but causes its
documented action-stage refusal. No ledger resets or implicit revision refresh
appear. The finite fixture acquisition and cleanup remain authored source only;
no filesystem scenario, geometry operation, callback or assertion was executed.
