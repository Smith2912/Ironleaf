# Owned motion configuration through native admission

The original bootstrap now owns the movement choice for both private saved
reservation and post-authentication projection. assemble_motion requires an
explicit MotionProfile and policy. It introduces no numeric default. Immutable
profile getters expose the already validated model configuration without changing
time, intent, geometry or state. The template must retain all initial bootstrap
packets and have no loaded or batch receipt before it can select saved projection.

SessionStore::prepare_bootstrap_reservation derives mode, policy, profile and
starting tick from that same bootstrap. All native entrypoints pass their owned
bootstrap to this reservation path. The authenticated pipeline derives saved
projection from the identical owner only after sealed service UUID evidence,
allowlist and saved-identity matching. Existing configuration boundaries, output
reservation limits and evidence-policy checks remain in place. The immutable
template cannot independently switch profile between reservation and admission.
Legacy public reservation helpers remain compatible.

Projection failure freezes the store and retains decoded world/player/inventory,
cursor, optional motion and the writer reconciliation fence through the existing
typed failure owner. No failed projection becomes a fresh starter inventory.
Original tests compare private reservation and re-projection bytes, exact motion,
all inventory roles and cursor; invalid geometry and a drained template retain
the complete record and fence. These tests do not mint service identity evidence
or establish successful online authentication.

Three original BoundedConnection simulations exercise the explicit mode through
configuration, loading, initial ACK, original frame parsing and terminal handback.
Movement arrives coalesced, split within a frame and byte by byte. Input/client
tick packets grant no physics interval; the explicit server tick applies one
coalesced jump step. Cursor pickup/right drag spans a silent tick, correction ACK
preserves midair velocity/time, selected-slot placement debits one item, and dig
cancel/finish sequences require a fresh attempt. The terminal v2 record roundtrip
retains motion and all seven remaining items. Failed output retains cursor seven
plus storage one; a fragmented malformed packet retains cursor eight, pending
correction and unchanged motion. These are simulated transports and byte records,
not native online authentication, a filesystem reconnect or a Minecraft client.

All three native entrypoints still assemble the legacy ground-only bootstrap.
This package provides the configuration route needed for an explicit future
motion selection; it does not enable jumping on Railway or choose a qualified
26.3 physics profile. Tests use the existing original binary-fraction profile
(0.5 impulse, 0.125 gravity, drag 1, fall bound 4). Target-version profile facts,
client trajectory compatibility, native activation and real-client acceptance
remain separate gates. Crafting recipes/results, armor, offhand effects, tools,
harvest drops/pickups and exact vanilla generation remain unfinished.
