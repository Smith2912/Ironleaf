# Native 3D spaghetti input candidate

This original source candidate extends accepted roughness `e92811b6` through the
same actual 23-entry native random-state owner. It provides one six-service input
envelope with the native 3D spaghetti field in position two. Existing five-service
APIs, layouts, math and caps remain separate. This is not complete Entrances,
final terrain density, a generated chunk or a client-ready world.

The retained Minecraft Java 26.3 reference index and manifest are controlling
locators. Source facts/design review are retained in the coordination proposal
`terrain-next/NEXT_NATIVE_STAGE_PROPOSAL.json` and
`reports/02-native-spaghetti3d-proposal-review.json`. No reference source, JAR,
asset or registry dataset is imported into this product.

## Operation and ownership contract

One semantic rarity cache supplies two interval inputs: first MISS, then HIT.
Each interval eagerly samples all four branches in fixed factor order
`0.75f, 1f, 1.5f, 2f`; thresholds use strict `< -0.5f`, `< 0f`, `< 0.5f`.
Equality enters the higher interval. The factors are cast to f64 before the
fixed reciprocal scale is computed; original native coefficient/frequency order
is retained. Each completed branch has its own f32 multiply pass.

Complete A selection/abs before B input/branches/selection/abs. Keep the left
bits on max ties by replacing A only when B is greater. Drop B before thickness
sampling. Thickness mapping uses separate f32 multiply/add passes with the
retained coefficients, followed by field addition and finite `[-1,1]` clamp.
No scalar replay, coordinate reassociation, FMA, Y=0 substitute or new generic
noise backend is intended by this candidate.

Issued volumes and their charges survive provider progress. Refusal must retain
previous outputs and terminal-failure custody; HIT must not redraw/reconstruct
native state. The new bind method reuses the warmed original owner. Append-only
private bridges expose the four fixed native keys without changing old engines.

## Memory and work contract

All following values are design/source bounds pending executable observation,
not measured RSS or stack peaks. Guards remain unchanged: production metadata
24,576 bytes, private fixture metadata 8,192, private auxiliary 131,072 and
canonical auxiliary 2,097,152.

The reviewed conditional production metadata ceiling is 17,824 and private
fixture ceiling 7,136. Native float-payload peak is 90,380. Preserve all four
branch buffers through selection, then drop them before abs. Corrected census:

| Phase | Logical payload bytes |
|---|---:|
| A selection, native leaf dropped, four branches live | 79,300 |
| B selection, native leaf dropped, four branches live | 84,200 |
| Post-selection abs/max, branch buffers dropped | 64,600 |

The old combined selection/max label was imprecise; these separate rows carry
review finding D3D-CENSUS-01. The 90,380 peak and all guards are unchanged.
Actual type sizes, allocations, work counters and fixture census must be checked
against the code and printed in the meaningful cases. A breach stops; it does
not authorize cap increases, an extra oracle lattice or presumed stack reuse.

## Authored cases and current evidence

Four cases are authored: private order/threshold/math/custody; private
caps/faults/terminal; three-seed canonical composition; scope/prior-output
custody. The source contract includes 41 fault fixtures, four actual native
owners and three sequential expected four-key states. Canonical expected
decomposition reuses accepted primitives and separately applies operators; it
is not an independent primitive or Java oracle. Legacy output/work comparison
uses the same warmed owner. All executable counts remain unobserved.

The private expected factors and thickness coefficients use independent literal
bits. Each of the 41 faults checks its typed error, active stage, completed pass
prefix, native/old calls, reservation and cache counters. Final-add overflow is
injected only at `N/2`. Issued-output hashes are independently established from
known synthetic inputs and literal operator values; scans before and after
terminal retries stay within the original 12N hash-read upper bound. The stored
hash baseline replaces one temporary hash array, and the existing scratch and
two-snapshot limits remain unchanged. Six accepted LF carriers retain LF.

The C2 test-census correction computes a 16-entry independent expected-bit
pattern once for each issued field. Nine issued patterns and four full numeric
comparisons cost at most `9*16*10 + 4*N*10 = 50440` scalar multiply/add operations,
below the original `128*N = 156800` bound without optimizer assumptions. The
hash fold then uses only integer operations. Its 64-byte pattern is explicitly
included in the unchanged 1536-byte scratch reserve; no fixture or cap is added.

The first strict Clippy gate rejected the manual clamp spelling. The C3
correction uses `f32::clamp(-1.0, 1.0)` for the final candidate pass and the
independent scalar and canonical expectations. Fixed finite ordered bounds cannot panic.
The preceding pass and the unchanged per-pass result check retain nonfinite
refusal; stage numbers, operation order, counters, limits and cases are unchanged.
The first gate failure and its closed resource evidence remain preserved.

At the initial handoff: raw source only; no formatter, compiler, lint or test had run.
ROOT completed this document after the original author stopped at a preserved
partial checkpoint. The sole REA reviewer must validate actual source/census
before any execution admission. Any later format or check result belongs to
its exact subsequent source/control binding.

No new genuine Java pairs exist. Old origin diagnostics are not rebound to this
candidate. Full caves, terrain, chunk/export/client composition and exact vanilla
parity remain unfinished. No default activation, save/auth change, runtime,
reference execution, deployment or publication follows from this source.
