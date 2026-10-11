# M37 collision-motion queue review

Read-only review of `crates/ironleaf-integration/src/collision_motion_queue.rs`
and eight independent connected bodies in
`crates/ironleaf-integration/tests/collision_motion_queue.rs` found no required
correction. The two private source bodies also preserve pending custody at
sequence/request refusal and reserved capacity through cancellation.

Whole admission checks count, checked sequence, all five incoming pool caps,
request credits and actual row allocation before effects. Accepted serial rows
use one ledger and capture current actors after earlier commits; exact expected
revisions are never rebased. The fixtures cover later collision against an
earlier committed position (entry infimum 1/2), stale revisions, three independent
late work failures with returned action custody/retry, every incoming pool cap,
revocation and accepted zero displacement. Earlier successes survive later row
failure; cancellation returns intent custody without changing either owner.

The inline error allowance avoids boxing a failed private proposal after prior
commits. Named static row/error and pending product assertions bound logical
payload sizes, not complete heap use, allocator overhead or CPU execution.

Root and world independently read the entire eight-body fixture file with no
required correction. This team authored and reviewed source only: no helper,
geometry, filesystem scenario, callback, provider, test, compiler, runtime,
network or git was executed. Parent compile-only results are separate evidence.
Original geometry/authority policies add no Minecraft movement, authentication,
protocol activation or cross-record persistence atomicity claim.
