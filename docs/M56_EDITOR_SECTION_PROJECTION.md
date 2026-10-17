# M56 coherent editor projection and shared logical palette

The M54 PlayableOwner editor can now supply an immutable 4096-cell projection
through project_editor_section. The existing palette algorithm accepts this
projection through build_editor_section_palette, retaining both editor/map borrows.
The resident WorldSession path remains available through the same private algorithm.
No registry IDs, game data, Join codec, wire section encoder or server was added.

## Custody and bounds

Projection checks declared caps, full coordinate extents and work credits before
fallible staging. Its original cell order is x-fastest, then z, then y. All mapping,
read, allocation and validation errors preserve caller credits; only successful
complete staging debits them. The result carries chunk position, base height,
editor mutation revision and optional saved generation. Dirty editor state is
permitted. Saved generation does not certify the projected cells as durable, and
there is no invented world clock, send permit or authenticated identity authority.

Palette construction shares the existing bounded algorithm and original packing,
including its minimum one-bit representation. This is a logical representation;
Minecraft section encoding and spatial semantics remain separately unverified.

## Executed evidence

All624 original tests passed across102 nonempty binaries, zero failures/ignored.
The12 new bodies comprise6 projection,4 palette and2 actual owned filesystem
fixtures. They cover exact cell mapping and packing, negative/extreme coordinates,
invalid/insufficient limits, dirty revision metadata, late unmapped-state rejection,
and unchanged credits on errors. The filesystem fixtures save the combined record
with world cells and empty actor/identity collections, drop the owner and load
through a fresh sync barrier.
One projects and packs exact cells, then observes a dirty edit through a fresh
projection. The other rejects an unmapped last cell without debit or metadata change.
Both emitted final success markers in this executor, proving the confirmed-sync
branches ran rather than their conservative uncertain-directory early returns.
This is actual API save/reload evidence, not crash recovery or client compatibility.

Four-team review covers all new/affected production and fixture bodies/helpers.
Rust/Cargo1.99 offline locked all-target check, no-run linking, formatting and
warnings-denied Clippy passed before the final two nonsemantic test markers; the
final source passed formatting and full test recompilation/execution. Earlier
compile evidence is reused for unchanged production. CARGO_INCREMENTAL=0, at most
2 compiler jobs, serial tests, fresh owned TMPDIR,2GiB virtual-memory/128MiB file/
256 open-file limits and180s outer timeout with5s kill grace bounded execution.
Logs: /tmp/ironleaf-{fmt,check,link,clippy,tests}-m56.log. The test-owned root was empty
after cleanup. No dependencies or lockfile changes occurred.

## Next concrete facts

[PROTOCOL_FACT_ACQUISITION_PLAN.md](PROTOCOL_FACT_ACQUISITION_PLAN.md) specifies a
finite separately contained official-reference experiment using fictional offline
identity, with no real account or implementation inspection. First establish
whether synthetic Login can reach Configuration at all; stop on required external
authentication, encryption, unsupported framing or isolation failure. If reachable,
record bounded packet-order metadata and small fully decoded Join vectors,
including previous-mode absence/presence where actually observable. Existing
user authorization is preserved; the parent supplies concrete executor, artifact,
probe and property/console execution inputs. No reference was launched here.

Required registry schemas/IDs, configuration omission/order, complete Join/bootstrap
fields, actual section/light semantics and authenticated cipher transitions remain
[separate factual gates](MINIMAL_JOIN_FACT_CONTRACT.md). Native OpenSSL3.5.9
acquisition remains paused pending confirmation of the published official-host
permission change. No native retry, software install or auth/play activation occurred.
