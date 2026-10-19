# Ironleaf controlled-chunk integration status

Sealed integration branch: `codex/playable-chunk-integration-20261019`, checked
commit `977464e412e27786ad6a498932fb293ad0d5d37a`.
Current reversible followup: `codex/persistent-session-followup-20261019`.
Starting main: `b620bec221b62d2373c144732026fa3bc603aa6c`.
Reviewed action checkpoint: `6ba0823ae8faa76fc61285244e391488ad52807a`.
The prior owner was contacted before implementation; their clean checkpoint was
published privately and used directly as this branch's starting commit. No merge,
default-branch replacement, deployment, reference execution or paid operation was
performed by this integration task. Existing checkout/evidence directories remain.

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
| Login/configuration/loading/Play | Implemented; simulated tests | Existing sealed online-auth path and initial admission preserved. Actual client on this candidate remains unproved. |
| Action sequencing/correction ACK | Tested in simulated full-driver flows | Prediction custody, safe ABORT, malformed/fragmented controls, stale revisions and matching-ID ACK movement all retain authority. |
| Looking/ground movement | Implemented; simulated tests | Finite rotation and staged full-block swept body/support/travel checks. Native client/jitter behavior remains unproved. |
| Crouch/sprint | Implemented original bounded policy; simulated tests | Different server-tick travel allowances and body height; no key-validation-only gameplay claim. See INTEGRATED_GROUND_GAMEPLAY.md. |
| Jump/gravity/swimming/partial geometry | Unfinished | Jump intent retained, vertical travel explicitly corrected; no jump or vanilla physics claim. |
| Dig start/cancel/finish and placement | Tested in simulated combined flows | Selected inventory debit, actor/world custody, body/support protections; breaking creates no drops. |
| Inventory pickup/split/merge/move/hotbar swap | Implemented; model and combined-driver tests | Authoritative36-slot storage/cursor, output preflight, replay/stale correction, selected-slot projection. Real client menu acceptance remains unproved. |
| Close/output failure/disconnect custody | Implemented; simulated tests | Deferred close across correction ACK, precommit output refusal and postcommit transport failure preserve items; native terminal returns complete custody. |
| Durable authenticated reconnect | Opt-in library and parent sequencing implemented; native/client followup gate open | Coherent PlayableRecord, exact epoch and sealed UUID binding preserve exhaustion. Followup clean-env forwarding and save-confirmed epoch advancement enable repeated independent workers; default remains disposable. Uncertain storage/handback halts with a reconciliation marker. Actual approved writable storage, native followup checks, authenticated reconnect and deployment remain unproved. No existing `/pumpkin` access. |
| Crafting/armor/offhand/item effects/containers | Unfinished | Explicit unsupported semantics; no item creation from untrusted claims. Shift-click/drag/drop and creative insertion remain unsupported. |
| Supplied Ironleaf logo | Tested returned PNG in actual status module | Original source preserved; exact64x64 PNG returned byte-for-byte and embedded in binary build graph; .dockerignore admits required assets. Container execution and deployment remain unproved. |
| RNG integer/float/double helpers | Tested finite Java numeric facts | Exact draw/bit vectors only; no claim that complete target release worldgen uses these streams. |
| Terrain/biomes/surfaces/caves/aquifers | Unfinished | Current test chunk is synthetic. No vanilla generation equality result. |
| Structures/features/neighbor generation | Unfinished | Empty display neighbors are not generated terrain. New fixture admission requires complete primary neighbor exports. |
| Reference fixtures | Admission and lossless NBT tooling tested synthetically; real oracle blocked | Exact official26.3 artifact acquired outside product graph; zero real fixtures. New bounded offline raw/gzip/zlib capture preserves all typed NBT; it is not a complete region/section extractor. Missing release-pinned framing/palettes, exporter, settings/mappings, isolation and frozen tick boundary. |
| Final Linux test/lint/build checks | Sealed candidate passed; followup exact-commit receipt pending | The existing `/workspace/integrated-validation-final/INTEGRATED_LINUX_VALIDATION_RECEIPT.json` proves only sealed977464e4:998 workspace passes/1ignore,50Railway passes,15Python passes, lint/fmt/release pass. The followup requires its own final Linux/native and shell receipt; historical green results cannot qualify changed source. Receipts stay outside the source/build graph. |
| Real Minecraft-client controlled-chunk playtest | Unproved | Requires approved candidate runtime/deployment and actual authenticated client; simulated driver tests are not this gate. |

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
