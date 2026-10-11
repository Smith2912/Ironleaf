# M9 two-chunk original session review

## Scope

This original session permits at most two resident chunks, cross-boundary edits,
one global step sequence and independent chunk revisions/dirty/generations. It
introduces no Minecraft mapping, world generation or global transaction. Review
reads authored source, fixture source and public format prose only. No compiler,
test, filesystem scenario, runtime, installation or deployment was executed.

## Source findings

Reviewed frozen `crates/ironleaf-integration/src/session.rs` read-only; no blocking
production algorithm issue under inherited host/editor limitations:

- Construction rejects a resident bound above two and fallibly reserves that
  bounded resident vector. Zero is a valid no-resident policy. Private residents
  remain sorted by chunk coordinate through binary-search insertion/removal.
  Duplicate/full admission rejects before host I/O; successful staged load alone
  installs an editor after aggregate and per-chunk capacity checks.
- Cached entry counts match validated snapshots. Growth/shrink accounting is
  checked before an edit and installed only after a changed Applied event.
  Conflicts/no-ops need no new capacity. Per-chunk world-capacity failure remains
  an event and never installs speculative aggregate growth. Distinct defaults
  are taken from each editor rather than inferred from state numbers.
- Whole-step count, global-step overflow and fallible result reserve precede
  global step advancement or edits. Accepted commands route in order and return
  independent indexed results; earlier edits survive later failures. Empty steps
  explicitly advance the global counter. Editor ticks remain local per chunk.
- Per-chunk checkpoint delegates complete token validation. `checkpoint_all`
  reserves result capacity first, visits sorted residents, captures fresh tokens
  and reports independent commit/error outcomes. Later failure cannot roll back
  an earlier visible generation; unconfirmed durability remains represented.
  Infallible snapshot allocations retain their existing OOM caveat.
- Require-clean unload rejects dirty state before accounting/removal; explicit
  discard subtracts cached entries and affects memory only. Dirty finish returns
  the whole owner inline, including both editors and lock, with no shutdown
  allocation. Ignored returns/drop/termination can still lose memory.

Reviewed seven `integration/tests/session.rs` fixture bodies as source. They cover
the signed boundary -1/0, aggregate capacity and deletion freeing capacity,
conflicts/no-ops/unloaded errors, per-chunk capacity events, whole-step caps/empty
steps, staged-load failure and resident admission, blocked finish/lock recovery,
and sorted independent checkpoints with a later temporary-file blocker. The
latter demonstrates intended partial-success reporting rather than a generation
conflict; its initially misleading name was reported and corrected, then verified.
The final added fixture covers resident bound three rejection and a valid zero
resident policy with unavailable reads and empty checkpoints. No fixture ran.
Reviewed the lead's `SessionFrameError`/`apply_internal_session_frame` addition
in `integration/src/lib.rs` and the eighth connected fixture in
`integration/tests/session.rs`. Complete original frame/payload decoding precedes
the single-command step; incomplete or malformed/trailing payload never calls
the session. Complete accepted input uses the same bounded step admission and
reports consumed bytes plus results. The fixture describes right-chunk routing,
unchanged left revision, aggregate growth and partial/trailing input preserving
the global step. No final production or fixture blocker remains; no fixture ran.

## Public evidence and implementation boundary

[PACKET_EVIDENCE_LEDGER.md](PACKET_EVIDENCE_LEDGER.md) records exact URL/date/
retrieval applicability and historical fields, not generic unsupported labels.
The accessible archive explicitly targets 1.12.2. Current Wiki pages failed;
unseen content supplies no facts. Public protocol output included pseudocode,
acknowledged without copying/translating it. Release selectors, state-specific IDs,
payloads, limits, login/configuration transitions and play data mappings remain
itemized evidence requirements. No Java 26.3 profile is enabled.

Trusted stable local roots, cooperative locks, external races, generation
conflicts, uncertain rename, Windows directory-unconfirmed dirty retention,
manual stale-file recovery and standard allocator caveats remain inherited from
M6-M8. Reading/reloading as clean means no pending memory edits, not retroactive
directory sync. Source review and API acknowledgements do not prove crash safety.

## Next original slice and actionable parity gaps

M10 should be a bounded integer point actor with deterministic swept-axis
movement. Query resident block state through a read closure; state explicit axis
order, movement/query budget, checked overflow and solid/unavailable-cell policy.
This is original behavior, not Minecraft hitboxes, physics or prediction.

World generation requires specified noise/PRNG math and numeric behavior,
seed/dimension/biome/structure/lighting ordering and lawful source/data provenance;
the world team's WORLDGEN_REQUIREMENTS map owns those details. Packet work needs
the ledger's release-specific fields before codec activation. Movement parity
would additionally need collision shapes, tick order, player modes and correction
rules; an original point sweep cannot fill those gaps. Registry/items/recipes and
region migration need explicit data rights and schema contracts. Separately
authorized owner runtime evidence remains necessary for any compatibility claim.
