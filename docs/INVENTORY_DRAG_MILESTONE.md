# Controlled cursor distribution followup

This records the distribution implementation published as `b1c49935`. The later
human retest reported the requested inventory actions working except shift-click;
the separate [quick-move followup](INVENTORY_QUICK_MOVE_MILESTONE.md) supersedes
the shift-click exclusion below. Other observations and limitations retain their
original milestone scope.

The deployed parent `ad6d0467` reached authenticated Play and saved a client
session, but recorded 31 inventory refusals (`unsupported-slot`/`unsupported-mode`).
The three/four-request groups fit mode5 drag gestures; the old diagnostics do not
record their buttons, so that explanation remains an inference. Actual visible
cursor and digging acceptance remains open. This followup is not deployed merely
because its parent was approved.

## Original implemented policy

The existing inventory/session prepare/commit owner now stages a `Distribute`
action with a fixed 256-bit destination set. Every target must be admitted storage,
nonfull and empty or the same item as the cursor. There must be 1..cursor-count
unique targets. EvenEach uses the initial count divided by target count, rounded
down, clipped to each capacity; undelivered portions remain on the cursor without
redistribution. OneEach transfers one per target. Invalid preparation and a
discarded output preview change neither inventory nor cursor/revision.

Mode 5 left 0/1/2 and right 4/5/6 collect start/add/end intent. Start/add own no items,
publish no inventory state and require an unchanged component-free prediction.
Only add selects storage; start/end do not interpret the wire slot as a drop.
Targets are unique, capped at 36 and at the starting cursor count. The gesture pins
the inventory-session revision, published wire state and cursor, and expires
after 200 server ticks. Any output publication interrupts its item-free intent.
Closing or disconnecting retains the existing cursor/item custody behavior.

End derives the entire transaction from server storage and requires the complete
changed-slot and cursor predictions to match, including at a current state ID.
Existing server-issued state windows and full semantic replay identities apply.
Authoritative output is encoded before committing the transaction/history or
clearing intent; output failure retains every live item owner. Middle/creative
fill, shift/drop, crafting, armor, offhand and item effects remain unsupported.

Refusal diagnostics retain only numeric mode/button/slot/changed-slot count and a
closed older/current/future category, tied to the last refused request. No item
identity, item counts, component hashes, raw payload or peer identity is logged.
The existing first-eight extra refusal-line bound remains unchanged.

## Evidence and compatibility limits

Finite phase scalars and broad even/one-per-slot intent were observed in pinned
maintainer declarations/documentation/tests, not copied implementation:

- [Pumpkin scalar mapping](https://github.com/Pumpkin-MC/Pumpkin/blob/c7a234ab8a3b3296d68a5f40411995920e11528a/crates/pumpkin-inventory/src/container_click.rs)
- [Minestom phase tests](https://github.com/Minestom/Minestom/blob/704be783b63cfb0666f38f527f90f5d118cffae3/src/test/java/net/minestom/server/inventory/click/ClickPreprocessorTest.java)

These projects do not establish every 26.3 rounding, capacity, target eligibility,
duplicate/order or prediction-timing rule. The arithmetic above is an explicit
original controlled policy, not a universal vanilla inventory claim. Matching
client predictions checks one observed transaction; it is not a registry-wide
compatibility certificate. A real 26.3 client retest is required after full checks,
review and separate human merge/deploy approval.

The source fixtures test atomicity, conservation, interruption, replay, malformed
phases, output failure and fragmented/coalesced flow. Synthetic tests must remain
distinguishable from human observations and exact vanilla generation comparisons.
