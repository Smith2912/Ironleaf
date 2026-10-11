# M29 world-team implementation review

Authored `block_selection.rs` and reviewed its original numeric and ownership
contracts as source only. No compiler, tests, helper calculations, callbacks,
world query, filesystem scenario, socket or runtime were executed by this worker.
Independent reviewers and prospective fixtures are recorded separately below when
frozen; compile-only acceptance belongs to the parent.

Catalog construction rejects duplicate states, invalid bounds and caller/hard count
limits before any owned copy. All copied entry/box vectors reserve actual bounded
counts fallibly. Box order and overlapping/duplicate geometry are deliberate policy;
empty mapped shapes and missing state mappings remain distinct. No mutable catalog
escape exists.

Selection validates policy and nonzero per-axis deltas, computes signed Euclidean
closed candidate bounds and checks their i32 representability plus checked volume
before world reads. Work credits reserve complete volume and actual-catalog maximum
boxes before traversal. No preflight failure charges work; admitted unknown world or
state failures retain the conservative charge. A prior hit cannot bypass a later
unknown candidate. Only resident readonly block calls are used by the session
wrapper; its adapter never grants writes.

Slabs use positive denominators and exact i128 cross products, clip [0,1] inclusively
and keep strict-entry-update face ties X/Y/Z. Origin-inclusive boxes yield face None.
Nearest-time updates are strict, so X/Y/Z cell traversal and physical box iteration
resolve ties without sorting or allocation. Reduced private fractions expose exact
unsigned numerator/denominator without permitting forgeable construction. The signed
coordinate/tick/delta/local-offset bounds keep all arithmetic inside i64 and cross
products inside i128. No floating-point uncertainty, game shape facts or release
reach semantics are claimed.

Logical selection/catalog bounds do not establish wall-time fairness, physical
allocator quotas or arbitrary external BlockWorld behavior. The public query reads
the whole conservative bounding region on success, rather than discovering a minimal
ray traversal. It can therefore reject because of an unknown off-segment candidate;
this is documented original conservative policy. Caller input and host/world owners
are retained; no persistence, authentication, inventory or interaction mutation is
added by geometry.

Eight independent protocol fixture bodies were reviewed without correction. They
cover complete catalog validation and owned-copy isolation; positive/negative closed
endpoint hits at 1/1; lexicographic cell, duplicate-box index and X/Y entry-face ties;
coplanar 1/2, inclusive-origin 0/1, partial and empty shapes; unknown candidates after
an earlier hit; policy/coordinate/volume preflight with unchanged credits and no reads;
signed extreme neighboring cells at 1/2 and maximum delta's 65-cell/127/128 hit;
and actual-catalog maximum-box charging for empty queried states. All expected values
were checked by source reasoning, with no helper or fixture execution. Protocol and
simulation source reviews reported no required correction. Owned source and M29
documents are frozen for parent compile-only validation.
