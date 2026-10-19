# Original timed harvest and resource accounting

The existing ActionSequence, Actors, ChunkEditor, ToolWear, InventorySession and
GroundItems now compose a finite model harvest. Opaque material9/resource23/tool24,
durability10 and durations4/2 in fixtures are original synthetic inputs. They are
not Minecraft26.3 item, hardness, loot, pickup or movement facts. No product/native
entrypoint selects this profile or grants a starter tool.

MiningProgress captures the selected hotbar slot, exact held stack/wear, actor
handle/revision, world revision and current GroundItems logical tick at start.
Finish requires the same captured custody and an explicit positive duration to
have elapsed. Requests and correction ACKs do not advance that clock. Selection
away and back cancels progress; trusted correction cancellation preserves sequence
high-water and pending receipts. Existing ActionSequence handles start/cancel/finish
and deferred receipts; it is not replaced by a second prediction sequence.
Rejected finish receipts can be staged and committed through prepare_finish, so
an early accepted refusal cannot later acquire a block effect through replay.
Discarding any prepared progress response preserves all tracking fields.

MiningResources derives finite material and tool budgets from the actual bounded
world, inventory, cursor and ground-item state at trusted fresh initialization.
Restore checks the exact saved budgets and profile against that complete state.
Material in explicit world cells or item custody plus recorded hand destruction
must equal its original budget. Retained tools plus recorded broken tools must
equal the tool budget. Remaining durability plus all spent wear must equal the
original tool budget times durability. No refill, repair or unknown item is
silently admitted. Initialization is not permission to reset a running session's
budget. The default world state cannot be the counted material; implicit default
cells are not enumerated as a finite resource source.

prepare_harvest directly prepares the originating timed finish and retains that
exact guard alongside actual staged editor, tool, ground, menu and accounting
owners. It accepts no proof-only mutation API. A matching tool spends the explicit
positive wear cost (capped by remaining durability), removes one material block
and creates one delayed resource at the integer block anchor. Final use removes
the exhausted tool once. Hand mining removes one block, records one destroyed
material and creates no drop. The replacement is the editor's explicit default.
The complete world/inventory/ground/report preview is available before publication.
All fallible work precedes the direct, infallible commit; output rejection drops
all guards, retaining block, tool, items, cursor, revisions and attempt.

prepare_accounted_pickup composes the existing ground-to-storage transfer with
the same ledger. Exact ground/menu/actor/resource revisions, source stack and
availability still apply. Partial storage capacity keeps the remaining source;
cursor and auxiliary slots are not automatic collection targets. The accounting
preview comes from the actual pickup guards, not independent caller-made copies.

Errors from prepare_harvest publish nothing, including no prediction receipt.
A protocol caller must stage its refused request through the existing sequence
response path and admit that response before consuming it. Successful preparation
must likewise remain borrowed until complete output admission. This package does
not implement packet routing, a response sink, persistence or authenticated owner
binding, so the model helper alone is not a native replay/security boundary.

All cooperating owners must belong to one trusted session. Progress uses the
existing conservative actor/world revision rule and integer-anchor reach policy;
movement or inventory revision changes invalidate a captured attempt. Native
fractional geometry, support reconciliation, progress survival while moving,
direction controls, block catalog/harvest classes, qualified durations, item
components/entity packets, placement accounting, ground/resource terminal parts
and coherent checkpoint formats remain subsequent integration work. Restoring a
GroundItems clock alone does not authorize continuation of an old mining attempt.
The current controlled anti-mint guard, authentication, projection refusals and
writer fences are unchanged. Existing saves are not silently upgraded/refilled.

Tests simulate timed start/finish/cancel, tool switching, stale/replayed sequences,
malformed custody, overflow, discarded output, final use, hand loss and a composed
tool-to-block-to-drop-to-storage sequence against original owners. They do not
establish an actual Minecraft-client playtest, production mining compatibility,
native reconnect persistence or any vanilla world-generation parity.
