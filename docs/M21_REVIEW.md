# M21 coordinated actor/world persistence review

## Scope and review criteria

Independent read-only review covers bounded original actor records, actor host
storage sharing the existing writer lock, owned actor restore/dirty/generation
and checkpoint tokens, and the lead ordered actor/world coordinator. Frozen source,
contracts and fourteen prospective fixture bodies have been reviewed. No pending
required correction remains. Compile validation is separately lead-owned.

Complete pure token/owner validation must precede coordinator I/O. This is logical
owner/revision/resident-set preflight, not a guarantee that all host storage caps,
record encoders, allocations or I/O will succeed. Subsequent
record commits are ordered independent effects: stop on the first returned error
and expose prior receipts, including visible committed-owner rejection and weaker
directory acknowledgement. No cross-record atomicity or automatic rollback follows.
Corrupt or unsafe record errors must not repair, delete or overwrite target bytes.
Generated fixed paths under the trusted canonical root retain existing local
filesystem/external-race, stale lock/temp and rename-visibility limitations.

Actor restore must create fresh process-local ownership and preserve persisted
contents without treating stored handles/revisions as network authority. Token
validation must cover identity/content/revision/expected generation before host
operations; returned errors preserve dirty ownership, while visible commits
advance generation with explicit durability acknowledgement. Recovery remains
inspection of bytes, receipts and retained owners/tokens, never an implicit retry.

No tests, compiler, runtime, filesystem fixture, callback/provider/HTTP, new
research or external operation is executed by this reviewer. Original actor/world
records establish neither game save compatibility nor authentication/permissions.

## Reviewed storage and actor owner

Read-only inspection covers storage `actors.rs` and `host.rs`, integration
`actors.rs` and `actor_checkpoint.rs`, [M21_ACTOR_RECORDS.md](M21_ACTOR_RECORDS.md)
and [M21_ACTOR_CHECKPOINT.md](M21_ACTOR_CHECKPOINT.md). No remaining storage or
actor-owner correction was found. A preallocation review follow-up was resolved:
actor count and inventory lengths now check their u32 encoding width in the first
checkpoint-size pass before token vector copies, alongside encoded slot indices.

The original ILAR v1 body has a nine-byte header, 32 fixed bytes per actor and
one/nine bytes per empty/occupied inventory slot. Complete byte/actor/per-inventory/
aggregate-slot, order, count, presence and termination validation precedes decode
allocations. Encode validates exact shape/size before fallible reservation. It
preserves full signed coordinates, unsigned IDs/revisions/counts and inventory
positions without normalizing or inferring game metadata.

Host actor reads use the fixed actors.ilaf namespace with nonzero generation and
13-byte ILAF v1 envelope. Actor body caps are clipped to the host byte cap; checked
maximum-plus-one bounded reads detect growth. Metadata and opened-file validation
reject unsafe/nonregular paths within the existing trusted stable local-root
assumptions. The same writer lock governs actor and chunk replacements. Existing
corrupt targets or stale temps are errors, not repair permission. Shared replacement
now retains both chunk and actor owned temp data on write/flush/sync/rename errors;
only lock control metadata is removed on HostStore Drop. Failed rename visibility
remains uncertain, and earlier external/file effects cannot be rolled back.

All successful actor admission/retirement/movement/transfer check and advance a
global change revision and mark dirty; failures preserve metadata and actor data.
Preparation checks successor generation and complete bounds before fallible copies.
Tokens privately retain process owner, revision, expected generation and immutable
record. All public mutation paths participate in revision invalidation, so public
callers cannot substitute record contents under a current token. Acceptance checks
the exact generation successor before updating metadata: visibility advances disk
generation, while directory uncertainty retains dirty. Postcommit owner rejection
includes its visible receipt.

Restore validates complete borrowed stored contents and target owner capacities
before allocating a new owner. It preserves stored actor revisions and inventories,
issues a fresh process identity and slot generation one, and restores no live
bindings or permissions. Clean restoration means no pending edits against validated
bytes; it does not retroactively prove prior directory durability. Allocation failure
discards private staged output and preserves the borrowed source. Pure acceptance
remains a caller-reported durability trust boundary, not observed file sync.

## Coordinator and fixture review

Read-only review additionally covered integration `coordinated_checkpoint.rs`,
its WorldSession process-owner/readonly resident-set/token and actor-store seams,
[M21_COORDINATED_CHECKPOINT.md](M21_COORDINATED_CHECKPOINT.md), and the revised
temporary-retention paragraphs in [HOST_PERSISTENCE.md](HOST_PERSISTENCE.md).
An import visibility follow-up was resolved through the actor module's public
checkpoint-type reexports. A contract ambiguity was narrowed explicitly: logical
preflight does not eliminate later codec, host-cap, allocation or I/O failures.

The private coordinated token ties an actor token and sorted chunk tokens to one
process-local session identity. Commit checks current actor owner/revision/generation,
session identity, exact resident coordinates/count and each chunk's content/revision/
generation before I/O. It reserves all result entries fallibly, then performs
sorted chunk commits followed by actors. The first returned error stops later
records and records NotAttempted statuses. Directory uncertainty remains a visible
success receipt and does not stop later commits. Committed-owner rejection exposes
its already-visible receipt; a rename error with no receipt is not proof of no
write. Aggregate acknowledgement helpers concern independent receipts only.

No journal, manifest transaction, cross-record atomicity or crash reconciliation
is supplied. Earlier acknowledged generations invalidate old prepared tokens;
recovery requires deliberate byte/receipt/owner inspection and fresh preparation,
not blind retry or deletion. Chunk token validation remains content/revision/
generation based within the session; it is not a persisted or authenticated
resident identity. Pending generation jobs require explicit cancellation before
mutable session access. Existing chunk snapshot copying/BTreeMap allocation limits
and record encoding/read transient memory remain separate from receipt reservation.

Four storage fixture bodies cover an independent 51-byte literal record,
signed/unsigned extrema, all truncations, independent caps, malformed fields/order,
actor envelope generation, tighter host cap and target/temp corruption preservation.
Six owner bodies cover borrowed fresh restore, stale global tokens, failed mutation
metadata preservation, exact generation and uncertainty acknowledgements, restore
policy/shape failure, stored per-actor/disk MAX values and exact record caps. Four
coordinator bodies cover sorted receipts, fresh restore/old-handle rejection,
stale-actor preflight, second-world temp failure preventing later records and corrupt
actors after earlier visible world commits. Fourteen bodies were read, not executed.

Allocator failure, global process/change-revision exhaustion, forced write/sync/
rename faults and committed-owner rejection are source-reviewed rather than induced
by these scenarios. Compilation and fixture source do not prove filesystem ordering,
power-loss behavior, fairness or Minecraft acceptance. Windows directory uncertainty,
trusted local roots/external races and manual stale-marker recovery remain unchanged.
Authentication, bindings, lawful registry data and exact-release gameplay/save
compatibility remain separate unresolved gates.
