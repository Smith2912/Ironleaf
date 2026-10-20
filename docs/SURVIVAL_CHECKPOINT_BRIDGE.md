# Inactive controlled survival conversion

This original component connects the accepted `ControlledSnapshot` shared view
to the accepted `SurvivalRecord` codec. It changes no launcher, active profile,
authentication rule, native menu, store, save file or deployment. Its item IDs,
durabilities and intervals are caller policy, not native compatibility facts.

`BridgePolicy::new` receives independently trusted world/identity/rule bindings,
the exact authority configuration and context, the immutable wood/stone source
budget, and the complete canonical protected **position/state** baseline. The
baseline is bounded, unique and sorted by local x/y/z. Neither source budget nor
protected history is inferred from the checkpoint being admitted. The caller
must supply the actual authenticated template/source provenance; a type name or
balanced record does not establish it.

`capture_encoded` borrows the actual C0 view through every fallible private
capture, record validation and encoding operation. It compares the supplied
`CaptureFence` with actual actor/menu/world/ground/resource observations, including
the historical next item ID and optional persisted generation. It uses bounded
world capture and checked private allocations. Failure drops candidate data and
leaves the same live actor, inventory, cursor, table, clock, IDs, ledger and request
context usable. No actor retirement is used as an encoding probe. Returned bytes
are candidate data, not a transport permit or durable save receipt. A future
writer must retain the appropriate source/generation fence through publication.

The record contains the unchanged resource-free base layout: one actor with 41
player cells followed by its cursor, one identity, and optional motion. The outer
survival record owns the nine table cells, complete ground revision/tick/next-ID/
availability, exact profile/rule binding, and separate wooden/stone tool budgets.
It counts every physical item once. All complete material and per-type wear
equations are revalidated by the existing B codec.

The bridge additionally requires exact expected source budgets and protected
positions, including rejecting moved, missing and added protected cells even when
all material counters balance. Unknown states are rejected by the complete B
world validation. Simultaneously nonempty player crafting inputs and retained
table cells refuse admission. No unknown state or inconsistent custody is erased,
normalized, replaced, migrated or converted to a fresh source.

`restore_record` borrows the original record while it validates and constructs a
private candidate. A later geometry or motion refusal still leaves that record
unchanged. The saved profile never selects active policy: the exact externally
trusted configuration is used. A present motion requires a separately trusted
`MotionProfile`; existing motion conversion and authority kernels preserve its
exact fractional position, velocity, contact and controls at the retained ground
tick. An absent motion stays absent, including when a validating profile is
provided. No position rounding, zero-time refill or new jump edge is introduced.

Reconnect routing follows the already established `SessionCustody` contract:
serialized actor, identity and motion associations are slot 0/revision 0. Actual
live actor/menu revisions are capture-fence evidence, not persisted permissions.
Restoration uses a fresh connection-local `InventorySession::with_cursor`, so
menu revision and cursor-origin routing reset while exact owned stacks remain.
Nonempty table cells become withdrawal-only retained custody. Old table IDs,
request tokens, action receipts and mining proofs do not survive as permission.

`ExternalGeneration::new` requires positive agreeing externally supplied
observations before `ChunkEditor::from_stored`. This only checks consistency of
the supplied binding. It does not inspect a file, acquire a writer lock, prove
freshness or prevent filesystem rollback. Those guarantees must come from the
future store/session receipt and atomic generation-fenced writer.

The focused tests use real empty-inventory gathering/crafting/two-pick building
before encoding, with wooden damage 4, stone damage 1, wood/stone source 24/4,
empty ground next ID 9 and tick 20. They cover exact cursor/input/table custody,
nonempty drop metadata, canonical reconnect associations, midair restoration,
quota/fence failures and a subsequent legitimate action, balanced protected-cell
tampering, per-type wear tampering and late private geometry failure. These are
parametric in-memory/byte conversion checks. No filesystem durability, native
packet/table UI, real client reconnect or live-save acceptance is claimed.
