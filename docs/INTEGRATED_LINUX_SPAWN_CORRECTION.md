# Bounded saved-world spawn correction

Linux validation of integrated candidate
`4f46212481f23c0f5bc33e5a4547419db8fab269` reproduced a failure in
`world_session::tests::resumed_staging_preserves_saved_edits_and_selects_supported_disposable_spawn`
in both the workspace and Railway feature commands. The initial formatting,
all-target Railway Clippy and Linux release build passed. The new Linux durable
session-custody round-trip test also passed in both test commands. Cargo stopped
those commands at the failing test target; their partial counts are not full-suite
success evidence.

The legacy world-only spawn selector checked a single block column. After the
saved center acquired a block, it selected integer position `[0, 1, 0]`, whose
standing body extends outside the owned chunk. The newly integrated bootstrap
correctly rejected that position. This is a reproducible selector mismatch, not
evidence identifying the earlier real-client failure.

The selector now reuses `GroundMotionState::validate_body` for the full standing
footprint, head clearance and support, before staging the bootstrap. Support must
be exactly local fill state9, and body cells exactly local air state2. Unknown
states, missing support and failed block lookups cannot establish a safe spawn.
Selection remains center-first followed by the same bounded row-major256-cell
scan, with at most12 read queries per candidate and no world mutation. A valid
far-edge footprint remains eligible.

The existing saved-world regression now requires the deterministic valid interior
position `[1, 1, 1]` and independently validates its complete body. It retains the
saved-snapshot, item-count, input-count and subsequent durable-epoch assertions.
New regressions cover adjacent head obstruction, partial and unknown support,
read-only selection and a valid far-edge footprint.

The correction does not change movement admission, authentication, inventory
restoration or the refusal of native legacy zero-actor resume. Authenticated saved
player restoration and its centered coordinates are unchanged. Final command
logs, exact source/binary identities and remaining native-client/worldgen gates
are reported in the Linux validation receipt, outside the source/build graph.
