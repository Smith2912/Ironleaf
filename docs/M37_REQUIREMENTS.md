# M37 serial collision-motion queue requirements

Original host BodyMotionIntent values retain exact supplied expected actor
revisions and revocable tokens. Geometry, session, Actors, Bindings and policy
are separate immutable/trusted dispatch inputs. Queue admission grants no auth,
wire identity, vanilla body rule, collision reservation or actual motion.

Pending and per-dispatch caps are independent, each <=256 including zero. Five
incoming shared work pools have independent configured/hard caps: authority768,
world cells65536, world pairs1048576, actor slots65536, actor pairs262144. Reject
invalid configured limits at construction. Before any request effect, check
actual pending count, sequence successor, every incoming work pool <= its
configured cap (including empty dispatch), request credits and fallible actual
result reservation. Whole refusal preserves FIFO, sequence, work and both owners.

Accepted requests execute serially under one shared ledger, never refreshed per
request. Fresh M36 capture sees every earlier committed position/aggregate revision.
Do not rebase a caller's expected actor revision: request0/1 can both succeed for
the same actor, while request0/0 stales the second. A different actor's later path
must collide against the earlier committed position. Individual failure consumes
accepted intent/request count and preserves all earlier motion; no batch rollback.

Each row retains original full intent/index, common dispatch step, current actor
aggregate revision/world step and Proposal(error) or Action(private failure)
custody. Returned action proposals survive queue consumption for explicit retry
with fresh bounded work and still-current observations. A later concurrent change
requires new capture. Zero displacement is M35's accepted host action, not an
implicit no-op revision. Catalog/body evidence remains immutable during the batch.

cancel_all returns a Drain iterator of original pending intents and retains the
reserved queue allocation. Consuming only part then dropping it cancels the rest;
neither path changes Actors or WorldSession. Cancellation never discards already
returned private action proposals or rolls back previous commits. Dropping dirty
owners still requires explicit caller custody handling outside the queue.

Eight source bodies cover sequential expected revisions, collision against prior
motion, stale expected revision, authority/world/actor pool exhaustion with retry,
whole admission preservation, hard pool/queue/cancel/empty policy, revoked grants,
and zero-motion serial ledger accounting. No helper, geometry, filesystem
scenario, callback, provider, test, compiler, runtime, network or git is executed
by this team. Size budgets remain logical payload measures and independently
committed persistence retains existing partial-visibility/durability caveats.
