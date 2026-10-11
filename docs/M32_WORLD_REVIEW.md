# M32 serial item queue review

The world worker first read the root-owned draft at
`task/m32-draft/item_placement_queue.rs`, then independently reread the promoted
`crates/ironleaf-integration/src/item_placement_queue.rs` and all eight bodies in
`crates/ironleaf-integration/tests/item_placement_queue.rs` after M31 publication
`dd559cd18e80a97120b7854dae5cf7712fae00e8`. This records source review, not runtime,
compilation or publication verification.

No required correction was found in the final source or eight fixtures.
Pending/per-dispatch limits are
independently capped at 256, with fallible initial queue and actual-result-count
reservations. Whole dispatch count, successor, request credit and result allocation
checks precede every proposal or owner effect. On whole rejection the queue, work,
credits and actor/world owners remain unchanged. Accepted dispatch charges the
whole request count, evaluates requests in order against current actors/world,
retains each error as an indexed result and clears the accepted queue only after
forming all results. Successful earlier joint operations are not rolled back by
later per-request rejection.

Each action failure retains its private M31 proposal in the result, borrowing the
same immutable host shape catalog. The queue does not manufacture proposals,
parse authority, bypass binding/revision/geometry checks or apply world writes
outside the joint guarded operation. Recorded world/actor sequence fields describe
the state after each attempted request. The separate dispatch counter is not an
actor revision or world step. Each row also retains the full original copied
intent, including slot, expected actor revision and delta, without converting it
into authority. Zero-request acceptance still advances the dispatch counter.

Shared work may be spent by failed readonly/preparation attempts; accepted request
credits are not refunded. Action credits follow M31's successful joint commit
rule. Results/candidates are logically bounded, without a physical allocator or
elapsed-time guarantee. No fixture, callback, helper, compiler or runtime was
executed by this reviewer.

The eight fixture bodies cover independent hard caps/zero capacity/cancellation
and empty dispatch; whole count/request-credit rejection preserving FIFO/work;
serial current actor revision after an earlier success; two distinct actor/world
successes with per-result sequence snapshots; a later shared-work refusal retaining
its proposal while the earlier joint commit remains; revoked then live requests
without filtering original indices; notice-capacity refusal surviving queue clear
and explicit retry; and trusted invalid policy recorded as per-request refusal.
The same-actor fixture deliberately supplies two target-query credits so its second
request reaches current revision validation rather than failing credit preflight.
Two-actor coordinates, three-cell selections, four-entry stage allowances, exact
shared work consumption, unchanged rejected-owner state and retry assertions agree
with the source. The owned temporary-root scenarios remain source only.
