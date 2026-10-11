# M32 bounded serial item placement

ItemPlacementQueue stores original intents under independent pending and dispatch
caps of 256. Host shape catalog and item-cost policy are supplied separately.
Queued tokens are revocable host grants, never authenticated wire identities.

Whole admission checks request count, sequence successor, request credits and
fallible result reservation before attempting an action. Rejection preserves
pending intents, credits, sequence and owners. Accepted requests run serially;
each observes the current owners after earlier joint commits. Shared placement,
selection and staging depletion yields individual errors, not batch rollback.

Each result retains the original intent/index/token, dispatch step and post-request
actor aggregate revision/world step. Failed actions retain their private proposal
inline for explicit fresh revalidation/retry. Result storage is reserved before
effects; inline custody avoids a later failure-box allocation. Cancellation clears
pending requests only. Empty and all-failed accepted dispatches still advance the
queue sequence. Individual successes retain M31's prepared joint commit contract.

No persistence action is added. Ordered partial record receipts remain explicit;
in-memory returned-error atomicity does not establish disk/crash atomicity. Map
allocation abort, termination and runtime scheduling remain outside the guarantee.
No Minecraft registry, shape, item rule, wire schema or external dependency was
admitted. Authentication remains fail-closed; M23 remains unrun.
