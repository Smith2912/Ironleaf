# Controlled F-key hand swap

The retained Minecraft 26.3 protocol facts identify ordinary swap-offhand as
PlayerAction7 with sequence0. This followup connects that control to the
original inventory transaction owner. It adds no foreign implementation and
does not qualify universal vanilla inventory or item behavior.

With an owned offhand, an acknowledged position and no deferred inventory close,
the control swaps the server-selected hotbar stack with offhand. The existing
layout resolves both slots; packet block coordinates grant no item authority.
Whole stacks retain their count, identity and wear. Cursor custody, selected
index, resource budgets, ground items and simulation clock remain unchanged.
The same guarded path supports both explicit yard capacities8 and64, with
tools remaining singular.

The complete authoritative inventory snapshot is encoded before committing the
candidate. A failed preparation publishes no swap, mining cancellation, drag
interruption or click-history change. Successful publication cancels active and
delayed mining and expires the previous menu prediction window. It preserves
the action sequence high-water and pending acknowledgement. Repeated ordinary
zero-sequence presses are distinct controls and each swaps the current hands.

While a position correction or deferred close is pending, the existing
authoritative refusal/reconciliation path preserves hand contents and mining
custody; it may publish the existing inventory/block correction. A positive
sequence7 remains refused under the existing ordered receipt policy. Layouts
without owned offhand also retain refusal. No close is consumed by a hand swap.

Tests use original model, scripted transport and owned temporary save fixtures.
They are separate from a real Minecraft-client playtest. Final immutable full
tests, lint/build and independent review remain required for qualification.
The live ba5 build and its temporary physical save remain untouched for the
deferred client test; source qualification alone does not approve a rollout or
preserve those bytes through container replacement.

The later `COLLECT_TO_CURSOR_MILESTONE.md` connects bounded double-click
collection. VOLUNTARY_DROP_CUSTODY_MILESTONE.md subsequently connects controls4/5
and owned-menu/cursor drops through paired stationary ground custody.
HELD_ITEM_CONTROLLED_MILESTONE.md subsequently connects the one supported block
placement from the owned offhand. Release-use6, stab8, armor, crafting recipes
and general offhand item-use effects remain unfinished.
