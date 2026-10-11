# M34 occupancy queue world review

The world worker independently read the root-owned source draft and all six
fixture bodies, then reviewed the promoted formatted source and static size
assertions at `crates/ironleaf-integration/src/occupied_placement_queue.rs` and
the six fixtures at
`crates/ironleaf-integration/tests/occupied_placement_queue.rs`. No required
correction was found. This is source-only evidence; parent compile/publication
verification is separate. No compiler, helper, callback, fixture, filesystem
scenario or runtime executed by this reviewer.

The original queue independently bounds pending and per-dispatch requests at 256.
It reserves its pending storage fallibly, then reserves the actual result count
before any accepted request effect. Whole count/successor/request-credit/allocation
rejections preserve pending intents, actors, world, notices and work accounts.
An accepted dispatch charges all requests, retains original indices/full intents,
evaluates each against current actor/world state and clears the accepted queue.
Earlier successful joint commits are never rolled back by later per-request errors.

Each request creates a fresh M33 occupied proposal, so the second request captures
the aggregate actor revision and world step after the first commit. Capture and
apply independently spend occupancy credits. Bodies and shapes remain shared
immutable host policy throughout returned proposal lifetimes; missing live body
mapping never becomes implicit empty geometry. Each action refusal embeds its
complete private proposal inline in a pre-reserved result row. No error boxing or
other allocation is introduced after an earlier request's live commit. The scoped
large-enum allowance documents that custody reason. The final source's compile-time
assertions cap both inline attempt errors and result rows at 1024 bytes, checked
256-row result payload at 256 KiB and checked pending-intent payload at 32 KiB.
The conservative M33 fixed-object sum plus the two new inline values must stay
within 16 KiB. These constant checks introduce no runtime work or post-effect
failure; compiler evaluation is target-specific. They bound named value/element
payloads, not referenced allocations, allocator overreservation, compiler stack
temporaries, aggregate retained batches or a physical-memory/stack ceiling.

All six fixture bodies agree with the source: hard/zero limits and empty dispatch;
two actors capturing current state and committing serially; one missing live body
rejecting both requests; same actor's second stale expected revision; a second
apply exhausting occupancy slots while retaining the first commit and current
proposal for retry; and notice pressure returning proposal custody after queue
clear. Explicit empty bodies make pair charges zero while the physical two-slot
scan remains charged. Four success inspections require eight slot credits; six
credits permit the second capture but not its apply. The two target-query credits
in the same-actor case let it reach the intended revision rejection. Retry and
notice cancellation do not refresh captured expectations or undo prior commits.

This remains trusted-host original authority/geometry and returned-error in-memory
atomicity per joint action. It does not establish authenticated gameplay, vanilla
collision/item semantics, atomic dispatch batches or crash-safe cross-record
persistence. No external implementation or game data was read/imported.
