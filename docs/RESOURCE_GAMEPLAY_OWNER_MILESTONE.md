# Resource gameplay in the original survival owner

This branch connects the existing timed mining, typed tool wear, ground-item
custody, inventory transactions and resource ledger to `FractionalSurvival`.
It is an explicitly configured owner-level mode, not native client activation.
The original implementations and previous storage format are reused.

## Ownership and admission

`restore_resource_mode` requires a complete paired resource snapshot, the exact
resource profile, explicit capacity/reach/timing policies and, when present,
an explicit motion profile with the saved logical tick. It does not initialize
a fresh budget or replenish a resumed inventory. Legacy constructors retain
their previous item/count rules and reject resource custody.

The resource mode stages timed harvest, actual tool wear/removal, delayed ground
items, accounted pickup, inventory/cursor transactions and placement against the
same owned world and ledger. Preparation does not publish effects. Callers must
admit the complete response before committing the prepared guard; discarding it
retains world, inventory, cursor, revisions, ledger, clocks and action receipts.
Mining progress must use the configured profile and timing at both start and
finish. Selection changes cancel the existing attempt; the composing host still
owns the original action sequence and must not replace it to reset replay state.

Only an explicit trusted next-tick operation advances time. Motion mode commits
its physics and resource clock together. Packets and correction acknowledgments
grant no elapsed mining or pickup time. Ground-only mode refuses removing the
support immediately under the player. Explicit motion mode reconciles support
loss against the staged world before the harvest becomes visible.

Complete session retirement captures paired ground/ledger state before retiring
the actor. Tuple-only and world-only extraction refuse resource sessions and
return the owner unchanged. Host wrapper world-only methods now also return a
fallible result retaining their complete wrapper on refusal.

## Verification and limits

Seven owner-level sequence regressions cover cancellation/restart, early finish,
wear/drop/delayed pickup, inventory split/merge/offhand custody, placement,
stale/replayed requests, discarded prepared output, capacity refusal, configured
timing, retained retirement/restore and synchronized motion/resource clocks.
All identifiers and motion/timing values in these fixtures are explicit original
test policies, not claimed Minecraft 26.3 constants or vanilla physics.

Default native admission still rejects this mode. The component-free inventory
projector cannot represent its general tool/drop state. The subsequent
RESOURCE_HAND_HOST_MILESTONE.md adds an explicit hand-only host projection for
plain mapped items and no ground entities. The later
NATIVE_RESOURCE_HAND_MILESTONE.md describes the explicit hand-only native
reservation and persistence policy. There are no qualified protocol777 mappings
yet for dropped-item entities, item metadata, pickup/removal or pickaxe
identity/damage components. This branch
does not fabricate those mappings, enable live tools or establish a client
playtest result. Crafting recipes/results, armor, offhand effects and exact
vanilla world generation remain separate unfinished work.

## Windows checkpoint correction

Two historical Windows barriers are distinct. `LoadSync` permission failure came
from flushing a read-only regular checkpoint handle. Directory durability is
separately unsupported by the current Windows directory helper. Reload now opens
the same regular file once with Windows write access for flushing, while probe
and commit preflight remain read-only; no create, truncate or reopen is added.
The focused Windows regression reaches the explicit `DirectoryUnconfirmed`
refusal and verifies unchanged target/lock bytes and retained cursor custody.
It does not claim confirmed Windows directory durability or a full Windows pass.
