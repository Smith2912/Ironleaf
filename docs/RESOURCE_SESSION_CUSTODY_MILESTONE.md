# Original paired resource record and terminal custody

Ground-item state and the finite resource ledger now travel as one optional
ResourceSessionSnapshot in the existing FractionalSessionParts and SessionCustody
handback. This extends the existing owner/save path; it introduces no second
survival/session owner or separate save file. Its capture performs the fallible
ground snapshot copy while the original owners still exist. restore_owners uses
the saved ledger, exact ground revision/tick/next ID/deadlines and explicit caller
capacity limits and an independently selected expected profile; profile mismatch
refuses before ground allocation. It never derives a fresh budget, resets wear
or refills items.
Ground owner capacity limits are policy inputs, not persisted snapshot fields.

The storage crate uses primitive DTOs and has no integration dependency. A paired
resource section selects canonical PlayableRecord v3. It follows an always-present
motion count (which may be zero), then a96-byte profile/ledger/ground header and
45 bytes per ground item, capped at256 items. A plain ground stack's wear tag and
payload must all be zero; tools have canonical count-one wear. When resources are
absent, the existing v1/v2 byte formats remain exact. An empty ground list does not
erase resource mode, spent/broken counters or next-ID history.

Typed validation and the allocation-free encoded scan apply complete nested size
bounds, canonical IDs/order, exact chunk membership, profile and stack semantics,
one actor/identity association, and all material/tool/durability equations before
decode allocation. Resource records use the existing37/42-entry actor shapes,
including the final private cursor. Profile IDs remain opaque original values,
including zero when the two item roles differ; no Minecraft mapping is inferred.
Tools, inventory roles, cursor and ground metadata convert without dropping wear.
Malformed budgets, unexplained loss/refill, unknown items, oversized lists,
truncations and trailing/noncanonical data refuse without repairing the input.

Legacy SessionCustody still enforces configured item23, plain stacks, max8 per
stack and at most8 total items. Explicit resource custody instead requires the
complete v3 profile and resource equations over the saved world and all item
locations. The existing fixed byte/slot/entry limits remain; a record that cannot
fit refuses while the borrowed live owner remains intact. This is serialization
custody, not permission to enable native mining or to reset a session's budget.

Native projection currently refuses any resource section before copying private
staging, in both ground-only and motion-configured paths. The original saved
owner, identity and cursor remain available after refusal. The generic
PlayableOwner also refuses sections it cannot retain and keeps its reconciliation
marker; it cannot silently rewrite them as an older format. The existing native
inventory-only count guard, sealed identity/allowlist checks and writer fences
remain unchanged. This initial custody milestone did not activate resource mode.
The subsequent RESOURCE_GAMEPLAY_OWNER_MILESTONE.md connects the explicitly
configured survival owner and complete terminal extraction. Legacy
restore_with_motion still explicitly refuses resource staging.
That constructor consumes private staging on failure; it must not receive the
sole authoritative terminal handback. Native borrowed projection checks first.

Original tests cover literal v3, every truncation, canonical/shape/accounting
failures, unchanged v1/v2 formats, high clocks/IDs/counters, opaque zero IDs,
host inventory/cursor/wear/resource roundtrips, borrowed failure preservation and
both native projection refusals. A Unix filesystem test commits/reopens one v3
record through the existing file-and-directory barrier, then injects partial
temporary output and verifies unchanged committed bytes and blocked reload.
Codec, model and filesystem simulations remain distinct from actual-client or
authenticated native reconnect acceptance.

The subsequent owner milestone implements the FractionalSurvival resource bundle,
fractional geometry/support reconciliation, coupled clocks and ledger-backed
placement/inventory changes. Native clock/selection routing, qualified
tool/component/entity packets, harvesting facts and native checkpoint policy
remain unfinished. These record and owner extensions do not activate a live
pickaxe/drop implementation. No world-generation
parity is established, and no existing save is automatically upgraded/refilled.
