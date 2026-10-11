# M43 original anchored section palette

`crates/ironleaf-integration/src/section_palette.rs` connects the original M42
SectionProjection to an original bounded in-memory palette/index container.
It serializes no bytes and establishes no Minecraft palette format, direct/global
palette mode, registry membership, network authority or configuration/play phase.
All external numeric identities remain explicit unverified caller declarations.

`build_section_palette(&projection, PaletteLimits, &mut PaletteCredits)` returns
a private SectionPalette borrowing the projection itself. The projection retains
immutable session/map borrows; this custody remains anchored transitively until
the palette is dropped. Readonly getters expose the palette, packed words, bit
width, entries per word, fixed cell count and checked cell lookup. There is no
owned Vec escape, mutable owner escape or counter-only freshness token.

Exactly4096 source cells are visited in their original x-fastest/z/y order. A
palette entry is added only at the first occurrence of a distinct opaque
ProjectedStateId. Input mapping order, block edit order and numeric sort do not
choose palette order. Explicit destination aliases collapse to one entry; packed
values are palette indices, never external numeric IDs.

Width is minimal `max(1, ceil(log2(distinct_count)))`, with1..4096 entries and
widths1..12. Each u64 has `floor(64/width)` complete LSB-first lanes, and an index
never crosses a word boundary. Word count is `ceil(4096/lanes)`; width1 uses64
words, width3 uses196 and width12 uses820. Words start at zero, so high bits above
the complete lanes and final unused entry lanes stay zero. `cell(index)` rejects
4096 and larger indices with None and safely extracts the privately validated
palette index. No floating-point calculation is used.

## Admission and logical work

PaletteLimits independently caps maximum_cells at4096, maximum_palette_entries
at4096, maximum_words at820 and maximum_comparisons at16,777,216. Deliberately
conservative admission requires **all four full allowances**, even for a uniform
projection. Lower limits refuse before traversal; larger configured limits are
invalid. The fixed comparison allowance is4096 source cells times4096 possible
palette entries. Constant assertions preserve this multiplication and the
maximum-width word-cap proof. A future optimization must change the explicit
admission contract rather than silently undercharge it.

PaletteCredits independently provides cells, comparisons and words. Every call
checks all limits, source count and required credits before allocating. It then
fallibly reserves three buffers:4096 ProjectedStateId palette slots,4096 u16
temporary indices, and820 u64 words. Any reserve failure returns without changing
credits or source custody. Only after all reserves succeed does it charge4096
cells,16,777,216 comparisons and820 words once, without a refund or refill.
Linear palette discovery, bounded index staging, width selection, zero-word
initialization and packing fit these reserved capacities; no allocation or
recoverable error follows admission. Temporary indices are discarded on return.

The820 charged word allowance is conservative reserved work, not actual output
length. Cell credit admits4096 input cells; the second packing pass, accessor
calls and caller operations are not a complete CPU quota. A shared caller ledger
can fund multiple operations and is never reset by the builder, but repeated
external calls have no automatic global termination bound. Allocators can reserve
more physical memory than logical capacity; Vec metadata, the existing projection,
world/map custody, transient fixture buffers and allocator/OOM behavior are not
covered by a physical heap/stack or elapsed-time guarantee.

## Source-only evidence

Seven complete bodies/helpers in
`crates/ironleaf-integration/tests/section_palette.rs` cover uniform maximum opaque
ID; first-occurrence ordering with literal two-bit word36; three-bit word boundary
with first word18056|(1<<60), next word34 and both padding kinds zero; destination
alias collapse; every minimal width1..12 and a complete4096-entry palette; all
independent configured and credit refusals before debit; and repeated builds
sharing one remaining ledger without altering checkpoint tokens/world metadata.
The maximum palette's last word contains only index4095; other lanes/high bits
remain zero. Allocation failure and private impossible source-count corruption
branches are source-reviewed rather than artificially forced by fixtures.

Root, simulation and protocol independently read production and the entire seven
fixture bodies/helpers without a required correction. The final uniform fixture
name explicitly distinguishes64 zero-valued words from an absent word array.
Workers executed no helper, assertion, compiler, filesystem scenario, callback,
fixture, server, game archive, network or runtime. Parent alone handles export,
compile-only checks and milestone publication. Only original local APIs were read;
no external implementation, extracted assets, generated registry data or runtime
oracle was imported.
