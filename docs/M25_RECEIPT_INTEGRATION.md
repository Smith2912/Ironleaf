# Pure coordinated receipt inspection

`plan_coordinated_recovery` borrows M21's complete per-record report alongside
explicit raw observations and calls the pure M25 planner. It preflights bounded
receipt count, canonical order, uniqueness and the observed target set. For a
validated plan, visible receipt generations must match the plan's checked AFTER
envelopes. Record errors preserve already-visible owner-rejection receipts.
NotAttempted remains distinct from an observed absence. A failed record without
a receipt remains unknown visibility, never an assertion that nothing was written.

The returned receipt statuses are explicitly reported evidence. Publicly constructed
inputs/CommitReport values do not become durable proof, and per-record receipts
never synthesize plan/mark sync acknowledgements. Any reported per-record directory
uncertainty only adds a blocked reason. It never removes one or establishes proof.
The adapter revalidates the same
bounded borrowed plan for generation correlation; nested pure codec validation may
allocate bounded temporary decoded state and repeated work has no wall-clock claim.

No API consumes or mutates live world/actor/dirty owners, raw bytes or host storage.
Returned block/retain/inspect/fresh-preparation flags are proposals for a future
host owner, not executed loading permission or recovery actions. There is no replay,
delete, rollback, repair, namespace issuance or file access. Two prospective source
fixtures cover visible owner rejection without manufactured proof, NotAttempted
with unknown target visibility and stale-generation rejection. They are compile-only
source evidence. Windows directory capability and crash behavior remain unverified.
