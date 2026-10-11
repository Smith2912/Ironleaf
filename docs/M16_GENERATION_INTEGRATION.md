# Original generated resident integration

generate_editor stages a complete original internal terrain snapshot, then constructs
a new dirty ChunkEditor with revision zero and no persisted generation. It applies
the tighter generation/editor entry cap before generating or allocating output.
It returns actual column samples and PRNG draws with the private edit owner. Errors
return no owner and cannot mutate existing residents or a caller random stream.
Generation makes no disk read/write, network or simulation tick call.

The existing editor supplies compare-and-set edits, checkpoint tokens, block queries
and explicit dirty ownership. Fixtures connect generated cells to those edits and
the existing original integer-cell movement callback. Caller opaque state IDs and
collision decisions are internal policies, not Minecraft registries or physics.
The generator's independently authored height rule is internal test terrain rather
than a vanilla density graph, biome/surface/structure/lighting implementation.

Snapshot insertion uses the existing BTreeMap restore path with standard infallible
allocation behavior; recoverable generation Vec allocation does not establish
recoverable out-of-memory for the whole editor. No filesystem scenario or test source
is executed. Java primitive specification agreement is separate from game generator
selection/call order and runtime interoperability. See M16_GENERATION.md and
WORLDGEN_REQUIREMENTS.md for public source custody, numeric scope and terrain gaps.

M17 will add explicit generated snapshot creation to WorldSession with existing
disk/resident conflict checks and aggregate entry accounting. The standalone new
editor here does not claim a chunk is absent on disk or installed into a session.
