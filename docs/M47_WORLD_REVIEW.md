# M47 world-team delivery review

Read the entire `crates/ironleaf-java/src/delivery.rs`, all eight prospective
fixture bodies and helpers in `../m47-draft/delivery_tests.rs`, and
`M47_DELIVERY_CONTRACT.md`. No required source correction was found. No compiler,
fixture, helper, callback, filesystem scenario, transport or runtime was executed
by this reviewer; no external implementation or game data was consulted.

Admission transfers a caller-owned Vec only after all checks and returns that
same allocation on every refusal. No admission copying or growth occurs. The
retained-byte ledger sums actual Vec capacities, independent of lengths and
unsent suffixes, and cannot exceed 65,536. At most sixteen fixed row slots are
allocated by the constructor. Frame preflight is bounded and requires exactly
one complete uncompressed frame with nonnegative ID; unknown IDs remain opaque,
not verified payloads or authorized packets. Early capacity and total-size checks
precede parsing malformed input.

Private process-owner identities and private monotonically checked sequence
tokens reject foreign, removed and out-of-order acknowledgements before effects.
The last sequence is issued once without wrapping; owner issuance is also
checked. Exhaustion and allocation failures are source-reviewed rather than
fixture-forced. Offset arithmetic follows validated remaining lengths. Zero is
a no-op on a live front, partial acknowledgement retains all capacity, and only
complete front removal refunds the entire original allocation capacity.

Terminal cancel/abort aggregate sums are bounded by retained capacity because
each full frame and suffix length is at most its allocation capacity. Cleanup
removes all rows and closes admission; repeated cleanup is empty. Removed tokens
are stale, so cancellation cannot acknowledge a later allocation. Debug paths
redact frame contents and token internals. Receipts express local custody and
caller-reported acknowledgements, not peer receipt, gameplay processing, durable
storage, world freshness, authority or authentication.

All eight source bodies and complete helpers were read: independent policy
refusal, opaque-ID ownership and full-capacity returned pointers, actual padded
capacity versus partial offsets, zero/partial/complete progress, foreign/nonfront/
stale/over acknowledgements, malformed/incomplete/coalesced frames, cap precedence
and terminal idempotent cleanup. Tests obtain actual allocation capacity instead
of assuming the allocator returns the requested capacity. No source observation
is reported as an executed network or memory check. Parent alone promotes and
performs compile-only checking. M48's callback scheduler is a separate review.

Also read both complete connected fixture bodies and helpers in
`../m47-draft/delivery_chunk_tests.rs`. M45's minimum typed outer becomes a
19-byte frame whose original pointer/capacity stays owned across a five-byte
acknowledgement, leaving fourteen bytes; over-acknowledgement fifteen preserves
that offset. Whole completion releases capacity exactly once. The second body
reports twelve remaining bytes after seven acknowledged bytes, terminally aborts
and returns a replacement frame's unchanged allocation with Closed. These ten
total prospective bodies establish source-level custody expectations only;
there was no callback or network execution. No correction was found.
