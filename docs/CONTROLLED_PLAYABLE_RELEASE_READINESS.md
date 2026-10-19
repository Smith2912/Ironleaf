# Controlled playable release readiness

This is the readiness contract for the next integration branch. Each candidate
needs an external receipt bound to its exact commit; a checklist is not evidence
that a check ran. The release owner retains main, Railway and live-save custody.

## Readiness at a glance

This is the source-handoff snapshot before final qualification. The external
exact-commit candidate report records subsequent checks without moving the
qualified source commit.

| Candidate / data | Evidence and remaining gate |
| --- | --- |
| Live `3b18f63e` | Save-preserving deployment and corrected tool tooltip verified; real-client flat movement and double-break acceptance failed |
| Next combined source | Placement, trusted-tick and typed pickup repairs integrated; component tests green, final combined qualification pending; not deployed |
| Survival core | Nine integrated offline model tests pass; native menu, mapping and durable profile wiring remain open |
| Worldgen tools | Corrected matrix20 and exporter16 synthetic tests pass; genuine comparisons0, parity unverified |
| Newer save | Generation4 backup8172 bytes, SHA-256 `2094afe5e663384d93e7e6a437526f283f3b447167822bd0beb0fa73e212d30b`; future restore/deploy needs a fresh check and approval |

- [x] Preserve release ownership, frozen3b and the newer generation4 backup.
- [x] Independently review and integrate completed placement/model/worldgen tools.
- [x] Reproduce lost motion interval and verify clock15/16 after its repair.
- [x] Review and integrate the separate typed pickup/mining proof repair.
- [ ] Pass final exact-candidate Windows/Linux, feature, release and recovery checks.
- [ ] Bind a fresh current save to an approved rollout and pass real-client retest.
- [ ] Complete native gather/craft/mine/collect/build/reconnect integration.

## Ownership

| Responsibility | Sole owner / boundary |
| --- | --- |
| Main, frozen pickaxe release, Railway, save transfer | Existing release chat `01a15207-287d-7dc1-87f3-59ede6a8aa72` |
| Next combined candidate | Qualification chat `01a15653-fa88-7f51-81df-787d02871412`; branch `codex/controlled-playable-integration-20261019` |
| Placement projection repair | Release owner's existing placement worker; its eight reserved paths remain exclusive until handoff |
| Survival recipes and model | Gameplay chat `01a15653-771a-72b1-9678-51b6a0d5d079`; assigned crafting and controlled-survival files only |
| Comparison matrix and offline snapshot export | Worldgen chat `01a1564f-ac4e-74b2-81b5-a62361bb9da4`; new tool/example/document paths only |
| Reference execution | Existing Linux owner `01a147c1-3317-70d3-9f21-a543e42e801c`; no duplicate capture |

No new release, reference run or compiler slot follows from branch creation.
At most two compiler jobs globally, each with one job; Railway builds count.
Coordinate actual slot release before starting a compiler. No test/security
relaxation, fresh-world fallback, grants, migrations or live-save edits.

## Frozen pickaxe candidate

Exact source: `3b18f63e91f811e93a8e1c927810c08292bccdbf`.
The player-visible change is the native stone-pickaxe item projection to wire
item 1037, retaining internal tool 24 and durability maximum 131. The reviewed
generation-3 save is decoded without migration or refill. This does not fix the
separate initial-chunk versus placement-update material projection mismatch.

Historical exact-source qualification: Windows 1468 passed, zero failed, one
ignored; Linux 1493 passed, zero failed, one ignored. Formatting and strict lint
passed. Linux's 12-check package includes feature tests and release compilation.
The ignored 60-second diagnostic and real-client acceptance remain separate.
Use `tool-projection-final-qualification-3b18f63e.json` and its hashed receipts
outside the product tree for the actual check identities and limitations.

GitHub main points to this source. The release owner's 2026-10-19 22:43 UTC
receipts show Railway deployment `c88e512b-87d9-49f0-b702-f958e5e3078b` successful
on replica `c9df54fa-a3c1-4272-8818-f7ef488380c9`. The hold, one exact upload,
unchanged post-startup checkpoint, original native listener and protocol/status
exchange were verified. This chat read the retained receipts and checked the
local backup independently; it performed no duplicate live operation.
The later actual client test confirmed the stone-pickaxe tooltip but **failed**
playable acceptance: blocks sometimes reappear after a first break, and walking
or sprinting on flat ground rubberbands. Exact-deployment logs show repeated
`step-limit` movement refusals and correction acknowledgements; the double-break
cause is unproved. No claim that placement projection repair fixes it is made.
Marker publication alone would not establish save-loaded startup.

