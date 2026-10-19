# Explicit resource hand-mining host flow

The existing `SliceHost`, `GameplaySlice` and `CandidateBootstrap` now have an
explicit resource hand-mining/motion path. It reuses original packet codecs,
loading/correction gates, inventory prediction/history, fixed outbox and motion
scheduler. It does not replace the server or add another survival owner.

## Supported private host mode

Admission requires saved resource custody, an explicit resource/timing policy and
motion profile. The hand-only projector accepts the existing mapped plain item
at count<=8 and an empty ground-item list. Tools, worn stacks, unknown items and
ground entities refuse before publishing initial inventory output. The previous
constructors reject resource owners; ordinary native projections still reject
resource snapshots before copying. NATIVE_RESOURCE_HAND_MILESTONE.md subsequently
adds a separate explicit hand-only reservation/save path. No launcher or
production mode is enabled here.

One action-custody enum contains either the legacy ActionSequence or the existing
MiningProgress with its own ActionSequence. Resource mining, placement, refusal
receipts and tick acknowledgments therefore share one replay high-water mark.
Selection changes cancel mining. Direction controls preserve its original ready
time. Inventory/world revisions continue fencing old attempts. A refused
placement preserves an unchanged attempt; a changed world invalidates it.

The host handles timed hand mining through the existing decoded action packet.
An early finish corrects the block and records receipt, so replaying it after
later ticks cannot become valid. A valid hand finish destroys one material unit
and records that loss in the resource ledger; it produces no item drop. Selected
hotbar placement uses the prepared resource world/debit/menu/ledger guard. Complete
block/inventory response bytes are prepared before committing model effects.

Only a trusted motion step advances the paired physics/resource clock. Incoming
actions, movement/look floods and correction acknowledgments do not grant time.
The explicit bootstrap selector uses the same batch/loaded/initial-correction
requirements. Neither loading nor a pending correction can advance mining time.
Complete retirement retains resource clocks, budgets, cursor and replay-safe
ground history; world-only extraction continues returning the complete owner.

## Verification and unfinished work

New host regressions use the real existing payload encoders/decoders and bounded
output preflight failures. They cover hand mining and placement, early/stale
receipts, direction controls, selection/inventory invalidation, deferred cursor
close, correction freeze, admission refusal and terminal restoration. Separate
bootstrap tests check loading/ACK gating. These remain in-process simulations;
packet custody transfer does not prove socket delivery or a client playtest.

Fixture profiles and durations are explicit original test policies. They do not
establish Minecraft26.3 movement/mining parity. Pickaxes, damage components,
dropped-item spawn/metadata/pickup/removal, general native resource admission and
an actual authenticated client resource session remain unfinished. Existing
authentication, allowlist checks, native inventory guard and writer fences are
unchanged. Exact vanilla world generation remains a separate unverified goal.
