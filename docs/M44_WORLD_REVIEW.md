# M44 world-team source review

Reviewed the entire original candidate payload implementation in
`crates/ironleaf-java/src/play.rs`, all ten prospective fixture bodies and their
helpers initially in `../m44-draft/play_tests.rs` and subsequently promoted to
`crates/ironleaf-java/tests/play.rs`, and the entire candidate frame adapter
and three fixture bodies in `crates/ironleaf-java/src/play_frame.rs` and
`crates/ironleaf-java/tests/play_frame.rs`. This is source review only: no helper,
test, compiler, transport, client, server, filesystem scenario or game artifact
was executed or inspected by this reviewer. Requirements came from the bounded
parent relay recorded in `M44_PLAY_FACTS_RELAY.md`; no implementation or registry
dataset was fetched.

The final `M44_PLAY_CONTRACT.md` and `M44_FRAME_CONTRACT.md` were also read;
their bounds, provenance qualifications and semantic exclusions agree with this
source scope. The complete review covers thirteen prospective fixture bodies.

The initially identified current-policy parse-ahead issue is corrected. Encoding
a captured chunk now checks its entire raw length against the current payload
cap before reparsing it. The fixture using a smaller payload cap and zero work
allowance checks this precedence. Both encoder passes revalidate the immutable
raw representation with current limits and share one work allowance; the count
pass checks the second pass allowance before fallible output allocation. Field
counts, checked word extents, light-array lengths, NBT bytes/nodes and text limits
remain bounded independently. An initial argument-order concern was retracted
after checking the actual current `validate_mutf8(input, limits, mode)` signature;
no argument-order change was needed.

Signed keepalive values, signed teleport VarInts, coordinates, deltas, rotations
and flags preserve their declared byte representations. Float fields remain raw
bits, including NaN payloads, infinity and signed zero. Constructed scalar packets
use canonical VarInts; borrowed validated chunk payloads deliberately preserve
their complete original representation, including accepted noncanonical count
prefixes. This is not a canonical chunk rewrite.

Chunk validation handles the outer fields only. Heightmap kinds are bounded to
the relayed six variants; words remain signed 64-bit values. Sections are opaque
bytes. Entity absence is exactly TAG_End zero; presence must begin with unnamed
compound tag ten and undergo bounded structural NBT plus compatible modified
UTF-8 validation. This does not interpret entity components. The four masks stay
raw byte arrays. Individual light arrays can be empty or shorter than 2048 bytes;
the independent cap rejects 2049. Neither spatial correspondence nor meaningful
light or section content is asserted. Repeated view iteration is caller work,
not a global cumulative CPU quota.

The ten payload fixture bodies cover direction-specific IDs, signed/scalar bits,
literal outer chunk offsets and borrowing, both NBT sentinels and malformed
roots/text, count and light caps, current-policy encoder checks, shared work
10/20/19 boundaries, preserved noncanonical raw payloads, tightened NBT budgets,
all prefixes of the minimal outer chunk and trailing/unknown input. Independently
read frame assertions cover incomplete and coalesced keepalive frames, unknown
Join rejection, independent frame caps and literal position body lengths 66 and
38. The adapter acknowledges only a fully validated first frame and keeps the
payload and framing allocations independently bounded; both buffers may coexist.

No remaining source correction was found. These APIs do not load or mutate world
storage, actors, session phases or authority. M42 projections and M43 original
packed palettes are not used as modern wire sections. Join, bootstrap, registry
membership, correction semantics, gameplay compatibility and authentication
remain outside this candidate subset. Compilation and publication belong to the
parent; this review provides no runtime interoperability evidence.

The final parent lint repair was read directly: only `ClientboundPlay` carries
the scoped `clippy::large_enum_variant` allowance, with a borrowed-envelope
rationale. Compile-time ceilings are tightened to 320 bytes for the enum and
328 bytes for its candidate frame wrapper. This preserves private borrowed Copy
views without introducing boxing, allocation failure or ownership changes. The
parent reported the current compiler diagnostic as 312 bytes for the enum; that
is platform evidence, not an ABI or physical stack quota. The assertions enforce
the selected ceilings on each compiled target. No behavior or API correction was
needed, and this reviewer did not compile or execute the repair.
