# Proposed bounded recovery manifest and journal contract

Status: DESIGN ONLY, unimplemented. This document proposes original host storage
policy for a later milestone. M21 currently performs independent record replacements
with receipts; it has no journal, commit mark, recovery engine or crash-consistent
multi-record transaction. M23 status transport does not implement this design. No
filesystem scenario, crash injection, test, compiler, runtime or external implementation
was executed/read for this proposal. No new verified durability or Minecraft save
compatibility is established.

## Scope and ownership

The proposed owner captures at most the current session's two chunks plus one actor
record in sorted chunk order followed by actors. It retains immutable staged record
bytes and logical checkpoint tokens. All pending generation work must be cancelled
before acquiring mutable session custody. Actor/world dirty owners stay recoverable
on any preparation or commit failure. Process actor handles, binding tokens, host
player keys and authentication assertions are never persisted by a journal.

A proposed constructor that consumes dirty owners must return those owners on
failure. A blocked finish must return the whole journal owner if records, unknown
outcomes or dirty live state remain. Dropping or process loss cannot guarantee custody;
must-use warnings do not replace explicit caller handling. Staged bytes represent an
intended snapshot, not a completed commit, and cancellation cannot undo visible writes.

## Exact plan identity

A plan has a nonzero transaction number, format version, record count and ordered
record descriptors. Transaction numbers are host-issued namespace labels, never
authentication; existing plan/mark namespaces must not be overwritten or numbers
reused while retained evidence exists. Durable monotonic issuance is an unresolved
implementation requirement, separate from process AtomicU64 handle issuance. Exhaustion,
an occupied transaction namespace or uncertain issuance must fail closed.

Each descriptor contains only an original record kind (Chunk or Actors), chunk x/z
for Chunk, expected prior generation/absence, and checked next generation. It contains
the exact bounded BEFORE envelope bytes when present and exact staged AFTER envelope
bytes. Absence is an explicit flag with zero prior bytes, not generation zero. AFTER
generation is1 for absence or checked prior+1; overflow is rejected. ILAF/ILCF envelope
kind/generation, chunk coordinate identity and nested codec limits must validate.

Exact identity means byte-for-byte envelope comparison, including the body; a generation
match alone is insufficient. No hash algorithm or dependency is selected or claimed
collision-safe here. An eventual bounded digest optimization requires separately
reviewed algorithm/dependency/provenance and cannot silently weaken exact comparisons.
The existing HostStore APIs return decoded values and therefore cannot capture raw
prior bytes or establish this identity by themselves. A future bounded raw-envelope
reader and immutable encoder boundary are required before this proposal is usable.
Prior chunk NBT may have valid alternate physical field order: BEFORE preserves raw
bytes rather than reconstructing or normalizing them. AFTER uses the current original
canonical writer. No manifest can manufacture trusted identity from copied files.

Descriptors reject duplicates, unsupported kinds/version/flags, noncanonical order,
invalid booleans, contradictory absence/byte lengths, wrong generation/body identity,
truncation, trailing bytes and checked-size overflow before any allocation or host
mutation. Encoded plans and marks bind the entire ordered plan identity. A mark must
not merely repeat a transaction number or list generations without exact body identity.
The proposed checksum-free mark stores the full exact bounded plan bytes alongside
transaction identity and ordered per-record receipts. Its independent byte/retention
cap includes this duplication. A future compact checksum/digest substitution requires
its explicit review gate; there is no cryptographic security claim for this design.
The concrete wire layout, Rust types and malformed-input error precedence remain
unimplemented and must be frozen/reviewed before code or fixtures are authored.

## Generated namespaces and retention

All paths are generated under the existing trusted stable root and cooperating-writer
lock, with no caller path strings. Proposed names are journal_{transaction}.iljm and
journal_{transaction}.iljm.tmp for a plan, plus journal_{transaction}.ilcm and its .tmp
for a final mark. Chunk/actor target names remain the existing fixed namespaces.
These are proposed names only; no file creation or reservation currently uses them.
Reject symlink/nonregular objects and bound both path metadata and opened file sizes.
The root and ancestors must stay trusted; no descriptor-relative hostile-race defense,
mount-change guarantee, network filesystem support or directory discovery guarantee
is inferred from std APIs.

Existing targets, journal evidence and temporary data are never automatically deleted,
overwritten, rolled back, repaired, merged or replayed. Create-new failures preserve
the occupied namespace. Owned partial writes remain available for inspection if they
still exist; an uncertain rename can already have moved them. Normal owned writer-lock
cleanup remains control-metadata handling, distinct from deleting record evidence.
Operator quarantine is a separate explicit approved action after a bounded inspection
report: it must preserve source evidence and verify both absolute paths remain inside
an explicitly trusted quarantine root. A report proposing quarantine does not perform
it. No automatic pruning, directory creation, recovery launch or deployment is authorized
by this document.

## Proposed commit sequence and evidence

1. Preflight owner tokens, exact resident set, record/plan byte and count budgets,
   next generations and result storage. Capture validated exact prior envelopes and
   encode every staged AFTER record before creating a plan. Any conflict preserves
   staged custody and dirty owners without beginning record replacement.
2. Publish the final plan path using direct create_new, then write/flush/file-sync,
   close and attempt directory sync. A partial final plan is InvalidEvidence, retained
   without overwrite or deletion. Optional temporaries are only inspection evidence
   and cannot silently replace an occupied final plan. Ordinary std rename is not
   create-new/no-clobber publication; selecting a different atomic publication method
   would require a separately reviewed platform capability. Record the receipt.
   A proposed policy requires acknowledged plan file AND directory sync before any
   target replacement. On platforms where directory acknowledgment is unavailable,
   return PreparationUnconfirmed and retain data; do not claim recoverable atomicity
   or silently bypass this requirement. Windows current std-only directory behavior
   would block this stronger proposed mode until an explicitly reviewed capability or
   separately labelled weaker inspection-only mode exists.
