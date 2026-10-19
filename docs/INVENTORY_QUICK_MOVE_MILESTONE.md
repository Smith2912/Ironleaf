# Controlled authoritative shift-click

The human Minecraft 26.3 retest of deployed `b1c49935` reported normal/fast
pickup/place, right split/merge and left/right dragging working, with shift-click
still missing. Stone blocks visibly broke without giving items. That is a
separate unfinished tool/drop path, not evidence of complete survival mining.
This source followup implements shift-click over admitted storage and hotbar.
It is not deployed merely because the preceding drag milestone was approved.

## Original storage policy

`InventoryAction::QuickMove { slot }` stages through the existing inventory/session
prepare/commit owner. A non-hotbar storage source targets the hotbar; a hotbar
source targets non-hotbar storage. Destinations use ascending internal order.
Compatible nonfull stacks receive items before empty slots. Transfer stops when
the source is empty or every destination has been considered; any remainder
stays in the original source. Incompatible/full slots remain unchanged.

Cursor and cursor-return origin are preserved, including when holding an item
while shift-clicking. Equipment, crafting, offhand and outside slots never enter
this routing. Empty sources and full destination groups are valid no-ops; like
other accepted actions they advance the transaction revision. Invalid layouts,
source slots, stale revisions, staging limits and revision overflow retain the
existing atomic refusal behavior. Work is bounded by two scans of the admitted
layout, at most 256 slots, with one existing fallible candidate allocation.

The player menu maps main storage slots 9..35 and hotbar 36..44 through the
existing original mapping. Mode 1, buttons 0/1 select the new model action. Both
current and previously issued in-flight state IDs require exact component-free
changed-slot and carried postconditions matching the server-derived candidate.
Client item/count claims never install state. The existing finite history,
semantic replay identities, stale/future-state refusal, authoritative resync and
output-before-commit sequence apply. A successful publication interrupts any
item-free drag intent; failed encoding retains live inventory/cursor/history.
Placement continues to debit the selected authoritative slot.

## Evidence boundaries

Pinned [Pumpkin protocol declarations](https://github.com/Pumpkin-MC/Pumpkin/blob/c7a234ab8a3b3296d68a5f40411995920e11528a/crates/pumpkin-protocol/src/java/server/play/click_container.rs#L104-L167)
identify QuickMove as shift-click and encode it as mode 1. Pinned
[Minestom click API declarations](https://github.com/Minestom/Minestom/blob/704be783b63cfb0666f38f527f90f5d118cffae3/src/main/java/net/minestom/server/inventory/click/Click.java)
distinguish left and right shift clicks. These facts do not qualify all 26.3
menu routing, armor/crafting priorities, component rules or destination ordering.
The storage policy above is original and explicit. Full prediction matching and
a later real-client retest provide finite compatibility evidence, not universal
vanilla semantics. No foreign handler, implementation or fixtures are imported.

Tests must cover conservation, merging before empties, partial capacity,
incompatible stacks, held cursor, both storage directions, no-ops and invalid
layouts. Host sequences must cover exact predictions, stale/replayed actions,
failed output, drag interruption, placement, close/disconnect and fragmented
transport. Record final immutable full checks and independent review separately;
do not describe a compile check or synthetic fixture as an actual client result.

Tools, hardness, harvesting/drop eligibility, dropped entities and pickup remain
unfinished. No starter pickaxe is added as a visual substitute for those rules.
Fresh deployment replaces the temporary container save and requires separate
human approval, followed by visible shift-click and reconnect acceptance.
