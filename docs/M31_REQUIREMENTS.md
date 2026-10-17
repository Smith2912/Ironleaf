# M31 original joint item and world placement

Status: FROZEN ORIGINAL CONTRACT; source/API and independent fixtures are separately
reviewed. This slice joins M30 selection/authority to one actual changed block write
and one exact inventory debit. It is not vanilla placement, survival rules, item
registry semantics, authentication or a disk transaction. No execution is authorized.

## Readonly proposal and preaccepted refusals

Trusted host ItemPlacementPolicy selects existing PlacementPolicy, opaque ItemId,
positive count and independent maximum staged inventory slots/world entries. Both
copy caps must be at most 4096. Equal replaceable/replacement states reject upfront
as NoChange policy. An item intent supplies existing PlacementIntent and inventory
slot; it supplies no catalog, item policy, permissions or credentials.

Readonly proposal uses M30's private immutable catalog, exact hit, world owner,
target expectation and current actor/grant evidence. Capture the exact live stack,
actor handle and selected slot, requiring the policy item and sufficient positive
count. No debit, actor revision, world step or notice changes. Caller cannot forge
an apply-capable proposal from public getter values.

Application revalidates the saved M30 owner/grant/actor revision/position/reach and
exact current selection through a crate-private readonly helper. It obtains the
current handle and captured-expectation BlockCommand, not a refreshed target
expectation. Validate exact captured stack, current handle/revision, slot, item
and count even before a conflict/no-change refusal. A different current target
state is a preaccepted Conflict; no actual change is a preaccepted NoChange.
These errors return the proposal and create no world step/tick, notice, actor
revision/debit or action-credit charge. M30's historical world-only accepted
conflict/no-op behavior is unchanged; M31 deliberately has a narrower changed-only
joint contract. Already spent readonly and staging work is not refunded.

## Two private staged guards

Actor prepare_debit exclusively borrows Actors and stages an actual bounded copied
Inventory. Check exact captured Stack, item/count, slot range, candidate slot cap,
checked actor revision and aggregate change revision before any live write. Copy
and debit are fallible staging operations; prepare failure preserves live actor,
inventory, revisions and dirty metadata. Its private guard stores validated direct
mutable fields and a fixed report; commit must not perform index/Option lookup,
allocation, query, callback, I/O or return an error after the first live effect.

World prepare_changed exclusively borrows ResidentInteractions and stages a bounded
target editor candidate, existing configured resident/entry accounting, checked
session/editor step/revision and seven notice positions. Check exact world CAS
expectation, changed outcome, conservative notice capacity and all neighbor
coordinates before live writes. Current and prospective target entry counts must
fit the independent host copy cap including insertion growth; a wider ordinary
session cap is not permission to copy more than 4096 entries. Fallible snapshot,
editor map and report staging happen before commit, and any returned preparation
error preserves live world, queue, dirty metadata and accounting.

The wrapper completes M30 revalidation, exact stack validation, actor guard staging
and world guard staging while holding synchronous exclusive owner borrows. If any
stage fails, dropping an uncommitted guard discards only private candidate data.
Only after both guards are ready may commits start. No fallible work, live-state
query, arbitrary callback, user code, I/O or allocation may occur between/after
the first live write and the completed joint receipt. Preallocated fixed reports
and reserved FIFO custody must cover all post-write results/notices.

Successful commit performs one changed block CAS and one policy-count debit. It
advances actor and world dirty/revision/accounting metadata consistently and
publishes exactly seven original M27 notices. Debit count reaching zero clears
the slot; otherwise item identity remains with the exact remaining count. No item
debit is possible without the corresponding changed write. A returned refusal
cannot expose half of the joint live change. This is in-memory synchronous custody,
not a promise against process termination, forced unwinding or allocator abort.

## Credits, persistence and evidence limits

Readonly actor/target/selection work and stage-copy budgets remain independent of
the action allowance. Require and charge configured bounded stage work before the
corresponding copy, with its actual versus conservative reporting explicit in the
frozen API. Refusals retain consumed work, while action credit changes only on the
successful changed joint commit. Retry is explicit and requires additional work.
All hard caps/count/size/revision arithmetic must be checked without live effects.

Staging BTreeMap construction may still abort on allocator OOM; do not call that a
recoverable allocation error or absolute process-level atomicity proof. Logical
copy credits are not total physical heap, syscall, CPU deadline or global repeated
call guarantees. No new game data, implementation, dependencies or evidence is
imported. Actor/world snapshots persist through existing M21 ordered independent
records and partial receipts; no cross-record disk atomicity or crash durability
follows. Authentication and unsupported recovery remain blocked.

## Independent prospective scenarios

Author roughly eight to ten source bodies for successful debit/change/notices and
both dirty-token invalidations; exact whole-stack removal; insufficient/wrong item
or slot; captured stack/actor revision changes; revoke/regrant/foreign world custody;
changed anchor and nearer occluder; stale target preaccepted conflict with mapped
empty shape; NoChange policy; independent slot/current-plus-growth entry caps and
stage credit gates; notice/boundary/revision preparation failure without half effects;
and explicit retained-proposal retry charged new work. No fixture/helper, geometry,
provider, callback, filesystem scenario, compiler or runtime is executed by workers.
