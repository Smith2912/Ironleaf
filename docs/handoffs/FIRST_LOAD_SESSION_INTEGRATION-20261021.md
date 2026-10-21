# First-load framed session integration

Status: TWO CAUSAL RED FAILURES VERIFIED; ORIGINAL REPAIR AND EXPANDED TESTS
QUALIFIED LOCALLY. INDEPENDENT INTEGRATION REVIEW AND ACTUAL CLIENT OPEN.
Base `b5694281a1e8c7dd65c86ec6367d20a19c72cad3`, isolated branch
`codex/local-first-load-integration-20261021` in
`C:/Users/theso/Documents/ChatGPT/Ironleaf/local-first-load-integration-candidate`.
ROOT owns integration, compiler allocation and the immutable release packet.

Read the workspace AGENTS and existing pinned SERVER_REFERENCE_INDEX/MANIFEST
first. The existing private26.3 reference is commit
`70d6596173e53d4191e0b815ccc6f1af45bda098` (protocol777/world5023/Java25).
Selected files were hashed and verified against retained Git metadata before
bounded body projection; no source bodies/import/download/runtime were created.

## Source finding and relevant retained facts

B569 already retains initial held-key input and has framed held-jump/release
coverage. The remaining source defect is a separately parsed sprint command
after client loaded but before initial admission:
`DiagnosticConnection` discards it while `play_started=false`, then applies
only the last retained PlayerInput when admission completes.

The retained listener's `handlePlayerInput` stores last input before its loaded
gate; `handlePlayerCommand`1980..1993 permits sprint start/stop after loaded,
independently of the pending teleport. Loaded notification and teleport ACK are
separate packet handlers. These facts support deferred ordered intent; they do
not authorize early motion, time, identity or weaker correction checks.

Reference identities and projected spans:

| Path under `net/minecraft/` | Raw SHA256 | Retained Git blob | Spans |
|---|---|---|---|
| `network/protocol/game/ServerboundPlayerInputPacket.java` |`acb787e266e887dbc664788acc38ffa87258232b7a64184c2339918eb215ad8f`|`72b35bcea85d90a8d5ee1b61ddd8943aac423edf`|1..21|
| `network/protocol/game/ServerboundPlayerLoadedPacket.java` |`a93c911182fb4c74a7ff73efdf89c74ef7d4344367ee9c56988436b6a7e656c8`|`f5f1569d2147984861386abcf2c7f584935605cf`|1..20|
| `network/protocol/game/ServerboundAcceptTeleportationPacket.java` |`16a55b97565e305d32e2ccabeb864b8ed20c1067f09c1f9861d21649be0be8c4`|`f58e0986075c71822d47161bd8b21af0a3eeb89b`|1..21|
| `server/network/ServerGamePacketListenerImpl.java` |`5f86bc11cb763a1bcd7daf6df0ba3ac1af4abe1c42c131ed53e69216df129f40`|`339a83d1c390678e06de604d9a42bf4c0b66cf07`|435..442,558..580,1980..2002,2540..2567|

Total projected source bodies6351 UTF8 bytes. Original compatibility summaries
only are retained. Preserve existing licensing, attribution and exposure records;
this is not a clean-room/legal-clearance claim or a native client observation.

## Executed RED proof

The new public host integration test uses actual ConfigurationExchange,
CandidateBootstrap resource-motion ownership, BoundedConnection framing and
partial scripted writes, then the real initial ACK payload from current pending
custody. The original resource-motion fixture profile is reused; arranged test
inventory is not a claimed earned survival progression.

Two independent final assertions failed against unchanged B569 production at
`fd8dbfd94481ea0d01c33b01f4171323b4063156`:

1. Loaded PlayerInput0, then sprint-start, then matching initial ACK must enter
   sprinting; B569 currently forgets the command and enters walking.
2. Loaded PlayerInput64, then sprint-stop, then matching initial ACK must enter
   walking; B569 currently reapplies the old sprint bit.

Both first prove no pre-ACK change to exact physical state, inventory, world,
resource/ground state, model tick, revisions or pending correction, and no early
Play callback/model-input charge. They do not depend on mocked private state.
The `red-v2` run compiled and reached exactly those two final assertions: zero
passed, two failed, primary exit101, all owned jobs zero. Receipt SHA256
`6e5ed68684234c7576f6396097a93c9b8129dbe40c66e5addd41e4100efac77b`.
The preserved `red-v1` fixture pump exhaustion is nonqualifying; its fixture-only
correction removed an invalid bootstrap-empty requirement while Configuration
was still awaiting receipt. Neither production code nor the causal assertions
changed before the successful reproduction.

## Agreed bounded implementation seam

Only `crates/ironleaf-host/src/diagnostic_connection.rs`, the new
`crates/ironleaf-host/tests/first_load_session.rs`, and this note are owned.
Gameplay/resource controllers, authentication/security and storage stay unchanged.
Retain sprint ONLY within the already loaded, not-yet-admitted window,
merge it into the same bounded latest advisory accumulator in arrival order and
seed absent input from the real current controls. Apply the existing checked path
at admission; do not reset controls, add an event queue or mutate physical state
early. Reverse order, latest-release, no-input/persisted controls, malformed or
wrong-entity commands, fragmented/coalesced frames and actual trusted-tick cases
must accompany the repaired tests.

