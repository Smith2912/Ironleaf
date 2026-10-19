# Original controlled-chunk ground gameplay

This milestone implements server-owned crouch/sprint intent and bounded movement
validation in the original Ironleaf model. It does not claim vanilla physics.

The trusted host scheduler advances a ground tick when GameplaySlice::tick is
admitted. The native scheduler uses 50 ms ticks. Client TickEnd packets, movement
packets, mode changes, correction ACKs and loading notifications grant no ticks.
Each tick permits at most 0.35 horizontal blocks walking, 0.12 crouching or 0.45
sprinting, counted as cumulative Euclidean distance over admitted movement.
Crouch takes precedence over sprint. Switching modes preserves spent distance;
idle ticks do not bank credit. Zero-distance packets remain valid after lowering
the allowance. These values are original controlled-test policy, not measured
vanilla constants or acceleration simulation. Network jitter behavior still needs
an actual client test.

A 0.6-wide, 1.8-high standing/sprinting body or 1.5-high crouched body is checked
against full-block occupancy. Each move conservatively checks the enclosing swept
rectangle, at most 27 block queries, empty feet/head volume and full floor support.
Diagonal corner rejection can be conservative. Unknown/out-of-chunk positions
are occupied, and initial bootstrap bodies must also fit. Placement cannot
intersect the body; digging cannot remove support under its footprint. Existing
chunk boundaries, per-step limit, reach, actor/world revisions and quotas remain.

Player Input decodes only the already pinned seven-bit layout. Crouch/sprint/jump
intent is retained only after Play begins; sprint commands still require the
server-issued entity identity and their pinned enum/data. Forward/back/left/right
keys do not directly move the actor: proposed positions pass authoritative checks.
Controls are charged against both the existing Play envelope and model-input caps.
Looking updates admitted finite rotation without fabricating movement.

Jump intent is observable, but every vertical movement is explicitly refused with
an authoritative correction. Jump trajectories, gravity/falling, swimming,
slopes, partial block shapes, combat, food/exhaustion and vanilla movement parity
remain unfinished. Full-block geometry cannot express the finer ceiling shapes
where vanilla crouch height alone changes clearance. No accepted key packet is
counted as jumping support.

Both ordinary position packets and the existing position-bearing correction ACK
model pass the same staged locomotion checks. The host encodes possible correction
output before mutation. The ground preview commits only after the owned host move
succeeds; failure preserves position, travel usage, rotation and pending custody.
Wrong IDs/revisions refuse, while a model-refused ACK receives a fresh correction.
Inventory Close during pending correction retains intent and cursor until the ACK;
a later trusted tick stages the return and its output without changing readiness.
If a reopened-menu click arrives first, that older close is settled before the
click and an authoritative post-close inventory snapshot is returned. The old
close cannot subsequently return a stack picked up in the reopened menu.

Original model tests cover speed modes, same-tick spam, mode transitions, dropped
previews, support, bounds, body collision and query limits. Full driver fixtures
exercise loading, corrections, malformed/fragmented actions, inventory transactions,
selected placement, digging cancellation, stale actor custody, crouch/sprint,
client TickEnd non-authority, malicious ACK coordinates, body protection and jump
refusal. These are simulated transport tests, not native authentication or a real
Minecraft-client playtest.
