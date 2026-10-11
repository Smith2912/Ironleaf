# M7 original lifecycle review and release boundary

## Review scope

This review covers the authored bounded single-chunk host lifecycle and its
error-preservation contract. Only source and documentation are inspected. No
test body, filesystem fixture, runtime, client/server, compiler, installation,
deployment or imported implementation is executed or used. Lifecycle convenience
does not strengthen the M6 host filesystem guarantee.

## Required lifecycle boundary

At most one editor is resident. Load/create requests with a resident editor must
reject before host I/O, preserving that editor. Missing files differ from corrupt
or unreadable files; load does not repair and create does not overwrite them.
Edits and checkpoint tokens retain the bounded editor's content, revision and
expected-generation validation. Stale tokens and returned host errors preserve
resident metadata; uncertain rename visibility still requires reconciliation.

Require-clean unload rejects a dirty editor without consuming or replacing it.
Explicit discard returns the discarded state/report, performs no file deletion,
and must not imply that unsaved edits were persisted. A consuming finish blocked
by dirty state returns the entire lifecycle in `FinishBlocked`; the caller must
handle and retain that value. Rust drop, ignored returned values or process
termination can still lose memory. This is an API recovery opportunity, not an
absolute prevention of data loss or an automatic shutdown save.

Windows successful visibility remains `DirectoryUnconfirmed`; checkpoints
advance generation while dirty stays true. Require-clean unload/finish therefore
continues to reject until the caller explicitly chooses discard or another
supported reconciliation policy. Explicit discard followed by reload constructs
a clean editor under the existing `from_stored` policy: clean then means no
pending in-memory edits, not retroactive acknowledgement of the previous commit's
directory synchronization. Trusted stable local roots, cooperating writer locks,
external substitution races, stale lock/temp manual recovery, uncertain rename
errors and allocator caveats remain as documented in
[M6_PERSISTENCE_REVIEW.md](M6_PERSISTENCE_REVIEW.md).

## Source review

Read-only inspection of `crates/ironleaf-integration/src/lifecycle.rs` found no
blocking production algorithm issue under the inherited M6 host scope:

- The private optional resident permits one editor. Load/create guard that option
  before any store access, and install a new editor only after complete successful
  load or construction. Failed operations leave the optional resident unchanged.
  Create reads/validates absence without publishing a file; existing/corrupt data
  is never replaced as a side effect of creation.
- Resident inspection exposes an immutable editor; neither mutable editor nor
  store escapes. Edit and checkpoint calls delegate to their existing bounded
  contracts. Checkpoint preserves coordinator distinctions including an exceptional
  committed-owner rejection, rather than flattening it into a failed write.
- Require-clean unload examines dirty state before clearing the option. Explicit
  discard produces coordinate and discarded-dirty reporting without file access.
  Clean `finish` transfers the same still-lock-owning store; dirty finish returns
  the whole lifecycle unchanged. `must_use` annotations warn about ignored values
  but are not an enforced save barrier or a crash guarantee.

Reviewed the six `crates/ironleaf-integration/tests/lifecycle.rs` fixture bodies
as source only. They cover missing/no-resident errors, consuming dirty finish
recovery, edit/save/reload, stale checkpoint rejection, unconfirmed durability,
dirty unload preservation, explicit discard without publication/deletion,
existing/corrupt record rejection, occupied rejection before other-file I/O and
independent zero-entry resident capacity. Disposable fixture directories are
exclusively created with a bounded collision retry count. No tests were run.

The initial in-progress source delegated load through checkpoint helpers while
the fixture expected direct errors. That transient interface mismatch was
reported to the owners. After source freeze, load explicitly maps store failures
to `Host` and editor construction to `Edit`; final fixture expectations match both.
The final read-only review found no remaining production or fixture blocker.
The owner also adopted the clean-after-reload wording distinction above.

## What still blocks Java 26.3 parity

The official metadata identity, protocol 777/world version 5023, does not establish
release packet contracts. The authored `schema_for_target` still returns
`EvidenceRequired`; the session's experimental schema is caller-supplied and
login is explicitly unsupported. Existing historical public format evidence is
scoped in [M2_PROTOCOL_RESEARCH.md](M2_PROTOCOL_RESEARCH.md); no implementation,
decompilation, mappings or generated release data are consulted here.

| Area | Missing contract or implementation |
| --- | --- |
| Connection and status | No socket transport; no verified release framing/packet IDs/selectors, field rules, limits or response schema; compression/encryption absent |
| Login and authentication | No login packet/state machine or verified identity/authentication exchange, encryption negotiation, compression switch or disconnect rules |
| Configuration | No release configuration packet sequencing, registries/data packs, feature negotiation or transition into play |
| Play | No release client/server packet mapping, client-visible chunk/state/entity synchronization, movement/collision, inventory/item rules, combat, commands/chat or session recovery |
| World generation | No specified terrain/noise, biome/structure/light algorithms or lawful release data; opaque original state IDs are not a vanilla registry |
| World persistence | ILCF and IronleafChunk are original formats; no Anvil region layout, vanilla chunk schema, data migration or crash-recovery parity |
| Acceptance | Compile-only evidence cannot prove joins, gameplay, world equivalence, filesystem failure behavior or crash recovery; owner-run acceptance remains absent |

## Next bounded host application milestone

M8 should expose this original slice through a small native operator library
boundary, not expand codec abstractions indefinitely. A strictly bounded raw-line
parser should accept a bounded command batch for status, create, load, edit,
checkpoint and unload with explicit clean/discard policy. The caller invokes
consuming lifecycle finish separately so a blocked owner can be retained; finish
is excluded from parsed commands. Bound total input, individual line bytes and command count before
allocation/execution; require exact command arity and checked integer conversion.
Make per-command errors and visible/unconfirmed checkpoint outcomes explicit.
Require-clean unload and caller-invoked finish must preserve dirty state unless the operator
explicitly requests discard. The application should compose existing simulation,
storage and integration contracts, with no Minecraft packet or parity claim.

This is a proposed next implementation boundary, not authorization to launch
a process or execute filesystem scenarios. Runtime acceptance remains separately
owner-controlled.
