# Shared contract v0.1

Integration owns root Cargo.toml, Cargo.lock, ironleaf-model, shared interfaces,
governance, provenance, release matrix and publication. Workers own disjoint
paths and cannot alter dependencies or each other's files. No runtime checks.
Compile test source only. No new installations. No third-party implementations,
decompiled source or extracted assets/data. Cite public specifications and record
prior exposure in each team delivery. Shared contract revision requires lead
review of all consumers before edits.

`ironleaf-model` owns BlockPos (signed i32 world coordinates), ChunkPos (signed
i32 x/z), opaque internal BlockState(u32), WorldError(Unavailable, Capacity),
and BlockWorld. Each store represents one original dimension context; no
dimension IDs or vanilla heights are guessed. BlockWorld reads never load or
create state. A failed write leaves state unchanged; successful write returns
the previous state. Internal BlockState values never claim vanilla registry IDs.

World team owns `crates/ironleaf-world/src`, its tests, and docs/team-world.md.
It implements bounded explicitly loaded sparse chunks and coordinate partition
with Euclidean division at 16 cells, documented as original policy awaiting
release evidence. No world generation parity or disk format claim.

Simulation team owns `crates/ironleaf-sim/src`, its tests, docs/team-sim.md.
It implements deterministic ordered compare-and-set block commands against
BlockWorld, explicit tick advance, bounded command count and original bounded
inventory transfers. No Minecraft gameplay parity or entity AI claim.

Protocol team owns `crates/ironleaf-wire/src`, its tests, docs/team-wire.md.
It reviews existing wire contracts, adds bounded explicitly UTF-16-measured
UTF-8 string primitives and boundary cases; policies remain unverified 26.3.
No version IDs, release packet schemas, compression or sockets without evidence.

Integration's vertical slice uses an explicitly original internal command
envelope, not a Minecraft packet: decode an uncompressed frame, read coordinates
and expected/new opaque states, submit one simulation command to a preloaded
world and observe an ordered event. Its test source is compiled, never executed.
Cross-team review checks atomic failure, internal IDs and ownership boundaries.

## M1 ownership and interfaces

Lead owns Cargo, ironleaf-java/src/profile.rs and all shared interface changes.
Protocol owns the other ironleaf-java source/tests and docs/team-session.md.
ExperimentalSchema is caller-supplied, validated, and carries all packet IDs,
protocol number, next-state selectors and bounds. schema_for_target(Java26_3)
remains EvidenceRequired. No numeric release values are built in. Session code
must label its constructor experimental and validate the schema. No sockets.
Handshake fields follow the historical public envelope: protocol VarInt,
address byte-prefixed UTF-8, port u16_be, next-state VarInt, no trailing fields.
Status response JSON must be constructed from bounded structured text/counts
with correct escaping; no unchecked raw JSON or fake player sample. Request/ping
ordering is explicit and bounded; login reports unsupported. All mutation and
response allocation must finish before committing session phase. Transport
incompleteness leaves phase unchanged; parse/error contracts are explicit.

World retains disjoint world source/tests ownership: add validated atomic snapshot
restore with independently checked entry count, local coordinates, duplicate
entries and default-state identity. It is an original memory snapshot format.
Sim retains disjoint sim source/tests ownership: add bounded original FIFO command
queue feeding Simulation, preserving queue on preflight step rejection. No
unbounded draining or new gameplay rules. Integration will connect restore and
queue to the internal slice and compile session source separately. Cross-review
is read-only. All test bodies remain unexecuted.

## M2 internal snapshot and release identity

World owns snapshot codec source/tests and INTERNAL_SNAPSHOT.md. Lead owns the
integration decode/restore boundary and factual release metadata API. Protocol
owns M2_PROTOCOL_RESEARCH.md; simulation independently reviews snapshot bounds.
No networking, runtime tests or disk writer is introduced.

Original snapshot v1 has a 24-byte big-endian header: ILCS magic, u16 version 1,
u16 reserved flags 0, i32 chunk x/z, u32 opaque default state and u32 entry count.
Each 10-byte entry is u8 local x, i32 y, u8 local z and u32 opaque state.
Require exact input length, x/z below 16, strictly increasing (x,y,z) order,
non-default unique entries and checked byte/count bounds before allocation.
SnapshotLimits maximum_bytes/maximum_entries apply independently. Fallible Vec
reservation reports errors; world restore retains its documented allocator caveat.
No vanilla registry identity, Anvil/NBT compatibility or durability claim.

