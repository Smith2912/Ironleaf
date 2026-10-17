# Generated snapshot admission into a world session

M17 connects the original M16 column generator to bounded session custody. It adds
no Java login, authentication, network, vanilla terrain, registry or dimension
interpretation. Generated states and ranges remain caller policy. The API performs
no checkpoint, file creation, implicit load or resident replacement.

`WorldSession::creation_entry_capacity(position)` is read-only. It rejects an
already resident position or exhausted resident slots, then returns the minimum
of the per-chunk entry cap and checked remaining aggregate capacity. A zero return
allows an empty snapshot. This preflight performs no I/O and establishes neither
host-record absence nor a durable reservation for a later call.

`WorldSession::create_snapshot(snapshot)` takes ownership of a complete snapshot.
It first checks vacancy and resident slots, checked aggregate count and the editor's
per-chunk/structural snapshot validation. Only then does it read the host record for
the target coordinate. A validated existing record returns `ExistingChunk`; host
corruption and read failures are forwarded without repair. Validated absence allows
the new editor to enter the sorted resident vector and updates aggregate entry count.
The new editor is dirty, revision zero and has no persisted generation. Session step,
existing editors, revisions and checkpoint tokens are unchanged on returned errors.
The submitted snapshot is consumed on either outcome; it is not returned on failure.

`generate_session_chunk(&mut session, spec, limits)` returns
`GeneratedSessionReport { samples, draws, entries }` or
`GenerationSessionError::{Generation, Session}`. It first obtains the no-I/O capacity
and clips the generator entry cap before generation's fallible snapshot reservation.
The complete staged snapshot is then admitted through `create_snapshot`. Generation
failure publishes no resident. A later disk conflict can discard the private staged
snapshot but cannot replace a resident or write a record. No authentication evidence
or provider result influences this path.

The session's fixed maximum of two resident slots and aggregate/per-chunk entry
limits still govern custody. Snapshot validation uses the existing editor/store
policy; BTreeMap allocator behavior is outside the generator's fallible Vec reserve
contract. These are logical bounds, not physical allocation quotas, total CPU-time
limits or protection from trusted-root races beyond the host contract. Installation
does not prove persistence: callers explicitly prepare/checkpoint, handle durability
reports, and retain dirty blocked finish results or choose discard. `create_empty`
retains its existing behavior and does not route through generation.

World team owns the two production source changes and this document; simulation
owns independent fixtures, lead owns module wiring and compilation, and protocol
reviews source. Tests are authored/compiled source only and never executed. No
filesystem fixture, runtime, helper, game implementation/data, authentication service
or crypto provider was executed/imported by this team. This original integration
adds no Minecraft compatibility evidence. New authored work is GPL-3.0-only; prior
exposure and unresolved generation inputs remain in the provenance/requirements docs.

Independent production/docs reviews found no required correction. World-team
read-only review of six simulation-owned connected fixture bodies also found none:
they cover signed boundary movement, edits/conflicts and retained tokens, explicit
checkpoint/unload/reload with durability handling, capacity and malformed snapshot
rejection before corrupt host reads, existing-record preservation, empty generation
under zero remaining capacity and dirty finish custody. These assertions remain
source evidence, without filesystem fixture or test execution.
