# M6 native persistence evidence and independent review

## Scope and provenance

This milestone connects the original bounded chunk record to host filesystem
persistence and a small original editor slice. Review reads authored source and
public API prose only. No filesystem scenario, test body, server, client, oracle,
compiler, installer or archive was executed by this reviewer. No implementation
code was copied. Source inspection cannot demonstrate crash recovery or platform
replacement behavior.

## Primary public evidence

- [Rust fs::rename](https://doc.rust-lang.org/std/fs/fn.rename.html) describes
  replacement and same-mount restrictions. Its current platform notes identify
  Unix rename and Windows APIs whose behavior varies. They do not promise one
  portable crash-durability contract.
- [Rust OpenOptions::create_new](https://doc.rust-lang.org/std/fs/struct.OpenOptions.html#method.create_new)
  documents atomic exclusive creation, including failure for existing dangling
  symlinks. This supports cooperative writer exclusion and fresh temporary files;
  it does not exclude processes that ignore the lock.
- [Rust File::sync_all](https://doc.rust-lang.org/std/fs/struct.File.html#method.sync_all)
  attempts to synchronize content and metadata. The File documentation also
  explains that dropping a File ignores close errors and that other processes
  may modify a file while a shared reference exists.
- [Microsoft MoveFileExW](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-movefileexw)
  distinguishes replacement, optional cross-volume copy/delete, and write-through
  flags. Their existence does not prove Rust uses particular flags, nor provide
  directory-sync acknowledgement for this implementation.
- [Linux rename(2)](https://man7.org/linux/man-pages/man2/rename.2.html)
  describes atomic replacement of an existing destination without a missing-path
  interval. Only the primary search excerpt was accessible during this review;
  full-page requests failed. That visibility property is distinct from durable
  persistence after power loss.
- [Linux fsync(2)](https://man7.org/linux/man-pages/man2/fsync.2.html)
  explicitly separates file synchronization from synchronizing its containing
  directory entry. Only the primary search excerpt was accessible; full-page
  requests failed. Open Group rename pages also failed, so no unseen POSIX prose
  is asserted as retrieved evidence.

The platform conclusions below are conservative inferences from these API
contracts and the authored design, not observations on this machine.

## Intended contract and limits

The root is existing, trusted, stable, local and canonical. Its ancestors must
remain trusted and stable throughout use. Coordinate-derived filenames contain
no caller path fragments. Exclusive creation of `.ironleaf-writer.lock` excludes
cooperating store instances. Symlink/nonregular-path checks reject observed bad
paths but cannot eliminate substitution races by an external process with root
write access. Canonicalization is not a capability-based sandbox. Network and
unusual filesystems remain unverified.

ILCF version 1 is an original envelope: 13 header bytes containing magic/version
and a big-endian u64 generation, followed by exact named IronleafChunk NBT.
Envelope and record limits are independent. Reads reject corruption and never
repair, truncate or reinterpret it. Generation checking is cooperative optimistic
concurrency, not a compare-and-swap against hostile external writers.

Commit must validate and bound encoding before temporary-file creation. It then
uses exclusive temporary creation, complete write, flush, file synchronization,
close, and same-root replacement. Returned failures before invoking replacement
preserve the target under the trusted-root assumption. A `TargetRename` error
has an unknown outcome on remote or peculiar filesystems: a returned API error
alone does not prove the destination was unchanged. Re-read and reconcile rather
than retrying as if no commit occurred. A successful replacement is a
visible commit even when directory synchronization cannot be acknowledged; that
case returns the new generation with `DirectoryUnconfirmed`, not an error
claiming the old generation is still current. Unix directory synchronization
success may report `FileAndDirectorySynced`; Windows reports unconfirmed
directory durability. Neither result is a universal crashproof guarantee.

The editor owns its world and revision state. A checkpoint token must match the
current revision, coordinates, expected generation and complete snapshot content
before I/O. A visible commit advances the tracked generation. Unconfirmed
directory durability retains dirty state so acknowledgement is not overstated.

Locks can survive abnormal termination. Existing locks must not be automatically
stolen based on a PID or age. Temporary files may remain after a crash or failed
cleanup. Recovery is manual: stop cooperating writers, inspect the trusted root,
preserve evidence and known records, then remove only confirmed stale locks or
orphan temporary files. No automatic salvage, durability repair or overwrite of
unreadable records is part of this milestone.

## Review status

Reviewed `crates/ironleaf-storage/src/host.rs`,
`crates/ironleaf-integration/src/edit_owner.rs`, and
`crates/ironleaf-integration/src/checkpoint.rs` read-only. No blocking production
algorithm finding arose under the narrowed trusted-root/local-filesystem scope.

- Envelope parsing caps the complete input before header access and exact record
  decoding, rejects generation zero and verifies requested coordinates on read.
  The reader checks metadata before and after opening and reads at most the
  configured maximum plus one byte to detect growth without unbounded reads.
- Encoding completes before temporary creation. Fresh temporary files never
  truncate an existing file. Write/flush/sync errors close and attempt cleanup;
  cleanup errors may leave an orphan but do not justify repairing the target.
  Temporary paths are fixed per coordinate, and an existing orphan blocks commit.
- Generation comparison follows a complete validated reread. Overflow precedes
  encoding and file mutation. Directory-sync uncertainty after successful rename
  remains a successful visible report. File Drop ignores close errors; prior
  `sync_all` acknowledgement is the recorded file synchronization evidence, not
  separately confirmed close success.
- The editor's world and token fields are private. Revision/generation/position
  and full snapshot equality checks precede host I/O. Changed writes advance
  revision; conflicts/no-ops only advance logical tick. Generation acknowledgement
  validates the token again, accepts only the next generation, and sets dirty to
  the inverse of durability acknowledgement. Integration distinguishes an owner
  rejection after a disk commit using `CommittedOwnerRejection` with its report.
- Snapshot creation/comparison and existing world restoration retain their
  documented standard-allocation/OOM caveat. Host byte-buffer reservations are
  fallible and bounded; that does not make the entire path allocation-failure
  recoverable. No mutable editor access occurs across the synchronous commit.

Reviewed `integration/tests/edit_owner.rs`, the private boundary fixture in
`edit_owner.rs`, and `integration/tests/checkpoint.rs` as source only. Fixtures
cover equal-metadata/different-content tokens, wrong chunk, failed edit capacity,
generation/revision/tick overflow, durable versus unconfirmed acknowledgement,
reload and stale disk/owner generations. The integration fixture uses a disposable
generated directory and releases the store lock before reopening. It is authored
test intent, not executed filesystem or crash evidence.

Reviewed `crates/ironleaf-storage/tests/host.rs` after delivery: seven source
bodies (one Unix-only) cover exact/truncated/version/generation envelopes,
independent byte limits, exclusive and stale locks, replacement/reload, corrupt
and mismatched-coordinate preservation, generation overflow, stale temporary
files, nonregular paths and Unix symlinks. Disposable roots are exclusively
created with bounded collision retries; store handles drop before root cleanup.
Windows directory acknowledgement is explicitly unconfirmed in its fixture.
These sources contain no crash/fault-injection proof and were never executed.

The lead independently identified an overly broad precommit-error statement at
the rename boundary. This review adopts the narrower contract above: errors before
rename invocation preserve the target, while `TargetRename` requires reconciliation
outside verified local behavior. The owning worker subsequently corrected the
source contract wording; this reviewer verified that correction read-only. No
source edits were made by this reviewer. A literal newline escape in the shared
team contract was also reported to its owner as a minor documentation correction.

## Release boundary and next observation

Official Java 26.3 metadata identifies protocol 777 and world version 5023;
identity is not packet, registry, NBT-use or Anvil schema evidence. The existing
release profile remains evidence-blocked. This native original format does not
enable Minecraft compatibility.

The next narrow human-run scenario, after explicit runtime authorization, should
use a disposable trusted directory: create an original chunk, edit one cell,
checkpoint, reopen, and compare content/generation; separately observe stale-token
rejection and a second cooperating writer's lock rejection. Record OS/filesystem
and durability acknowledgement. Fault injection and crash interruption require
separate authorization and evidence; normal success alone does not prove them.
