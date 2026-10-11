# M31 joint item/world placement review

Reviewed original source: item_placement.rs, placement.rs readonly helper,
actors.rs debit preparation/commit, edit_owner.rs editor staging,
session.rs prepared accounting, resident_interactions.rs prepared notice custody,
and world try_snapshot_chunk. No required production correction was found.

The readonly proposal retains immutable catalog/hit/owner and exact stack evidence.
Apply repeats authority/actor/selection checks; the original target expectation is
never refreshed. Exact stack validation and actor candidate construction precede
world preparation, including target conflict refusal. All returned failures retain
the proposal and leave both live owners unchanged. Actor and world guards hold
exclusive private references; after both prepare successfully, world and actor
commits directly install prepared state and fixed reports with no fallible work,
callback, state lookup or allocation. The notice FIFO's actual capacity and logical
seven-notice allowance are checked before preparation. Its reserved pushes cannot
grow the allocation. This is a synchronous source-level contract, not execution or
crash evidence.

The inventory stage charges the actual number of slots; world staging charges the
admitted maximum copied-entry allowance. Both are checked together before either
charge. These charges are retained on subsequent preparation errors, even when no
world copy is reached. Readonly credits are also retained on failure. Action credit
is charged only after successful changed joint installation. A CAS conflict or
NoChange policy cannot be accepted as an item debit. Existing ordinary M30 behavior
is unchanged. Current and prospective world entries each fit the staged cap;
candidate editors retain the wider ordinary configured cap instead of silently
shrinking it.

Eight independent connected source bodies are authored in tests/item_placement.rs:
readonly capture and changed joint commit with both old checkpoint tokens stale;
last-item removal; policy/stack rejection; revoked/regranted and stale-actor refusal;
changed selection versus preaccepted CAS conflict; insertion-growth failure after
actor staging; owner/action/independent stage-credit gates; and notice-capacity
failure followed by explicit cancellation and charged retry. The last case admits
three entries (anchor, unrelated changed cell and target), spends six world-stage
credits across two attempts, and nine selection cells including capture.
World and simulation independently reviewed all eight bodies. Simulation caught a
missing InventoryError import in this fixture source; the import is corrected.
No behavioral correction was required.

Read-only review also covers the two new actor-private counter/drop/debit bodies
and the two new editor-private counter/growth/drop bodies. These reach exhausted
counters without public setters and check candidate custody and unchanged source
metadata. Thus M31 adds twelve authored source bodies: eight connected plus four
private boundaries. No test, helper, geometry, filesystem scenario, provider,
callback, compiler, runtime, network or external research was executed by this team.
Compile-only results are owned and reported by the lead separately.

Map rebuilding may abort on allocator OOM during private staging; no recoverable
OOM or process-abort atomicity is claimed. Logical copy allowances are not a total
heap/CPU quota. Existing persistence remains independently committed actor/chunk
records with ordered partial receipts, never cross-record atomic durability.
Original item/state rules confer no vanilla registry mapping, authenticated player
authority, login activation or Java 26.3 gameplay parity. No imported game source,
data, dependencies or schema research is used in this milestone.
