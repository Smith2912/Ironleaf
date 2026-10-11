# M25 pure journal and inspection planner review

## Scope and review criteria

Independent review covers the original bounded borrowed journal/mark codec,
exact generation/envelope identity, pure inspection planner and receipt bridge.
Frozen production and all thirteen fixture bodies were read without a remaining
required correction. This milestone
implements no namespace publication, filesystem journal or recovery operation.

Complete structural/nested input validation must precede descriptor allocation;
plan/mark/retained-envelope and nested body caps remain independent. Exact BEFORE
and AFTER bytes, kind/coordinates and checked generation successor must agree.
Marks bind complete plan bytes and ordered receipts; caller-reported sync flags
are assertions, not durable proof. Planner malformed/unknown/conflicting/overlap
outcomes must preserve input and propose inspect/retain/block/fresh preparation
only, never grant automatic deletion, repair, replay or host mutation authority.

No compiler, tests/helpers, filesystem scenarios, socket/status binary, callbacks,
providers/authentication, network or external research is executed by this reviewer.
No existing executable host source is changed. Original recovery formats remain
separate from Minecraft saves and crash-consistency claims.

## Final source findings and limits

Reviewed `storage/src/journal.rs`, `integration/src/recovery_plan.rs`,
`integration/src/recovery_receipts.rs`, their three fixture files and producer
contract documents. Authored five journal fixture bodies; reviewed six planner
and two receipt-bridge bodies. World independently reviewed the five journal
bodies without correction. These are source assertions, not executed outcomes.

The codec scans complete framing, count/order, retained bytes and trailing data
before envelope validation and descriptor reservation. Complete embedded record
bodies and coordinates are validated before generation/equality decisions.
Successor generations are checked, including overflow and absent-record creation
at generation one. Literal 42-byte plan and 61-byte mark fixtures independently
exercise encoding, borrowed slice custody, truncated prefixes and error offsets;
additional fixtures cover 68-byte successor plans, strict ordering, coordinates,
independent caps and caller-provided receipt labels. Structural validity does not
establish durable plan publication or truthful receipt reporting.

The planner preflights checked aggregate observations, counting the full mark's
duplicated plan and target bytes separately. It compares complete validated raw
envelopes, not generation alone. A codec-valid mark containing another valid plan
retains its Validated status but produces InvalidEvidence for association failure.
Missing observations, unknown visibility/history and conflicting target content
remain explicit. Allocation failures return a resource error rather than marking
the evidence malformed. All classifications preserve evidence, retain dirty
owners, block loading and require inspection/fresh preparation. The unimplemented
filesystem adaptor and adaptor-needed action remain set even when all caller
capability and acknowledgement labels are positive.

The receipt bridge keeps Committed, Failed-with-visible-receipt and NotAttempted
distinct. It checks canonical kinds and visible generations against a validated
plan. A visible DirectoryUnconfirmed receipt only adds a blocking reason; no
receipt establishes a plan/mark acknowledgement or grants mutation authority.
NotAttempted is neither target absence nor proof of no prior effect. Returned
errors retain borrowed observations and the prior coordinated report.

Borrowed retention and configured byte caps are logical accounting, not a total
heap quota. Existing nested body validators allocate bounded temporary records;
descriptor/report vectors fallibly reserve actual bounded counts. The bridge may
validate the same bounded plan again. No cumulative CPU deadline, filesystem
snapshot isolation, power-loss guarantee or cross-record atomicity follows.

## Remaining implementation gates

M25 has no filesystem journal namespace, durable transaction issuance, raw host
capture/recheck adapter, plan/mark file-and-directory publication, evidence
discovery, execution owner or recovery operation. Existing host rename uncertainty,
manual inspection and directory durability caveats remain. A later adapter must
implement the separately documented M24 gates; these pure types do not authorize
automatic deletion, rollback, replay, repair or normal loading. No new public
source, game data or implementation was retrieved or imported, and Java release,
authentication and gameplay evidence gates are unchanged. Parent-owned compile
checks are separate evidence and do not establish runtime or crash acceptance.
