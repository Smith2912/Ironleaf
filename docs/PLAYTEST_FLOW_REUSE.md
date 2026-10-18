# Controlled chunk: reuse and regression boundary

This milestone connects existing original components. It does not import a game
implementation, data set, registry, asset or dependency. Pinned protocol evidence
and complete packet disposition are in PLAYTEST_PACKET_COVERAGE.md. The new flow
fixtures are original synthetic input, not a captured or executed game client.

| Behavior | Existing implementation reused | Integration boundary |
| --- | --- | --- |
| Configuration plan, known packs, finish acknowledgement | `ironleaf-java/configuration_exchange` | Existing exchange drives bootstrap; no new authentication or admission path |
| Center and display-neighbor chunks, batch receipt, loaded notification | `candidate_bootstrap`, `candidate_chunk` | Existing readiness gates remain authoritative |
| Position correction and acknowledgement | `teleport_pending`, `GameplaySlice` | Movement remains deferred until pending correction is acknowledged |
| Ground position, look, collision and revisions | `fractional_survival`, `SliceHost`, `GameplaySlice` | Four movement forms share the existing ground-only, finite, bounded step policy |
| Crouch/sprint inputs and sprint command | Existing Player Input notification plus bounded controls | Advisory flags do not grant speed, flying, jumping, pose/collision changes or loading progress |
| Block placement | `fractional_survival`, actor inventory, chunk editor | Existing main-hand slot0 starter stack, target/reach/revision checks and authoritative slot/block output |
| Break start/direction/abort/finish | `action_sequence`, `GameplaySlice` | Existing attempt/sequence/CAS custody; direction notification preserves a matching attempt; finish3 performs existing break |
| Hotbar selection | Existing gameplay codec and selected-slot owner | Slots1..8 remain empty; selecting them creates no items |
| Use item in air, drops, release, hand swap and stab | Existing receipt and inventory projection | Valid requests receive explicit refusal/reconciliation; no consumable, dropped entity, offhand or weapon simulation |
| Inventory click and close | Existing fixed46-slot authoritative inventory projection | Bounded prediction parsing never imports client item values; click refused with full correction, close only acknowledges lifecycle |
| Keepalive, quiesce and disconnect | Existing bounded connection, keepalive and deadline owner | No credit reset or deadline extension |

The prior initial bootstrap already connected the world, actor, inventory and
movement primitives; it was not a disconnected second world. The principal gaps
were packet entry points and prediction reconciliation surrounding those stateful
operations. General crafting, arbitrary stack transfers, crafting/output slots,
containers, entities/combat, item use, jumping/flying, persistence beyond the
approved disposable chunk and unrestricted world travel need separate coherent
implementation. Accepting packet framing does not establish those capabilities.

## New original protocol-flow regression

`crates/ironleaf-host/src/playtest_flow_tests.rs` is a child of the existing
`railway60_tests` and reuses its bounded scripted transport, exchange, bootstrap,
clock and readiness fixtures. No account, socket, native crypto or reference
execution occurs. It covers Configuration through loaded/teleport gates, settings,
chat session notification, crouch/sprint flags, sprint commands, all four movement
forms, empty Punch, hotbar selection, placement, digging lifecycle, refused item
use/drop/swap, click correction, close, keepalive, quiesce and terminal frame.
World state, inventory counts, versions, outbound correction contents and cleanup
are asserted. Both every-byte fragmentation and each split1..33 of every frame
must reach the same authoritative result. Malformed controls must close without
world or inventory mutation.

The immediate baseline fixture sends 484 valid client tick notifications followed
by a synthetic34-byte read containing packet42/payload3 plus movement and tick.
Before integration it fails with `UnknownPacketId(42)`; see
`/workspace/playtest-command-baseline.log`. The real trace disclosed ID and payload
length, not payload bytes; this fixture does not claim to reproduce undisclosed
bytes or the user's exact action. A later real client join remains necessary to
establish client compatibility and visible behavior.
