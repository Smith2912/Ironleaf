# M26 bounded host observations review

## Scope

Independent read-only review and prospective fixture authorship cover the original
host observation boundary. Frozen `storage/src/host/observation.rs` and five
prospective `storage/tests/observation.rs` bodies and M26_OBSERVATION.md contract
were reviewed without a remaining
required correction. No filesystem
scenario, test/helper, compiler, runtime, callback, socket or network operation is
executed by this reviewer. Existing status-host source remains untouched.

Review requires independent byte/read-work limits, retained diagnostic prefixes,
explicit absence and failed observations, exact-byte matching and private captured
session identity. Path and opened-file metadata checks do not
prove exclusion of hostile external path races or crash durability. Observation
and equality must confer no replay, repair, delete or loading authority.

## Source findings

Constructor checks hard operation/read-call caps and checked file-cap-plus-one
sentinel arithmetic before taking its nonwrapping process-local owner identity.
The mutable HostStore borrow prevents operations through that owner while the
observation session exists. Private capture fields prevent callers fabricating
an eligible baseline. Foreign and incomplete baselines reject before capture
credits or I/O; rechecks compare artifact-selected complete bytes or absence.
An incomplete current capture produces Unknown, never Unchanged.

Capture validates nonzero plan/mark labels and all operation, aggregate reserved
byte and read-call preflight before charging or metadata access. Once admitted,
one operation and the full file-cap-plus-one byte reservation are consumed even
for absence, metadata failure or allocation failure. Actual capture byte/call
getters are distinct from those conservative credits. Each read attempt consumes
a call, including Interrupted retries and EOF; no unbounded retry loop is present.
The sentinel detects growth beyond the cap. Partial read prefixes are retained
with typed failure information. Initial and opened metadata reject symlinks,
nonregular files and known oversize lengths; metadata failure retains an empty
prefix because no byte read has occurred.

Paths are generated from typed coordinates or nonzero u64 transaction labels.
Fallible bounded name/path reservation and fallible sentinel-buffer allocation
precede reads. Captured raw plan/mark or envelope bytes are not decoded, normalized,
issued, repaired or deleted. Complete raw bytes can remain semantically invalid;
downstream M25 validation is a separate gate. Durability capability always reports
Unsupported, with no acknowledgement manufactured by capture or equality.

## Prospective fixture evidence

Five independently authored bodies cover invalid caps/overflow and independent
zero-work rejection with unchanged credits; absent-to-present and exact content
rechecks including a deliberately malformed same-generation byte change; foreign
session rejection; retained incomplete prefixes after one read attempt; metadata
oversize and directory-path failure; and selected generated plan/mark names with
unvalidated raw bytes preserved. A previously absent chunk path becoming a directory
produces Unknown. Source fixture directory cleanup is limited to an exclusively
created direct child of a canonical temporary root. No fixture body or cleanup
helper was executed. World independently reviewed all five bodies without required
correction. Exhausted global owner IDs, Interrupted reads and external
race schedules are source-reviewed, not forced by these fixtures.

## Limits and next slice

The stable trusted root and cooperating-writer lock do not exclude hostile external
rename/symlink races, concurrent file mutation, replacement between checks or changes
after recheck. Metadata/open/read operations have bounded counts and offered bytes,
not bounded OS latency, syscall time or snapshot isolation. Caller-retained captures,
path storage and allocator overhead are separate from logical byte credit; no total
physical heap quota follows. Exact equality proves neither durable publication nor
history, authorization, authentication, safe automatic loading or recovery permission.

The simulation-authored M26_NEXT_GAMEPLAY proposal was reviewed as a source-grounded future
design: reserved bounded neighbor notices, explicit later CAS proposals and retained
dirty ownership do not imply implemented gameplay. Journal publication, durable
transaction issuance, raw recheck coupled to a commit, directory acknowledgement,
recovery execution and runtime/crash acceptance remain separate gates. No external
source, implementation, game data, dependency or credentials were retrieved/imported;
existing provenance and release/authentication gaps remain unchanged. Parent compile
checks, if reported, are separate evidence rather than execution by this reviewer.

## Final integration review

Read the M26 additions to README, ARCHITECTURE, COMPLETENESS,
DEVELOPMENT_BLOCKERS, PROVENANCE and TEAM_ASSIGNMENTS. Their source-only observation,
Unsupported durability, missing mutation/recovery adapter and design-only gameplay
scope agree with the reviewed contracts. Parent replaced explicit `drop(observer)`
with a lexical scope for borrow release without a lint allowance. Review identified
the changed-byte expected value also needing to leave that scope. The final
formatted tuple `(appeared, changed)` was reread and resolves the finding while
preserving all assertions; no correction remains. This is a fixture source
correction, not a production behavior finding. Compilation/link evidence
reported by the parent is separate from this worker's read-only review.