Official metadata-only archive reading is explicitly owner-authorized for M2.
ReleaseIdentity records Java 26.3 protocol 777 and world data version 5023, while
resolve and schema_for_target remain EvidenceRequired for unproven schemas.

## M3 borrowed structural NBT

World owns new ironleaf-nbt source plus NBT_CONTRACT.md; simulation owns its
independently authored test source and read-only review. Protocol owns
M3_PROTOCOL_RESEARCH.md and format/protocol evidence review. Lead owns Cargo,
framed integration, final source review and compile/publication evidence.

The parser borrows all output and performs zero heap allocations. NbtLimits
separately bound total supplied bytes, tag count, per-collection length, string
bytes and nesting depth. Root depth is 1; configured depth must be 1..=64 and
the implementation always enforces the hard ceiling 64. NamedFile requires
compound root with u16-prefixed name; UnnamedNetwork omits the name and accepts
known non-End roots. This explicit network mode is not release evidence.
All negative signed list/array lengths are errors, even historical empty-list
conventions; zero lists accept known element types 0..=12. Positive End lists
are invalid. Compound duplicate names remain raw ordered bytes, not resolved.
Names and strings use bounded raw u16-prefixed bytes, without UTF-8 coercion,
modified UTF-8 validation, decompression or schema claims. Terminators do not
count as tags. parse_prefix returns consumed bytes; parse_exact rejects trailing
data; parse_reader uses a cloned Reader and commits only successful consumption.
Internal frame ID 1 carries exactly one root, distinct from mutation ID 0 and
from all Minecraft mappings. Complete malformed roots report errors; incomplete
transport frames return None. No world or simulation mutation occurs.

## M4 typed views and modified UTF-8

World owns views.rs, its tests, lib.rs parser reuse and NBT_VIEWS.md. Simulation
owns text.rs, its tests and MODIFIED_UTF8.md. Protocol owns
M4_PROTOCOL_RESEARCH.md and read-only evidence review. Lead owns module integration,
typed internal frame access/test source, shared records and compile/publication.

Typed views validate complete structure before construction and do not accept
public forgeable ParsedRoot input. Collection wrappers have private fields, borrow
immutable bytes, preserve physical order and reuse bounded traversal. Scalars
are signed values; floats retain raw bits. Arrays have bounded access and fused
iterators; list/compound iteration is lazy with explicit errors and no heap use.
Compound find_first returns the first exact raw-byte name; find_unique scans for
a second match and reports DuplicateName. No decoded Unicode lookup/deduplication,
map insertion or game schema interpretation occurs.

Mutf8Limits cap bytes and decoded UTF-16 units. Canonical mode allows NUL only
as C0 80, excludes other overlongs/raw zero and accepts 1/2/3-byte groups encoding
code units. DataInputCompatible follows documented readUTF group acceptance,
including literal zero and overlong groups. Neither allows 4-byte UTF-8 groups.
Surrogates are valid code units in both; scalars() reports unpaired surrogate
errors without replacement or String allocation. eq_units compares decoded units
and does not change raw name lookup. This is a public API-based contract, not
runtime-verified Java 26.3 acceptance. read_prefixed_mutf8 clones Reader, bounds
its u16-declared field, validates, then commits only on success. Heap allocation
budget remains zero. Root modes and internal ILCS/frame envelopes remain separate
from release NBT, Anvil, packet or durability claims.

## M5 contract

ironleaf-storage consumes only original ChunkSnapshot, RootMode and RecordLimits.
Records use named IronleafChunk or unnamed Compound roots with schemaVersion=1;
exact unique raw fields, sorted unique nondefault entries and exact consumption.
Writer failures preserve the entire caller buffer; success preserves unused tail.
Reader reserves entry output fallibly only after independent count validation.
Generic modified UTF-8 writer takes raw u16 units; body and unit budgets remain
independent, and prefixed encoding additionally requires a u16 byte count.
Canonical reencoding preserves decoded units, not noncanonical source bytes.
Integration restoration changes neither simulation ticks nor command queues.

## M6 checkpoint boundary

Host read returns missing separately from bounded parse/I/O errors. Commit rereads
existing valid data and compares expected disk generation; failures do not repair
or overwrite corruption. Before rename, write/flush/sync failures preserve target;
postrename directory-sync uncertainty returns visible generation with a weaker
acknowledgement. Cleanup failures may leave owned temporary files and stale locks.
These prevent retry until explicitly handled by the owner; no automatic recovery.

