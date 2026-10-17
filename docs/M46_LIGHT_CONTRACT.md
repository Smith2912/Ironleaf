# M46 original logical resident block light

`section_light.rs` computes a finite fixed point over exactly one resident
16-by-16-by-16 cube at a supplied ChunkPos and base Y. Its independently chosen
cell order is x-fastest, then z, then y: x + 16*z + 256*y. This is original
logical block light, not Minecraft lighting, skylight, nibble packing, masks,
heightmaps, section encoding, actual registry data or a release parity claim.
No external implementation or game data was read or imported.

The caller supplies an immutable LightCatalog of unique opaque BlockStates.
Emission is 0 through 15 and attenuation is 1 through 15. Even the resident
default requires an explicit mapping; missing states never imply transparency.
Catalog construction validates at most 4096 entries, bounded quadratic duplicate
comparisons and fallible ownership copying. That independent constructor work
and repeated caller invocations are outside a solve's ledger.

BoundaryLight supplies six borrowed arrays of 256 values, each 0 through 15,
in order -X,+X,-Y,+Y,-Z,+Z. X faces index z + 16*y, Y faces x + 16*z, and Z faces
x + 16*y. These values are explicit historical caller inputs, not queried
neighbors; supplying six zero arrays explicitly means no incoming boundary
light. All 1536 values are checked before allocation or admission. The result
does not borrow these arrays or prove external-neighbor freshness.

Each cell equals the maximum of its own emission, incident incoming boundary
values reduced by that cell's attenuation, and six internal neighbor values
reduced by that cell's attenuation, using saturating subtraction. Destination
attenuation applies both internally and at boundaries. Only values strictly
greater than the current cell light are installed. Initial emission/boundary
contributions merge into one initial increase per cell, starting from zero.
Propagation retains the maximum and terminates at the least fixed point reached
from those seeds. There is no decreasing update, mutation of the world or implicit
external load, callback, checkpoint, file operation or queue dispatch.

LightLimits has independent maximum_cells, maximum_comparisons and
maximum_relaxations; hard values are 4096, 16,777,216 and 393,216. This conservative
version requires all three full allowances even for an empty catalog or dark
volume. LightCredits supplies separate remaining pools; one admitted solve
debits each full allowance once. Policy, coordinate, residency, boundary,
credit or allocation refusal leaves credits unchanged. Missing mapping or a
resident-read error after admission returns no partial output and refunds nothing.

All signed cube endpoints and residency are checked before allocation. Four
buffers, each with capacity 4096, are fallibly reserved before debit or reads:
cell properties, output light, pending flags and a ring of cell indices. Scratch
initialization cannot grow these buffers. The complete immutable resident/mapping
pass finishes before seeding or propagation. There is no subsequent allocation.
The catalog's actual lookup length is at most 4096, so a full 4096-by-4096
comparison charge bounds lookup work without assuming mapped coverage.

A pending flag permits only one queued occurrence of each cell, so the ring
never needs more than 4096 slots. Popping clears its flag before examining
neighbors. Every enqueue is associated with a strict integer increase in
0..15, including initial seeds, so total enqueues and processed cells are at most
4096*15 = 61,440. At most six neighbor checks per processed cell plus a conservative
six face-condition checks per initial cell gives 368,640 + 24,576 = 393,216.
The output reports actual processed cells and this counted relaxation allowance;
it is not an instruction, allocator or elapsed-time quota. Boundary validation,
allocation overhead, caller repetition and getters are separately bounded work,
not debited as solve relaxations.

Private SectionLight owns its 4096 output bytes and retains immutable borrows of
WorldSession and LightCatalog. Checked get returns None out of range. Chunk,
base Y, observed world step and resident revision are informational getters;
they are not durable evidence, a send token or an unload/reload freshness proof.
The caller cannot mutate the borrowed session/catalog while the result is live.
Allocator capacity may exceed requested logical capacity; no physical memory
ceiling or out-of-memory recovery beyond the fallible reservations is claimed.

Seven prospective fixture bodies/helpers were authored outside Cargo discovery in
`../m46-draft/section_light_tests.rs` and then promoted by the parent to
`crates/ironleaf-integration/tests/section_light.rs`: dark defaults, complete isolated-emitter
Manhattan decay, destination attenuation and alternate paths, explicit face
indices on negative coordinates, absent/later mappings with no partial result,
independent refusal/credits/boundary/coordinate limits, and catalog copying with
two solves sharing finite credits. Owned filesystem fixtures only provide session
construction source; no fixture, helper, assertion, compiler, callback, filesystem
scenario or runtime was executed by this worker. Parent alone exports and performs
compile-only verification after independent complete source review.

Root, simulation and protocol independently read the complete production source
without a required correction. Root, simulation and protocol also read all seven draft
fixture bodies and their entire helpers without a required correction; hand-derived
decay, attenuation and competing face-contribution vectors remain prospective
source evidence, not executed numerical validation.

Parent compile-only checking exposed E0689 in the isolated-emitter fixture's
ambiguous integer loop types. The parent made all three loop starts explicit
`0_usize`, matching the cell-index helper, with no production or assertion
change. This worker read the exact promoted repair and found no correction.
Source review did not replace compiler type validation; the parent owns subsequent
compile/link/lint checks, and this worker executed none of them.

This closes original resident light computation only. Modern candidate chunk
output still needs verified light spatial/index/nibble rules, actual registry and
dimension association, meaningful sections/biomes/heightmaps, bootstrap and
authentication. No light values are automatically passed to M45's opaque arrays.
