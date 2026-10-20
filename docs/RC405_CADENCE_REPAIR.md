# RC405 cadence and mining continuity repair

This is an isolated source milestone based on deployed commit
`405f4c2c92b8c78ef65086bbf79cde3f457f1f9a`. It does not change main or the live
server. The existing release owner retains Railway and save custody. The human
reported rubberbanding, double breaking and slow mining on that deployment;
passing local simulations does not close actual client acceptance.

## Original repair contracts

- The native session loop and framed tests share `SessionTickDriver`. Its
  monotonic due interval remains a lease until the actual model tick advances.
  Transport Pending and correction acknowledgement gates do not consume it.
  Readiness arms the clock after loading. Catch-up is bounded at four retained
  due timestamps; expiry and regressed observations fail closed.
- ResourceMode retains at most four validated position intents in order, with
  controls captured from each actual accepted ingress stamp. Packet arrival
  grants no physics interval. Later crouch/sprint controls do not reinterpret an
  earlier segment. Original generic Motion coalescing remains intact.
- The actual motion owner prepares queued controls, geometry and restoration of
  the latest accepted controls on a private draft, within one aggregate query
  allowance. The actor, resource clock, position and mining continuity are staged
  together. A dropped guard or failed preflight publishes none of them.
- Mining continuity is available only through the actual typed prepared motion
  guard and a complete current proof check on the same actor/world/tool owners.
  It preserves original START, ready/full deadlines, target, selected tool,
  sequence, acknowledgement and pending finish. A legitimate cell crossing may
  update only its actor revision. No public revision-rebase API is introduced.
- Out-of-reach, airborne, jumped or clipped committed motion cancels eligible
  progress without granting an effect or restricting legitimate movement.
  Selection changes and generic/stale actor mutations cannot regain continuity.
  Existing generic revision refusals, speed limits, reach, timing and wear are
  retained. Correction preparation does not use the continuity API.

## Evidence and limits

The new tests in `resource_cadence_yard_tests.rs` use the actual
ResourceYardLegacy8 constructor, bounded connection, framing, configuration,
loading and teleport acknowledgement gates. Literal expectations include spawn
`[8.5, 1, 8.5]`, native cobble block 14, item 62, stack capacity 8, ten elapsed
stone-pick STOP intervals, one wear unit and one drop.

One joined test feeds the actual shared clock driver through fragmented controls,
coalesced movement, mining, pickup, placement and binary record restoration. It
checks nine collected material units, eight remaining after placement, one tool
wear unit and unchanged inventory/resources/world/position after reconnect
admission. Replay, discarded guard, wrong revision/tick/query quota, stale actor,
selection and leaving reach have separate negative cases. Early-finish history
is retained across discard and the later successful commit.

These are original synthetic delivery schedules using actual composed product
paths. They are not captured real-client timing, authenticated admission, socket
delivery, Railway durability, a complete gather/craft survival loop, or vanilla
parity. The record roundtrip uses a synthetic confirmed generation; it does not
exercise filesystem sync/rename or prove live save transfer. Exact frozen-commit
check results belong to the external qualification receipt, including prior REDs.

## Reference-first exposure

The owner-required index and manifest are on the separate private guidance branch
`codex/reference-first-guidance-20261020`, commit
`55331382113787f95046f3745ded44bb0dbe9192`. The existing private reference is
Minecraft Java 26.3, protocol 777, world version 5023, Java 25, repository
`Smith2912/minecraft-server-reference` pinned at
`70d6596173e53d4191e0b815ccc6f1af45bda098`.

Relevant bounded source study in this lane exposed:

| Retained file | Git blob | SHA256 |
| --- | --- | --- |
| ServerPlayerGameMode.java | 285437eeaf89d01e2ee5d70d30ad33dae8e7e3d0 | e4773745955fb4ccfcdbcb3a119ad82166eef0616f98a004aae5b990c227f47d |
| ServerGamePacketListenerImpl.java | 339a83d1c390678e06de604d9a42bf4c0b66cf07 | See private reference-access receipt |
| Player.java | 461126e9f0f2e1aff2edcb705de36287b2a74062 | See private reference-access receipt |

The Windows access receipt is
`reference-access-Windows-qualifier-20261020.json`, SHA256
`c4da2d0442b1ef58c8ebf171b89c5a7f879c49213bf6fdb31ffa0a5ecc22e417`.
Relevant spans were GameMode 184–295, packet listener 1263–1372 and 1458–1472,
and Player 591–624, plus bounded symbol searches. The GameMode timing span was
rechecked against its actual local hash before this continuity implementation.

Finite facts informed expectations: server-owned time is separate from received
movement counts; mining retains a target/start counter while checking current
block/tool/environment. The reference has no equivalent to Ironleaf's arbitrary
actor CAS revision. Timing arithmetic already relayed by the reference owner
remains source-derived evidence, not observed client timing. This repair authors
original Rust guards and tests, retains Ironleaf's explicit policy limits and
imports no foreign implementation, source, JAR, assets or registry data. No new
reference execution, download, decompilation or transfer occurred in this lane.

## Readiness checklist

- [x] Preserve original RED source and terminal failure evidence.
- [x] Reproduce clock, queued movement and mining continuity on actual paths.
- [x] Add control transitions and typed transactional negative coverage.
- [ ] Seal final exact-commit formatting, lint, compilation and regression checks.
- [ ] Obtain final independent source/evidence review.
- [ ] Qualify the native Linux session loop and extended runtime diagnostics.
- [ ] Complete the full gather → craft → mine → collect → build → reconnect loop.
- [ ] Obtain fresh save/connection evidence and separate Railway approval.
- [ ] Verify deployment startup and preserved world/inventory, then invite playtest.

No save schema, migration, reset, world generation or inventory refill is part of
this patch. Generation 5 or newer live data must supersede the earlier generation
4 transfer backup. Any prerequisite or save mismatch stops the affected rollout;
there is no fresh-world fallback. Native build and actual client checks remain
open until independently performed against the exact candidate.
