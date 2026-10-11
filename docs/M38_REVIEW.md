# M38 mixed queue and frame review

Read-only review of the promoted `crates/ironleaf-integration/src/body_actor_intents.rs`
and `body_actor_frame.rs` found no required correction. The independently authored
fixture file is frozen at `task/m38-draft/body_actor_intents_tests.rs` for parent
promotion; it contains eight complete prospective bodies using original rewrite
helpers only. World and simulation independently read every helper and body and
reported no required correction. Root performs promotion and compile-only checks.

The queue validates actual count, sequence, all five incoming shared pools,
request credit and actual result allocation before effects. Accepted mixed rows
resolve current authority and exact actor revisions serially. Transfer spends one
authority query without resetting geometry work; Move reuses M37's exact shared
capture/apply helper. Each row preserves full request/index and current metadata.
Inline failed motion proposals retain custody after earlier commits and queue
consumption; no rollback or successful authentication is implied.

The literal mixed-success body `move_transfer_move_serial_successors_share_work_and_preserve_world`
supplies revisions 0/1/2 and expects revision3, position(3,1,3), one Item7 in each
of two slots, unchanged world step1 and state0 at the moved-through target.
Its ledger contains exactly seven authority queries, sixteen world cells/eight
world pairs and eight actor slots/four actor pairs. Other bodies cover committed
transfer followed by stale motion/collision, invalid transfer, three late shared
work failures with explicit retry, whole admission/revocation/cancel/empty, and
three frame scenarios. The actor collision uses independent entry infimum1/2.

The adapter decodes the first frame, requires original envelope2, parses the
existing exact thirteen-byte payload and then pushes a host-supplied token/revision.
Only successful admission returns consumed bytes. Fragmentation, malformed/wrong
payload, full queues and coalescing preserve this acknowledgement boundary; bytes
establish no identity or permission. The unsigned transfer-count fixture preserves
all 32 bits independently of actual inventory acceptance.

Scoped inline-error size allowances avoid a postcommit box allocation. Static
row/error/pending size assertions bound logical retained payloads, not whole heap,
allocator overhead, CPU work or network buffers. This team executes no helper,
filesystem scenario, geometry, fixture, compiler, provider, callback, binary,
network or git. Original authority/body/inventory rules establish no Minecraft
protocol activation, vanilla physics or cross-record persistence atomicity.
