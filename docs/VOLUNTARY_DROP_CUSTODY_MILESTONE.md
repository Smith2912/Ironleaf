# Controlled voluntary drop and pickup custody

This original milestone connects selected-slot drop-one/drop-stack controls,
owned-menu THROW and outside cursor clicks to the existing stationary ground
items, delayed pickup, material/tool conservation ledger and coherent v3 save.
It builds on the checked F-key and collect-to-cursor milestones.

## Authority and publication

Ordinary actions4/5 use sequence0 and the server-selected hotbar slot. Their
packet target grants no slot, position or clock authority. Positive action
sequences retain refusal and reconciliation; no drop receipt is fabricated.
The later HELD_ITEM_CONTROLLED_MILESTONE.md corrects the efcb binding: ordinary
action4 means all and5 means one. Efcb implementation/tests reversed these
despite the retained facts; its automated passes do not qualify that binding.
The frozen source/receipts remain preserved and that candidate was not deployed.
Menu mode4 buttons0/1 remove one/all from an owned slot only with empty cursor.
Outside slot-999 in modes0/1 drops the complete cursor with button0 or one with
button1. Empty sources and held-cursor THROW have explicit checked no-op
semantics. Unsupported roles, modes and components remain refused.

A separate positive extraction preparation owns the exact expected complete
stack, source, count, menu/actor revision and cursor origin. It is deliberately
absent from generic InventoryAction: the gameplay composition must pair removal
with ground admission. PreparedResourceDrop holds the extraction, newly staged
ground item and Conserve ledger transition together, with authoritative world
and action custody. All revision, capacity, count, identity, timing and initial
and candidate ledger checks precede commit. Commit performs no fallible work.

The host prepares the complete inventory snapshot and four-packet item bundle
before committing any owner. Stable entity identity and visibility are checked
before publication. Complete server-derived slot/carried predictions and bounded
semantic replay history apply to menu drops, including current-state requests.
Ground capacity refusal returns an authoritative inventory correction without
removing anything. An active drag is interrupted by correction without dropping
on that input. Failed correction/output preparation retains the gesture.

Actual extraction cancels active/delayed mining while preserving prior sequence
high-water and pending ACK. Ordinary controls expire menu history; menu drops
can continue an admitted recent-state pipeline. Failed preparation preserves
inventory, cursor, ground, ledger, revisions, history and mining intent. Failed
socket output after commit retains the committed ground/source custody for
terminal handback; it does not restore duplicated source stacks.

## Explicit controlled policies and unfinished behavior

The admitted native tool/resource yard keeps its configured16 ground entries,
128 ground units,8/64 material capacity and singular worn-tool policy. Generic
and hand-only profiles do not acquire drop support. Stationary ground anchors
use the floor of the actual authoritative position inside the owned chunk/Y
bounds. The existing projector uses block-center X/Z and Y+0.25, NoGravity and
stable identity. Voluntary drops wait40 owned ticks; no peer timestamp grants
time. Harvest drops retain their separate delay policy.

This does not implement the reference eye-relative creation position, moving
throw trajectory, random velocity, ground merging, despawn, equipment/recipe
callbacks, owner-exclusive pickup or general item effects. It changes no save
format, source budgets, operator defaults, authentication or deployment settings.
An authored test yard remains distinct from exact vanilla world generation.

## Provenance and qualification

Finite fact relays remain outside the product tree at private reference pin
70d6596173e53d4191e0b815ccc6f1af45bda098:

- voluntary-drop-control-facts-70d65961.json, SHA256
  fbbad57e1a7335cb2ff836cd574dacba9add5e1e6c05d84bb4e41c197ea8f658.
- voluntary-drop-entity-facts-70d65961.json, SHA256
  3d2612524251403456f04eec30992cabf8e18caecd37bfe80dd7d50256dc630e.
- voluntary-drop-owner-facts-70d65961.json, SHA256
  7b36ec787697c0593253dac004c50e8ea1f7fa3320f892ef11b8081b939bac32.

A specialist checked fresh private identity/ref and selected local Git blobs
before each bounded read. Initial ItemEntity defaults0/10 alone did not qualify
player delay: the final LivingEntity3676-3708 chain establishes the applied40.
ContainerInput11 establishes modes0/1/4. Detailed anchors, forwarding limits and
unread split internals remain in the relays. No foreign implementation, dataset,
asset or archive enters the product/build/runtime; existing notices and prior
exposure remain. No legal clean-room or universal compatibility claim follows.

Model, controller, fragmented/coalesced post-login transport, failure and v3
reprojection simulations are distinct from an actual Minecraft-client playtest
and Unix filesystem fault evidence. Full immutable tests, lint, release build
and independent review remain required qualification gates. No merge, rollout
or save reset is authorized by these source checks. The deployed ba5 build and
its physical temporary save remain preserved for the later client test; retaining
those bytes across container replacement is a separate release decision.
