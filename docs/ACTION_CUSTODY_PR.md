Normal Java26.3 controls use sequence0, while predicted digging uses explicit
sequences. The controlled chunk incorrectly rejects ordinary controls after a
positive prediction and also rejects safe cancellation while a later position
correction awaits its actual ACK. Separate control custody from prediction
ordering, keep cancellation/reconciliation nonmutating, and admit it during
correction only after Play has actually started. Initial bootstrap reservations,
readiness, replay guards and all authority/resource limits remain intact.

The combined regression covers correction/control/ACK coalescence, subsequent
digging and existing placement/inventory/output paths, malformed/replayed input,
conservation and initial-phase refusal.950 workspace and40 Railway tests, Clippy,
3 integrity checks and26 independent selected tests pass. Precise static refusal
labels improve the formerly generic diagnostic without retaining payloads.

This is a consolidated integration checkpoint, not a full controlled-chunk or
packet-only deployment recommendation. CONTROLLED_CHUNK_GOALS.md records real
inventory rearrangement unfinished, actual logo binding blocked on image bytes,
and vanilla exporter/goldens/generation unfinished. Actual /goal activation also
could not be confirmed because the worker control socket is unavailable. Actual
client acceptance and any merge/deployment still need their separate gates.
