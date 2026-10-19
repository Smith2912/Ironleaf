# Controlled resource-client yard

This is an original integrated controlled-test candidate. It connects the existing
survival owner, motion model, timed mining, inventory transactions, ground-item
custody, resource ledger, v3 records, bootstrap and native session reservation.
It is not vanilla world generation or a completed Minecraft server.

## Behavior and authority

The dedicated Railway test binary selects an authored cobblestone yard, eight
starting material units and one stone pickaxe in the second hotbar slot. Generic
configuration constructors retain GroundOnly. No new peer-controlled option,
environment selector, authentication exception or resource grant is added.
The fixed Railway60 policy, service identity/membership, deadlines, namespace,
epoch and confirmed file/directory requirements remain in their existing paths.
This source selection has not itself launched or deployed the candidate.

The fresh ledger derives from the complete existing yard: 783 world blocks plus
eight inventory units give a material budget of791; the tool budget is one with
131 available wear units. A resume never recreates either budget. World material,
storage, cursor, drops and destruction share the existing conservation equation.
Remaining tool wear plus spent wear, and retained tools plus broken tools, are
checked independently. Inventory growth through pickup uses the pinned total
resource source rather than the old inventory-only nine-item ceiling.

Each successful tool finish prepares its whole six-packet bundle before any
world, tool, ground, menu or ledger commit. The plan contains block and complete
inventory updates followed by entity spawn and metadata. The fixed outbox has
eight512-byte payload slots. There is no allocation after committing that plan.
Failed preparation drops the guards unchanged. A later transport failure retains
the committed world, worn tool and ground source for coherent terminal saving.

Trusted ticks publish or collect at most one ground item per call. Saved drops
are paired again after loading and the correction ACK, before advancing physics.
Pickup delay uses the saved resource/motion clock. Full storage leaves the source
unchanged; partial pickup retains the same ground ID and sends remaining-stack
metadata. Full pickup sends the original source amount, then removal. All pickup
inventory/entity payloads precede commit. Cursor/crafting/offhand slots are not
automatic pickup destinations. Ordinary inventory actions still use the existing
storage/cursor owner; worn tools require exact server-derived hash predictions.

The original drop policy anchors each item at its block-relative position with
zero initial movement and NoGravity=true. This is a restricted controlled mode;
moving items, fluids, item merging/despawn and universal client physics behavior
remain unfinished. Partial pickup sends metadata without claiming exact vanilla
partial-collection animation parity. IDs derive monotonically from saved ground
IDs, reserve the player ID, and refuse unsupported ranges before harvest commit.

## Finite reference facts

The private reference pin is
`70d6596173e53d4191e0b815ccc6f1af45bda098`, version26.3/protocol777/
DataVersion5023. Read-only specialists matched every inspected local file's raw
Git blob against a fresh, untruncated pinned tree manifest. ROOT authored the Rust
from finite relays; no reference bodies, archive, assets or generated registry
dataset enter the product or build graph. Historical exposure and notices remain
accurate; this is not a legal clean-room or rights-clearance claim.

The three frozen outside-product relays are:

| Relay | SHA256 |
| --- | --- |
| entity-wire-facts-70d65961.json | d3e3af2914eab6f6faac81ebb4548cca343ec758bf9e2937a9fa49da23cf1459 |
| tool-stack-policy-facts-70d65961.json | 069f218ef83543ff686a1ff7b7e28c4da6d1899787f6c39abd1c71efe2e04994 |
| tool-mining-motion-facts-70d65961.json | 6390fdc5cd95babb7d27f9928ef77743604ff26f4ee7269688090dde2e6aee17 |

The old relay's pickaxe733 binding is superseded by the independently re-audited
collection-aware count. See [tool projection correction](TOOL_ITEM_PROJECTION_CORRECTION.md)
for its source identity, finite assumptions, real-client failure and test limits.
The original relay is preserved rather than overwritten.