Checkpoint requires exclusive editor and store access. Prepared token validation
includes snapshot content, coordinates, owner revision and disk generation before
I/O. Returned errors preserve owner generation and dirty state; TargetRename is an
unknown visibility outcome requiring manual inspection before reconciliation. Visible
commit acknowledgement advances generation; only file-and-directory sync API
success clears dirty. Exceptional owner rejection after disk replacement has an
explicit CommittedOwnerRejection result with the visible report; callers must not
retry it as a failed write. The coordinator performs no implicit reload/repair.

## M7 lifecycle ownership

At most one private resident editor is owned. Load/create refuse replacement
before I/O; create requires validated missing disk data. Every returned operation
error preserves existing residency. RequireClean unload refuses dirty state;
DiscardDirty explicitly removes resident RAM and reports discarded_dirty, without
file deletion or implicit checkpoint. Dirty finish returns the whole lifecycle in
FinishBlocked. A caller must retain and resolve that returned owner; dropping it
or terminating a process defeats RAM preservation and is outside the API guarantee.
Unconfirmed Windows checkpoint visibility retains dirty state and cannot silently
be treated as clean shutdown. No destructive recovery or automatic discard default.

## M8 operator contract

Explicit total-byte/raw-line/command caps bound parser admission. Entire input
validation precedes actual-count command reservation and any lifecycle operation.
Exact ASCII grammar has no paths, aliases, comments, finish or implicit save.
Runner checks complete typed batch count and reserves actual outcome capacity
before all actions. An accepted batch executes in order with one result per
command and continues after lifecycle errors; it is not a transaction. Caller
retains lifecycle ownership, including dirty state on errors, and must handle
finish separately. Explicit discard remains explicit even inside a batch; no
error is treated as permission for cleanup, retry or forced unload.

## M9 contract

At most two resident chunks, explicit per-chunk/aggregate entries and command caps, global accepted-step metadata distinct from editor local ticks. Capacity/conflicts/removals update counts only on changed successful writes. No implicit I/O from block queries, dirty eviction or all-world transaction. Dirty finish returns the entire owner inline. Original frames use complete decode before session stepping. Runtime assertions remain unverified.

## M10 contract

Movement is a caller-owned integer-cell point, X/Y/Z ordered with unit-cell queries, preflight distance/endpoint checks, explicit query cap and staged actor commit. Initial solid/unavailable cells reject even zero displacement. Collision meaning is caller-provided for opaque IDs; callback side effects cannot be rolled back. Resident queries perform no I/O/mutation. No physics/AABB/velocity/prediction/entity persistence or Minecraft compatibility promise.

## M11 candidate contract

Parent-approved bounded field/encoding facts only, no fullschemas/datasets/code imports. Candidate handshakeID0 with protocolVarInt/UTF8hostname255units765bytes/u16BEport/intentionVarInt1status2login3transfer; request0empty,response0JSON32767units98301bytes; ping/pong1signedi64BE. Frameprefix1..3body1..2097151,callerreductionsallowed. Login/transfer/legacy/compression/encryption absent. Phase changes onlyafter complete decoding/responseconstruction; input/outputbounded. Exactprotocol/ordering/echo/closed/JSONsubset/malformed rejection are originalpolicy, notreleaseconformance. Broad profilesfailclosed.

## M12 contract

Input admission is all-or-none; complete-frame byte/count budgets precede state mutation. Candidate state is staged until actual output fits retained frame/byte credit. Partial front acknowledgements cannot refund retained credit until the complete frame is popped. No duplicate consumption; errors do not replay earlier accepted frames. EOF empty/pong preserves output for drain; truncated/malformed/fatal output conditions discard owned queues. Caller read/write/work concurrency and external acknowledged effects remain outside rollback. Explicit candidate policies not Minecraft acceptance claims.

## M13 contract

Shared whole-call processing credits never reset inside IO loops. Operation credits include Pending/EOF/errors; positive read/write credits clamp callback spans before invocation. Pending retries onlyon nextdrive, otherdirectionmayprogress. Validfrontwritesacknowledgeonlyactualreportedbytes, no duplicateprefixes. Read0/oversized/write0/error faults abortownedstream; earlierexternalbytes cannotrollback. EOF/drain/Closed inheritance explicit. Callback implementation mustnonblocking/honorofferedspans; globalCPU/deadlines/concurrentconnections external. No OS socket/code/data imports.

