# M32 serial item-placement queue review

Read-only review of promoted crates/ironleaf-integration/src/item_placement_queue.rs found no required
production correction. Pending storage is fully reserved under independent hard
256 limits. Whole dispatch checks pending count, sequence overflow, request credits
and fallible actual result reservation before effects. An accepted dispatch then
performs proposal/application serially and returns per-request outcomes. Request
allowance is charged for all accepted intents, while shared M31 readonly/staging
work and actions remain individual fallible accounts. Earlier successes survive
later failure. There is no immutable authorization prefilter or batch rollback.

Action failures preserve private M31 proposals in the results after the accepted
queue clears. Results retain full original intent, index/token and post-request world step and
actor aggregate revision. Empty accepted dispatch changes only queue sequence.
Cancel clears only pending intents; it never reverses owner changes or consumes
already returned failure custody. The queue is caller-bound to the Actors,
Bindings, ResidentInteractions, immutable catalog and trusted policy supplied at
dispatch; it is no wire identity or authentication capability.

Eight prospective connected fixture bodies were originally authored outside Cargo
and are now promoted to crates/ironleaf-integration/tests/item_placement_queue.rs
after the lead verified separate M31 publication. The serial stale-actor fixture
also asserts both returned full intents equal their original requests.
They cover independent hard and zero caps/full/cancel/empty, whole count/work
rejection, serial stale actor revision, two distinct actor successes with exact
per-request metadata, later stage-work failure preserving first commit and second
proposal, revoked/live index preservation, notice-failure proposal retry after
queue consumption, and trusted policy errors as accepted per-request results.
The two-actor geometry is original: actor cells x=2/8 select full anchors x=4/10
and place adjacent x=3/9. Each capture/application scans three cells, so two
successes spend twelve selection cells and eight admitted world-stage entries.
Simulation independently reviewed all eight draft bodies with no required
correction, including remaining target credit reaching the serial revision check.
World independently reviewed the promoted production and all eight bodies with
no required correction, including conservative staging allowances and retry custody.

The scoped large_enum_variant allowance applies only to ItemAttemptError. Its
inline private failure proposal avoids introducing a fallible box allocation
after earlier requests have committed. Actual result storage is reserved before
dispatch; this rationale does not waive logical bounds or imply a heap quota.
The full-intent field and its source assertion were reviewed after promotion;
there is no required production correction.

No helper, geometry, filesystem scenario, test, compiler, runtime, provider or
callback was executed by this team. This report is source review; compile-only
evidence and promotion/publication belong to the lead. Process-abort/OOM and
cross-record durability limitations remain unchanged from M31. No imported game
source/data, auth activation, new release schema or vanilla placement claim.
