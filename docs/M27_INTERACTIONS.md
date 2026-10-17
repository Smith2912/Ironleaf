# M27 original resident interactions

`ResidentInteractions` owns one `WorldSession` and a bounded reserved FIFO of
`NeighborNotice` values. This implements the small original support policy proposed
in [M26_NEXT_GAMEPLAY](M26_NEXT_GAMEPLAY.md). It provides no game block registry,
neighbor rules, gravity, fluid, light, loot, collision shapes or vanilla parity.
Opaque caller-selected states do not become game material identities.

`InteractionLimits` independently caps commands per advance, pending notices and
requested notices per drain. All may be zero. Construction fallibly reserves the
configured FIFO capacity; failure returns `InteractionBuildError { session, error }`
with the complete consumed session. Scoped `result_large_err` allowances on new and
finish preserve owners inline without a second failure-path allocation.

`session()` returns readonly access. `pending_count()` and `pending()` inspect the
queue without mutation; `limits()` returns the configured limits. There is no public
event-admission method or arbitrary snapshot substitution. Only results produced by
this owner's own ordered step can create notices.

## Change admission

`advance(&[BlockCommand])` returns the ordered `Vec<SessionCommandResult>` from one
`WorldSession::apply_step`. Before any world mutation, it checks the command cap,
checked `7 * command_count` additional notices plus existing queue length, and every
center and six adjacent i32 coordinate. Capacity is conservative even for commands
that would later conflict, no-op, fail or be unloaded. An unrepresentable neighbor
returns Boundary for the whole batch before any writes. It then fallibly reserves
actual-command staging arrays and repeats checked coordinate construction. Session
step/count/outcome-allocation preflight still applies; its whole-step error leaves
the queue and world metadata intact.

An accepted step is sequential per-command atomicity, not whole-batch rollback.
Only `Applied { previous, current }` with different states publishes notices. A
conflict, unchanged write, WorldFailure or per-command SessionError emits none.
Each changed command appends exactly these targets, in this order:

1. Center.
2. Negative X, positive X.
3. Negative Y, positive Y.
4. Negative Z, positive Z.

Command order encloses target order. Duplicates remain in the FIFO. Each notice
contains `BlockChange { position, previous, current, step }` as its cause plus the
target `position`. Cause step is the world session's accepted logical step, distinct
from editor-local event ticks. It records a past change, not current-state proof.
Pre-reserved capacity and conservative fanout guarantee no queue allocation failure
after accepted edits. Earlier effects remain if later individual commands fail.

The crate-private `preflight_advance` shares the exact count/fanout/coordinate checks
without allocation, world queries or effects, for a later trusted bound dispatcher.
It grants no public event or mutation seam and proves no future capacity reservation.
The actual advance repeats its checks before its single session step.

## Readonly support evaluation

`drain(maximum_notices, SupportPolicy, &mut InteractionWorkCredits)` chooses the FIFO
prefix `min(requested, pending)` after requiring the request not exceed the configured
drain cap. Whole-prefix preflight checks the checked work reservation and fallibly
reserves actual-count results before changing queue or credits. Every selected
notice spends one notice, two query and one proposal credit up front. Any preflight
error preserves all credits and notices. Accepted failures and simpler outcomes
receive no refund. Empty drains can succeed with zero credits.

`SupportPolicy` supplies `dependent_state`, `required_support_state` and
`replacement_state`. Evaluation queries only `WorldSession::block`:

- A target read failure returns `SupportError::World { position, error }`.
- A different state returns `NotDependent { actual }` after one query.
- A dependent cell checks its Y-1 coordinate, returning Boundary on overflow.
- Its support read failure returns World with the support position.
- Matching support returns `Supported { state, support }`.
- Other support returns a CAS `Proposal(BlockCommand)` replacing the dependent
  cell, with its actual observed state as `expected`.

At most two resident queries and one proposal occur per accepted notice. A target
whose Y is MIN can arrive as a neighbor of an admissible Y=MIN+1 change; its support
overflow is a per-notice drain error with no proposal. Queries never load, save or
mutate. `InteractionDrainReport` returns ordered `NoticeResult { notice, result }`
outcomes, conservative `charged` credits and actual `queries`/`proposals` counts.
Consumed notices are removed even on query failure; unselected notices retain FIFO
order. Drain does not modify session steps, dirty flags, entries or revisions.

Proposals are ordinary original CAS commands, never applied by drain. A trusted
caller must explicitly submit them through a later advance. Intervening edits become
normal expected-state conflicts; changed accepted proposals create later notices.
Equal policy states are allowed: a replacement equal to the dependent state may
produce a later no-op and no changed notice. There is no recursive processing,
deduplication, automatic application, replay or fixed-point loop. Explicit repeated
caller advances may cycle; queue/per-call limits are not a global termination proof
or cumulative CPU/wall-clock quota.

## Lifecycle custody and bounds

`cancel_all_and_session()` removes all pending notices before returning
`InteractionSessionAccess { cancelled_notices, session: &mut WorldSession }`.
Cancellation does not reverse accepted edits. This is the only external mutable
session access, so unrelated loads/unloads/edits cannot keep presumed-current pending
notices silently. Callers may explicitly perform lifecycle/checkpoint operations
through the returned borrow under the existing session contract.

`finish(self)` returns `InteractionFinishBlocked { interactions }` if notices remain.
Otherwise it returns the whole `WorldSession`, including any dirty residents. It
performs no checkpoint or I/O. The caller must retain that session and honor its
own dirty finish gate. Must-use annotations warn but cannot guarantee preservation
if callers drop owners/results or the process terminates.

Logical resident/entry caps remain the session's independent bounds. FIFO capacity,
command staging and outcome/report vectors are fallibly reserved; allocator
overreservation and underlying editor BTreeMap allocation are outside any strict
physical-memory guarantee. Traversal is bounded by selected command/notice counts;
work reservations do not measure elapsed time or external host activity. This owner
contains no actor identity, binding, login or permission logic. Trusted caller
authorization remains external, and the status executable has no gameplay path.

## Provenance and evidence

This source is independently authored original policy built on existing original
session/CAS contracts. No game implementation, data, registry, archive or assets were
read or imported. Eight independent prospective fixture bodies cover notice order,
duplicates and changed-only admission; fanout/boundary/session rejection; FIFO/work
credits; unavailable negative neighbors; stale proposal conflicts; generated terrain,
dirty tokens and point motion; owner-returning failures/finish; and explicit mutation
cancellation/zero limits. This team only read fixture/source text and executed no
compiler, test, helper, filesystem scenario, callback, socket or runtime. Parent
compile-only evidence remains separate from observed gameplay acceptance.
