# Original typed tool-wear custody

The mining lifecycle needs tools to retain their state through inventory and
checkpoint transactions before harvesting can be admitted. Existing Stack,
InventorySession, Actors and the length-delimited actor record are reused.
ToolWear retains unsigned damage and a positive maximum, with damage strictly
below maximum; exhausted tools are represented by absence. A tool has count one.
Plain stacks retain their existing construction and transaction behavior.

Merge compatibility includes wear. Click, split, quick-move, drag, swaps,
auxiliary custody, cursor return and close preserve the complete stack. Equal
tools cannot merge above one, and unequal wear cannot merge. The existing
sixteen-entry exact replay history remains intact. Its explicit authored value
width ceiling increases from10 to20KiB to include typed wear in all41 slots;
queue counts, Railway resources and limits are unchanged. This compile-time
ceiling is not a claim about allocator or process-stack peaks.

Actors::prepare_tool_wear is a trusted effect primitive, not mining permission.
It checks owner handle, actor revision, exact slot/stack, positive cost, staging
bounds and revision overflow, then prepares a complete inventory preview. The
caller can encode/reserve output before an infallible commit. Dropping it changes
no wear, count, dirty state or revision. A final use removes the tool once; a cost
larger than remaining durability spends only the remaining amount. Replayed or
stale custody cannot wear a replacement tool. Generic debit reconstruction now
preserves complete stack metadata too.

ILARv2 adds a wear-presence byte to each occupied stack and two unsigned32-bit
wear fields for tools. Records with no wear remain byte-identical canonical v1;
v2 without any tool is refused. Tools with count other than one, zero maximum,
exhausted/invalid damage, invalid tags, truncations and trailing data refuse.
Shape bounds precede version scans; exact version-aware byte budgets precede
record allocation. The allocation-free combined PlayableRecord association scan
uses the same typed stack reader, preserving identity and optional motion checks.
Generic actor checkpoint/reload retains wear without a durability refill.

The controlled eight-block SessionCustody, FractionalSurvival and component-free
packet projector explicitly refuse wear. Their item-count anti-mint ceilings,
sealed identity checks and writer fences remain in place. No starter pickaxe,
wire item/component mapping, changed mining duration, harvest grant, ground-item
entity, collection behavior or live tool support is introduced by this package.
Those are subsequent pieces of the tools/drops/pickups milestone. In particular,
legitimate harvested growth needs a coherent block/drop/inventory resource ledger;
removing the old item ceiling would not establish that authority.

Original tests use opaque internal item24 and synthetic durability10. They assert
no Minecraft26.3 registry, damage-component, hardness, harvesting or timing fact.
Inventory and record simulations, output-discard, final-use/replay, exact budgets,
malformed records and combined identity/motion roundtrips remain distinct from
native authentication, filesystem reconnect and Minecraft-client acceptance.
