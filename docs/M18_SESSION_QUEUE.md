# Resident command intent after generation

M18 adds an original `SessionCommandQueue` alongside the generation scheduler.
It routes a reserved, bounded insertion-order slice directly to the existing
`WorldSession::apply_step`. No commands, loaded chunks or storage are inferred
from packets. States are opaque and command positions remain caller policy.

Construction fallibly reserves the complete configured command capacity. Zero
capacity is permitted; subsequent admission cannot exceed the configured cap.
Rejected push preserves all existing intent. `commands`, `len`, `is_empty` and
`maximum_commands` expose read-only queue facts. This queue is not a registry,
entity scheduler, game tick rate or Minecraft gameplay implementation.

`advance` borrows a mutable session and submits the complete FIFO. The existing
whole-step command bound, step overflow and outcome reservation checks happen
before mutation. Rejection preserves commands, step, resident revisions and dirty
checkpoint custody. An accepted step consumes every command including conflicts,
unloaded positions and individual capacity failures. Commands execute in order
with per-command atomicity; earlier effects are not rolled back when a later
command fails. Empty accepted steps also advance the session sequence once.

`cancel_all` returns the count of discarded commands and preserves allocated
queue storage. It never changes resident state or reverses accepted effects.
Queue Drop discards caller intent, not world custody. There is no retransmission,
automatic retry, cross-session binding, packet mapping or idempotency guarantee;
the caller deliberately chooses the session on each advance.

The connected path is scheduler admission -> budgeted private generation ->
explicit resident commit -> explicit mutable session access -> queue advance.
Mutable access cancels all remaining scheduler jobs before granting the borrow;
its cancellation report remains visible even if the subsequent command batch
rejects. Queue preservation and scheduler cancellation are separate transactions.
After commit, job cancellation cannot unload or edit a dirty generated resident.
Resident edits retain explicit checkpoint, unload and blocked-finish rules.

The five root-owned fixture bodies are source only: whole-step rejection and
token preservation; ordered accepted edits/conflicts; consumed unloaded failure
and zero-capacity empty step; generated resident commit with cancellation report
and subsequent queued edit; incomplete/malformed/backpressured original frames.
Filesystem fixture bodies are authored but never
executed. Source/compile evidence does not prove runtime behavior, persistence,
vanilla generation or gameplay parity. No provider, network, game or authentication
execution is supplied. New source is GPL-3.0-only with no dependencies or game data.

The original internal frame adapter reuses full strict command decoding before queue admission. Incomplete input acknowledges no consumption and changes no intent. Malformed payload or full queue returns an error without a consumed-byte acknowledgement; the caller retains input and existing queue state. The successful path acknowledges only the single admitted frame. This is an internal envelope, never a Minecraft packet mapping.
