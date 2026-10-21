# Controlled survival connection handoff — 2026-10-21

This candidate extends accepted prerequisite commit `68abbc0b6d1611490cb90bc180b7116e8dc88704` on isolated branch `codex/local-controlled-connection-20261021`. ROOT owns integration, publication, Railway and saves. The approved pickaxe release and terrain work remain separate. No main promotion, push, deployment, live data change, authentication change, reset or starter refill is included. The final source commit/tree and qualification receipts must be bound by ROOT after this document is committed.

## Implemented connection

The existing GameplaySlice, CandidateBootstrap, DiagnosticConnection and BoundedConnection now carry one generic SessionAuthority. OwnedSliceAuthority remains a SliceHost alias and preserves legacy constructors, host observation and consuming terminal APIs. ResidentAuthority has private construction/fields and borrows the original resident host, immutable policy, frozen flag and store/lock together. It exposes no mutable host, extraction, replacement, saved-DTO adoption or claimed-UUID constructor. Every mutating preparation checks current identity, policy, source and frozen state; the driver retains the sole transport/deadline/work budget.

The same click history (16 entries), 8-packet outbox, action sequence and motion owner implement controlled finite inventory/crafting, target-dependent mining, tool wear, block mutation, ground drops, pickup, table opening/closing and reconnect. Crafting uses the existing recipe matcher and original prepared transaction; every input/output/count is server-derived. Entire model/publication/output/history plans are staged before their synchronous infallible commit suffix. Hard authority, stale-model, allocation, overflow and invariant failures propagate without a client-refusal publication. Work charged by the existing framed security layer is not refunded.

The complete seven-item/six-state finite bindings drive initial chunk rendering, inventory/results, block updates and entities. IDs and menu wire words accepted by the lower trusted-host constructor are explicit unqualified declarations. The actual native upper route reuses the existing sealed service evidence, membership and LoginFinished/actual-ACK/cipher handoff. Its private native-binding factory currently **always refuses**, before resident attachment, Play or output, because the retained facts have not qualified all native registry/menu/packet words. Synthetic test words cannot activate it.

Closing a borrowed driver requires explicit closed release. Authority/source/overflow checks precede private connection rotation and permission revocation. Actor, cursor, table, world, resources, wear, motion, actions, generation and store lock remain with the same Resident. Old ControlledRequest tokens fail. Nonempty retained table inputs reopen with a new positive Recovery container, empty result, and withdrawal-only model rules. Correctly predicted insertion, recipes and premature close refuse; the cursor can be stored and inputs withdrawn before closing to Player. Unexpected drop without release does not regrant live table permission.

## Evidence and limits

Focused intermediate checks are retained under outer `LOCAL_CONTROLLED_CONNECTION_CHECKS-20261021`; they are not final qualification. The private resident suite runs actual fresh C5 adoption and the original framed driver, with 3-byte reads and partial writes. It earns the loop from an empty 41-slot inventory and authored 3 logs/4 stone: 12 planks, 4 sticks, table, wooden pickaxe, three cobblestone, stone pickaxe, another cobblestone, placement, closed release and full reconnect. Literal assertions cover recipe inputs/results, wear3 on the wood pick and wear1 on the stone pick, drop/pickup counts and retained world/inventory.

The placement assertion distinguishes world mutation and wire output: exactly the intended air cell becomes cobblestone, the support stays protected stone, every previous world entry is unchanged, one item is consumed, and the emitted block-update plan names only the intended cell. Existing accepted placement matrices retain all supported faces, hands, negative coordinates and chunk-edge refusals; ROOT's final workspace qualification must rerun them.

Other private tests cover replay/future-state/prediction resync without physical mutation; actual EOF with table/cursor recovery; correctly predicted forbidden Recovery operations; immediate early FINISH without delayed policy and exactly one wire ACK before a fresh sequence; 18 late Source/Frozen/stale/overflow/allocation/revision faults across crafting/placement/finish; four delayed-harvest tick faults preserving pending mining; and partial output failure followed by reconnect and one pickup. ROOT separately owns the three target/held/ground-air host matrix tests. The public resume test uses explicitly accounted restored full-capacity custody to prove connection revocation, stale request rejection and cancelled close/recipe conservation; it is not earned progression evidence.

The private tests use synthetic finite IDs and timing. They establish no authenticated native session, real socket/client acceptance or vanilla timing/parity. Windows actual checkpoint reports directory durability unconfirmed and freezes the resident under the original storage rules; no successful disk reopen is fabricated. Native feature compilation is subject to the retained Linux-only pinned OpenSSL build contract. Final full tests, strict lint, release build, formatting and independent source/evidence review remain ROOT gates. Any failed intermediate receipt remains part of the evidence history.

Controlled mode currently refuses unsupported item use and voluntary item dropping; legacy modes keep their prior behavior. Controlled drag gestures are not yet activated; existing legacy drag limits/behavior remain. No terrain generation or unrelated mechanics are changed. These limits must stay explicit in integration and player acceptance.

## Player checklist after native qualification and approved release

1. Join with an allowlisted Minecraft Java 26.3 client; finish loading and position acknowledgment.
2. Gather wood normally; craft planks, sticks and a table. Check exact counts and cursor behavior.
3. Place/open the table and craft a wooden pickaxe. No item grants or starter refill.
4. Mine stone with the pickaxe, wait for drops, collect cobblestone and check tool wear.
5. Craft a stone pickaxe, mine another stone and verify the correct pickup slot.
6. Build with that cobblestone on each supported face and hand; check the support stays unchanged and only one item is consumed. Include negative coordinates/chunk edges in the controlled area.
7. Disconnect with normal inventory and with table inputs/cursor retained; reconnect, withdraw Recovery inputs, and verify conservation and placement persistence.
8. Record real client observations separately from simulated tests. Preserve every newer checkpoint; ROOT handles any approved rollout or recovery.
