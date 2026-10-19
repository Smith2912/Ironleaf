# Controlled-chunk integration goals and completion gates

Working branch: `fix/play-action-custody-20261019`.
Base: `b620bec221b62d2373c144732026fa3bc603aa6c`.
This is a review candidate, not a recommendation to deploy a packet-only patch.
No merge, deployment or reference runtime execution is included.

| Existing worker | Goal | Actual completion state | Evidence and exact next action |
| --- | --- | --- | --- |
| Integration owner + flow_regression | Preserve prediction custody across normal controls, corrections, digging, placement and output drain without unexpected supported-flow disconnect | **Passed in source/mock tests; actual-client verification unfinished** | Two baseline failures reproduced: START1 then ABORT0 caused StaleSequence; ABORT0 while correction pending caused LoadingPending. Integrated custody tests pass, alongside existing full-flow/place/inventory/production-assembly regressions. Actual user packet subaction/sequence remain unknown. Review and qualify the combined candidate before any separately approved real-client run. |
| gameplay_integration | Reuse existing inventory/model operations without inventing item authority; identify the real rearrangement contract | **Audit passed; rearrangement unfinished** | CONTROLLED_CHUNK_INVENTORY_NEXT.md maps transfer, revision, staged debit, owner and wire APIs. Existing runtime already debits placement and projects inventory. Click correction is a refusal, not rearrangement. Next: choose bounded storage/cursor/menu semantics and implement staged atomic transfers with preencoded output and conservation tests. |
| protocol_dispatch | Serve the actual selected Living Iron logo and verify decoded returned64x64 PNG | **Blocked** | LIVING_IRON_FAVICON.md records two supported transfer failures: exit1, exact generic download-failed message, no exposed HTTP status or installed bytes. New visible chat image has no accessible binary/path/Library ID here. Runtime still sends no favicon. Next: expose original attachment bytes or an accessible file location, normalize without redrawing, bind source asset, and decode/compare actual status PNG. No substitute is accepted. |
| worldgen_parity | Pin the vanilla reference/export contract and identify exact missing original stages for1:1 generation | **Reference/contract inventory passed; exporter, goldens and parity unfinished/blocked** | WORLDGEN_PARITY_NEXT.md verifies archive pins, identifies tooling without executing it, and specifies WG1–WG6. Next: freeze Overworld seeds/settings/packs/registry/full-height output, review exporter, obtain bounded reference runtime authority and independent goldens. Existing random columns and synthetic comparator fixtures do not establish parity. |
| independent_review | Independently validate final replay/malformed/custody/conservation/output-failure boundaries and all changed paths | **Passed for current source; final byte seal recorded separately** | ACTION_CUSTODY_REVIEW.md records selected independent checks and explicit remaining live/asset/reference gates. Any functional edit requires relevant revalidation. |

## What is working versus deliberately absent

The existing scoped editor has real ground movement/look, checked hotbar selection,
server-issued loading/correction custody, sequenced digging and bounded placement
with real inventory debit. The new integration handles nonpredictive controls
without resetting prediction order; it also permits only those nonmutating
controls only after Play has begun, with loaded+batch and an actual correction ACK
still outstanding. Initial bootstrap gates and phase reservations remain strict.
Predicted start/finish/place/use and inventory transactions remain blocked by the
position gate. Initial loading and all authentication, frame, rate, native, IO,
poll, output and deadline prerequisites remain unchanged.

Crouch/sprint metadata validation is not physical posture/speed simulation.
Inventory correction is not pickup, split/merge, swapping, drag or crafting.
Unsupported drop/use/stab is not an item/entity effect. The synthetic ground slab
is not vanilla terrain. These distinctions are completion criteria, not exceptions
that can be waived by accepting more packet IDs.

The next coherent inventory milestone is bounded real menu0 rearrangement of the
existing items, with explicit cursor ownership, selected-slot placement and close/
disconnect behavior. Physics, item entities/effects, combat, crafting and vanilla
generation require their own stateful contracts and qualification. Existing
read-only/offline-test authorization does not authorize reference runtime execution
or replacing the fixed service resource/capacity profile.

## Actual /goal feature access

Prose assignments and this checklist do not activate `/goal`. The enabled tool
catalog exposes no worker-goal setter. Read-only inspection of the installed
Codex CLI's generated experimental schema confirms `thread/goal/set` with
threadId/objective/status/tokenBudget fields, but the supported CLI proxy cannot
connect to the existing control socket:

```
failed to connect to socket at /run/codex-environment/codex-home/app-server-control/app-server-control.sock
No such file or directory (os error 2)
```

No actual goal IDs or goal state changes were confirmed. Starting a separate
daemon would not bind the existing cloud workers, so no replacement controller
or guessed worker-thread IDs were created. The parent/client must expose its
supported goal control for these existing workers; ordinary tasks continue.
