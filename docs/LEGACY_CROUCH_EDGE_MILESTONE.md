# Grounded crouch at a full-block edge

The enabled legacy player-motion path previously applied crouch speed/body
height but moved the complete horizontal intent beyond support. An actual
pre-fix unit reproduction starts grounded at(1.25,1,0.5) on a single full block,
crouches and earns a0.12 step: the old result is(1.37,1,0.5), airborne with
vertical velocity-0.0784. The retained RED receipt remains outside the product.

The original prepared motion step now backs unsupported grounded crouch travel
off in0.05 units, checking each horizontal axis then their combination. Current
authoritative support and nonascending velocity decide eligibility.
Each eligible step checks axes even when the combined destination has support:
a supported diagonal endpoint cannot hide an unsupported X-only or Z-only phase.
Standing, an actual jump, airborne motion and support removal remain separate. No peer
grounded flag, extra tick, persistent field or new capability is introduced.
This is the finite full-cube case; partial shapes, step-height support and full
Minecraft movement parity remain outside this milestone.

All probes and final collision resolution spend from the same existing caller
query allowance. Unknown cells or exhaustion refuse the complete preparation;
discard preserves position, velocity, controls, cooldown and tick. The host's
existing prediction/correction and guarded output retain authority: a peer
position beyond the clamp is corrected before movement/time publication, while
a legitimately clamped position can commit on an earned interval.

Finite compatibility facts reuse the retained private26.3 reference pin
70d6596173e53d4191e0b815ccc6f1af45bda098, Player.java78142bytes/SHA256
cfa15a8c4e6bf2e557203bc178e6b31a2946909b496dd3c9b1969b8fba1dcfd0,
selected anchors300-301/862-900: shift-held ground-surface eligibility,
nonascending movement and separate-axis/combined0.05 backoff. The Rust uses
Ironleaf's existing bounded geometry and prepare/commit model; no foreign
implementation, source, JAR, dataset or asset is imported. Existing provenance,
licensing and attribution remain unchanged.

Focused tests cover signed axes, a diagonal corner, standing/jump/air/support
loss, every insufficient query budget, unknown occupancy on every query and
discard. A framed enabled Legacy8 journey actually mines and collects a floor
cell, approaches it crouched, validates correction/ACK/no-time behavior and
standing release, and retains exact world/inventory/wear through a partial
correction-output failure and record roundtrip. These are scripted post-service
tests, not a real account/client, native Linux artifact or new durable save run.

Player check after an approved artifact: mine a nearby floor hole, crouch to its
edge and verify remaining supported; release crouch to step off, and jump from
supported ground. Note corrections and compare inventory/tool damage before and
after reconnect. Actual client acceptance is UNRUN. ROOT still owns the missing
native Linux artifact and all deployment/save decisions; this source milestone
changes no authentication, profile, schema, live data, worldgen or controls.
