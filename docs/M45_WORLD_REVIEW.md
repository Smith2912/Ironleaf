# M45 world-team source review

Read the entire `crates/ironleaf-java/src/chunk_builder.rs`, the narrow
crate-private Budget/compound seam in `play.rs`, the entire
`chunk_builder_frame.rs`, all eight fixture bodies/helpers in
`../m45-draft/chunk_builder_tests.rs` and both frame fixture bodies/helpers in
`../m45-draft/chunk_builder_frame_tests.rs`, subsequently promoted to
`crates/ironleaf-java/tests/chunk_builder.rs` and `chunk_builder_frame.rs`.
The final parent repair replacing the optional-compound fixture's mutable
borrowed array with separate immutable absent/present arrays was read directly;
it preserves the sentinel and exact-consumption assertions without changing
production or API behavior. Also read the final
`M45_CHUNK_BUILDER_CONTRACT.md`. No remaining source correction was found.
This reviewer executed no compiler, helper, test, filesystem scenario, transport
or runtime and fetched no reference implementation or game data.

The typed constructor validates all fields before reserving its public output.
Counts admit aggregate entries before traversal; length checks, checked word
extents and future payload size checks precede variable array or NBT traversal.
The count/fill passes use one shared remaining work allowance. Packet-specific
entry/text/NBT quotas reset per pass, while crate-private `next_pass` cannot
replenish work. Immutable borrowed fields make both render passes deterministic.
All output growth fits the fallibly reserved count-pass size.

Present entity NBT must begin with compound ten and consume the entire explicit
slice under structural and compatible modified UTF-8 validation. Absent NBT
writes exactly zero, with no Boolean presence field. Scalar and collection
prefixes are canonical; raw validated NBT is preserved. Duplicate heightmaps and
entities remain in physical order, signed values remain signed, and opaque
sections/masks are not interpreted or substituted with the M43 palette.

Independently checked source literals include the 17-byte minimum payload,
54-byte multifield outer record, absent/present offset fifteen, canonical
128-byte section prefix at offset twenty-nine and the 27-byte one-word-heightmap
payload. Ten work units per render explains shared allowance twenty succeeding
and nineteen refusing. Individual update lengths 2048/2049, independent aggregate
entries, payload, text, NBT bytes/nodes and depth are represented by the eight
prospective bodies. Exact explicit root slices can require a different admitted
window than the decoder's root-plus-following-payload window; equal small work
limits do not promise decoder acceptance of every builder result.

The pure frame adapter stages the bounded payload and then one independently
bounded frame, with both buffers potentially retained simultaneously. It has no
extra decode pass, phase transition or send permission. Both connected fixture
bodies cover the literal minimum frame (18-byte body, 19-byte total), invalid
heightmap kind, frame cap refusal and signed coordinates with arbitrary section
bytes. No partial public output escapes an error.

The next useful original world capability is a bounded logical block-light fixed
point from explicit caller emission/attenuation and boundary values. This would
compute real world-derived light values without pretending they are wire arrays.
Remaining candidate-play gaps include section spatial order/count meanings and
biomes, registry association/global widths, dimension/heightmap/light indexing,
complete bootstrap/Join sentinel and authenticated admission. M45 closes outer
construction only; it supplies none of those missing facts or runtime evidence.
