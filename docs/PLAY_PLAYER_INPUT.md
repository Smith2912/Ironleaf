# Bounded Java26.3 Player Input notification

Base: `984ce7bea564a0cd8ed2cb9399798a8d555eb294`.
The real-client railway60 trace reached loaded/ready/Play, then refused an
unsupported packet with decimal ID43 and payload length1 at envelope55. No
transport failure or exhausted budget was reported. The actual payload byte is
unknown. Original fixtures use synthetic flags; no client payload was imported.

## Pinned format evidence

Finite static inspection of the existing official26.3 server archive confirms
that GameProtocols' serverbound registration binds SERVERBOUND_PLAYER_INPUT and
ServerboundPlayerInputPacket.STREAM_CODEC through addPacket at ordinal43 (0x2b),
between PLAYER_COMMAND42 and PLAYER_LOADED44. Registration ordinal includes
common packet types; neither constant-pool order nor another release's IDs were
used as a substitute for registration wiring.

The packet's codec wraps Input.STREAM_CODEC. Input$1 reads/writes one byte with
seven flags: forward1, backward2, left4, right8, jump16, shift32 and sprint64.
The encoder leaves bit128 unused; the reference decoder ignores it. Rejection
of that bit here is an explicitly stricter local reserved-bit policy. Every
combination of the seven known flags, including opposite directions, is accepted.

Existing archive SHA256 pins were verified before inspection:

- Outer server archive: `d052f14d7a173734fba553711e5b570162e2f2a313267ee31a21b975a679be64`.
- Nested26.3 JAR: `a362163eec5d1612d520772bc16e5b39c09e3b234fdc045f56bf544284ee8ae6`.

Finite metadata retained outside the product/build/runtime graph:

- `/workspace/IRONLEAF_PLAYER_INPUT_FORMAT_METADATA.json`, SHA256 `e956182212ebe7c9fa91273ae490346fffd4bf15e13cd2f3917b67a697308e6d`.
- Independent `/workspace/IRONLEAF_PLAYER_INPUT_REVIEW_METADATA.json`, SHA256 `484bb8c13ecdfa8c541834869ed00ee697f794284157e5d96574c2d576a576e6`.

Only named registration/codec references and finite format/scalar flag facts were
inspected. No game/reference class ran; no decompiled implementation, archive,
resource or dataset entered the product. Parser and fixtures are original source.
Prior reference exposure and third-party notices remain; no clean-room claim.

## Handling policy

The allocation-free parser requires exactly one byte and rejects the reserved
bit, then returns unit success. No key state is returned, retained, logged or
forwarded to gameplay. This is advisory validation/discard, consistent with the
existing finite ground movement model's authoritative position-packet checks.
It does not implement jumping, sprinting, crouching, riding or key-driven motion.
It grants no identity, permissions, loading, teleport acknowledgement, world
mutation, server tick or output. Existing controls still establish readiness.

Only this packet gains a handler. It runs after the existing post-ready envelope,
frame-rate and native-hook charges. Malformed input is charged then closes with
static category player-input-malformed. Before loading it makes no progress and
remains subject to existing framing/IO/poll/loading limits. Configuration and
coalesced-bootstrap boundary checks are unchanged. No quotas, deadlines, auth,
cipher, keepalive, source/dependency identity or Docker integrity checks change.

## Regression and remaining gate

An original railway60 scripted transport reproducer fails on the baseline with
UnknownPacketId(43) after54 controls, then passes with the handler. The notification
spends envelope55, leaves authoritative position and model input count unchanged,
preserves whole/work deadlines, and permits a subsequent supported movement.
The trace's other packet/byte counts are not claimed to be reconstructed.

Parser tests exhaust all256 possible bytes and reject absent/extra/oversized
payloads. Driver tests cover every frame split, preloading nonprogress, no output,
malformed input before/after readiness, unchanged world/position, one transport
drop, the original16-envelope limit, and railway60 rate200/envelope8192 refusal.
The8192 boundary test seeds the existing cumulative counter near the boundary;
it is a boundary check, not an8192-frame runtime qualification.

Actual client acceptance of the repaired packet and sustained gameplay remain a
later parent-owned deployment/observation gate. Other unsupported packets may
still close the finite playtest. No merge, deployment or actual client/reference
execution is included in this source repair.

## Source validation

- Scoped Java/host suites:383 passed,0 failed; the existing explicit60-second
  wall-clock fixture remains ignored and was not repeated for this packet change.
- Full default workspace:910 passed,0 failed,1 ignored.
- Railway feature host suite:39 passed,0 failed.
- Workspace all-target Railway-feature Clippy with warnings denied:passed.
- Docker lock/notice input suite:3 passed, including independent tamper refusal.
- `git diff --check`:passed. Cargo.lock/manifests/notices remain unchanged.

Offline source checks use installed Rust and the existing qualified Linux
OpenSSL3.5.9 where required, with one compiler job. Logs are retained locally as
`/workspace/ironleaf-player-input-{before,scoped,workspace,railway,clippy}.log`.
These are source/mock regression results, not client or deployment success.
