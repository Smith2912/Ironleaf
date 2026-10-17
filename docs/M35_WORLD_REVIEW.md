# M35 world review

The world worker independently authored `src/body_sweep.rs` from the agreed
original bounded geometry contract and current authored APIs. No external game
implementation, extracted data/assets, archive or runtime oracle was read/imported.
Source review is distinct from parent compile/link/lint and runtime evidence.

Self-review checks independently validated direct body slices, Manhattan and
endpoint bounds, conservative closed/half-open candidate conversion, checked
volume/pair/cell credits, both anchors even for empty bodies, full mapping before
geometry, exact clipped signed rational interval comparisons and stable earliest
time/lex-cell/body/world index ties. The sweep never changes actor/world state or
allocates. Allows reports entry infimum and requires a positive strict-overlap
time interval; Blocks accepts isolated contact as blocking. Logical cell charge
is volume plus two, distinct from two physical candidate scans.

The simulation worker independently read the full sweep source without a required
correction, including strict endpoint-contact handling, zero/empty geometry,
preflight budgets and tie order. The simulation worker's position guard and two
private counter/custody bodies were independently read without a required
correction: exact position/revision and checked global/actor successors precede
the direct-reference infallible commit; drop preserves metadata/inventory, and
zero-motion commit has explicit revision semantics. The root body_motion wrapper
was read without a required correction: captured owner/step/global actor revision
checks precede fresh binding/revision/body sweep and prepared position commit.
The same borrowed catalogs persist, inventory/world are untouched and no
fallibility follows the live actor effect.

All nine final `tests/body_motion.rs` fixture bodies were independently read.
An observed helper/local-name shadow was already corrected by the fixture owner
to `make_session`; final source confirms that correction. No remaining required
correction was found. Assertions cover unchanged capture/world token/inventory,
intervening obstacle with entry infimum 1/3 and duplicate-index ties, isolated
diagonal contact at 1/2 under both touch policies, full missing evidence even
after a possible nearer hit, independent body/distance/coordinate/volume/pair/work
preflight, signed extreme cells, stale owner/actor/world observations, revoked
binding and credited retry, empty anchors and zero-motion revision policy.
The INNER one-cell move's two candidates plus two anchors and two pair allowance
per attempt agree with exact credit assertions. All scenarios remain unexecuted.
No compiler,
fixture, callback, helper or filesystem/runtime scenario was executed by this worker.
