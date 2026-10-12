# Original absolute attempt budget

Isolated safe library, publication disabled. Uses exact Tokio1.53.2 already in the reviewed dependency graph; no resolver/build/runtime evidence is claimed by the author. Root supplies the lock and bounded validation. No network, native calls, threads or spawned tasks occur here. Production source and lints remain unchanged.

The reviewed registry pin is Tokio1.53.2, checksum `e95f91fcc7a621e8b030f6aa23c71fe9838ae2fb4d8118b75602a328f5144044`, licensed MIT. This pin/provenance is not a new download or execution receipt. Public API references: [watch](https://docs.rs/tokio/1.53.2/tokio/sync/watch/index.html), [send_replace](https://docs.rs/tokio/1.53.2/tokio/sync/watch/struct.Sender.html#method.send_replace), [borrow_and_update and changed](https://docs.rs/tokio/1.53.2/tokio/sync/watch/struct.Receiver.html), [sleep_until](https://docs.rs/tokio/1.53.2/tokio/time/fn.sleep_until.html), and [paused time/advance](https://docs.rs/tokio/1.53.2/tokio/time/fn.advance.html). Only the pinned local API declarations/docs were consulted; no third-party implementation was copied.

`Cancellation` clones share one persistent monotonic watch value. `cancel()` uses `send_replace(true)` even without subscribers; no reset exists. Each supervised future subscribes, checks/marks the current value and registers `changed` before polling work. Cancellation before subscription or between subscription, observation and registration is retained; cancellation wakes all registered subscribers. Repeated cancellation remains cancelled.

`AttemptBudget::new(std::time::Instant, Cancellation)` accepts a future absolute deadline at most ten seconds from entry. Clones preserve exactly that deadline and cancellation. `check`, `remaining` and supervised operations never refresh it. Cancellation has priority over expiry. `supervise` owns its work future, checks before polling and after Ready, and polls a Tokio sleep at the same absolute deadline. Admitted supervision requires a Tokio runtime with its time driver enabled. No runtime is needed for constructor/check/remaining or pre-refused supervision. An elapsed timer also refuses before work in paused-time fixtures; actual `check`/`remaining` use std monotonic time, which Tokio test-time advancement does not change.

Return or dropping the outer future drops owned work. This is cooperative: synchronous work inside a poll is not interrupted, and started detached DNS/NSS/native operations may outlive the future. A ready output, copied deadline or successful check carries no lasting freshness/authorization. No immediate timer cleanup of separately retained bodies, process memory/worker bound or physical network cancellation follows. Callers must retain the same budget in returned owners and check access; transport must propagate remaining duration into library request limits as well as supervise waits.

Seven original fixtures cover constructor limits/clone/remaining, cancellation and expiry pre-refusal with zero work polls, registered pending work wake/drop, cancellation during pending/ready work polls, multiple waiters and late subscribers, paused-time send/read sharing one100ms deadline (advance60ms, then the remaining duration to that same preserved absolute deadline plus1ms, observing a timer wake before manual repoll), and dropping pending supervision. The remaining-duration calculation avoids drift between the runtime's initially paused time and the later std deadline construction; it does not reset the budget. Private expiry injection uses no public reset API. These are original mock future tests, not HTTP/native/DNS qualification. The subscription registration race follows pinned Tokio watch API semantics; no cross-thread schedule enumeration or wake latency claim follows.

M80 adds a separate SessionBudget with an absolute<=30-second guard and consuming
AttemptBudget::into_session move. The original cancellation and auth deadline are
checked before transfer; callers of the actual bounded path take the whole deadline
only from the plan installed before authentication. No duration refresh is implied.
A sealed BudgetClock permits only these two budget types. Four new original tests
and a fake-clock compile-fail fixture cover cancellation, expiry, consuming transfer
and whole-session limits. No tasks/network/native work are introduced by these
primitives. [M80 source handoff](../../docs/M80_BOUNDED_SESSION_SOURCE_HANDOFF.md)
records the sealed actual completion required separately.
