# Inactive survival checkpoint store

The explicit `HostStore` survival methods use its existing trusted directory and
cooperating-writer lock. They do not select a runtime profile or extend root
admission. Existing `resume_root`, ILPF and ILPR formats remain unchanged.

The new literal target is `survival.ilpf`; the exclusive temporary name is
`survival.ilpf.tmp`. The envelope is `49 4c 53 46 01`, followed by a positive
big-endian u64 generation (13 header bytes total) and unchanged ILSR-v1 bytes.
Survival operations never inspect, migrate or repair `playable.ilpf`.

`SurvivalStoreBinding` is an external trusted assertion: exact world, identity,
chunk, complete original rules/profile, initial wood/stone source budget and
canonical protected local-position/state pairs. It does not authenticate a
player or establish source provenance. Both existing and candidate records must
match it, including every protected position, with no missing, added or moved
positions. Bindings and records are bounded to at most 4096 world entries;
the existing codec validates identity associations and all conservation rules.

`probe_survival` validates bytes and binding read-only. Its observation provides
no sync receipt or generation reservation. `load_survival` requires a positive
expected generation and a fresh sync on the retained opened file, followed by
directory confirmation. `commit_survival` borrows the complete candidate and
requires the exact optional observed generation; `None` means explicit first
publication of the supplied record only. It never synthesizes an initial world.

The private common IO engine has a closed two-namespace dispatcher, bounded
128-attempt reads/writes, exclusive temporary creation, flush/file sync, rename
and directory confirmation. The old public APIs, error ordering, handle access,
fault positions and test assertions remain unchanged. Survival alone additionally
rejects Unix targets whose link count is not one and Windows reparse attributes,
using checks before open and on the retained handle. Stable Rust 1.85 Windows
metadata does not provide the Unix single-link guarantee; Windows hardlink
exclusion is therefore unverified. This is a trusted-root cooperating-writer
contract, not protection from a hostile concurrent filesystem actor.

Malformed or unsafe targets, leftover temporary files, stale generations and
binding mismatches refuse without repair, cleanup or fallback. Candidate custody
is unchanged on every result. Pre-rename failure preserves any partial or complete
temporary file. A rename error is `OutcomeUncertain`: visibility may have changed.
A commit receipt can report `DirectoryUnconfirmed`, including after the new
generation becomes visible. Neither result means rollback, durable success,
permission to retry blindly or permission to mark the live owner clean. Reconcile
the actual target and retained evidence explicitly. Load refuses an unconfirmed
directory; Windows observations are not Unix confirmed durability evidence.

Tests use original synthetic records and owned temporary directories. Private
fault hooks exercise the actual wrapper and IO path; they do not simulate an OS
crash or power loss. Native crafting/menu bindings, source authorization, live
capture fences, root admission, reconnect/session activation and production
filesystem survival remain separate gates. This component neither reads nor
reinterprets the protected live generation-4 backup.
