# Explicit original motion controller

GameplaySlice::new_motion and CandidateBootstrap::new_motion now connect an
already configured original motion host to input, trusted ticks, corrections,
inventory and block actions. The legacy constructors still refuse a motion host.
The native service continues selecting the legacy path: no production 26.3
profile or live jump support is established by this package.

Player input changes stance and retained jump intent; it grants no impulse or
clock interval. During a pending correction, only the latest controls are held
as metadata. A matching exact ACK stages the pending-ID guard and optional
control guard before committing either. Invalid ACK coordinates, stale ID or
invalid stance preserve motion and retained input, with a fresh current-state
correction. Successful ACK changes no position, velocity, jump consumption or
tick. Initial and replacement correction packets preserve authoritative velocity.

Movement reports stage and discard a read-only next-step preview. Horizontal
targets must fit one current stance allowance and the full-cube collision result.
Only the latest validated absolute X/Z target is retained; multiple packets
cannot accumulate movement allowance. A server tick applies at most one step.
Client-reported Y is never assigned to the model: it must match the predicted
height or one of at most eight recent server heights, within 1e-7. This finite
asynchronous-report policy grants no time, velocity or grounding authority.
Same-tick control updates cannot evict history. Rotation is applied only after
the complete report validates. Unknown cells and out-of-scope geometry refuse.

Trusted physics ticks are frozen while a correction is pending or output remains
queued. Loading, chunk-batch receipt and initial correction are independently
gated by CandidateBootstrap. Tick ACK and optional collision correction bytes are
encoded before model publication; commit has only infallible owned operations.
A silent tick preserves an in-progress inventory drag. Deferred close remains
its own inventory/output transaction and grants no physics interval or catch-up.
Queued targets invalidated by stance changes receive a current-state correction
without advancing time. A world edit that newly clips a target stages correction
with the committed pose/revisions. Removing all actual support is allowed only
in motion mode and reconciles its falling phase before terminal extraction.

bootstrap_from_motion_session requires explicit profile and trusted starting
tick. It copies private staging from a borrowed confirmed saved owner, retains
all roles/cursor and exact optional snapshot, then validates geometry through
restore_with_motion and builds motion-aware bootstrap packets. The default saved
builder continues refusing motion. This is private projection, not UUID matching
or permission to release bytes; authenticated pipeline and reservation mode
selection must still use the same owned movement configuration before native
activation. Neither a profile fallback nor starter refill is introduced.

Original tests use the existing binary-fraction profile (0.5 impulse, 0.125
gravity, drag 1, fall bound 4), not a qualified Minecraft profile. Sequences cover
packet coalescing, look/crouch/sprint, jump/landing without a held-input refill,
forged height/speed, output backpressure, exact ACK/retry, failed deferred stance,
wire inventory dragging across a silent tick, digging cancel/finish, selected-slot
placement, support removal/falling and complete terminal item/motion custody.
Native bootstrap projection tests include populated crafting/offhand/cursor,
loading/batch/initial-ACK freeze and exact first-step continuation. The inventory
drag uses actual original request bytes; the mixed-action test also uses the
private original inventory transaction helper. These are simulations and original
codec composition, not a Minecraft-client or live-auth playtest.

Remaining gates: finite target-version physics facts/profile qualification,
one owned movement configuration through native reservation/authenticated session
projection (now implemented by MOTION_NATIVE_CONFIGURATION_MILESTONE.md), full
framed motion sequences (three bounded simulations now cover the explicit mode),
real-client compatibility and controlled
chunk acceptance. Held auto-jump, slabs/stairs, fluids, entity collision, item
effects, tools/harvest/drops/pickups and exact vanilla generation remain unfinished.
