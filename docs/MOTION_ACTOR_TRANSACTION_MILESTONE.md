# Original actor, motion, world-edit and correction transactions

Controller preparation followup: prepare_current_correction stages an initial
or replacement correction from the existing owned snapshot, without a physics
step. It derives the current actor/world revisions and exact motion stamp,
preencodes the retained velocity, and borrows the host through commit or discard.
Initial/replacement intents enforce the existing pending-state and fresh-ID
rules; output reservation must precede commit. Its inline guard is bounded to
768 bytes, including the existing 512-byte output payload. New original codec
sequences cover failed reservation, malformed retry, stale superseded ACK,
preserved midair velocity, exact terminal item/motion handback, and the next jump
edge remaining available after initial correction and matching ACK. This helper
is preparation for controller wiring; it is not active native jump support.

This package connects the checked parameterized motion model to the existing
FractionalSurvival actor, world and inventory owners. It does not enable jumping
in the active packet controller or native service. No production physics profile
is selected. The preceding checked source remains preserved on its own branch.

FractionalSurvival retains optional PlayerMotionState inside its complete owner.
Only a fresh unchanged owner can enable an explicit MotionProfile. Legacy
operator movement refuses this mode; it cannot publish arbitrary coordinates
around the physics owner. Exact fractional feet determine actor anchors and
action reach, while placement tests the complete fractional body and stance.
The old ground-only policy remains unchanged for owners without motion.

prepare_motion_step checks actor/world revisions, then stages one exact next
trusted tick against known default/fill cubes inside the controlled dimension.
Unknown cells, excessive work or malformed time return no publication. Physics
and the existing actor position guard are retained together with a borrowed
world and fractional position. Cell crossings advance the existing actor
revision; same-cell motion retains it. The exclusive preview prevents edits or
inventory mutation before commit. A dropped preview leaves all owners unchanged.
Commit has no callback, allocation or fallible operation. Trusted physics does
not consume a client-input slot; its caller must provide the bounded scheduler,
and the existing action ceiling still refuses an exhausted owner.

World edits also reconcile phase before publication. Place/break prepare the
new world, inspect physical contact against that candidate and retain a motion
preview before publishing either world or inventory debit. Removing support
clears grounded state; adding support settles nonascending velocity. Positive
ascent remains airborne. Reconciliation changes no position, tick, controls or
jump-edge consumption and applies no impulse or gravity. This permits immediate
disconnect/restore after an edit without inventing a physics tick. Any failure
drops candidate world, debit and phase previews together.

The named FractionalSessionParts carries world, actor, cursor and optional exact
MotionSnapshot. Its explicit restore reuses all existing layout, item identity,
count and boundary checks, validates the snapshot's actor anchor and physical
geometry, and accepts an explicit trusted tick rebase/profile. It does not first
center or ground an airborne saved position. Legacy triple extraction refuses
present motion and returns the complete owner. Actor retirement errors likewise
retain motion, clock, world, inventory and cursor. Constructor failures consume
staging, so native projection must keep original saved custody until success.

PendingTeleport can retain a MotionStamp containing the exact snapshot and
trusted tick. Position/velocity float bits, phase, last jump edge and current
controls must all match on motion ACK, alongside ID and actor/world revisions.
Legacy ACK and replacement methods refuse stamped state even at zero velocity;
there is no downgrade to an unstamped correction. Replacements retain the old
stamp until an explicit commit. Shapes are fixed and bounded: MotionStamp at
most 64 bytes, pending/teleport/ACK guards at most 128 bytes.

OutputPacket::correction now serializes the retained correction velocity.
Legacy pending state still encodes zero velocity. prepare_correction_step
combines the staged actor/physics update, exact pending stamp and original
correction encoder before any publication. It refuses an existing pending
correction before geometry. Its fixed guard is bounded to 1536 bytes; the encoded
payload is at most 65 bytes within the 80-byte codec and 512-byte packet buffer.
The caller must reserve output before commit. The returned bytes remain owned
output on write/shutdown failure; preparing or popping them proves no delivery.
This helper is for explicit corrections, not a policy of teleporting every tick.

prepare_motion_ack validates finite view metadata and decoded client coordinates
against current owned motion. It derives the current stamp and revisions instead
of trusting values relayed by the client. Its borrowed host prevents actor/world
or physics mutation until the ACK guard commits. Clearing pending state changes
no model position, velocity, tick or jump edge. View publication remains with the
future connection controller.

Original simulated sequences cover actor jump/apex/landing, inventory pickup and
split, selected-slot placement, controlled breaking, support edits followed by
immediate terminal restore, actor-retirement failure, stale revisions/ticks,
unknown geometry, every insufficient query budget and fractional head overlap.
Host composition tests use the actual correction/ACK codecs, with simulated
output reservation failure, same-cell and cell-crossing publication, altered ACK
coordinates, malformed rotation and exact next-step continuation. They are not
native transport failures, Minecraft-client gameplay or harvesting/drop tests.

Before active use, connect client movement sequencing and trusted scheduler,
loading/correction gates, the complete terminal SessionCustody/save/bootstrap
chain and the same explicit qualified profile on reservation and authenticated
reprojection. Preserve sealed UUID checks, all-role counts, durability and writer
fences. The runtime/development retirement-error path must retain its separate
SessionStore fence as Railway already does. The current GameplaySlice constructor
explicitly refuses a motion-enabled host until these consumers support it.
Final integrated checks and real-client acceptance remain mandatory. Exact
vanilla world generation is a separate unfinished goal.
