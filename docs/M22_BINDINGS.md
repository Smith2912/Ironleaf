# Original host-issued actor bindings

`Bindings` is an in-memory registry of immutable associations between an opaque
HostPlayerKey and a live ActorHandle. HostPlayerKey([u8;16]) is caller-selected key
data: its size establishes neither UUID semantics nor authenticated identity. The
trusted caller must establish its own authority before grant. This registry does
not invoke authentication, authorize a network peer, load world data, save grants
or infer permissions. Login remains failclosed.

`BindingLimits { maximum_bindings }` bounds fixed slot storage. `Bindings::new`
fallibly reserves and initializes that many slots; zero capacity is valid. A separate
global checked AtomicU64 issues nonzero process-local owner IDs without wrap/reuse.
Exhaustion fails closed; atomic contention, allocator over-reservation and repeated
calls are outside any logical scan/storage quota. No thread, clock or service runs.

Private BindingToken fields hold owner, slot and generation. There is no numeric
token constructor or decoder. `grant(&Actors, player, actor)` first validates the
actor handle, then rejects an active duplicate player, active duplicate actor or
exhausted capacity. Successful admission checked-increments the first vacant usable
slot generation before installing its immutable association. A generation-MAX slot
can be revoked but never reused. Failed grants leave every existing association
unchanged; no owned actor/inventory is transferred to this registry.

`resolve(token, &Actors)` verifies registry owner, live slot and exact generation,
then validates the associated actor in the supplied Actors owner. Foreign, revoked
and reused tokens fail before actor effects. Retired/reused actors and restored
fresh owners reject the old actor handle rather than retargeting the grant. Resolve
does not validate expected actor revision; the operation owner checks that separately.
`lookup(player)` reports an active registry association only. It can return a token
whose actor has been retired; resolve still rejects it. There is no silent repair,
automatic reassignment, or actor deletion.

`revoke(token)` clears the association immediately. A second revoke or later resolve
fails InvalidHandle. `disconnect(player)` performs lookup then revoke, returning
UnknownPlayer when absent. Reconnect requires an explicit new grant and gets a new
slot generation; queued old tokens cannot regain authority. Revoke/disconnect do not
undo prior actor/world effects or delete actor inventories. Dropping the registry
also drops only associations, not the Actors owner. Nothing persists process IDs,
tokens, keys or grant decisions through the M21 actor-record format.

The companion bound-intent queue must resolve tokens against current registry AND
actor ownership at dispatch, rather than capturing a resolved actor and trusting it
after revocation. Queue admission cannot grant authority by itself. Revocation may
leave pending intent in the queue for an explicit failed outcome; prior successful
operations are never rolled back. Caller-supplied keys, grant decisions and handles
remain host policy, without game packet mappings, permission checks or identity proof.

Four original source-only fixtures cover zero/full storage, duplicate associations,
foreign tokens, revoke/disconnect/reuse, retired actor rejection and restored-owner
fresh grant requirements. Atomic/slot exhaustion and allocation failure are guarded
in source, not fixture-forced. No test, callback, filesystem fixture, helper, compiler,
network, authentication service or runtime was executed by this team. Lead owns
module wiring/compile, simulation companion queue/fixtures and protocol source review.
New work is GPL-3.0-only; existing prior exposure and compatibility gaps remain recorded.

Independent root/protocol review of registry source and four fixture bodies found
no required correction. World-team read-only review of the companion dispatch queue,
eight connected fixture bodies, frame helper and two frame bodies also found none.
Fourteen M22 bodies cover revocation after enqueue, reconnect/foreign/restored/stale
ownership, explicit host binding absent from frame bytes, queued preflight preservation,
ordered actor revisions and credits, collision/inventory effects and unchanged world
state. These are source assertions, without test or runtime compatibility evidence.
