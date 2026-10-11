# M32 serial joint item-placement queue requirements

Status: reviewed implemented contract. Production is promoted at
crates/ironleaf-integration/src/item_placement_queue.rs and eight source fixtures
at crates/ironleaf-integration/tests/item_placement_queue.rs after separate M31
publication. Execution remains unauthorized.

This original host queue admits bounded ItemPlacementIntent values carrying private
binding tokens, expected actor revisions, segments and slots. A queued token is
never wire identity or authentication. Catalog and item/placement policy are
separate trusted dispatch-time parameters. No new packet, vanilla item rule,
provider or persistence transaction is introduced.

Independent configured pending/per-dispatch caps are each at most 256, including
zero. Queue admission never queries authority or changes actors/world. A whole
dispatch checks request count, checked sequence successor, actual request credits
and fallible actual result reservation before any proposal/action. Whole rejection
preserves FIFO, dispatch sequence, credits and owners. Accepted dispatch consumes
all pending requests and charges one request allowance per request, including
failed authority or staging. Empty accepted dispatch advances only queue sequence.

Requests run serially. Each proposal and application sees all preceding committed
actor revisions, inventory, world entries and notices. An immutable prefilter would
be incorrect: a first action can stale the next expected actor revision. Separate
actors/positions can each succeed if the shared work/notice/staging allowances fit.
Every result preserves the full original intent and index/token plus the common dispatch step and
post-request actor aggregate revision/world step. These metadata values may remain
unchanged on a failed request. No all-batch rollback or final-only metadata claim.

Proposal errors retain no apply-capable proposal because capture did not complete.
Action errors must retain the private ItemPlacementFailure proposal in the result
after accepted queue consumption. Its immutable catalog borrow, captured target,
stack and original host policy survive for explicit retry or discard. Retry spends
new reads/staging and is subject to current authority and revisions. Cancelling
pending intents never reverses past effects or discards already returned proposals.

M31 joint changed-only custody remains intact per action: private guards stage all
fallible work, then commit directly without returned errors/allocations/callbacks.
Shared work depletion is per-request, not a whole-batch credit guarantee. A later
action failure leaves earlier successful changed block/item debit live, dirty and
independently persistent. Request credit is a count allowance, not CPU/heap/time
quota; map allocator abort, process termination and existing cross-record partial
disk visibility remain outside returned-error guarantees.

Eight prospective connected bodies should cover whole rejection/cancellation/empty
and zero caps; serial stale revisions; distinct-actor successes and per-request
metadata; later work exhaustion with earlier commit retained; authority failures
before/after success; returned staged-action proposal retry; dispatch-time policy
rejection; and capacity/notice conflict failures retaining proposal and owner state.
No helper, geometry, filesystem scenario, test, compiler or runtime is executed by
this worker. Original out-of-Cargo staging isolated M31 publication; the lead now
owns compile-only verification and M32 publication.