3. Commit records in the M21 order with validated expected generation AND exact BEFORE
   byte identity rechecked. Existing M21 commit methods lack the latter compare and
   are not sufficient for this step alone. Stop at first returned error and preserve
   Committed/Failed/NotAttempted receipts. A committed-owner rejection retains its
   visible receipt. An absent receipt never proves absence of a write.
4. Only after every target's exact AFTER bytes are observed and every required per-record
   sync API is acknowledged, direct create_new/write/flush/file-sync/close a final mark binding the exact
   plan, then require directory-sync acknowledgment for MarkAcknowledged. Retain both
   plan and mark. A mark write/sync failure does not reverse prior visible targets;
   partial final marker bytes are InvalidEvidence, not an occupied path to overwrite.
   Its unknown visibility must be reported separately from record outcomes.

MarkAcknowledged means APIs acknowledged the proposed sequence, not physical durability,
cross-record crash atomicity or verified hardware behavior. After a crash, a present
valid mark proves recorded intent/evidence shape, not that current target bytes still
match or that the marker survived all ordering failures. Every target must be inspected.
There is no atomic publication to readers spanning all records; loading mixed snapshots
must be blocked by a later explicit recovery-owner policy, which is not implemented.

## Bounded recovery classification, never automatic repair

Recovery takes a bounded explicit set of transaction numbers. If optional directory
discovery hits its independent entry/plan cap, return DiscoveryIncomplete without
claiming the root has no other evidence. Do not allocate from an unchecked file count,
glob all historical data or assume filesystem iteration is a stable transaction index.

| Observed evidence | Proposed report and required handling |
| --- | --- |
| No valid plan, but temporary/mark evidence exists | OrphanEvidence; retain and inspect; do not infer target validity |
| Invalid plan/mark or exceeded resource limits | InvalidEvidence/LimitReached; stop, preserve bytes, offer explicit quarantine report |
| Valid plan, targets all match BEFORE or absence | PreparedNotObserved; retain; no automatic replay or deletion |
| Valid plan, some exact BEFORE and some exact AFTER | PartialObserved; list each record and receipts; preserve dirty custody and stop normal loading |
| Valid plan, all targets exact AFTER, mark absent or unconfirmed | AfterObservedUnmarked; visible intended state, durability/mark incomplete |
| Valid plan and matching mark, all targets exact AFTER | MarkedAfterObserved; consistency observed now, not verified crash durability |
| Target matches neither BEFORE nor AFTER, including same generation/different body | IdentityConflict; operator investigation, never overwrite |
| Unreadable, malformed, unsafe path or unknown rename outcome | Unknown/InvalidTarget; retain all available evidence and stop |
| Multiple plans overlap targets or marks disagree/replay | AmbiguousHistory; reject automatic ordering/replay until explicit investigation |

Replayed/copied old plans are not permissions to replace later data. Compare exact
BEFORE/AFTER generations and bodies against current records; a newer generation,
same generation with changed bytes, duplicate journal ID or overlapping plan must not
be resolved by guessed timestamp or transaction ordering. Proposed reports include
per-file observed identity, error stage, visibility uncertainty and sync acknowledgments,
without exposing live credentials. Manual adoption or deliberate retry requires a
fresh logical preparation after inspection; no original token is resurrected.

## Retention, allocation and work limits

Future limits must independently cap transactions under inspection, records per plan
(hard maximum3), bytes per record, actor/slot and chunk entries, plan/mark bytes,
aggregate retained BEFORE/AFTER bytes, outstanding staged plans, discovered directory
entries, report entries and per-call bytes/records inspected. Checked sums/products and
u32/u64 length/count conversion precede actual-count fallible reservations. Frame or
status network limits are unrelated and must not be substituted for storage quotas.

Retention is charged before creating evidence or accepting staged ownership. A full
quota returns explicit backpressure with owners and existing files intact; it never
prunes old evidence to admit new work. Unknown existing evidence blocks capacity
accounting or returns a bounded incomplete report rather than being ignored. Transient
plan/body/envelope copies, decoded inventories/maps and report storage must be counted
separately or explicitly excluded from a physical-memory claim. No allocator ceiling
or cumulative CPU quota follows from logical entry limits alone.

Inspection work reserves whole-file byte and record credits before traversal, reports
actual bytes separately, and does not refund failed-attempt quota without explicit
policy. Processing accepts no unbounded restart loop. OS reads/sync/rename may block
or retry Interrupted; work credits do not enforce wall-time deadlines. The future
implementation must document which errors occur before versus after each possible
visibility point and retain receipts even when later operations fail.

## Required evidence before any implementation claim

Freeze and independently review layout/API, raw-byte custody, arithmetic bounds,
error precedence, platform sync capability and operator-facing classifications.
Author original malformed/duplicate/replay/overlap/partial-write source fixtures within
the branch's compile-only policy. Compiler success is not recovery execution evidence.
Crash/fault/FS qualification would require separate explicit authorization and cannot
be inferred from this design milestone. No external implementation, game source,
archive, extracted data or third-party recovery format was consulted. This original
proposal is GPL-3.0-only and makes no legal clean-room or release compatibility claim.

Root design review identified ordinary rename's replacement semantics as insufficient
for no-clobber plan publication. This proposal therefore selects direct final
create_new writes with retained partial-final InvalidEvidence, leaving alternative
atomic publication capabilities unresolved. Root's other design review found no
required correction. This documents proposed semantics only, without freezing a Rust
API, concrete parser layout or implementation/recovery acceptance evidence.
