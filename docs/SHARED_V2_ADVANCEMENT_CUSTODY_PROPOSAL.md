# Shared V2 advancement: custody proposal

Status: design for review, not authority to activate V2, publish output, modify
storage, run a server, or deploy. This describes gaps at source commit 26862d6;
the active integration owner must reconcile it with newer work before adoption.

## Existing boundary

`SharedAlphaOwner::resume_v2` retains the V2 bundle in
`V2AdvancementHeld`. `restore_v2_motion` restores exact actor-bound motion for
the residents, validates geometry and persisted generation, and does not grant
time or unfreeze the owner. `read_v2_motion_stamp` rechecks the bundle, world,
ground and the selected resident motion before returning an observation. It does
not by itself establish an exact pair or distinct identities and slots. The geometry is
retained for a cadence that is not yet connected.

The V2 loading issuer and handles are structural owner/association custody,
not authentication or a ready connection. `prepare_v2_loading_guard` borrows
the actual owner and observes the pending initial packets and motion; the
`V2CutoverHold` retains their exact identities and has no release operation.
The guard does not establish exposure or settlement of native output. Dropping
handles or receipts does not establish terminal custody.

The current shared checkpoint path cannot persist a V2 successor: `stamp`
refuses a held owner, active bindings and peer/output custody, and the prepared
checkpoint commit accepts only V1. No proposed transition may route a V2
record through the V1 checkpoint or discard per-resident ticks and world policy.
Existing V2 storage errors and their retained actual store/proposed record must
remain authoritative, especially when publication or durability is uncertain.

## Required transaction properties

Before enabling cadence, design and independently review a bounded transaction
owned by the actual shared model and native session custodians. Its inputs must
identify the exact owner, root/store generation and world policy, each resident's
identity, actor and association generations, motion/actor revisions and tick,
world/ground revisions, output queue reservations and native transfer custody.
Each connection must retain its own authenticated session and readiness evidence;
an owner key, successful encode, local hold, or receipt is not that evidence.

Preparation must be bounded and preserve both resident owners, shared world,
inventories, ground items, per-resident clocks and output queues on refusal or
drop. Earned time and validated input are explicit; neither loading nor one
peer's activity grants the other peer time. Candidate motion and collision must
be computed against the same checked world revision, with deterministic ordering
or conflict refusal for simultaneous mutations. Stage all required output and
capacity before committing a corresponding state mutation. Validate all stamps
again at the transition boundary.

A native handoff needs a reviewed terminal/partial-output protocol bound to the
actual session, association and reservation. It must distinguish unexposed,
partially exposed, delivered, closed and uncertain outcomes without guessing
delivery from transfer. A partial or uncertain exposure retains the fence and
recovery custody, refuses replay or unrelated advancement where ordering could
be violated, and cannot be cleared by dropping a handle. No sticky hold can be
released merely to let a client progress. Define how both peers' outstanding
outputs, disconnects, acknowledgements and cancellation are settled before any
checkpoint or retirement; a disconnected peer does not settle another's work.

A V2 checkpoint requires a coherent exact V2 snapshot, including both resident
ticks, actor/world/inventory/ground state and immutable policy, and a checked
expected generation. It must retain the actual owner and proposal on every
failure, distinguish confirmed durability from visible-but-unconfirmed or
unknown publication, and freeze on uncertain outcome. Only a durable verified
receipt can acknowledge coherent generations. Restart must validate and restore
the exact committed V2 data; no fallback to a fresh world or V1 conversion is
implied. Preserve existing saves and require separate approval for deployment or
any migration, reset or other irreversible action.

## Smallest first change for review

Add a private, immutable **read-only cadence preflight** that produces a
bounded observation of exactly two distinct resident stamps and the held V2
owner's shared world/ground/generation stamps. Restoration itself accepts one
or two residents; this preflight deliberately requires exactly two. It must borrow the real owner, reuse existing
`read_v2_motion_stamp` checks and reject missing, duplicate, stale or mismatched
resident evidence. It must not change `OwnerMode`, create a loading issuer,
release a hold, reserve output, grant cadence, write storage, or accept
caller-fabricated readiness. Review the exact module and ownership with the
integration lead before implementation; this observation alone is not an
activation capability.

Add focused synthetic tests proving both distinct residents are observed from
the same owner. Retain an initial observation and revalidate it after changes to
either resident, generation, world or ground, rejecting mismatches without
changing state. A new observation alone is not a comparison with prior state.
Exercise missing/duplicate identities and foreign-owner evidence where the
existing constructors allow them. Retain the existing tests that checkpoint and
mutation stay refused while held. These tests are source-level and do not prove
authenticated joins, packet compatibility, native settlement or persistence
after real gameplay. A subsequent, separately reviewed contract must define
native output settlement and V2 persistence before exposing a mutating cadence.
