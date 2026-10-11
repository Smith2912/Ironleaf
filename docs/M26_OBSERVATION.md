# M26 bounded raw host observation

`ironleaf_storage::host::observation` adds only raw capture and exact recheck under
an existing `HostStore` cooperating-writer lock. It never writes, deletes, repairs,
publishes, discovers arbitrary filenames or issues a transaction. No socket,
runtime, filesystem scenario or test was executed by this team.

`ObservationSession::new(&mut HostStore, ObservationLimits)` retains an exclusive
mutable borrow of the store. It checks that the store still owns its lock and
issues a private nonzero process-local owner ID using a checked atomic increment.
Exhaustion fails closed; IDs never wrap. The ID only associates immutable captures
with one session, and is neither a durable transaction label nor authentication.
It introduces no thread or task. Other store methods are unavailable through the
session. Ending it releases the borrow, with no evidence cleanup; the existing
HostStore lock-metadata cleanup remains its separate Drop policy.

Only these original generated artifacts can be selected:

| Artifact | Fixed generated filename |
| --- | --- |
| `Chunk(ChunkPos { x, z })` | `chunk_{x}_{z}.ilcf` |
| `Actors` | `actors.ilaf` |
| `Plan(nonzero u64)` | `journal_{transaction}.iljm` |
| `Mark(nonzero u64)` | `journal_{transaction}.ilcm` |

Chunk/actor names match the existing host namespace. Journal names follow the
M24 proposal; existence proves neither valid contents nor publication. Signed
coordinates and unsigned transactions use canonical decimal formatting. Caller
paths, temporary-file selection, directory listing and transaction discovery are
absent. No codec or envelope identity is inferred from the filename.

## Public contract and credits

`ObservationLimits` contains `maximum_file_bytes`, `maximum_operations`,
`maximum_read_bytes` and `maximum_read_calls`. The operation cap is at most ten,
allowing three targets plus plan and mark to be captured and rechecked once.
The shared read-call cap is at most 1024. Zero operation/byte/call budgets are
valid configurations that can reject captures. The file cap may be zero to
observe an empty file, but checked file-cap+1 must fit usize and the cap must fit
u64 for metadata comparison.

`capture(Artifact)` returns an immutable privately constructed
`CapturedObservation`. Its getters are `artifact()`, `state()`, `read_calls()`
and `read_bytes()`. Borrowed `CapturedState` is `Absent`, `Bytes(&[u8])` or
`Failed { failure, prefix: &[u8] }`. Failures retain all bytes successfully returned
by reads; unread zero-initialized capacity is excluded. Failure details distinguish
unsafe path, file limit, exhausted read calls, and metadata/open/opened-metadata/
read I/O with error kind and optional raw OS error. Absent means initial metadata
reported NotFound. An open failure after successful metadata remains failure,
including NotFound, rather than guessed absence.

Capture validates nonzero journal IDs, then available operation, byte and call
credits before filesystem access. Preflight rejection preserves all credits.
An admitted capture reserves one operation and the full file-cap+1 byte allowance
before path allocation or metadata. No later error refunds those credits, even
absence or allocation failure. At least one remaining read call is required before
metadata, including for a path that might prove absent; this is conservative
original policy. Actual `File::read` invocations consume one shared call credit
immediately before invocation. Interrupted calls spend credit and retry only while
credit remains. `remaining()` exposes immutable remaining operation, byte and call
counts. Returned read counts/bytes describe calls and bytes obtained, while reserved
byte credits describe a conservative quota and are not refunded for shorter reads.

Metadata rejects symlink/nonregular files and lengths exceeding the file cap before
open; opened-file metadata repeats regular-file/size checks. Fallible reservation
prepares a file-cap+1 sentinel buffer. EOF at or below the cap yields complete raw
bytes. Reading the sentinel byte yields FileLimit with retained prefix. Exhaustion
before observing EOF yields Failed(ReadCallLimit), even when the retained prefix
already equals the file length. Zero-length files still need a read call to establish
EOF. Metadata rejection retains an empty prefix and consumes no read calls.

Generated ASCII names and a joined path are fallibly reserved with checked lengths.
At most ten capture buffers can be created per session, each bounded by cap+1 and
charged to the aggregate reserved-byte budget; rechecks count as new captures.
The caller may retain all of them after the session. Path/root storage, filesystem
implementation allocations and allocator overreservation are separate; no strict
physical-memory ceiling is asserted. The loops bound authored read attempts and
byte traversal, not OS-internal syscall counts, blocking latency or wall-clock time.

## Exact recheck and remaining gates

`recheck(&CapturedObservation)` first rejects a foreign session owner or an
incomplete baseline before credits or I/O. A complete baseline can be absent or
bytes. It performs another charged capture of that exact generated artifact and
returns `RecheckReport { status, current }`. Status is Unchanged only for matching
absence or exact full-byte equality, Changed for other complete observations,
and Unknown when current observation fails. The current owned evidence, including
its failure prefix, is preserved in the report. Baseline evidence is never modified.

Private fields prevent external manufacture of an accepted capture; borrowed
public state views do not become capture tokens. Equality proves only that these
two complete observations matched. It proves no record schema, generation,
transaction identity, permissions, stable future contents or recovery right.
Malformed byte strings can compare Unchanged and are deliberately retained for
inspection. The pure M25 planner may consume borrowed views only with explicit
caller mapping; no automatic evidence upgrade is performed.

`durability_capability()` always returns `Unsupported`, independent of platform.
There is no raw exact-before mutation adapter, journal create-new publication,
durable transaction issuance, plan/mark sync acknowledgement or recovery operation.
M25's filesystem-adapter-unimplemented blocked reason remains true. Existing
per-record receipts do not become stronger acknowledgements from observation.

The root, ancestors, mount mapping and participating writers must remain trusted
and stable throughout the borrowed session. The existing lock excludes cooperating
writers only; it does not defeat hostile path replacement, symlink races, mount
changes or external modifications. Separate metadata/open calls have TOCTOU windows.
Recheck itself is not a compare-and-swap or reservation against subsequent changes.
Standard filesystem calls can block regardless of bounded read credits.

## Provenance and evidence

The source and limits are original policies built on existing authored HostStore
and M24/M25 contracts. No external implementation, game archive, source or extracted
data was read or imported. Prospective fixtures and parent compile-only results are
reported separately; source review does not establish observed filesystem behavior,
durability or crash acceptance.