- [x] Release owner rechecked latest save and connection state against the plan.
- [x] Preserve the checked local backup: generation 3, 8202 bytes,
      SHA-256 `90f2e1f42617b5021edf53c60b256ef2827a346748b31e42b011ab0979276a76`.
- [x] Respect the separate Railway approval and bind the exact new deployment.
- [x] Transfer only under the reviewed hold, without overwrite or retry.
- [x] Confirm original native startup with the unchanged reviewed checkpoint.
- [x] Verify current status/protocol and expected configured source/resources.
- [x] Release owner invited the player after verifying these startup gates.
- [x] Player confirms the stone-pickaxe tooltip.
- [ ] Resolve actual double-break/reappearance and flat walk/sprint failures.
- [ ] Player confirms expected world/inventory, mining and reconnect acceptance.

The actual session saved **generation 4** at 22:45:26 UTC. The retained
generation-3 backup is historical rollback evidence only: never restore it over
newer data. Every future deployment requires the release owner's newly reviewed
latest-save backup/transfer and explicit deployment approval. The successful
initial rollout does not make the current candidate playable-qualified.

If a newer save or failed prerequisite appears, stop that rollout and preserve
the newer state. Storage under `/app` is ephemeral; this one-use transfer is not
durable storage across container replacement. Leave `/pumpkin` untouched.

## Next integration candidate

Base: `bcaa2262d0f532fc833557f0162990be2cc2c796`, a descendant of the frozen
pickaxe source. The intervening changes affect world numeric components and
documentation, without activating them in the playable flat-yard producer.
Its sealed historical checks are Windows 1549/0/1 and Linux 1574/0/1, twelve
Linux checks, 146 optimized numeric cases and zero blocking review findings.
Those results qualify that base, not future combined commits.

Accepted tool component: `50e1ebc3d67af9e4a738f16dc3a2c2a372367804`, four new
comparison-matrix paths. Independent read covered the runner, tests, documents
and reused complete validator. The initial `d2957070` handoff had a Windows
alternate-data-stream output-name gap; its owner supplied this reviewed fix.
All 20 exact-commit Python synthetic tests passed in the qualification worktree,
including output-name refusal without mutation. This adds diagnostic tooling only.

Accepted original snapshot exporter: source
`9f81d4e5e03658d3e940a0de4264011d5f466311`, integrated as `55d1cbe4` with original
commit attribution. All five paths were independently read and their committed
blobs matched the sealed handoff. Its 16 Python adapter tests passed here.
The component's 204 Rust tests, strict lint, build and four executable CLI
checks are separately retained component evidence, not final combined checks.

Accepted placement repair: source
`691ab37df08c8c596ee0ec2192df022ed7e79922`, integrated as `2f180ad5`. All eight
changed paths were independently reviewed. Initial and resumed chunks now use
the same explicit cobblestone14 mapping as updates; generic stone1 interfaces
retain their strict contract. No placement transaction or save schema changed.
At exact `2f180ad5`, the four independent public host acceptance tests compiled:
three passed, including 24 both-hand/all-face/signed-coordinate placement and
resume scenarios. One failed: delayed harvest leaves motion tick14 at trusted
interval15. The baseline `f789101b` had two failures; the repaired projection
test now passes, while the clock failure remains. Failed receipts are preserved.

Accepted survival core: source `86190f5a25cf8854b0ca2a8101fb326c010faf80`,
integrated as `6c0ab27d`. Independent review covered all seven paths, finite
recipe transactions, bounds, custody and provenance. Nine focused tests passed
at that exact combined commit, including empty inventory through gather, craft,
mine, pickup, build and in-memory snapshot reopen. Full workspace strict lint
and formatting passed at `6c0ab27d`. Native menus, the new46-slot profile,
versioned mappings/timings and durable save wiring remain unimplemented.

Accepted motion continuation: source
`1adbb305e34bfcc2c8f0cc7bca5b05a5374e15be`, integrated as `435e3294`. All ten
changed paths were independently reviewed, including the explicit fallible
continuation and existing test-driver adoption. Direct callers now drain the
owned output and service that same token, without granting another ordinary
tick. At exact `54052401`, clock15/16 and the prior three placement/refusal tests
pass. A new fifth independent test fails: automatic pickup of an earlier drop
invalidates the next attempt's actor revision despite an unchanged tool and
target. The second block remains solid rather than mining once. No blanket
revision bypass or test restart is accepted. The actual client double-break
cause is still unproved.

