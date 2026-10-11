# M38 original body-aware actor intent slice

The new queue retains host-issued binding tokens, exact expected revisions and
original ActorIntent fields. Move intents use the shared M37 collision attempt,
with fresh M36 world/actor validation against previous successful actions.
Transfer intents resolve current authority and use the existing original checked
inventory transfer. No token/revision is inferred from frame bytes and no
expected revision is silently rebased. Moves and transfers share actor/global
revisions, so a later caller's stale revision refuses rather than bypasses order.

The same five-pool M37 finite batch ledger is shared across all requests. A move
spends actual attempted authority/world/actor credits; transfer spends one logical
authority query even on binding/actor/inventory refusal and spends no geometry
credits. Incoming credits above configured/hard caps reject the whole batch.
Fresh reads are synchronous under exclusive Actors and immutable world/catalogs.
The transfer validates all slots/counts and both revision successors before any
live inventory assignment. No fallible operation follows its first assignment.
All result storage is reserved before request-credit deduction or live changes.

Whole admission count/step/work/request/allocation refusal preserves queue,
credits and owners. Accepted FIFO requests yield indexed outcomes, consume pending
intent, advance queue step once even empty, and preserve earlier successes after
later refusals. Failed motion actions retain private nested proposals; transfer
errors retain the original request row for explicit re-admission. Cancel drains
pending intent without allocation and retains reserved capacity; dropping the
drain discards remaining cancelled requests. Dropping a queue discards pending
requests only and cannot revert committed actors or a world state.

The original internal frame adapter accepts envelope ID2 and the existing exact
13-byte ActorIntent payload. It structurally validates one complete bounded frame
before queue admission. Incomplete input acknowledges nothing; malformed or full
queue refusal acknowledges no consumption and preserves pending intent. Host
supplies token/revision independently. Coalesced trailing frames remain caller
custody; successful admission acknowledges only the first frame bytes, never an
authenticated or committed action. This is not a Java/Bedrock packet schema,
network/login activation or Minecraft physics. Runtime behavior remains unverified.
