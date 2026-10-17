# Original attempt-worker diagnostic (M74)

Std-only isolated candidate, excluded from production. Unsafe is forbidden and
publication disabled. No native/HTTP authentication, secrets, service requests or
admission grant. `WorkerPool::start` accepts an original immutable dummy executable,
one fixed `DummyMode`, and a future absolute `Instant` at most twelve seconds away.
Four slots are shared by all pools in the loaded crate/process. Shutdown/drop or
containment poison is permanent across subsequently created pools; no reset or
borrowed Child/PID adoption exists.

A charged slot precedes launch. The supervisor checks the same deadline, cancellation
and shutdown at intervals at most 25ms while cooperative OS calls complete, with
512 polls maximum. Successful custody release requires owned-child reap, joined
readiness reader and verified empty PID namespace. Failed/unknown termination,
reap, ownership or verification poisons the domain and quarantines capacity.
A new pool cannot bypass that latch. Drop and controlled parent shutdown await
supervisor cleanup. Abrupt parent death is a separate unqualified process case.

The strict Linux x86_64 GNU backend runs fixed prlimit/bwrap with cleared environment,
private user/PID/network/IPC/UTS namespaces, disabled nested user namespaces, dropped
capabilities, parent-death handling, read-only runtime mounts, private proc/dev and
8MiB scratch tmpfs. The separate sandbox root tmpfs remains writable and is
not bounded by that scratch cap. Private dev/proc mounts also need independent
writable-mount inspection. There is no weaker backend or network/settings fallback.
The dummy reports a bounded namespace receipt and waits for one fixed GO byte.
The parent validates namespace ownership against its own Child before GO and
rechecks expiry immediately before the write. Cancellation can race that check;
OS calls/write may block. Readiness channel polling is nonblocking, not every
operation in `arm`. This is **not a completed twelve-second lifetime guarantee**.
An independent watchdog must start before launcher/native initialization and
bound the whole contained domain, await reap, and verify no remaining helpers.
After an initial kill failure, real `Contained::Drop` may retry kill/wait and join
the reader while a surviving child keeps stdout open. That fallback can remain
blocked until independent watchdog cleanup. Mock single-call failure completion
is not proof of real failed-kill cleanup completion; custody and capacity stay held.

Limits are 256MiB address space per process, CPU soft5/hard6 seconds per process,
core0, file size128KiB, descriptors64 per process, and real-UID tasks32. These are
not aggregate attempt memory/CPU/PID limits. A qualified dedicated resource domain
with independent enforcement, immutable executable/runtime/tool/loader hashes,
no inherited non-CLOEXEC descriptors, exclusive child-reap ownership, readable
proc metadata and namespace/cgroup support are deployment prerequisites.
No atomic executable hash/TOCTOU qualification is implemented here. The 8MiB
scratch cap is not a total writable-storage limit; inspect every mount and bound
aggregate writable memory/storage in the outer resource domain.

Original dummy modes: exit, abort, wait, PID1 default-signal stall (`IgnoreTerm`),
and blocked thread plus unreaped descendant/16 open scratch files. `IgnoreTerm`
installs no signal handler; it is not SIGTERM-injection evidence. Termination uses
owned Child SIGKILL. Namespace death/helper propagation must be independently
observed before treating it as whole-worker cleanup.

Source checks passed with Rust/Cargo1.99.0: fmt, offline locked all-target check,
no-run Rust linking, Clippy warnings denied, nine private lifecycle mock
tests after the M75 correction.
The mocks cover exit/crash, deadline/cancel/drop/controlled shutdown, pending
readiness, four-slot refusal/recovery, staged terminate/reap/verify retention,
cleanup poison/quarantine, arm/poll/launch errors, closure-owned guard
drop, and failed-kill/natural-exit race quarantine.
They neither launch OS workers nor qualify actual thread-spawn failure, public
process-global pool behavior, namespace isolation or native/HTTP execution.
Actual local bwrap probe refused: `setting up uid map: Read-only file system`.
See ../../docs/M74_ATTEMPT_WORKER_HANDOFF.md for exact receiver gates.

M75 correction: a kill error always retains its charged slot, including a later
verified natural exit. The fatal latch remains permanent. M74 had released that
slot after subsequent verified reap despite retaining the fatal latch; the ninth
mock explicitly covers this race. No OS failure-completion evidence is implied.
