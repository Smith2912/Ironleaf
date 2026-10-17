# M49 world-team receipt review

Read the entire changed `crates/ironleaf-java/src/delivery.rs` and
`delivery_scheduler.rs`, all eight new prospective bodies/helpers in
`../m49-draft/receipts.rs`, and every affected existing fixture/helper in
`crates/ironleaf-java/tests/delivery_tests.rs` (eight), `delivery_chunk_tests.rs`
(two) and `delivery_scheduler.rs` (eight). No required source correction was
found. This is complete source review of 26 bodies, not executed assertions.
No compiler, helper, callback, transport, filesystem scenario or runtime was
executed by this reviewer.

ConnectionGeneration retains a private checked process-owner identity. Token
membership proves only that local generation, not actor identity, authentication
or world freshness. Progress scans at most sixteen rows and returns only Queued
or PartiallyWritten for retained tokens; foreign tokens fail and removed tokens
are StaleToken. Removal, cancellation and missing evidence never imply delivery.
The original actual Vec-capacity ledger and returned admission custody remain
unchanged.

The receipt-aware scheduler uses the same bounded engine as legacy sweep.
Before zero-work handling or any callback it sums initial retained frame counts
for precisely the cursor-selected admitted visits and requires that many receipt
cells. Sixty-four owners with sixteen frames each bound this sum to 1024.
Exclusive safe owner borrows prevent admission or substitution during callbacks,
so complete removals cannot exceed the initial count. There is no allocation or
fallible output-capacity check after a frame is acknowledged. Only a whole-front
acknowledgement's receipt is written once in visit/FIFO order; partial progress
and terminal discard cleanup produce none. Previous receipts remain visible when
a later callback faults. Cells beyond actual receipt/event progress are untouched.
The legacy entry point deliberately discards completion receipts through the
same engine rather than pretending stale progress is completion evidence.

The new source bodies cover generation and non-front progress, receipt capacity
before zero credit, partial then whole completion, prior completion followed by
fault, cursor-selected preflight, multiple-owner FIFO order, invalid writes and
cancelled owners, and legacy discard/zero visits. Existing capacity, stale-token,
partial acknowledgement, opaque-frame, typed-frame, bounded callback, fair
full-cycle rotation and terminal cleanup assertions remain coherent. Script
helpers are prospective test adapters; they were read, never invoked.

Public receipts remain trusted caller reports of local acknowledgement metadata,
not proof of peer delivery. M50 must additionally match its private stored token,
generation, length and capacity and must not turn mere token absence into echo
eligibility. Parent alone promotes, compiles and publishes these sources.

Final `M49_CONTRACT.md` and `M49_PROTOCOL_REVIEW.md` were read without correction.
The new eight-body fixture is promoted as
`crates/ironleaf-java/tests/delivery_receipts.rs`. The contract accurately separates
owner-instance generation from actual connection identity and requires the caller
to preserve one owner per connection lifetime. No external schema or implementation
was fetched; this is an original custody interface, not game protocol semantics.
