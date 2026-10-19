# Controlled material stack capacity

The authored ResourceYard now allows64 cobblestone units per ordinary stack.
Its original inventory owner still implements pickup, split, merge, quick move,
dragging, cursor storage and hotbar swaps. The old cap8 prevented a normal
eight-plus-one merge after harvesting; the authoritative model correctly refused
the client's nine-unit prediction under that old policy. This change repairs the
capacity policy rather than weakening prediction, replay or source checks.

CONTROLLED_YARD_COMPATIBILITY.md documents a separate explicit Legacy8 mode for
existing saves. The dedicated worker's source preserves that mode when its
trusted operator profile setting is omitted; Material64 requires explicit
selection. The original ResourceYard library API remains Material64. No current
deployment or saved state changes through this source-only compatibility work.

Fresh construction retains eight starter cobblestone units and one stone
pickaxe. The authored783 material blocks, material budget791, tool budget1,
durability131, output limits and admission/authentication rules are unchanged.
The material capacity is chosen before deriving the fresh source ledger.
Inventory and resource-ledger transactions continue to conserve that source.
Worn and undamaged tools remain singular through the original model, host
projection and resource/storage guards. No new inventory implementation is added.

The plain inventory and stationary item-entity wire cap is now64. A generic wire
codec treats item IDs as opaque: it does not identify a plain default pickaxe
from an arbitrary numeric ID. Damage-bearing wire stacks remain intrinsically
singular; the host binds undamaged tool identity and enforces its singular model.
Unknown components remain unsupported claims, and malformed/overflow counts are
refused. Sixty-four still uses one VarInt byte, preserving the preflighted packet
size and queue bounds. Actual client output remains an independent acceptance gate.

The v3 record already carries inventory capacity and resource profile. Resource
resume now restores the validated saved capacity, rather than reconstructing an
eight-capacity inventory. The configured profile must still match exactly.
An old eight-capacity tool-yard record is incompatible with a Material64
template and is refused with its
borrowed custody and record preserved. There is no automatic upgrade, refill,
regeneration or new source budget. A future deployment must explicitly account
for that incompatible temporary test save; this source change does not deploy
or replace it. The explicit Legacy8 template can resume its matching record
unchanged. Legacy ground/motion and explicit hand-only profiles retain8.

Finite default facts were relayed from private26.3 pin
70d6596173e53d4191e0b815ccc6f1af45bda098: unmodified cobblestone64 and stone
pickaxe1. The outside-product receipt material-stack-limit-facts-70d65961.json
has SHA2566e30efe59a1db411f3ef2d418d474e17c51d108b7a1f6d340243621ffdfeaa00.
It preserves file/blob hashes, precise anchors and the specialist's source
exposure. Static defaults are separate from runtime overrides and observed client
behavior. No reference implementation or generated registry dataset is imported.

Original bounded tests cover wire counts9/63/64, malformed65, full46-slot
content and component restrictions. Controller and framed tests exercise actual
owned transfers and record restoration across the former eight-unit boundary;
their synthetic transport is not an authenticated Minecraft-client playtest.
Full final-commit checks and changed-path review remain required before release.
Crafting recipes/results, armor, offhand effects, general item physics, complete
tool/effect semantics and exact vanilla world generation remain unfinished.
