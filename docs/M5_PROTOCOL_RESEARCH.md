# M5 canonical text writer and internal chunk record

Research date: 2026-10-11. This milestone supplies public-format evidence and
read-only review for small original writers. It does not establish Java 26.3
packet compatibility, vanilla registry identity, Anvil persistence or durability.

## Public sources and limits

[Oracle Java SE 25 DataOutput.writeUTF](https://docs.oracle.com/en/java/javase/25/docs/api/java.base/java/io/DataOutput.html#writeUTF(java.lang.String))
describes canonical modified UTF-8 with a two-byte byte-length prefix. Nonzero
ASCII units occupy one byte, NUL and units through U+07FF occupy two, and larger
UTF-16 units occupy three. A supplementary surrogate pair occupies six bytes.
The encoded body cannot exceed 65,535 bytes. The documented per-unit encoding
does not require surrogate pairing; preserving an unpaired u16 is distinct from
claiming Unicode scalar validity. This is API prose evidence, not proof of a
Minecraft field's encoding or implementation parity.

[Historical #mcdevs NBT specification](https://c4k3.github.io/wiki.vg/NBT.html#Specification)
supplies compound/list headers, big-endian numeric widths and u16 byte-prefixed
names. It does not supply this record's field names, types, validation policy or
schema version. Those are original Ironleaf choices. No referenced implementation
or example file was opened/imported.

[Official Minecraft Java Edition 26.3 announcement](https://www.minecraft.net/en-us/article/minecraft-java-edition-26-3)
remains release context only. The inspected official prose and historical
[handshake](https://c4k3.github.io/wiki.vg/Protocol.html#Handshake)/
[status](https://c4k3.github.io/wiki.vg/Server_List_Ping.html) descriptions establish
no current release packet IDs, selectors, fields or limits. Identity 777/world
5023 is insufficient. Java 26.3 resolvers should remain `EvidenceRequired`.

## Text writing contract

The original writer consumes u16 units, bounds both unit count and computed body
bytes, and writes canonical encoding into caller-owned capacity without a String
or heap allocation. It must count complete output and validate limits/capacity
before changing any output byte. Prefixed output also checks the unsigned 16-bit
body length independently of caller caps; that prefix measures encoded bytes,
not unit count. Extra destination bytes should remain untouched.

Compatible input byte groups may decode raw NUL or overlong forms to units.
Re-encoding those units deliberately changes their bytes to canonical form.
Only unit roundtrip is promised; byte roundtrip is promised only for canonical
source bytes under unchanged units. No implicit normalization belongs in raw
NBT lookup. Unpaired surrogate units survive writing, while an explicit later
scalar conversion can still report them as errors without replacement.

## Small original record contract

The internal record has either a named compound root `IronleafChunk` or an
explicitly unnamed compound root. Five root fields are required exactly once:
schemaVersion Int 1; chunkX and chunkZ Int; defaultState Long restricted to u32;
entries List of Compounds. Each entry requires localX Byte 0..15, y Int,
localZ Byte 0..15 and state Long restricted to u32. States remain opaque full-range
internal IDs, not vanilla registry values.

Readers reject unknown, missing, duplicate and mistyped fields. Structural NBT
validation alone cannot establish this schema. Entry count and total byte caps
remain separate from structural depth/tag/string caps. Snapshot identity,
coordinate, duplicate-position, redundant-default and canonical-order rules must
also be applied at their documented boundary before mutating the world.

The dedicated writer should preflight the entire record and exact destination
size before touching bytes. Reading can borrow structural views then reserve
the bounded entry Vec fallibly. No generalized serialization framework, file I/O,
compression, registry mapping or recovery claim follows from this record.

## Narrow next product steps

The next useful persistence milestone is one host-native atomic file replacement
for this exact internal record, with bounded reads, staged validation and an
explicit error contract. Define temporary-file ownership, flush/replacement
behavior and interruption/recovery expectations for the selected host. Logical
atomic replacement and crash durability need separate evidence; do not assert
either from the in-memory codec. Keep file operations outside world mutation
until decode/restore validation succeeds. Runtime interruption checks remain
human-owned and separately authorized under the current no-runtime instruction.

Connect that one record to a small original gameplay slice: preload or restore a
chunk, apply a bounded ordered compare-and-set edit, observe its event, and
produce the next checkpoint. An optional bounded inventory action can reuse
existing simulation rules. This makes persistence and simulation useful together
without adding unrelated codec abstractions or claiming Minecraft gameplay.
Handshake/status release evidence can progress independently; do not route the
original slice through guessed packets merely to attach a release label.

## Provenance and execution

Only known exact public API/format/release URLs were consulted; no broad searches,
implementation links, archives, assets, mappings, decompilations or extracted data
were inspected/imported. Public API pages contain illustrative expressions; none
were copied or translated. Implementation belongs to the text/world workers;
this worker owns documentation and read-only review. Earlier project exposure is
retained without a legal clean-room claim. No compiler, tests, servers, clients,
installation or runtime scenarios ran.

## Read-only text writer review

Reviewed `ironleaf-nbt/src/text_write.rs`, `tests/text_write.rs` and
`MODIFIED_UTF8_WRITE.md`. No blocking finding arose. `encoded_length` checks unit
policy before traversal, then checked byte sums and body byte policy. The raw
writer checks destination capacity before its private emit pass. The prefixed
writer additionally validates u16 body representation, checked prefix-plus-body
size and capacity before changing the prefix. Its byte cap excludes the prefix.
All returned-error paths precede mutation; success preserves tail bytes.

The independently authored division/remainder emission correctly preserves all
u16 values with canonical widths. No heap/scalar conversion occurs. Source cases
include independently specified vectors, NUL, surrogate pairs and isolated units,
exact/short destination buffers, policy failures, prefix body 65,535/65,536 edges
and explicit compatible-byte canonicalization. Tests remain unexecuted; arithmetic
overflow review is source evidence rather than a practically allocated fixture.

## Read-only record and integration review

Reviewed `ironleaf-storage/src/lib.rs`, `tests/record.rs` and the integration
restore boundary. No blocking production finding arose. Independently recomputed
writer extents: unnamed base 86 bytes, named base 101 bytes, each entry 45 bytes.
Entry count representation, checked total size, byte/count caps, every entry and
destination capacity are checked before its private fixed-name writer mutates
anything. The fixed ASCII names fit u16; success preserves unused output tail.

The reader first bounds input and fully validates structural views with depth 4,
tag budget 6+5*n, bounded names and collections. Root and entry field-name sets,
uniqueness, types, schema version, ranges and required fields are checked. The
independent entry cap precedes fallible Vec reservation. Entry semantic validation
uses detached staging, including increasing unique local coordinates and
non-default states. Default/state Long values convert fallibly to the full u32
range; negative or excessive values are rejected. Field order can vary while
entry order stays canonical. Structural limits may reject malformed records
before a more specific schema error; exact error precedence is original policy.

`restore_internal_chunk_record` calls world restore only after record decoding
succeeds. It changes no simulation/queue state and performs no file I/O. World
restore retains its previously documented BTreeMap allocator limitation; returned
validation errors remain logically atomic.

One concrete test-source issue was reported: the duplicate root-field fixture
changed byte 40 rather than the final chunkZ name byte 42. That would create an
unknown field instead of the asserted duplicate. The owning world worker corrected
the offset to 42; the correction was verified read-only. No test was executed.
Other source cases cover truncation, strict schema errors, independent caps,
full-range states, entry order, exact extents and unchanged output on failures.
