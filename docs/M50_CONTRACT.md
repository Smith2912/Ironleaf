# M50 original keepalive and teleport correlation

This bounded local owner correlates two candidate play requests with caller
reported whole-frame writes and corresponding decoded responses. It activates
no protocol phase, authentication, actor movement, flag interpretation or
position arithmetic. Existing candidate codecs preserve raw floating-point
bits; the correlator compares only the response's keepalive or teleport ID.

Construction permanently claims one open `DeliveryOwner` generation through a
mutable borrow. A second correlator for that owner is rejected, even after the
first is dropped. There is no release or reset of that claim. A fresh owner has
a fresh process-local generation and may use the same wire IDs. This is an
original host lifecycle policy, not network identity or cryptographic replay
protection. The host must associate that owner with its actual connection.

There are exactly two inline records and two signed highwater values. IDs must
increase strictly within each kind and generation. Active queued, partial or
fully written requests occupy their kind until acceptance, cancellation,
expiration or connection close. Terminal replacement retains the highwater;
there is no unbounded request history. Signed maximum IDs cannot be followed by
a larger ID in that generation. Owner and view sizes have compile-time ceilings
of 512 and 128 bytes, respectively, rather than a physical stack guarantee.

Queue admission checks matching open generation, monotonic caller tick,
positive timeout, checked deadline, occupancy and highwater before encoding or
delivery admission. Only successful admission installs the token, original
frame length/capacity, highwater and clock. Encoding and retained-frame failures
leave correlation state unchanged. The frame's scalar payload and bounded
delivery capacity follow the existing candidate policies.

Synchronization stages both inline records before committing any change.
Queued/partial progress may update offsets, but a removed token produces
`MissingEvidence`: removal can also mean cancellation or abort. Whole-written
state requires an exact stored token, total length and released capacity in a
caller-supplied `DeliveryReceipt`, and that token must already be stale in the
same still-open owner. Queued or partial tokens reject that receipt as pending.
Public receipts are trusted caller reports and can be fabricated; this API
does not certify peer processing or make them authentication capabilities.

Acceptance requires the exact current kind/ID, the same open owner and a
fully-written record before its deadline. Wrong, duplicate, undelivered,
cancelled, expired and closed responses are separate refusals. At
`now >= deadline`, acceptance and completion reject without changing status;
explicit `expire` records expiration. Caller ticks have no wall-clock meaning.
Only successful operations advance the monotonic clock; errors preserve it.

Cancellation affects eligibility only and retains delivery bytes. Their later
whole-write receipt cannot resurrect a cancelled request. Explicit close
aborts the bound delivery owner and marks active records connection-closed;
foreign owners cannot be aborted through this correlator. Synchronizing an
already closed owner likewise terminalizes active records, retaining accepted,
cancelled and expired statuses. Previously acknowledged external effects cannot
be undone. No future request is admitted after global close.

Production is `crates/ironleaf-java/src/correlation.rs`, with the one-time claim
seam in `delivery.rs`. Twelve prospective bodies and their full helpers are
promoted at `crates/ironleaf-java/tests/correlation.rs`. They cover signed
literal framing and raw teleport bits, queued/partial/missing/whole evidence,
receipt metadata and generation errors, per-kind ordering, clock/deadline
boundaries, admission failures, atomic synchronization, closing, and connected
scheduler completion/cancellation/fault flows. Root owns exports and compile-only checks; passed evidence is in M50_INTEGRATION.md. This worker has executed no helper, fixture, callback,
compiler, socket, binary, authentication provider or external implementation.
