# M49: local connection generations and completion handoff

This original extension adds bounded local correlation metadata to the existing
owned delivery and output scheduler. It does not establish peer delivery,
authentication, a protocol phase, or permission to send.

`DeliveryOwner::generation()` returns an opaque, redacted, Copy/Eq
`ConnectionGeneration`. `DeliveryToken::belongs_to` compares the private owner
identity. The caller must use one owner for each connection lifetime: this value
identifies that owner instance, not a status-manager handle, a remote identity,
or an authenticated connection. Process-global checked identities do not wrap;
they do not survive process restart or provide cryptographic capabilities.

`progress(token)` scans at most sixteen private rows and reports either queued
total bytes or a partial written offset and total bytes. Foreign-owner tokens
return `ForeignToken`; removed tokens return `StaleToken`. Removal could mean
completion, cancellation or abort, so a stale token conveys no delivery proof.
Generation remains the same after partial acknowledgement, completion and close.

`sweep_with_receipts` takes caller-owned event and completion buffers and returns
`ReceiptSweepReport { sweep, completed_frames }`. Before any callback, mutation
or cursor change it checks event capacity and completion capacity. Required
completion capacity is the sum of initial frame counts of every admitted slot,
in cursor order, even when resource budgets are zero. At most 64 slots with
sixteen frames require 1,024 cells. Zero admitted visits require zero cells.
There is no receipt allocation or temporary 1,024-cell stack array.

Each successful whole-frame acknowledgement writes one `FrameCompletion` into
the leading result cells, ordered by slot visit then FIFO frame order. Partial
writes, Pending, cancellation and abort produce no completion. An earlier
completion stays visible if a later callback fails; remaining owned frames are
reported separately by the existing cleanup receipt. Callers consume only the
returned prefix; cells after it remain unchanged and may contain old results.
The existing `sweep` uses the same engine and deliberately discards completions.
Public receipt fields can be assembled by callers and remain local assertions.

Exclusive safe borrows prevent owners gaining frames during a callback, so the
initial sum bounds subsequent completions. Existing offered-span, actual-write,
retained Vec-capacity, fair-cursor and operation/byte policies remain in force.
Callbacks themselves can allocate, block or misreport; these logical allowances
are not elapsed-time, physical-memory or network verification guarantees.

Production is in `crates/ironleaf-java/src/delivery.rs` and
`delivery_scheduler.rs`. Eight prospective fixture bodies and their complete
helpers were authored outside Cargo at `task/m49-draft/receipts.rs` and promoted
to `crates/ironleaf-java/tests/delivery_receipts.rs`: generation
and queued/partial/stale progress; zero-work capacity preflight; once-only whole
completion and untouched tails; completion followed by fault; cursor-selected
admission; multi-owner FIFO receipts; invalid writes and cancellation; and legacy
discard behavior. Parent owns promotion and compile-only validation. This worker
has executed no test, helper, callback, binary, socket or compiler.

No external schema or implementation was fetched for this milestone. The change
is an original local custody contract built on the already reviewed M47/M48
interfaces. Protocol, authentication and world-projection gaps remain unchanged.
