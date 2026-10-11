# Explicit original host lifecycle

`lifecycle::HostLifecycle` privately owns one HostStore, zero or one ChunkEditor,
and a configured editor entry bound. Its public resident accessor returns only
Option<&ChunkEditor>; no mutable editor or host-store reference can escape while
the lifecycle owns it. This is an explicit synchronous original storage/edit
workflow, not gameplay/world-generation, vanilla persistence or a background service.

## Transitions and failure behavior

`new(store, maximum_entries)` starts without a resident. `load(position)` rejects
ResidentPresent before any host I/O, even for the same coordinate. With no resident,
it reads a validated stored record and constructs the editor under the editor's
entry bound. Absence is MissingChunk. Host parse/I/O and editor construction errors
are forwarded as Host and Edit respectively; none creates or replaces resident state.
Loaded editors start clean because they have no pending in-memory edits. This is
not retroactive directory-sync evidence: explicit discard followed by reload can
produce a clean editor from a previously DirectoryUnconfirmed visible record.

`create_empty(position, default_state)` likewise rejects any resident first. It
rereads the host target: a validated record produces ExistingChunk, absence alone
permits creation, and corruption/I/O errors are forwarded as Host. Creation builds
an empty dirty editor at revision 0, with no persisted generation. It creates no
host file and does not infer world generation, dimension identity or default IDs.

`apply(command)` and `prepare_checkpoint()` reject NoResident, otherwise delegate
to the existing exclusive editor. `checkpoint(&prepared)` rejects NoResident and
uses the existing coordinator with disjoint mutable editor/store borrows. It keeps
stale token, host generation, unknown rename outcome and committed-owner-rejection
error distinctions. No returned error implicitly clears the resident. Acknowledged
visibility advances persisted generation; dirty clears only after file/directory
sync API acknowledgement. In particular Windows DirectoryUnconfirmed leaves dirty
even after a visible successful commit. See [HOST_PERSISTENCE.md](HOST_PERSISTENCE.md)
for trusted-root, unknown rename, crash and physical-durability limits.

`unload(RequireClean)` rejects DirtyResident without removing the owner.
`unload(DiscardDirty)` explicitly removes a dirty owner and reports its position
with discarded_dirty=true. Both policies remove a clean owner with that flag false.
NoResident is an error for either policy. Unload is memory-only: it neither deletes
host files, checkpoints, reloads, nor switches chunks. Thus DiscardDirty can discard
unsaved edits or an unconfirmed dirty acknowledgement without changing visible disk
content; callers must choose it deliberately. Loading again is a separate operation.

## Finish and ownership

`finish(self)` returns the HostStore when no resident exists or the resident is clean.
The clean editor is dropped in memory. The returned HostStore still owns its writer
lock; transferring ownership performs no filesystem I/O and does not remove the
lock. The caller determines subsequent store use or drop. When dirty, finish returns
`FinishBlocked { pub lifecycle }`, carrying the complete original lifecycle, editor,
generation, dirty state, configuration and still-held HostStore lock. The caller can
recover that field, inspect/checkpoint again or explicitly discard through unload.

The lead added a scoped clippy::result_large_err allowance on finish only. The
blocked error deliberately contains the full owner inline, preserving the frozen
API without adding a heap allocation and possible allocation failure during shutdown.
This exception does not change the transition or retention behavior.

HostLifecycle and FinishBlocked are #[must_use]. These diagnostics encourage explicit
handling but cannot prevent ordinary Rust drop, dropping a Result, process kill,
panic/abort or power loss. Dropping a blocked result loses its in-memory edits and
drops the HostStore (best-effort lock cleanup); it does not save. There is no automatic
Drop save, reload, replacement, hidden retry, retention guarantee after termination
or crash durability. Callers are responsible for retaining and handling blocked
results. As with earlier APIs, arbitrary caller repetition is not a global CPU quota.

## Bounds, evidence and provenance

The resident bound is exactly one chunk. Its sparse entry cap is the caller's
maximum_entries; HostStore's RecordLimits independently cap serialized entries and
bytes. Loading can fail the editor cap after a host read succeeds. A dirty editor
can hold content that a smaller host record cap cannot serialize; failed checkpoint
retains it. No silent clipping or automatic cap reconciliation occurs. Prepared and
validation snapshots use existing per-chunk bounded allocation policies. Lifecycle
adds only an empty Vec descriptor on creation and no unbounded collections/cache.
Host byte limits, blocking-I/O limitations and allocator caveats remain documented
in the host, editor and world contracts. No aggregate disk/memory quota is introduced.

World team authored lifecycle source and this document; simulation owns independent
source-only lifecycle test fixtures and lead owns module/shared integration and
compile checks. This team performed no test execution, filesystem fixture execution,
runtime program, compile, installation or game-archive access. Reviews and compile
evidence do not establish lifecycle runtime/crash behavior. New source/docs are
GPL-3.0-only, authored from this branch's contracts and the owner's M7 requirements.
No external implementation/data was read or imported. Broader prior reference
exposure remains recorded in PROVENANCE.md; no legal clean-room claim is made.

World-team read-only review of the six independent lifecycle test bodies found no
required correction. Their final Host/Edit load mappings match source. The authored
fixtures cover empty operations, blocked finish recovery, stale checkpoint tokens,
dirty unload rejection, explicit discard without publication/deletion, corruption,
resident guards before I/O, reload visibility and editor-entry-cap failure. They
remain source/compile evidence only; this team did not execute them.