ROOT assigned one compiler slot using only the existing released
`native-survival-mining-policy-boundary-candidate/target`. Use the pinned reviewed
bounded_runner_v2 supervisor unchanged, original process/job handles, exact VCTIP
cleanup policy, existing1.99, locked/offline j1,1200 seconds/check and32MiB/log.
The supervisor binding v2 additionally sets rustfmt skip_children=true and pins
its own wrapper identity. The supervisor itself is unchanged. ROOT clarified
that loaded intent retention is independent of batch receipt: tests include
Loaded/Sprint/batch/ACK and Loaded/ACK/Sprint/batch while every admission gate
remains intact. Pre-loaded sprint is still discarded.

No hosted run, cloud contact, dependency installation, cache cleanup, merge,
deployment, release-packet edit or live-save action is authorized.

## Qualified source and evidence

All checks below ran at clean `2c135e2881a4f0f094af74b66b1d78ecb22a38e2`.
This final handoff revision changes documentation only; the two Rust blobs remain
identical to that tested source. The original repair is commit
`7294b77ca093eb8a419a7d572f53c8a2ec256b42`; its successor fixes only the new
fragment helper's expected retained-byte count. Production delta from B569 is
13 additions/four removals in one dispatch branch. No gameplay owner, storage,
save version, security, license or attribution file changed.

Receipts are under the coordination directory's
`LOCAL_FIRST_LOAD_INTEGRATION_QUALIFICATION-20261021/`:

| Check / receipt directory | Actual result | Receipt SHA256 |
|---|---|---|
| `focused-debug-v2` |11 passed,0 failed,0 ignored|`e9e685dbe4aefb89f118ae170073eac5d6e61e668a01e478eae3c5d91e3ae523`|
| `focused-release-v1` |same11 passed,0 failed,0 ignored|`ce55923fa890b1b1ea53abfb0dc138459410e4c5aa70b363c7183aad77175f6f`|
| `host-tests-v1` |302 passed,0 failed,1 existing ignored|`ea92f723f4dd85f43aac25cd4e1e64cf27e97cdbe98a8543d4323bb9c9764c28`|
| `playtest-lib-v1` |124 passed,0 failed,0 ignored|`7fe179ba441d27528b6ddb6fa3865ff8984203f5c1916ac6a531e5f3c8abde3d`|
| `all-target-check-v1` |host all targets, warnings denied, exit0|`abc9c23eea70b4ba471b00da7ac4589343047fcbe1fff3fc2fc665a79414cd21`|
| `strict-clippy-v1` |host all targets, warnings denied, exit0|`d81db85f8636ba022cee60fb27bc4691eda1e35105a6174fcc7e4c2eb210535f`|
| `scoped-format-check-v1` |both owned Rust files only, exit0|`fed61866065a165286ba39936b52f797a32fda1f303e8cbc28f5c2759a4f6f81`|

All seven acceptance runs preserve exact clean source bookends, return primary
exit0 and leave zero processes in their owned JobObjects with stopped readers.
The one ignored host test requires explicit 60-second wall-clock qualification;
it was not invoked or counted as passed here. No workspace-wide, Linux/native,
real-client or deployment qualification is claimed for this delta.

Preserved intermediate `focused-debug-v1` was10 passed/one fixture failure at
fragment pumping, not a successful complete GREEN run. The helper now expects
the exact incomplete frame suffix at every boundary; no state oracle or
production change was needed. Both RED attempts and this intermediate failure
remain available alongside the final evidence.

The11 tests cover both reproduced lost commands; latest full-input/command order;
loaded/batch/ACK order; pre-loaded refusal; no-input retained controls, crouch,
held jump and delay7; all57 splits of a56-byte coalesced sequence; no packet time
credit and one actual elapsed tick; wrong entity/malformed commands; blocked
partial output, stale/replacement corrections, output faults and refused Play
callback. Physical, resource, inventory and world custody are checked directly.
These use scripted framed in-process connections and arranged fixture inventory,
not authenticated Minecraft clients or earned gather/craft progression.

## Integration notes and player checklist

ROOT should review and integrate this separate component, then repeat affected
checks on the joined source. Keep B569 and its release packet immutable. Retain
all batch, output, correction identity, deadline, tick and security gates. Reuse
the one existing latest-input slot; no unbounded queue or early model write is
introduced. Public gameplay/resource paths and save formats are untouched.

After ROOT authorizes a real-client session against the integrated build:

1. Join while holding/releasing sprint, crouch and jump through loading; confirm
   the latest held state is honored after admission without early movement or a
   phantom jump, including a reconnect with a remaining jump cooldown.
2. Gather wood normally and craft planks, sticks, a table and wooden pickaxe;
   check exact consumed inputs, output counts, cancelled/repeated actions and
   full-inventory transfers. Do not use free item grants to pass progression.
3. Mine stone with that pickaxe, collect cobblestone, craft the stone pickaxe,
   and check timing, suitability, wear and pickup with full inventory cases.
4. Place earned cobblestone on supported faces with both hands, including
   negative coordinates/chunk edges. Check only the intended cell changes,
   support stays unchanged and exactly one item is consumed.
5. Disconnect/reconnect and confirm blocks, inventory, tool wear and legitimate
   pending/cancelled crafting custody remain preserved.

These client observations and the complete controlled progression remain open;
this first-load component does not claim to close them.
