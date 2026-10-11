# M43 original palette integration boundary

This slice connects the original resident-section projection to an explicitly
original in-memory palette container. It does not add a Minecraft packet,
configuration transition, authenticated player, registry dataset or compatible
chunk stream. Parent research is gathering a finite pinned layout relay; no
modern section or Anvil rule is inferred from old documentation.

The input is the private immutable4096-cell SectionProjection. Palette entries
are distinct opaque caller-declared IDs in first-occurrence order, following
the projection's x-fastest, then z, then y ordering. Equal destination IDs from
different original states intentionally collapse. Packed values are palette
indices, never raw registry IDs. The independently chosen contract uses at least
one bit, even for a uniform section, and packs indices into LSB-first numeric
u64 words without crossing word boundaries. It specifies no byte endianness or
serialization, direct/global mode, game registry range or release palette policy.

Private palette output retains a borrow of the projection, which retains the
immutable session and state map. This custody prevents world/map replacement
while output is live. Copied numeric slices do not become a current send token;
an eventual owned outbound queue needs a resident-incarnation, bounded fresh
comparison or explicit historical snapshot contract. Step/editor counters alone
remain insufficient after unload/reload.

Preflight must validate independent hard policies and credits and fallibly
reserve all palette, temporary index and packed-word buffers before debit or
traversal. A conservative full4096 cells,4096 palette entries,820 words and
16777216 lookup comparisons bound admitted work, even for uniform input. Credits
do not cover allocator overhead, caller repetitions, elapsed time or instruction
count. No buffer growth is permitted after admission; failures return no partial
container and never replenish admitted credits. All unused high bits and final
unused entry slots must be zero.

Prospective compile-only fixtures must cover uniform and first-occurrence alias
cases, exact width transitions, non-crossing word boundaries, final padding,
4096 distinct opaque IDs, out-of-range cell access, independent policy/credit
refusal before debit, and unchanged resident observations. Complete production
and all fixture/helper source must receive four-team review before export and
publication. Root alone performs existing-tool offline compilation/linking; no
fixture, helper, callback, filesystem scenario or binary may execute.

Outbound compatibility still needs release-specific IDs/field sequence, registry
association, section/palette thresholds and long framing, non-air count meaning,
dimension/section height, biome and heightmap encoding, light masks/arrays, block
entities and bootstrap order/omission. A reliable finite relay may enable a
separate bounded candidate encoder; it never authorizes finish/play activation,
authentication bypass, actual registry import, runtime checks or deployment.
