# M49 independent simulation review

Read the complete changed `crates/ironleaf-java/src/delivery.rs` and
`delivery_scheduler.rs`, all eight promoted `tests/delivery_receipts.rs` bodies
and their helpers, and the eighteen affected existing bodies and helpers in
`delivery_tests.rs`, `delivery_chunk_tests.rs` and `delivery_scheduler.rs`. No required
source correction remains. This worker executed no compiler, fixture, helper,
callback, scenario, socket or executable.

Opaque generations distinguish owner instances. The bounded progress scan
reports queued or partial bytes; removed tokens remain stale regardless of
whether completion, cancellation or abort removed them. Generation membership
and removal alone therefore provide no whole-write or peer-delivery evidence.

The scheduler checks caller completion-buffer capacity against the initial
cursor-ordered admitted owners' frame counts before callbacks, cursor movement
or zero-work return. The maximum is 64 times sixteen cells. Exclusive borrows
prevent admissions during the sweep. Whole acknowledgements publish exactly one
receipt into the returned prefix; partial writes do not. Previously published
receipts survive a later transport fault while cleanup describes its remaining
suffix. Unused output cells stay untouched. Legacy sweeps explicitly discard
completion output through the same bounded engine.

The complete scripts cover foreign/stale progress, zero-work preflight,
partial then whole acknowledgement, FIFO multi-owner receipt order, sparse
cursor selection, invalid/zero writes, cancellation, a later fault after prior
completion, and legacy discard. The existing scripts preserve capacity custody,
typed opaque chunk admission, offered-span accounting and scarce-credit/full-
cycle fairness. Public receipt fields remain trusted caller reports rather than
unforgeable acknowledgement or authentication. M49 neither activates play nor
changes actors, world ownership or protocol phases.

The parent reports passed formatting, offline all-target checking, `--no-run`
fixture linkage and Clippy with warnings denied. Those compile-only results are
parent evidence; no runtime acceptance is established here. M50 correlation is
separate and is excluded from this review and publication scope.