## M14 connection contract

Fixed slots retain closed owners until explicit retirement. Rejected admission returns the transport; stale generation handles fail without owner mutation. Aggregate buffer credits are checked before allocation and per-owner drive credits are clamped against shared sweep credits. Every sweep visits a slot at most once, including vacant slots, and caller event capacity is checked before callbacks. Cancellation discards only owned queues with explicit reporting; acknowledged external bytes cannot be recalled. Source scheduling intent is not observed fairness or liveness.

## M15 login contract

Pure payload decoding is borrowed and fully consumed; encoding validates complete
fields before allocation. Protocol field caps and original resource limits are
distinct. Booleans decode nonzero as true and write canonical0/1; UUIDs are16bytes,
profile success requires its session UUID. Identifiers and JSON syntax are separate
semantic gates. A decoded hello is an untrusted name/UUID claim; LoginGate stops at
AuthenticationBlocked and supplies no success/bypass/configuration transition.
Existing status transport still rejects login. No encryption/compression/auth mode
or negotiated state changes follow from field encoding.

## M16 generation contract

Java primitive rules and original resource/terrain policy remain distinct. Bounded
nextInt uses staged state; failures preserve caller PRNG. Generation validates whole
coordinate/y scope and column/draw caps, shares draw credits and counts actual entries
before exact fallible Vec reservation. It emits a complete sorted non-default snapshot
without world effects. Editor integration clamps the entry cap and creates a dirty
owner with no persisted generation; existing BTreeMap OOM and runtime acceptance
limits remain. No game registry, height/noise/biome pipeline or implicit I/O.

## M17 contracts

Readonly capacity establishes no host absence or reservation. Owned snapshot admission validates before host read and preserves resident/session state on returned errors; staged snapshots are consumed. Generation clips actual entry capacity before allocation. Auth borrowed limits and binding/identity equality establish shape/correlation only. Ten evidence flags default Unverified; CallerAssertedContractComplete and CheckedProviderClaim never authorize LoginGate advancement. No provider method is invoked.

## M18 scheduler and command contracts

Private synchronous generation spends reserved worst-case draw credits, including failed attempts, while WorkLimit preflight preserves credits. Staged entry capacity is separate from resident admission and does not reserve it. Failed commit retains snapshot/token; successful commit invalidates the job and preserves dirty session custody. Global process-local issuance rejects foreign/stale tokens without relying on guessed owner names. Mutable access cancels all jobs before any borrow. Queue whole-step rejection preserves FIFO; accepted per-command failures are consumed and earlier effects remain. No cancellation rolls back accepted world effects.

## M19 actor contract

Actor admission errors retain the consumed incoming inventory. Private owner/slot/generation handles select only occupied current custody; exhausted counters do not wrap. Both operations check exact revision and checked successor before mutation/callback. Returned failures preserve position/inventory/revision, while successful blocked or zero-delta motion advances revision. Readonly view grants no mutable escape; retire returns owned state without retaining revision. No parsed input establishes identity or access permission, and caller collision effects remain outside rollback.

## M20 requested intent contract

Operation parsing is structural and allocates no identity or permissions. Trusted host handle/revision args are separate from input; handle possession still proves no authorization. Whole batch cap/step/query arithmetic/credits/results-reserve preflight precedes charging. Every accepted intent consumes one operation plus Move's conservative query allowance, even on stale or failed operations. Failed actor operations preserve authoritative state; earlier accepted success is not rolled back. Pending cancellation cannot reverse accepted effects. Caller-selected owner/world association remains external, and original frame acknowledgement refers only to queue admission.

## M21 persistence and M22 binding contracts

Actor mutation checks global snapshot revision before effects. Immutable checkpoints belong to exact owner/revision/generation; restore borrows validated data and issues fresh handles. Coordinator logical preflight precedes I/O, but host/codec/allocation errors can leave earlier record replacements visible. Stop-first failure and per-record receipts expose that custody without rollback or cross-record durability claims. Failed writes retain temporary record data for explicit inspection.

Host player keys are opaque caller assertions. Private bindings require live actor handles, unique active player and actor, checked generations and explicit revoke/disconnect. Bound queues retain token rather than resolved actor, then resolve each dispatch. Revocation invalidates queued authority; restore/retirement prevents old actor handles retargeting a grant. The synchronous immutable registry borrow supports host revocation before advance, not concurrent interruption of accepted effects. Actual identity and permission establishment stay external and LoginGate remains blocked.
