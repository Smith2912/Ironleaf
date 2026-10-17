# Original one-chunk edit and checkpoint owner

`edit_owner::ChunkEditor` privately composes one resident `ChunkStore` and a
`Simulation` bounded to one command. It introduces no game rule, filesystem
operation, asynchronous job or Minecraft compatibility claim. The owner exposes
read-only block access and explicit edit/checkpoint operations, with no mutable
world or simulation escape.

`new(snapshot, maximum_entries)` restores a validated original snapshot, starts
revision/tick zero and dirty, and has no persisted generation. `from_stored`
requires a nonzero supplied generation and starts clean at revision/tick zero.
Both independently enforce store entry capacity through atomic restoration.

`apply(command)` rejects another chunk before simulation access and checks the
next revision before any possible world mutation. This conservative policy also
rejects conflicts/no-ops once revision is exhausted. Accepted commands advance
one logical tick and return its sole ordered event. Only an Applied event with
different previous/current states increments revision and marks dirty. Conflicts,
no-ops and world failures preserve revision and dirty status. Simulation preflight
errors preserve world and tick; per-command world errors remain failure events.

## Tokens and acknowledgment

`prepare_checkpoint` captures an owned sorted snapshot, current revision and
expected persisted generation. `PreparedCheckpoint` fields are private; public
getters are immutable. Tokens can be cloned without exposing mutation.
`validate_checkpoint` compares chunk, revision and generation, then compares
the complete current snapshot, including default state and ordered contents.
This rejects another editor's token when metadata matches but contents differ.
Equivalent metadata/content tokens may validate: no global owner identity or
authorization claim is introduced. Dirty status and simulation ticks are not
token identity; they do not change checkpoint contents.

`accept_checkpoint(token, generation, durable)` revalidates first, requires a
nonzero generation equal to checked `expected.unwrap_or(0) + 1`, and changes
owner metadata only after validation. It records the visible generation even
when durability is unconfirmed; dirty remains true in that case. A durable
acknowledgment clears dirty. After either accepted acknowledgment the old token
is stale because its expected generation changed. A later checkpoint uses that
new expected generation. This API cannot promote an old visible acknowledgment
to durable using the same token/generation: a new checkpoint must be prepared
for the next generation. Generation overflow and mismatch preserve owner state.

The caller supplies the durability acknowledgment. The owner does not establish
that bytes were written, synchronized, renamed or persisted, and does not treat
visibility alone as durability.
Public acceptance trusts caller-reported authority; it is not a security
boundary preventing a caller from falsely asserting durability. Hosts must pass
their actual commit report rather than invented status.

## Host I/O boundary and limitations

An integration host must validate a token before any I/O, publish using its
expected generation and chunk identity, then report the actual returned visible
generation and durability status to acceptance. Revalidation after publication
protects owner metadata if edits occurred meanwhile, but cannot undo external
publication. The intended synchronous borrowing boundary keeps an exclusive
mutable owner for the entire checkpoint call. Filesystem guarantees, process
locking, path validation and uncertain publication reconciliation belong to that
host, not this memory owner.
In particular, a failed rename may have ambiguous visibility on some filesystems.
Host errors preserve editor metadata, but that alone does not prove that external
state is unchanged. Manual inspection and validated generation reread are required
before resolving an uncertain publication or retrying it.

Existing BTreeMap insertion and snapshot cloning use standard infallible allocator
behavior. Snapshot preparation and content comparison are logically bounded by
the owner's entry limit but do not promise recoverable process-wide OOM. The
single-command event allocation remains fallible before simulation mutation.
Prepared token data are owned copies, so their allocation/copy cost is explicit.

Eight integration test bodies and one private counter-boundary unit body describe
initial state, changed writes, conflict/no-op/failure ticks, stale tokens, canonical
snapshots, cross-editor content rejection, visibility/durability acknowledgment,
generation errors and counter exhaustion. Private test setup reaches revision
and tick maxima without adding public counter setters. These sources were never
executed; lead owns compile evidence and any authorized future I/O validation.

This work uses only the branch's authored model/world/simulation contracts and
the owner's frozen checkpoint requirements. No external implementation, game
asset or decompiled code was read. Source and fixtures follow GPL-3.0-only;
prior project exposure remains acknowledged without a legal clean-room claim.
