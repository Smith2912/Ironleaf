# M25 pure journal codecs

This milestone implements only an original bounded in-memory representation of
the [M24 recovery proposal](M24_RECOVERY_CONTRACT.md). It publishes no files,
issues no transaction IDs, compares no actual host files and performs no recovery
actions. It adds no Minecraft save-format compatibility or verified crash safety.

`ironleaf_storage::journal` exports `JournalRecordKind::{Chunk(ChunkPos), Actors}`,
`JournalRecord { kind, before, after }`, `JournalPlan { transaction, records }`
and `JournalMark { plan_bytes, receipts }`. BEFORE and AFTER are borrowed exact
envelope bytes; a mark borrows the full exact encoded plan. Public fields are
forgeable, so every validation/encoding operation validates their complete contents.
Decoders borrow the caller's input and allocate only descriptor/receipt vectors
plus temporary body records described below. Caller input is never mutated.

`JournalLimits` has independent `maximum_plan_bytes`, `maximum_mark_bytes`,
`maximum_retained_record_bytes`, `maximum_records`, `chunk: RecordLimits` and
`actors: ActorRecordLimits`. The effective record cap is the smaller of the caller
cap and three; an empty plan is invalid. A plan contains zero to two strictly
ascending unique chunk coordinates followed by exactly one Actors record. No
sorting or deduplication occurs. Transactions are nonzero caller-supplied u64
values; their uniqueness, replay handling and issuance remain external gates.

The public functions are `validate_plan`, `encode_plan`, `decode_plan`,
`validate_mark`, `encode_mark`, `decode_mark`, and `envelope_generation`.
Validation returns the exact encoded size; encoding returns a fallibly allocated
`Vec<u8>`. Decoding rejects trailing bytes. `envelope_generation` validates the
entire existing ILCF/ILAF envelope and body, nonzero generation and chunk coordinate
identity. Absence is represented only by `before: None`. A present BEFORE must be
valid; AFTER must have generation BEFORE+1, or one for absent BEFORE. Overflow
rejects the plan. Generation equality never substitutes for raw-byte equality.

## Original version-one binary representation

All fixed-width integers are big endian. Lengths are unsigned u32 byte counts;
negative signed encodings have no special interpretation. There is no checksum,
authentication field, compression or filename in these payloads.

| Plan field | Bytes |
| --- | --- |
| Magic `ILJP`, version 1 | 4 + 1 |
| Nonzero transaction, record count | 8 + 1 |
| Record kind | 1: zero Chunk, one Actors |
| Chunk coordinates, only for Chunk | 4 x + 4 z |
| BEFORE presence | 1: zero absent, one present |
| Present BEFORE only | 4 length + exact bytes |
| AFTER | 4 length + exact bytes |

The plan header is 14 bytes. An absent-BEFORE Chunk record has 14 bytes of
overhead; an Actors record has six. A present BEFORE adds four bytes plus its
length. Retained-record bytes sum every BEFORE and AFTER occurrence across the
plan, even if caller slices alias. The full encoded plan has its own byte cap.

| Mark field | Bytes |
| --- | --- |
| Magic `ILJM`, version 1 | 4 + 1 |
| Full exact plan | 4 length + bytes |
| Receipt count | 1 |
| Each ordered receipt | 8 generation + 1 durability |

Mark size is 10 + plan length + 9 times receipt count. Durability is zero for
`DirectoryUnconfirmed` and one for `FileAndDirectorySynced`; other values reject.
Count and generations must match the embedded plan's AFTER records exactly.
Receipts are caller-asserted observations, not proof of a filesystem action or
physical durability. A mark containing unconfirmed receipts is structurally valid;
any stronger recovery policy must evaluate them separately. Matching an observed
plan to a decoded mark requires exact equality with `mark.plan_bytes`, outside the
codec. No digest comparison or implicit mark adoption occurs here.

## Bounds and failure custody

Plan decoding first scans all record framing, kind/presence, count/order, retained
bytes and trailing-data conditions without descriptor allocation or body decoding.
It then validates complete envelopes and generations, finally reserving the actual
record count. Mark decoding first scans outer framing, count, flags and exact length,
then validates the embedded plan and receipt correspondence before reserving actual
receipt count. Encoders similarly check complete shape, checked lengths/sizes and
limits before output reservation. Output uses `try_reserve_exact`; unknown tags,
versions, flags and malformed bodies fail closed. Error precedence follows these
passes, rather than promising one universal error for multiply malformed input.

Existing pure chunk/actor decoders allocate temporary owned records to validate
each envelope. Their entry, actor, slot and body-byte caps remain independently
enforced. These allocations are transient and separate from descriptor counts,
retained borrowed bytes and encoded output. An encoder can coexist with caller
records, temporary body records and its output. Allocators may overreserve; logical
limits are not a physical-memory ceiling. Work is bounded by configured input/body
lengths and counts, with repeated passes and nested NBT work; repeated caller
operations have no cumulative CPU quota or wall-clock deadline.

All returned errors preserve caller bytes and perform no world/actor/host mutation.
Malformed existing envelopes are never repaired. Descriptor ownership is local to
each returned value; no disk capture, writer-lock operation, create-new publication,
directory acknowledgement, namespace quota, quarantine, deletion or replay API is
implemented. M24's missing raw capture/compare, durable issuance/publication and
operator recovery gates remain unresolved.

## Provenance and evidence

The layout and source are independently authored internal policies based on the
reviewed M24 design and existing original Ironleaf codecs. No external journal
implementation, game archive, extracted data, assets or implementation was read or
imported. This team performed source inspection only; it ran no compiler, tests,
filesystem scenario, socket, callback, executable, installation or deployment.
Parent compile-only checks and independent fixture/review evidence are recorded
separately when available. No executed round trip or crash-recovery evidence is
claimed by this document.
