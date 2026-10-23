# Selected normal spaghetti 2D

Original Rust normal named `SPAGHETTI_2D` density, a real underground dependency:
17 nodes, four canonical noise definitions, existing scalar density/WorldSession
entry. This is not complete underground caves, final density or default terrain.
Base: accepted `9eb1a087f14c8f6b59af2e6c58ae21a68043900a`; branch/worktree:
`codex/overworld-spaghetti2d-20261023`, `overworld-spaghetti2d-candidate`.
ROOT admitted seven files in `CURRENT_CHECKPOINT-SPAGHETTI-2D-SCOPE-20261023.json`.
Publication/live saves remain with ROOT; other work and evidence are preserved.

## Exact scalar computation

The selector samples spaghetti_2d_modulator at xz2/y1. Strict thresholds
[-.75,-.5,.5,.75] choose [.5,.75,1,2,3]. Sample spaghetti_2d at f64 coordinates
multiplied by `1.0_f64/f64::from(rarity)`, multiply its f32 result by rarity, then
abs. The unchanged 3D threshold family shares the exact existing sampling tail.
No normal-noise, RNG or Perlin kernel is rewritten.

Elevation samples xz1/y0 and maps [-1,1] to [-8,8]: gain8, zero bias, so only
constant*8 and no zero add. Add YGradient(-64,320,8,-40), then abs. Thickness
samples xz2/y1 and maps to [-.6,-1.3] with ordered f32 gain/bias. Cube the sum of
the absolute slope and thickness as `(x*x)*x`, retaining rounding and -0. Add
rarity noise to thickness*.083 separately. Guarded Max samples cave on the left,
Cube on the right, then clamps [-1,1]. No powi or general product substitutes
for Cube, which would discard negative zero through the old zero shortcut.

Nodes0..16: selector, rarity, elevation noise, *8, Y gradient, add, abs, thickness
noise, gain multiply, bias, mapped-thickness add, layer add, cube, thickness*.083,
cave add, guarded Max, clamp. The only new operators are Cube and selected 2D
rarity; 3D's public variant/thresholds are retained. Existing guarded-Max, normal
cache, finite/topology/coordinate limits and all prior cap policies remain.

The four createParity rows are modulator/-11, cave/-7, elevation/-8,
thickness/-11, each single-unit, adjustment1/span0. The typed owner consumes the
same plans used for its ranges into an ordinary normal-Overworld/nonlegacy state
with four definitions and zero factories. Existing WorkCredits, successful-key
cache retention and no-refund behavior remain. No Base3D owner or per-point heap.

Five accepted cave helper bodies remain unchanged, now crate-visible only:
lo/hi/product_bounds/mapping/radius. A private fixed recipe derives canonical
radii, elevation and thickness ranges, adds Y[-40,8], computes absolute bounds,
adds thickness and cubes both endpoints with ordered f32 operations. Only the
right Cube upper bound feeds guarded Max. Cave-left and layer-right must both
straddle zero, proving no whole-expression pruning replaces this sampler.
Nonfinite/inverted/overflow or unsupported overlap fails. No guessed noise
bounds, public range getter, generic interval/compiler engine or extra helper file.

## Retained source facts and provenance

The existing private index/manifest was checked first; selected ordinary retained
26.3 files were hash-bookended and bounded spans read. No Java execution,
download, source/JAR/assets or registry data enters original product/build/runtime.

| File | SHA-256 | Selected facts |
| --- | --- | --- |
| NoiseRouterData.java | 4685165d309bc7283043d740b0102441d9e6d600772d9e9d9828ac49fc4dc470 | 114,218-243,401-412: thickness mapping, graph, underground use, distinct 2D rarity thresholds |
| NoiseData.java | 99a637f00dafe4918c9058daf541e511db5c1b9a4e3a662b7b4e6f868f2594d0 | 28-32: four rows |
| Noises.java | 4823b437fab8438f3931d33de01d53a3c5086db870e07375132372b5f443af52 | 32-35: keys |
| util/Mth.java | 9fb5c751e4e199208b9e235f5a5c96886e757110cbdb1b644b6005d9a2e3a77c | 650-651: float cube |
| op/UnaryFunction.java | 05b148a56b783c81cf5e414a623013c2efbda6cfa1a020525ca3d57302544845 | 87,182-196: cube range and sampler |
| util/Interval.java | f651f27e4f050fbe809040497b805ae8c307dd7a176a5a88a78ba4d5fe4759a9 | prior algebra,254-268: monotonic endpoint mapping |

Accepted mapping, interval selection, guarded binary, normal range/construction
and world-name seed facts are reused. Code and controlled fixtures are original;
authored bit vectors are not observed Java values or clean-room guarantees.

## Checks, composition dependency and missing proof

Admitted: fmt6, strict world/integration Clippy, five new world cases (one private
range/guard case plus four external, --lib/new target, exact `spaghetti_2d_`
filter) and one new session case, debug and optimized. Cases cover canonical
plans/radius/map/guard bits, Cube seams/-0/subnormals/nonfinite, both rarity
families and shared tail, elevation Y0/gradient boundaries, seeded formula,
partial credits, topology/work and adjacent session late-failure custody. Old
cases stay filtered. No old baseline/full cave/volume/DB7/390/comparator repeats.
Actual final-source results and process/lease evidence belong in
`SPAGHETTI_2D_CHECKS-20261023`; no unrun check is claimed here.

Full underground cannot simply append: needed entrance/sloped nodes0..47 count48,
plus these17 count65, before cheese/layers/pillars/branch. Later integration needs
an explicitly reviewed fixed named-component composition/work-accounting plan
preserving64 per program and shared seed/cache contracts. No implicit graph
nesting, framework, cap increase or partial fallback here. That underground noise
union would be23, below32; the immediate dependency is graph composition.

Genuine 2D oracle/390 coverage and new chunk comparison are absent. V19 remains
the accepted seed0 origin diagnostic: 48,187 name mismatches, 50,117 semantically
unqualified and zero certified equal of98,304, different generator/phase. Reuse
requires separately admitted latest full-height candidate and consumer/domain/
phase/mapping bindings, not another capture. No diagnostic export occurs here.
Complete underground/noodles/slide/interpolation/aquifers/biomes/surfaces/features/
structures/dimensions/final density, matrix and default/playable integration remain
unfinished. Live worlds are untouched.
