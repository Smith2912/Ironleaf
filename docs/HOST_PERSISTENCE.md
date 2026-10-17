# Original trusted-root host persistence

`host::HostStore` adds bounded std-only file persistence around the original
NamedFile chunk record. It is not an Anvil/region implementation or Minecraft
storage contract. No implementation/game archive, extracted data, compression,
network filesystem feature, or registry identity was imported.

## Trust and paths

`HostStore::open(&Path, RecordLimits)` requires an existing trusted directory.
The direct root must not be a symlink and is canonicalized; all ancestors,
mounts and directory contents must remain trusted and stable throughout use.
Generated target filenames are exactly `chunk_{x}_{z}.ilcf`, where each component
is a signed i32 decimal coordinate. Temporary filenames append `.tmp`, yielding
`chunk_{x}_{z}.ilcf.tmp`. No caller filename component is accepted. Generated names
contain no separator or traversal component, including at signed extremes.
Root path length comes from trusted host configuration and is not a wire cap.

Opening exclusively creates `.ironleaf-writer.lock` with create_new. An existing
marker fails closed, including stale markers after crashes. This coordinates
cooperating writers; it is not an OS advisory lock or defense against hostile
writers. Drop closes its owned handle and best-effort removes its own marker.
Removal failure leaves a stale marker. Only an operator who has established that
no writer remains may recover a stale marker; this implementation never steals
locks, deletes crash leftovers automatically or creates the root directory.
[Rust create_new documentation](https://doc.rust-lang.org/std/fs/struct.OpenOptions.html#method.create_new)
describes exclusive creation including existing symlinks. No linked implementation
source was read or imported.

Target and temporary paths are checked with symlink_metadata; symlinks and
nonregular files are rejected. Opened target metadata is also checked. These are
checks under the trusted-root assumption, not descriptor-relative race prevention.
Hostile replacement between checks, altered ancestors/mounts, hard-link attacks,
external target mutation, lock removal and remote/peculiar filesystems are outside
the supported contract. The std-only path APIs cannot close every such race.

## Original envelope and limits

Each file contains exactly:

| Offset | Bytes | Field |
| --- | --- | --- |
| 0 | 5 | Literal `ILCF` followed by byte 1 |
| 5 | 8 | Generation, big-endian u64, at least 1 |
| 13 | Remainder | Exact NamedFile IronleafChunk NBT record |

There is no length field, checksum, compression or multi-record container.
File cap is checked `13 + RecordLimits.maximum_bytes`; a read sentinel adds one
more byte with checked arithmetic. Root opening rejects extent overflow. Both
path metadata and opened-file metadata reject oversized/nonregular files before
allocating a read buffer. Buffer reservation is fallible and occurs once; cap+1
bytes are initialized and bounded slice reads avoid growable read_to_end. The
sentinel detects growth past the cap. Exact envelope/NamedFile validation follows,
and snapshot coordinates must equal the requested generated filename identity.
Missing targets return None; corrupted targets return errors and are never repaired.
`decode_envelope` is a pure bounded validator without filename context, so coordinate
identity is separately enforced by HostStore::read.

Encode staging reserves at most the configured envelope cap and reports allocation
failure. The chunk record writer validates its complete canonical schema before
temporary creation. Decoded snapshots use the record reader's independently bounded
entry allocation. Temporary vectors and snapshots are scoped; there is no global
cache or aggregate storage quota. File byte caps do not impose a CPU deadline:
blocking OS I/O or repeated Interrupted reads can delay indefinitely. Callers own
operation deadlines and aggregate disk/cache/lookup policies. Path descriptors and
short generated names use ordinary std allocation under trusted configuration.

## Generation compare and commit boundary

`commit(&mut self, &ChunkSnapshot, expected: Option<u64>)` rereads and fully validates
the existing target first. Expected None requires absence; Some requires an exact
generation match. A malformed target blocks commit even if expected is None.
Next generation is checked: initial generation is 1 and u64::MAX cannot advance.
All record and byte/count validation plus encoding finish before temporary creation.

Commit exclusively creates the generated temporary with create_new, never replacing
an existing leftover. It writes all bytes, flushes, syncs the file, closes the handle
and calls same-directory std::fs::rename to replace the target. Errors before rename
is invoked preserve the target. Since M21, failures after owned temporary creation
leave whatever temporary data remains for explicit recovery inspection; no automatic
deletion, rollback or retry occurs. Rename itself can already have moved data in an
uncertain error outcome. A preexisting temporary is never removed. File drop has no
fallible close API; file sync is explicitly checked.

Rename returns platform/OS errors tagged IoStage::TargetRename. Under ordinary stable
local filesystem behavior, a failed sharing/permission rename preserves the old
target, but **an arbitrary rename error can have an unknown visibility outcome**.
Remote/peculiar filesystem behavior is unsupported. Callers must inspect/reconcile
that error manually; no automatic retry or universal rollback claim is provided.
A reread on retry still validates actual generation, preventing silent stale overwrite.
[Rust rename documentation](https://doc.rust-lang.org/std/fs/fn.rename.html) describes
replacement and platform differences; it establishes no crash-atomicity proof here.
No rename-failure injection or filesystem qualification was executed in this task.

Once rename is acknowledged, every subsequent path returns CommitReport with the
new generation, never an ordinary precommit error. Durability is FileAndDirectorySynced
only when Unix directory-open plus sync_all both succeed; otherwise it is
DirectoryUnconfirmed. Windows always reports DirectoryUnconfirmed because std has
no portable directory-sync confirmation path in this implementation. Successful
file/directory sync is an API acknowledgement, not physical durability, crash testing,
filesystem-specific ordering proof or a guarantee about storage hardware.
[File sync_all documentation](https://doc.rust-lang.org/std/fs/struct.File.html#method.sync_all)
is the public API evidence; no runtime durability claim is made.

## Errors and evidence

HostError exposes logical path/limit/allocation/envelope/record/coordinate/generation
errors and Io { stage, error }. IoStage identifies root metadata/canonicalization,
lock creation, target metadata/open/opened metadata/read, temporary metadata/create/
write/flush/sync and target rename. Directory-sync uncertainty is a successful commit
status rather than a returned error. Only owned lock-metadata cleanup is best-effort;
record temporary data is retained on failures under the M21 policy. Expected generation should advance only from
an acknowledged CommitReport; unknown rename outcomes require reconciliation.

Seven authored test bodies include pure envelope corruption/truncation/overflow,
cooperating locks/stale markers, create/update/reload/stale generations, malformed,
oversized and wrong-coordinate target preservation, pre-rename validation, stale
temporary handling, generation overflow and nonregular paths. Conditional Unix
fixture source covers symlinks. Fixture roots are exclusively created beneath the
canonical temporary directory using at most 64 attempts; only those owned roots
are recursively removed. No test, executable or filesystem fixture was run by this
team; lead owns compile-only evidence. These fixtures are prospective source checks,
not crash/fault-injection or supported-filesystem qualification results.

New source/docs follow GPL-3.0-only. Broader prior reference exposure remains in
PROVENANCE.md; no legal clean-room claim. This milestone consulted public std API
documentation and the owner's original envelope/record requirements, not external
implementations. Integration owns load/edit/checkpoint semantics and dirty-state
handling; this layer changes no world, simulation tick, queue or editor state.
