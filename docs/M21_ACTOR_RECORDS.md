# Original bounded actor records and host commits

The original actor record stores state for host restoration, without player UUIDs,
network identities, permissions, process owner IDs or live handle generations. It is
neither NBT nor a Minecraft/Anvil/player-save format. Opaque item numbers retain
only the branch's caller-defined internal meaning.

`ActorRecord { entries }` contains strictly ascending unique StoredActor slots.
Each StoredActor has slot:u32, revision:u64, BlockPos, maximum_stack_count:u32 and
an ordered Vec of optional StoredStack { item:u32, count:u32 }. Empty records and
empty inventories are valid; max stack count is positive and occupied counts are
positive and no greater than the actor's maximum. All signed coordinates and full
unsigned revision/item/count/slot values are preserved. Record actor-count limits
do not constrain physical slot identities; restoration separately checks its owner
slot capacity. No sorting, merging, deduplication or numeric normalization occurs.

The v1 body is exact, big-endian and independently selected:

| Field | Bytes |
| --- | ---: |
| ASCII ILAR | 4 |
| Version1 | 1 |
| Actor count:u32 | 4 |
| Each actor: slot:u32, revision:u64, x/y/z:i32, maximum_stack_count:u32, inventory length:u32 | 32 |
| Each inventory slot: presence0 or1 | 1 |
| Presence1 only: item:u32, count:u32 | 8 |

Unknown magic/version, noncanonical/duplicate actor slots, zero maximum/count,
count overflow above maximum, presence other than0/1, truncation and trailing bytes
are rejected. Empty inventory slots retain their positions. This schema has no
externally researched format or compatibility citation because it is original.

`ActorRecordLimits` independently bounds maximum_bytes, maximum_actors,
maximum_slots_per_actor and maximum_total_slots. `validate_actor_record` performs
complete structural and checked-size preflight with no allocation and returns exact
encoded size. `encode_actor_record` reserves that actual size fallibly before emission.
`decode_actor_record` first scans the entire bounded input, validates every nested
count/stack/order and exact termination without allocation, then reserves actual
actor and per-inventory counts fallibly for a private staged result. No unvalidated
count causes a reservation. Allocation failure discards only private partial output.
Configured huge maxima do not themselves cause codec reservations; body/actor/slot
limits are logical, not physical allocator ceilings or repeated-call CPU quotas.

`HostStore::read_actors(limits)` reads the fixed actors.ilaf path and returns optional
StoredActors { generation, record }. Its envelope is ASCII ILAF plus version byte1,
then nonzero u64 big-endian generation followed by the exact ILAR body; header size13.
Pure decode_actor_envelope validates this same envelope without file access. The
effective body cap is min(actor maximum_bytes, HostStore chunk-record maximum_bytes).
Header addition and bounded extra-byte growth checks are checked before allocation.
Host reads validate symlink/nonregular/metadata sizes before opening and again on the
opened file, then reserve at most envelope maximum+1 and reject growth past the cap.
All codec errors are wrapped separately in HostActorError::{Host, Codec}; malformed
existing bytes are returned as errors and never repaired or overwritten.

`commit_actors(record, expected_generation, limits)` rereads and validates the current
actor record, compares exact expected generation (None means absent), checks successor
generation and encodes the bounded new body before creating data. It uses the same
existing trusted root and exclusive cooperating-writer lock as world records, the
fixed actors.ilaf.tmp create-new namespace, write_all, flush, file sync, close and
same-directory rename. Existing temporaries are rejected and remain unchanged;
symlink/nonregular paths are rejected. Successful rename returns CommitReport even
if directory sync is unconfirmed. DirectoryUnconfirmed remains the Windows policy;
Unix successful directory sync is API acknowledgment, not proof against physical loss.

M21 changes both actor AND existing chunk replacement helpers to retain their owned
temporary files after write/flush/sync/rename errors. The implementation leaves
whatever temporary data remains for inspection; rename itself may already have
moved it in an uncertain error outcome. No automatic rollback, recovery, deletion
or retry occurs.
Before rename invocation errors preserve the old target. Rename returning an error
can have uncertain visibility on unusual filesystems: callers must inspect/reconcile
the target and retained temporary, without assuming no write or blindly retrying.
The trusted stable local-root assumptions still exclude hostile racing writers,
mount changes and network-filesystem guarantees. Interrupted reads may retry without
a time limit; byte bounds do not enforce a scheduler deadline. Normal Drop cleanup
removes only the owned writer-lock control metadata, not record or temporary data.

Actor and chunk commits are independent per-record replacements. A coordinated
receipt must preserve each outcome and cannot claim cross-record atomicity or undo
earlier visible writes. A failed later record can coexist with earlier successful
records and dirty live owners. Restored process handles must be freshly issued by
the actor owner; persisted numeric slots/revisions establish no authorization.
Commit encoders may simultaneously hold body and envelope vectors plus decoded
existing state; actor nested arrays remain bounded by supplied logical limits but
the host makes no aggregate physical heap promise.

World team authors these storage sources/docs; simulation authors actor restoration
and private checkpoint tokens; lead authors coordinator, independent fixtures and
compile-only validation; protocol reviews source. No file operations, test bodies,
callbacks, helpers, compiler, game code/data, installs or runtime were executed or
imported by this team. New authored work is GPL-3.0-only and prior exposure remains
accurately recorded without a legal clean-room or release compatibility claim.

Protocol independently reviewed the codec/host sources, retention documentation and
four original storage fixture bodies with no required correction. World-team read-only
review of six actor-owner checkpoint fixtures and four coordinated receipt fixtures
also found none. Reviewed source covers exact51-byte literal/extremes/truncations,
independent limits and malformed fields, stale/corrupt/temp preservation, fresh restored
handles, private owner token/dirty/visible-generation acknowledgments, exhaustion,
whole logical preflight and ordered partial-record receipts. All fourteen bodies are
source evidence only; no filesystem fixture or test was executed by this team.