Selected facts only: cobblestone state14/item62, stone pickaxe item1037/default
damage0/durability131, item entity72; AddEntity01, metadata65, collect7f,
remove4e, bundle00. The26.3 AddEntity movement field precedes three rotation
bytes and uses LP encoding; only exact-zero00 is supported here. Metadata
NoGravity5 uses Boolean serializer8; item field8 uses stack serializer7.
The one supported component addition is DAMAGE3/nonnegative VarInt/count1.
Raw patches place both counts first; hashed requests place added entries before
the removal count. Default damage0 inherits an empty patch. Positive damage
predictions use CRC32C over integer tag8 plus four little-endian value bytes;
the result travels as a big-endian fixed32 hash. Unknown patches stay refused.

Sources and exact line/file hashes are in those relays, including
[pinned packet declarations](https://github.com/Smith2912/minecraft-server-reference/blob/70d6596173e53d4191e0b815ccc6f1af45bda098/reference/26.3/src/net/minecraft/network/protocol/game/GameProtocols.java)
and the [official Guava byte-order API contract](https://guava.dev/releases/33.4.2-jre/api/docs/com/google/common/hash/Hasher.html).
The exact resolved Guava dependency version is unavailable in the retained source
metadata. These are source-derived facts and original synthetic vectors, not
executed vanilla captures or actual client acceptance.

## Movement and mining limits

The binary's explicit normal-air scalar subset is float jump0.42 promoted to
double, gravity0.08 and float vertical drag0.98 promoted to double. The existing
four-block per-axis work bound and horizontal speed allowances remain original
policies. Full-cube Y/X/Z collision is supported by the original model. Slabs,
stairs, stepping, fluids, effects, complete vanilla movement timing and real-client
jump compatibility remain unproved; the scalar subset does not establish parity.

Mining supports the grounded, no-effects cobblestone/pickaxe profile. Committed
airborne movement cancels an attempt; airborne starts/finishes receive an explicit
refusal. Baseline full-progress samples are15/200 for tool/hand, while vanilla's
early-stop threshold uses11/140 inclusive samples (10/139 elapsed intervals).
This candidate uses10/139 trusted elapsed intervals for its readiness gate.
It does not implement vanilla delayed completion after an earlier stop, or all
wrong-tool speeds/effects/enchantments. Suitable-tool harvest creates one source
drop and spends one wear unit; hand destruction creates no resource drop.
Tools that exhaust wear disappear once, with broken-tool accounting retained.

## Evidence and remaining gates

Fourteen original wire tests cover exact restricted payloads, typed damage hashes,
canonical parsing, truncation and bounds. Eleven controller scenarios cover
harvest/wear/break, delayed/full/partial pickup, stale/replay, airborne refusal,
output-preflight rollback and active-attempt erasure through actual v3 codecs.
The native framed sequence uses the binary's exact movement preset, fragmented
requests and partial writes through configuration/loading/ACK, walk/look/sprint/
crouch/jump/landing, dig cancel/finish, pickup, damaged-tool cursor/storage moves,
close, placement, correction ACK and terminal v3 reprojection. A separate real
scripted write failure preserves committed resources. A midair reload preserves
velocity, tick and held-jump state without a new jump grant.

The Unix-only new regression covers actual pending-drop save/reopen, growing
inventory10>fresh9, worn-tool/clock preservation, second save/reopen and a temp
output collision retaining the prior file and private custody. Its execution is
pending the existing Linux qualification environment. The five known Windows
world-session directory-confirmation failures are not reclassified as passes.
Full final Linux tests/lint/release and real-client acceptance are required before
promotion. No binary execution, merge, deployment or client test is implied here.

Live503c1667 inventory acceptance remains separate. This candidate cannot silently
upgrade a legacy save to resource authority; a future approved test deployment
needs an explicitly fresh owned test save. Recipes/results, armor, offhand item
effects and other usable-item effects remain unfinished. Exact world-generation
parity remains separate and unverified; this authored yard proves none of it.
