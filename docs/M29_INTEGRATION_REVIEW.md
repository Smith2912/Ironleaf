# M29 integration source review

The lead reviewed the independently authored catalog and selection source against
the frozen original geometry contract. No required correction remained. The
resident wrapper uses WorldSession.block only; neither generic selection nor the
adapter calls a write, load, checkpoint or observation method.

Catalog validation bounds both nested loops before allocation. Local boxes have
strictly positive extents and coordinates within 0..=1024; empty mapped shapes
are explicit host policy and absent mappings are errors. Input slices are copied
into private owned storage, retaining caller order for deterministic box ties.

The cell-center origin and every i32 coordinate times 1024 fit i64. The nonzero
delta is independently bounded by 65536 ticks on each axis. Candidate low/high
are checked back into i32, including the extra lower cell at a closed boundary.
Checked region volume is capped at 4096 cells before reads. At most 32 boxes per
state and 256 admitted mappings give finite box work and catalog lookup work;
these are logical limits, not allocator or elapsed-time guarantees.

Slab denominators are positive; zero axes use closed containment. Entry/exit
comparisons widen to i128, clip to [0,1] and reject disjoint intervals. Reduction
of a clipped nonnegative numerator with positive denominator has a nonzero gcd,
including a zero entry. Exact equal entries retain X/Y/Z priority. Distance ties
retain lexicographic cell order and original catalog box index. Inclusive origin
containment returns no outward entry face.

Selection charges the entire conservative region and its maximum box work before
reads. It inspects every bounding cell, including cells the segment does not
cross; an off-segment unavailable cell or unmapped state therefore rejects a
known hit. This is a deliberate conservative original policy. Bounding volume
can also reject long diagonal segments below the per-axis delta cap. No DDA,
vanilla shape, eye position, floating-point ray or collision occupancy claim is
made. The generic BlockWorld provider is trusted to honor its read contract;
arbitrary provider callback time or interior side effects are outside this proof.

Source fixtures and compiler evidence are recorded separately. No query,
fixture, helper, provider, callback, filesystem scenario or executable ran.