Accepted pickup transition: source
`2f099cbf7f1dcba6aeac67dffae7e2ccd73e0b53`, integrated as `c329a05a`. All nine
paths were independently reviewed. An already-valid private witness and the
actual prepared accounted pickup stage exactly one actor-revision update in
both proof owners, with all tool/time/world/sequence/ACK fields retained. Failed
output publishes neither pickup nor proof; legitimate non-material pickup keeps
its old behavior without refreshing a stale attempt. Independent review caught
and the author corrected that fallback edge case before sealing the component.
Five unchanged public acceptance tests, five guard tests, an actual host output
refusal/retry case and the affected-package806/0/1 regression pass in the sealed
component. These remain component evidence until final combined checks run.

The combined branch is **not release-qualified or deployed**. The pre-motion
workspace at exact `ef412d40` recorded1565 passed, one failed, one ignored; its
only failure was the now-repaired independent clock test. That result does not
qualify the later pickup repair. Full final-candidate workspace, feature,
release and Linux checks must run on the eventual exact candidate. Do not call
model-only crafting playable or add these changes to the frozen pickaxe release.
Preserve provenance and record every conflict resolution for independent review.

## Qualification gates for every combined candidate

| Gate | Required evidence |
| --- | --- |
| Identity and scope | Exact commit, ancestry, changed paths, independent review, clean tracked tree and compiler allocation |
| Protocol and mappings | Protocol 777 packets, independently expected item/block IDs; initial chunk, updates, drops, inventory and resumed chunk agree |
| Crafting | Actual integrated menu/host transactions: recipe shape, ingredients, output, stack limits, cancellation, replay, full inventory and rollback; no free grants |
| Conservation | Independently calculated before/after material totals across world, slots, cursor and ground; exact tool count and spent/broken durability |
| Mining and pickup | Tool suitability, timing/cancellation, wear, single drop, delayed pickup, capacity refusal and stale packets through integrated paths |
| Placement | One adjacent cell and one debit; support unchanged; all six faces, main/offhand, supported negative coordinates and chunk-edge refusal/success |
| Persistence | Exact record roundtrip plus actual store close/reopen; world, inventory, cursor, wear, drops, ledger and revisions preserved without refill |
| Failure recovery | Malformed input, precommit encoding refusal, postcommit transport failure and checkpoint/fence failures retain the correct committed owner |
| Build and regression | Exact candidate formatting, strict lint, compilation, focused and approved broader suites; name failures, ignored and unrun checks |
| Deployment | New explicit release authority, reviewed latest-save procedure, separate platform approval, actual deployed identity and startup verification |
| Player acceptance | Actual tooltip, mining, pickup, placement appearance, reconnect; automated simulations alone cannot close this gate |

Independent expectations must not be computed by the production mapping or
codec being tested. Use literal face offsets and signed packed positions, parse
the emitted sections/updates independently, and distinguish synthetic packet
drivers from authenticated client evidence. Preserve failed receipts with their
candidate hashes; stale-source failures are not current-candidate failures.

## World-generation coverage

Keep numeric tests, synthetic fixtures, actual candidate exports, genuine
reference captures and paired generation comparisons as separate counts.
Current genuine fixtures: **0**. Paired generation comparisons: **0**.
Exact generation mismatches: **unmeasured**, not zero. Vanilla parity remains
unfinished. The comparison runner authenticates neither opaque receipts nor
reference origin and refuses incomplete domains rather than inventing air or
biomes. The playable producer remains a controlled flat yard.

The approved v4 reference attempt was consumed with no qualified fixtures.
Only its sole owner may prepare the narrow source/mock repair; a new runtime
attempt requires its own reviewed proposal and explicit approval.

## Player checklist after verified release

For the frozen pickaxe release: confirm the second hotbar slot shows a stone
pickaxe, mine one supported block, check one wear increment and one collected
material, then reconnect and confirm exact state. Report placement appearance
separately while the projection repair is pending.

For the future full-loop candidate: gather wood, craft planks/sticks/table,
craft a wooden pickaxe, mine stone, collect cobblestone, craft a stone pickaxe,
place one block above its support and reconnect. Record counts and tool wear
before/after. This checklist is pending implementation and qualification; it is
not a statement that the full loop can be played now.

Each external candidate receipt must state exact commit; player-testable
changes; passed, failed and unrun checks; limitations; save compatibility;
deployment state; and the owner/action/evidence for every remaining gate.
