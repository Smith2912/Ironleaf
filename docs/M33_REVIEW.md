# M33 occupied item-placement review

Reviewed occupancy.rs and occupied_placement.rs production with no required
correction. Body offsets are relative to actor-cell corners, unlike selection's
cell-center origin. Signed i32 coordinates become i64 tick corners; admitted
offsets remain within +/-65536. Body catalog validation/copying is bounded and
fallible, preserves original physical boxes and rejects duplicate actor handles.

Inspection preflights configured/hard slot, live-count, comparison and credit
bounds before charging. It charges actual reserved actor slots and conservative
live-count times actual catalog maximum body-box count times replacement boxes.
The slot allowance is logical despite two bounded scans and catalog searches;
the pair allowance may exceed comparisons reached before an error. Complete body
mapping precedes comparison, including when the replacement shape is empty. Missing
body/shape differs from explicit empty nonblocking geometry. Both overlap policies
are precise: Blocks includes contact, Allows requires positive overlap on all axes.

The wrapper retains immutable catalogs/private item proposal and captured actor
aggregate revision/world step. Apply checks these observations before new work,
then freshly inspects occupancy and delegates to M31's joint path. No occupancy
inspection follows a successful live commit. Returned failures reconstruct private
proposal custody inline. The scoped result_large_err allowance avoids a fallible
allocation on rejection; its retained size and copy work remain bounded original
planning policies, not a total heap/stack or process-abort guarantee.

Nine authored source bodies at integration/tests/occupied_placement.rs cover
readonly capture/success; placer and other overlap; face/edge/corner touching under
both policies; missing and explicit-empty bodies/replacement; catalog copy,
malformed boxes, duplicate handles and signed coordinate extremes; independent
limit/credit preflight; actor/world stale capture; notice-pressure rejection and
explicit retry; and revocation after fresh occupancy. The helper admits two actor
slots, so each inspection charges two logical slots even with one live actor.
Empty body maps charge zero comparison pairs. Notice retry performs three readonly
inspections (capture, failed apply, successful apply), six slot credits and fresh
M31 staging/read charges, with no debit on rejection.

Lead source review caught a fixture moving a non-Copy error before a second match;
both matches now borrow the error. World and simulation independently reviewed all
nine bodies without a behavioral correction; final contact additions remain within
the same body count. Compile-only evidence belongs to the lead. No helper, filesystem
scenario, geometry, callback, provider, compiler, test or runtime was executed by
this team. No imported game code/data, auth activation or vanilla body/rule claim.
Map allocation abort and independently committed persistence limits are unchanged.
