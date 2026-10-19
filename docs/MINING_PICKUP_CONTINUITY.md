# Accounted pickup preserves an unchanged mining tool proof

Base: `5405240195ea51434280b2566b79523c1134fd09` includes the independently
reviewed placement correction, offline crafting core, trusted-motion continuation
and the qualification owner's consecutive-mining regression. This is a separate
original source repair. Frozen component branches, live3b and generation4 remain
untouched; no deployment, save change or native client execution is included.

## Reproduction

The independent public host test uses the actual controlled profile's10-interval
tool finish and10-interval pickup delay. Mine A and finish at10, start B at10,
then run trusted intervals11..21. A's legitimate pickup credits the player's
inventory during B's attempt. The prior finish then refuses B because the actor
inventory revision changed, although the selected tool, wear, position, target
and world are unchanged. The existing v3 reopen/mining fixture independently
exposed the same coupling after motion stopped losing resource intervals.

The source defect is reproducible without a client. It could contribute to
double-breaking; historical live packet/position/timing evidence does not prove
that it caused the particular3b report. Real-client retesting remains necessary.

## Typed transaction contract

The old `prepare_resource_pickup` remains unchanged. The controlled host's actual
entity-pickup path now uses `prepare_resource_pickup_with_mining`. Before pickup
staging, a PRIVATE witness can be captured only by the unchanged complete
`MiningProgress::checked_attempt` checks against the actual actor/world/ground.
An absent, foreign, cancelled or stale attempt produces no witness.

The ordinary accounted pickup then stages its existing inventory/ground/menu/
ledger guards. A private rebase guard accepts that actual typed
`PreparedAccountedPickup`, verifies its actor handle and derived revision exactly
old+1, and verifies the candidate selected held stack including count and wear.
It also verifies the unchanged complete active attempt, profile, selection,
pending finish, sequence high-water and pending ACK. No caller supplies a new
revision, new START, replacement deadline or permission to ignore a mismatch.

Only qualifying material pickup may rebase. Other legitimate pickup, including
a worn tool, still succeeds under existing custody rules with NO proof refresh.
A material pickup that changes the held stack count similarly leaves the attempt
stale. Existing invalidations from cursor/inventory, selection, changed world,
foreign actor, movement or held-stack changes remain in force.

The returned prepared owner holds BOTH the actual pickup and optional proof
guard until complete output admission. Its infallible commit pairs inventory,
ground, menu, ledger, action charge and exactly these two proof-field changes:
`MiningProgress.active.custody.actor_revision` and
`ActionSequence.attempt.actor_revision`. Started/ready/completion times, selected
slot, held item/count/wear, target/world, pending finish, sequence and ACK stay
unchanged. Discard/output-preencoding refusal publishes neither pickup nor rebase.
Actual transport failure after commit retains both in terminal handback.

## Regression evidence and review

The unchanged independent public host suite passed all5 tests on the first
implementation: consecutive mining, clock15/16,24 placement/projection/reopen
combinations, malformed/replay/output refusal, and unavailable neighbor refusal.
Its Cargo process40984 and actual exit0/stopped record are retained outside this
worktree in `mining-pickup-public-first-20261019.*`.

Original new guard tests passed5/5 after independent review identified a WIP
eligibility bug: non-material tool pickup initially entered a hard refusal branch.
It now takes the explicit non-rebasing fallback. Tests cover an actual collected
worn tool with a still-stale hand/material attempt, plus material positives,
original normal/delayed deadlines and sequence/ACK custody, guard discard,
repeated pickup, exact one harvest/wear, full inventory, unavailable pickup delay,
unrelated cursor mutation, changed held count, foreign actor, selection/cancel
and changed world. Initial4-test and final5-test outputs remain preserved.

The first broader host run reached143PASS/1FAIL/1ignored: mining B now succeeds,
but the old v3 fixture still expected two ground drops even though A was actually
collected during B. Its follow-up assertion must retain exact B id/position/count,
inventory +1, wear/world and budget checks; a changed item total alone is not
acceptable evidence. Final reviewed exact-commit results belong in the component
receipt, including source hashes, command outcomes, owned PIDs and stopped state.

The specifically allocated fixture update now asserts remaining drop B id2 at
the exact second target, resource23/count1, carried inventory total exactly+1,
wear5, actual world removal and unchanged material budget. The broader host
library rerun passes144/0/1ignored with no extra START, skipped pickup or looser
proof. The original143/1/1 output remains in the evidence directory.

The next coherent three-package run exposed one additional old clock assertion
in the framed offhand/item lifecycle fixture: both drops were explicitly eligible
at clock61, one was correctly collected, and motion correctly reached62 while
the assertion still required61. Only the old output-only comment and the two
clock assertions were allocated for adoption to61+1/61+2. Eligibility, one-drop/
zero-drop progression, exact stack/tool/cursor custody, item total9, ledger791
and resume projection checks remain unchanged. Its105PASS/1FAIL log is retained;
the reopened-process exit-code observation was NULL and is explicitly unverified,
not represented as a captured exit101.

An added actual host output-limit regression forces pickup response preencoding
to fail while an unchanged-tool attempt is active. It compares complete world,
inventory, ground, menu, ledger, motion, both proof/sequence witnesses and timing,
then retries the same pickup once and finishes the ORIGINAL attempt without a
new START. The focused case passes; repeated finish remains refused. The guard
matrix also explicitly crosses an actor cell through legitimate motion before
pickup and proves that this invalidated proof is not refreshed.

No other server implementation, foreign body, generated registry, game asset,
reference/JVM/game/client runtime or external dataset was used for this original
Rust repair. Existing license/attribution/exposure records remain intact. No
authentication, speed/collision, ACK admission, save schema/profile, source budget,
terrain generation or native scheduler changes are included. Native crafting,
full survival wire/menu/disk integration and client acceptance remain open.
