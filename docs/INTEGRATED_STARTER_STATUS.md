# Ironleaf controlled-chunk integration status

Sealed integration branch: `codex/playable-chunk-integration-20261019`, checked
commit `977464e412e27786ad6a498932fb293ad0d5d37a`.
Deployed reconnect milestone: `f80502283896afd6bc3c67badc089e478067133c`.
Current reversible followup: `codex/cursor-digging-milestone-20261019`.
Starting main: `b620bec221b62d2373c144732026fa3bc603aa6c`.
Reviewed action checkpoint: `6ba0823ae8faa76fc61285244e391488ad52807a`.
The prior owner was contacted before implementation; their clean checkpoint was
published privately and used directly as this branch's starting commit. The human
subsequently approved promoting f8050228 and deploying reconnect testing on the
existing service. Main was promoted; the human applied its exact staged Railway
patch after a connector approval cancellation. Read-only verification confirmed
deployment `46fd18eb-2bb3-4f62-a2df-984e1af58238` succeeded. No reference execution
or paid operation occurred. Existing checkout/evidence directories remain.

## Real-client observations on f8050228 (2026-10-19 UTC)

The client completed authenticated configuration, loading and Play twice. Runtime
logs confirmed coherent saves at generations 1 and 2. The human reports: "Placed
block and inventory total persisted" after reconnecting. This is one reported
scenario within the current container; `/app` is lost on container replacement.
The human also reports cursor-to-storage snap-back. Inventory client acceptance
therefore **fails**, despite earlier passing simulated tests. A later reply
"1-3" did not isolate slow clicks, fast clicks or drag; no single cause is claimed.
Movement corrections occurred while jumping/changing height, which is explicitly
unsupported. Digging remains untested adequately: the deployed slab supplies no
convenient standing targets. These observations keep overall acceptance open.

The current followup adds a clearly synthetic digging yard and repairs cursor
sequencing. Saved worlds are never filled in or replaced during resume. See
`CURSOR_DIGGING_MILESTONE.md`; this is not vanilla terrain generation.

## Original source and ownership inventory

INTEGRATION_BRANCH_INVENTORY.json records all fetched branches and the twelve
original workspace crates before new implementation. Existing action sequencing,
Java numeric RNG, Inventory, staged actor debit/revisions, chunk editor, playable
record, writer lock, authentication and configuration exchange were reused.
Pumpkin is not a product dependency or replacement implementation. New reference
admission tooling stays outside the active product/build/runtime graph.

The lead owns host/protocol integration, full-driver regressions and final checks.
One worker owns original inventory transactions, actor bridges and terminal
custody; one owns worldgen reference admission/numeric primitives and read-only
review; one sequential package owner handles exact branding, bounded ground
locomotion and independent ground review. Work paths were assigned separately;
shared terminal forwarding regions were explicitly coordinated with the lead.

## Acceptance ledger

| Feature | Current status | Evidence and remaining gate |
| --- | --- | --- |
| Login/configuration/loading/Play | Implemented; actual f805 client reached Play | Existing sealed online-auth path preserved; real first and reconnect sessions reached loaded/ready/Play. Followup requires retest. |
| Action sequencing/correction ACK | Tested in simulated full-driver flows | Prediction custody, safe ABORT, malformed/fragmented controls, stale revisions and matching-ID ACK movement all retain authority. |
| Looking/ground movement | Implemented; simulated tests | Finite rotation and staged full-block swept body/support/travel checks. Native client/jitter behavior remains unproved. |
| Crouch/sprint | Implemented original bounded policy; simulated tests | Different server-tick travel allowances and body height; no key-validation-only gameplay claim. See INTEGRATED_GROUND_GAMEPLAY.md. |
| Jump/gravity/swimming/partial geometry | Unfinished | Jump intent retained, vertical travel explicitly corrected; no jump or vanilla physics claim. |
| Dig start/cancel/finish and placement | Tested in simulated combined flows | Selected inventory debit, actor/world custody, body/support protections; breaking creates no drops. |
| Inventory pickup/split/merge/move/hotbar swap | Implemented; model tests pass; client bug open | Human reports cursor-to-storage snap-back on f805. Followup must repair and retest this actual failure; simulated passes are insufficient. |
| Close/output failure/disconnect custody | Implemented; simulated tests | Deferred close across correction ACK, precommit output refusal and postcommit transport failure preserve items; native terminal returns complete custody. |
| Authenticated reconnect within current container | Implemented; runtime saves and human scenario passed | Approved f805 /app deployment saved generations1/2 and resumed after fresh authentication; human reports block and total persisted. Container replacement and unsaved hard termination are not durability guarantees. No existing `/pumpkin` access. |
| Crafting/armor/offhand/item effects/containers | Unfinished | Explicit unsupported semantics; no item creation from untrusted claims. Shift-click/drag/drop and creative insertion remain unsupported. |
| Supplied Ironleaf logo | Returned PNG and release artifact checked | Exact64x64 source-derived PNG decoded from actual977 status and recovered from f805 release binary; Docker COPY/asset allowlist checked. f805 is deployed; no different image substituted. |
| RNG integer/float/double helpers | Tested finite Java numeric facts | Exact draw/bit vectors only; no claim that complete target release worldgen uses these streams. |
| Terrain/biomes/surfaces/caves/aquifers | Unfinished | Current test chunk is synthetic. No vanilla generation equality result. |
| Structures/features/neighbor generation | Unfinished | Empty display neighbors are not generated terrain. New fixture admission requires complete primary neighbor exports. |
| Reference fixtures | Admission and lossless NBT tooling tested synthetically; real oracle blocked | Exact official26.3 artifact acquired outside product graph; zero real fixtures. New bounded offline raw/gzip/zlib capture preserves all typed NBT; it is not a complete region/section extractor. Missing release-pinned framing/palettes, exporter, settings/mappings, isolation and frozen tick boundary. |
| Final Linux test/lint/build checks | f805 passed; followup requires a separate exact-commit receipt | `/workspace/persistence-validation-f8050228/PERSISTENT_SESSION_LINUX_VALIDATION_RECEIPT.json`:1006 workspace passes/1ignore,59Railway passes,10 shell/integrity,6 comparator,16 reference tests; fmt/lint/release passed. Historical results do not qualify changed followup source. Its final receipt is recorded outside source/build graph and must match the proposed commit. |
| Real Minecraft-client controlled-chunk playtest | Incomplete; actual inventory failure | Authenticated Play and reported reconnect persistence passed on f805; cursor snap-back and inadequate digging fixture remain open. Current followup needs its own real-client retest after approved deployment. |

## Independent review closure

Reviewers separately examined transaction conservation/encoding, selected-slot
placement, actor revisions, deferred close/ACK/tick, movement authority and native
identity/storage handoff. Findings repaired during integration:

1. Zero-distance packets after walk-to-crouch must not refund credit or refuse
   merely because old travel exceeds the new stance limit.
2. Correction ACK movement must use the same staged body/tick validation as normal
   movement, preventing a matching-ID bypass and stale locomotion coordinates.
3. Confirmed SessionStore saves must update their identity/count ceiling so a
   reusable owner cannot refill exhausted or debited inventory.
4. Unsupported saved semantic projection must retain/freeze the loaded custody
   and writer marker instead of dropping them through a plain setup error.
5. A supervisor cleanup error must not replace an already retained custody error.

The implementation is a reviewable original starting point. It is not complete
until the controlled-chunk client acceptance passes. Exact vanilla world-generation
completion remains a separate unmet gate even after gameplay acceptance.
