# M10 original point movement and narrow packet-reference review

## Source scope and findings

Reviewed `crates/ironleaf-sim/src/movement.rs`,
`crates/ironleaf-integration/src/movement.rs` and both module exports read-only.
No production algorithm blocker found. No compiler, fixture/test, filesystem
scenario, actor runtime, server/client or installation was executed.

- Manhattan requested distance is formed from `unsigned_abs` deltas promoted to
  u64, including i32::MIN, and bounded independently from query count. Requested
  coordinate endpoints use checked addition before any callback. This conservative
  overflow policy rejects an invalid endpoint even if an intervening obstacle
  would stop movement earlier.
- The starting cell is queried once even for zero movement. A solid start or
  world-read error fails without actor mutation. Every query is budget-checked
  before invocation/increment, including initial and obstructing cells.
- Unit-cell sweeps occur in X/Y/Z order. A solid next cell stops only its current
  axis; later axes begin from the last clear position. Local staged coordinates
  are committed to the actor only after complete success. Query exhaustion or
  unavailable cells during later axes preserve the original actor, while callback
  side effects remain visible and are explicitly outside rollback.
- The production primitive performs no heap allocation; distance/query caps bound
  traversal independently. Callback cost/effects and repeated caller operations
  have no global CPU/side-effect quota. This is integer point-cell policy, not a
  continuous trajectory, volume/AABB, gravity, Minecraft collision shape or physics.
- The integration wrapper reads through immutable resident-session `block` access
  and a caller-supplied solid predicate for opaque state IDs. It loads nothing,
  performs no I/O, changes no world entries/revisions/steps and persists no actor.

Reviewed eight `crates/ironleaf-sim/tests/movement.rs` bodies as source: exact
query order and counts, per-axis obstacles, integer/distance endpoint extrema,
i32::MIN bounded traversal, zero movement, solid/error starts, every-query budget,
and later-axis world failure preserving actor with visible callback effects.
No test ran; these descriptions are not runtime evidence.

Reviewed four `crates/ironleaf-integration/tests/movement.rs` connected bodies
after delivery. They describe crossing the signed resident boundary, an obstacle
in the adjacent resident stopping X while Y/Z continue, rollback when a later
cell is unloaded without implicit load, and query/start/zero-motion policies.
Token contents, resident count, entries, revisions, dirty/generations and session
step stay unchanged by movement. Temporary roots use bounded exclusive-creation
retries. No fixture was executed; no final source/fixture blocker remains.

## Authorized packet reference and next gate

[PACKET_EVIDENCE_LEDGER.md](PACKET_EVIDENCE_LEDGER.md) adds exact pinned reference
URLs, retrieval results and narrowly observed intention/selector/frame statements.
The parent authorized factual schema reference only, not generated dataset import,
implementation copying or blanket license inference. The raw documentation is
derived from Mojang bytecode/data; MIT presence, matching metadata/hash and
third-party success reports do not establish official completeness or underlying
rights. Stale prose counts and opaque schema gaps remain explicit.

Public rendering incidentally exposed derived implementation summaries and
unrelated schema prose; no implementation source or full schema JSON was fetched,
vendored, copied or translated. This prior exposure is recorded accurately, without
a legal clean-room claim. Secondary PR discussion similarly reports decompilation
derivation and approximate gaps; it is not independently verified runtime evidence.

The next precise packet milestone is a narrow original handshake/status adapter
behind an evidence gate. The parent can supply bounded pinned excerpts naming
each state/direction/packet ID, ordered fields/types/limits and transition rules,
with rights/provenance review. Resolve intention-selector differences (including
the candidate transfer selector), string measurement, frame/payload caps and
malformed/sequencing policies before schema enablement. The inspected prose alone
does not fill address/port/status payload details. No release profile activates
here. Login/auth/configuration/play/worldgen remain separately blocked, and any
runtime exchange requires separate authorization.
