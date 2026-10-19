# Supplied normalization foundations

This isolated milestone exports the original amplitude-record plan, scalar
deviation estimate and supplied-target factor alongside the integrated normal sampler.
It does not change the playable yard or select a default world generator.

The original components were frozen as422f3828,ed733766 and96fa8bae and independently
reviewed before this integration. Their production implementations and historical
component documents are retained exactly. All three component test imports use
the exported crate implementation instead of compiling another copy through a
path attribute. Deviation test success/error helpers also use explicit returned
results for the workspace's strict lint policy; their named cases, literal
expectations and refusal assertions are retained. The component documents
describe those earlier standalone freezes; this document describes integration.

A public boundary regression passes a sparse supplied plan through deviation:
four original slots retain source positions0,2,3 and amplitudes1,2,3. Expected
variance/deviation bits come from the existing independent exact-rational
synthetic fixture receipt eed755e9. It is not a vanilla output fixture.

A second boundary regression connects the plan, deviation and supplied-target
factor. The unit amplitude with explicitly supplied target10 uses literal factor
bits from independent exact-rational receipt74575120, distinguishing the retained
decimal numerator multiplication from division by3 and denominator regrouping.
The target is supplied by the test; no target-reduction recipe is inferred.

The original finite-input policies remain explicit. The plan has a32-slot cap,
checks the original octave-index range, omits zero modifiers while advancing the
original positions, and refuses an overflowing frequency needed by a later slot.
Deviation has its own32-amplitude cap and preserves ordered double multiplication,
square, accumulation and one final square root, including zero entries.

Full target-amplitude reduction, power-derived parameter construction, complete
normalization from original parameter records, RNG/default named streams and the actual density/world graph remain
unfinished. No genuine vanilla chunk fixture or paired generation comparison has
passed. Terrain, biomes, surfaces, caves, aquifers, structures, features and
neighboring chunks remain outside this milestone; no1:1 generation claim follows.

Final qualification is tracked in separate source-bound receipts. Earlier
standalone and base3b passes alone do not qualify this integrated commit.
