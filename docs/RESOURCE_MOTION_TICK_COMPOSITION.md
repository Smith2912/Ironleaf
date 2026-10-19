# Controlled resource and motion interval composition

Base: `2f180ad5487f1a098416c5de66b79a7d4e7c7737`, with the separately
reviewed placement projection correction already integrated. This is a separate
source repair; the approved3b live build and current generation4 save stay intact.

## Reproduction and scope

The independent public `controlled_release_acceptance` regression reproduced a
lost trusted interval: early STOP,14 trusted ticks, then an ordinary0.2-block
flat report at interval15. Delayed harvest published its complete resource plan
and returned before motion, leaving clock14/position unchanged. At interval16,
another ordinary0.2-block report was then validated as0.4 against the stale
stamp's ONE0.35-block walk allowance. Baseline/post-placement logs and failed
expected15/actual14 are retained by the independent qualification owner.

This establishes a deterministic integrated defect. Actual3b client logs lack
position/tick traces, so it does not prove the sole cause of every observed
rubberband or double-break. Corrected tool appearance was client-confirmed;
projection consistency and delayed mining/client prediction still need retest.

## Original bounded continuation

`GameplaySlice::tick()` remains the only source of a new interval. When a
successful delayed harvest, ground projection/pickup or deferred close publishes
output before motion, it retains exactly ONE next-tick token in `MotionIngress`.
It does not accumulate credit, advance physics, reset clocks or change speed.
Resource effects retain their original full preencoding and commit guards.

After every resource/bootstrap/health/transport output has drained,
`CandidateBootstrap::continue_tick()` delegates to the fallible
`GameplaySlice::continue_tick()`. The diagnostic connection services this before
dispatching a later peer input. Direct trusted-host callers must explicitly
drain and service the same continuation. The independent public test driver
uses this API without calling a second ordinary tick.

The continuation invokes the existing staged motion transaction against the
COMMITTED post-resource world. Its ACK/correction output is encoded before
motion commits; its queue starts empty, preserving resource output ordering.
Successful model clock advancement consumes the token exactly once. Calling
continue with no token changes nothing. Calling ordinary tick while a token is
owed resumes that same interval, without creating another. Backpressure refuses
before the continuation changes any motion. Packet TickEnd, report floods,
extra drains and ACKs cannot mint tokens or bypass ordinary speed/collision.

This deliberately composes TWO individually atomic transactions in one owned
interval. A committed resource action is not rolled back if later motion cannot
prepare: its preencoded output/custody remain legitimate, motion stays unchanged
and the token remains retryable. No fallible operation follows either transaction's
own commit that can erase its output plan. A policy correction may leave motion
owed; actual correction ACK is required, then the same token resumes. Invalid
actions and malformed/replayed packets retain their original refusal rules.

If the connection terminates during resource backpressure, existing terminal
handback retains actual world, inventory, wear, drop and clock. An unconsumed
token is transient intent, never a saved tick or a replay/refill on reconnect.
No persistence schema, authenticated admission, ledger profile, registry mapping,
world generation or native scheduler/resource limit changes are included.

## Evidence and limitations

New public regressions cover two legitimate distinct intervals, exact clock15/16,
harvest/wear/drop once, pending output, repeated continuation/drains, peer-report
overspeed refusal and terminal handback before continuation. Retained delayed
mining tests retain output preflight rollback, cancel/replay/airborne/correction
gates; only the old lost-clock expectations change after a FULL interval drain.
The actual framed diagnostic path exercises fragmented IO and scripted transport
failure with retained resource custody. Exact final commands/outcomes/source pins
and process identities belong in the component validation receipt.

Initial focused run7PASS/2FAIL was retained: hand harvest and deferred-close
assertions still expected clocks6/4 after a now-completed interval; corrected to
7/5 without changing item/world/refusal assertions. Focused rerun9/9 passed.
Initial broader host run141PASS/3FAIL/1ignored exposed direct helper consumers
that drained resource packets without servicing the new explicit continuation;
their test-driver adoption must be reviewed before final qualification.

After the explicit direct-caller helper adopted drain/continue/drain, the same
broader suite reached143PASS/1FAIL/1ignored. The remaining v3 reconnect/mining
test is intentionally retained RED: an earlier drop becomes available during
the next attempt, legitimate pickup changes the actor's inventory revision,
and unchanged held-tool/world/target mining then fails RevisionMismatch. The
corrected cadence exposes this preexisting proof coupling. Do not hide it by
restarting the test attempt, ignoring actor revisions or skipping pickups.
It needs a separately reviewed, pickup-specific staged proof transition.
This clock component is therefore reviewable but BLOCKED for full integration
acceptance until that separate repair passes. The actual client cause remains
unproved; this is a deterministic original model reproduction.

The final added flat-motion test exercises16 distinct walk intervals and16
sprint intervals with unchanged0.35/0.45 limits, plus refusal of0.5-block travel.
New public tests3/3 passed after correcting a test-only use of private
trusted_sprint: the fixture now restores explicit trusted sprint controls via the
existing public motion snapshot, without widening API visibility.

The finite mining ACK facts explicitly describe sequence ACK as receipt before
eventual delayed destruction. This repair does not delay or suppress those ACKs.
No foreign implementation body, game archive, generated registry or asset was
read/imported for this original Rust repair. Existing notices/exposure remain.
No client, listener, game/JVM/reference runtime or live save/deployment was used.
The final native client walk/sprint, mining, placement and reconnect checklist
remains the integration owner's acceptance gate.
