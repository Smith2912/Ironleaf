# Integrated controlled-chunk ground editing flow

Review branch: `feat/controlled-chunk-flow-20261018`.
Base: `17db1db409203ecc49968a55bad183eeacaa0d11`.

The deployed client reached Configuration, loaded, ready and Play, then closed at
packet42/payload3, envelope485, with34 input bytes retained and no budget/transport
failure. Pinned26.3 registration identifies Player Command. Its body is entity,
action and data VarInts. The trace does not reveal the actual three bytes or
subaction. Synthetic fixtures reproduce this ID/length/counter/buffer boundary;
they do not reconstruct undisclosed user input.

The user requested an integrated controlled-chunk starting point. The team audited
all69 registered Play and10 Configuration inputs, selected pinned client send
references, and existing original implementation modules before wiring the gaps.
See PLAYTEST_PACKET_COVERAGE.md for every packet and PLAYTEST_FLOW_REUSE.md for the
reused modules and exact existing-authority boundary. No blanket unknown-packet
handler or stateful-operation discard was added.

## Resulting behavior

Existing online authentication, same-socket/native custody, exact core-pack
configuration, batch/loaded/teleport readiness, owned world, ground-only movement,
collision and revision checks remain unchanged. The new immutable bootstrap
entity ID comes from the same server-issued Join fields and binds sprint commands.

- Movement/look and hotbar selection use existing authoritative model paths.
  Crouch/sprint key notifications grant no displacement, physical posture, speed
  credit, jumping, flight or additional reach.
- Self-entity sprint start/stop, empty Punch, no-flying abilities, default-inventory
  close and recipe UI preferences have bounded exact format validators. Successful
  validation discards advisory metadata; all existing envelope/rate/native/frame/
  byte/poll/deadline charges still apply. Unsupported subactions close explicitly.
- Digging uses existing sequence custody. Direction changes preserve only the same
  existing target and actor/world revisions; they cannot retarget or create a dig
  attempt. Start/abort/stop retain version-specific0/2/3 wire ordinals. Placement
  retains the eight-item, face, reach, chunk, sequence and compare-and-set checks.
- Complete bounded menu0 click predictions are structurally parsed and refused,
  then all46 slots and empty carried cursor are corrected from the model. Claimed
  hashes, component IDs, counts and state IDs grant no item authority. There is no
  cursor/menu transaction model, so rearrangement and crafting remain unavailable.
- Air-use, drop/release/swap/stab requests are explicit policy refusals. Existing
  sequence receipt handling and full authoritative inventory correction prevent
  client prediction from becoming server state. Snapshot versions advance from
  server state; preencoding/capacity/overflow checks precede receipt/state commits.
  A receipt means received, never successful item use or drop.

Malformed payloads close fail-closed without world/inventory mutation. The
existing16-envelope profile and Railway60's8192 envelopes,200-frame burst/100fps,
78-second whole deadline,60-second Play work window, framing/native/IO limits and
terminal reserves are unchanged.

## Evidence

The immediate original regression fails on the deployed base with
`UnknownPacketId(42)` after484 valid controls, then succeeds at envelope485 with
unchanged authority. The integrated transcript exercises Configuration/finish,
batch/loading/teleport, settings/chat-session notification, all four movement
forms, key/sprint controls, hotbar, Punch, dig direction/abort/finish, placement,
air-use/drop/swap refusal, inventory click/correction/close, keepalive, quiesce,
terminal drain and one-time transport cleanup.

Seven driver tests include every-byte input, every split1..33 within the normal
frames, byte-fragmented Configuration/loading, preloading advisory nonprogress,
malformed controls/NaN item input and exact authoritative outcomes. Seven full
inventory snapshots are decoded: monotonically increasing versions2..8, seven
remaining starter items,45 other empty slots and empty cursor. Separate model/
codec tests cover truncation, canonical fields, caps, duplicate slots/components,
nonfinite angles, stale receipts, backpressure and transactional output-capacity
failure. Both default and Railway60 production-assembly regressions exercise the
actual core offer and24-packet bootstrap with the new controls/correction paths.

Source/mock tests do not authenticate a real account, run the reference client,
prove visible behavior or establish a successful deployment. A parent-owned real
client attempt on the exact approved candidate remains necessary. The existing
ignored60-second wall-clock fixture is historical qualification and was not rerun
for this packet-flow integration.

## Separate capabilities and parity gate

This is a finite ground editing milestone, not a complete Minecraft server.
Inventory rearrangement/drag/crafting, cursor/offhand item effects, dropped-item
entities, physical crouch/jump/sprint simulation, entity combat, death/respawn,
chat/commands, general containers and generated terrain need additional stateful
contracts and qualification. The packet matrix inventories these gaps together.

Vanilla26.3 same-seed1:1 generation is a separate unmet acceptance requirement.
The active FlatSpec is synthetic; neither its loading halo nor serialization nor
prior original random-column generation establishes parity. See
WORLDGEN_PARITY_INVENTORY.md for original modules, missing implementation/spec/
data, strict differential fixture contract and reference-execution gates. No
vanilla generation golden outputs or universal equality are claimed here.

## Validation closure

Full default workspace:932 passed,0 failed,1 ignored. Railway-feature host suite:
40 passed,0 failed. All-target workspace Railway-feature Clippy passes with
warnings denied. Three Docker lock/notice input checks pass, including tamper
refusal. Six original synthetic worldgen comparator tests pass; they establish
comparator behavior only. Independent review reran28 selected Rust tests and the
six comparator tests. Saved log identities and remaining gates are in
CONTROLLED_CHUNK_FLOW_RESULTS.json; final review is CONTROLLED_CHUNK_FLOW_REVIEW.md.
No source dependencies, Cargo.lock, legal notice text, runtime limits, deployment
configuration or protected authority gates change.
