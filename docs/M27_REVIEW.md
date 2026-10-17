# M27 resident interactions review

Independent frozen production and eight current fixture bodies were read without
required correction. Final M27_INTERACTIONS and M27_SIMULATION_REVIEW contracts
were also read and agree with current source. Review scope
is bounded actual-change notice fanout, complete preflight before effects, ordered
resident-only support observation and later explicit CAS proposals, dirty owner
custody and cancellation. No compiler, tests/helpers, filesystem scenario,
callback, runtime, network or external research is executed by this reviewer.

## Source findings

The owner fallibly reserves its configured bounded VecDeque and returns the whole
consumed session inline on failure. Private notices cannot be inserted through
public event input. Pure crate-private preflight checks command count, checked
seven-per-command worst-case capacity and every center/six-neighbor coordinate.
Advance repeats this preflight, reserves coordinate staging and calls exactly one
normal session step. Whole errors precede accepted session effects. Only changed
Applied results from that exact step produce notices, in command order then center,
negative/positive X, negative/positive Y, negative/positive Z. Conflicts, no-ops and
per-command errors produce no notices; duplicates remain physical FIFO entries.
The configured queue reservation covers all possible notices before world writes.

Drain bounds its requested prefix, checks doubled query arithmetic and independent
notice/query/proposal credits, then fallibly reserves actual outcome count before
charging or resident reads. Accepted failures and irrelevant cells spend their
conservative allowances without refund. Actual query/proposal counters remain
distinct. Evaluation reads only current residents and proposes at most one later
CAS using the observed dependent state; no load, save, callback, recursive edit or
proposal execution occurs. Missing cells and coordinate boundaries stay typed.

Explicit mutable session access clears notices before returning its borrow.
Cancellation does not reverse accepted writes. Pending finish returns the entire
owner inline; empty-queue finish transfers even dirty residents to WorldSession,
whose own clean-finish gate still applies. Rust drop/process termination cannot
guarantee custody. Empty advance intentionally performs an accepted empty session
step; M28's separate proposal deliberately skips that call for empty/all-invalid
intent batches rather than inferring the same policy.

## Evidence and limits

Eight current prospective bodies cover changed versus no-op/conflict/unloaded
results, exact fourteen-notice duplicate/order/cause metadata, capacity and boundary
preflight, lower session command limits, partial FIFO drain with four queries
charged versus three performed, unavailable negative neighbors without load,
proposal conflict after an intervening edit, generated terrain removal connected
to dirty tokens and point motion, recoverable build/finish and explicit access,
and zero-budget empty operations. Final additions explicitly cover Supported
evaluation with ten actual queries/one proposal on five notices and below-i32MIN
Boundary with six queries on four notices. These are source assertions, never
observations.

Logical reservation/work caps establish neither physical heap quota nor CPU/OS
deadlines. Existing editor allocations and host custody caveats remain. Caller
states are opaque original policies, with no vanilla material/support, inventory,
loot, lighting, fluid, tick, reach, registry or physics inference. No new external
source, implementation/data, dependency or authentication evidence was retrieved.
Parent compile checks are separate evidence and do not prove runtime acceptance.

M28_BOUND_BLOCK_REQUIREMENTS.md is design only, reviewed/approved by the lead:
immutable live actor/binding admission checks, conservative all-pending preflight,
preallocated filtered commands/index mapping and one M27 advance. Per-intent errors
consume accepted requests without notices; outer rejection retains queue/credits.
No authentication or release transition is enabled by either milestone.
