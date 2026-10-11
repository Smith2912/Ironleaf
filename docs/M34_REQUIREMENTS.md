# M34 serial occupied item-placement queue requirements

Status: reviewed implemented contract. Production and six prospective fixtures
are promoted to crates/ironleaf-integration/src/occupied_placement_queue.rs and
crates/ironleaf-integration/tests/occupied_placement_queue.rs after separate M33
publication. Workers execute no tests or runtime.

Original bounded host intents use M32 serial queue custody with M33 occupied
placement. Catalog/body policy is trusted and immutable during dispatch; intent
bytes or tokens do not establish identity, permissions, vanilla data or auth.
Pending/per-dispatch limits each have a hard maximum of 256, including zero.

Whole request-count, checked dispatch successor, request-credit and fallible
actual result reservation preflight precedes effects. Whole refusal preserves
pending FIFO, queue sequence, both owners and work. Accepted requests are executed
serially with current actor/world state, not a batch-captured aggregate revision.
Two independent actors can both commit: the second captures observations after
the first. A stale expected revision on the same actor instead fails individually.

Each result carries original full intent/index/token, common dispatch sequence,
post-request actor aggregate revision/world step and its own outcome. Missing a
live body's mapping cannot silently become empty policy; every request's M33
inspection fails closed. Explicit empty geometry remains valid nonblocking policy.
Shared inspection/item credits can deplete per request. Request acceptance does
not guarantee action acceptance or reserve all future work.

Action failure retains the private occupied proposal in the returned result even
after queue clears. It preserves the captured immutable geometry, exact item
expectation and current actor/world observations for explicit retry. No returned
failure reverses earlier joint successes. Cancellation only drops pending intents,
never changes owners or discards previously returned proposals. No batch rollback,
network authorization, process-abort atomicity or cross-record disk durability.

Six prospective fixture bodies cover whole caps/credits/zero/empty/cancel; distinct
actor serial successes and metadata; missing-body per-request refusal; same-actor
serial revision refusal; later occupancy-work failure retaining first success and
second proposal; and notice-failure proposal retry after accepted queue consumption.
They were authored outside Cargo while M33 was published separately. No helper,
geometry, filesystem scenario, provider, callback, compiler or runtime is executed
by this team. Lead owns compile-only promotion and publication evidence.
