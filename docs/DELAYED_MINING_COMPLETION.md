# Controlled delayed mining completion

This milestone follows the controlled resource-client yard in ba5a91d8. That
candidate is preserved for later human Minecraft26.3 testing. Further source
changes belong to the isolated codex/delayed-mining-finish-20261019 branch until
their own checks and publication gates are satisfied.

## Behavior and original authority

A client can send one matching finish before the configured immediate stop
threshold. Previously the host acknowledged that request, consumed its sequence,
and corrected the block, but scheduled no completion. A replay stayed stale.

The original MiningProgress owner now optionally retains one validated pending
finish. Accepting it commits only its receipt and pending custody. The original
start tick, selected slot, held stack/wear, actor and world revisions, target and
profile remain bound. No time, block, wear, drop or inventory effect is granted.
Legacy MiningTiming::new policies remain refusal-only; delayed behavior requires
the explicit with_delayed_completion policy.

Only a trusted tick at the separately configured full-progress boundary can
prepare the pending harvest. It uses the existing prepared world/tool/ground/menu/
resource/motion transaction and complete preencoded harvest packet plan. Internal
completion consumes no new client sequence and creates no receipt. Replays and
newer receipts cannot retarget, postpone or multiply the pending effect.

The controlled yard retains immediate stop admission at139 hand/10 matching-tool
elapsed intervals. An earlier matching finish waits until199/14 elapsed intervals
from the original start. These full deadlines are explicit original elapsed-time
policy, not a qualified reproduction of the reference delayed-counter behavior.
No finish packet means no automatic harvest.

Accepted cancellation, selection changes, a committed replacement start and
existing world/airborne invalidation clear pending custody. Completion rechecks
the original actor/world/tool/target binding and current fractional reach. This
preserves the original strict policy even where the inspected reference differs.
No security, authentication, allowlist, action budget or source ledger check is
relaxed to keep a client connected or finish a block.

Queued output and pending correction/loading acknowledgment grant no time.
Publication-only ticks do not add a physics interval. Deferred inventory close
retains priority after correction ACK; a failed close cannot leak a pending
harvest. All fallible encoding, counter and capacity work precedes effect commit.
A failed preflight preserves pending custody for retry. A later actual transport
failure preserves the coherent committed world/tool/drop record. Pending mining
intent is connection-local and is never restored across reconnect.

## Finite reference provenance and limits

The source-local fact relay mining-delayed-finish-facts-70d65961.json remains
outside the product. Its SHA256 is
96c2aef35fecd53601cead1c0ec98137c3df80290b3f54ef3382093f00e88b80.
It records15 finite facts from three files verified against private reference pin
70d6596173e53d4191e0b815ccc6f1af45bda098, Minecraft26.3/protocol777.
One read-only specialist inspected those reference bodies. ROOT authored the
original implementation from the bounded relayed requirements and existing
original owners; no reference implementation body or dataset was imported.

The relay distinguishes a below0.7 matching stop that arms delayed destruction,
a later1.0 completion threshold, and receipt ACK independent of completion. It
also records a discrepancy: the inspected delayed call supplies a saved start
counter where its helper treats the argument as an inclusive sample count. Its
exact elapsed delayed deadline has not been runtime-qualified. The source-local
abort/new-start/selection and environmental observations do not override the
original stricter custody/cancellation requirements.

No JVM, reference server, game client or account was executed for these facts.
No exact vanilla delayed timing, general tool/effect semantics, moving-item
physics or world-generation parity follows from this milestone.

## Evidence boundaries

Fourteen bounded integration tests cover immediate versus delayed deadlines,
receipt/ACK separation through i32::MAX, replay/newer receipts, discarded guards,
cancel/selection/replacement, actor/tool/world/target/clock mismatches, stale
intents, ground limits, wear/drop accounting and preflight rollback.

Nine controller sequences use actual original gameplay/inventory codecs and
shared harvest output construction. They cover once-only tool harvest, hand
destruction without drops, output/counter/backpressure failure, cancellation,
correction ACK/deferred-close ordering, airborne cancellation, final tool use
and v3 physical restore without intent.

Two complete framed transport simulations start at the trusted post-login
boundary, exercise fragmented configuration/loading/ACK, one early stop, the
actual dedicated yard policy, full completion, drop/pickup, placement and borrowed
restore. A scripted write failure after a tick harvest retains committed custody.
These are simulated transports, not real authentication or Minecraft-client
playtests. Full immutable workspace/feature/lint/build checks and final independent
review must be recorded separately before qualification or publication claims.
