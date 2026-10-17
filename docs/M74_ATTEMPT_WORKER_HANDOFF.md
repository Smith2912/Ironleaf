# M74 contained attempt-worker source handoff

New isolated std-only scratch/attempt-worker-candidate is a diagnostic prototype.
Production startup, crates, Cargo graph, main, Railway and admission remain unchanged.
No native initialization/HTTP/game/account/reference execution occurred here.
The M72 external qualification receipt is separately pinned in
M74_PINNED_M72_QUALIFICATION_RELAY.md; M70 native receipts keep their original pin.

## Local evidence and blocker

Rust/Cargo1.99.0 with two compiler jobs/incremental disabled passed offline locked
fmt/check/all-target no-run linking/Clippy and eight private mock tests. Dummy bin
was linked; its body was not executed. Mocks are original bounded fixtures with
three-second gate fallbacks; no public successful auth evidence factory exists.

Installed bwrap0.12.0 (Debian0.12.0-1~deb13u1), prlimit util-linux2.41.5,
Linux x86_64, uid/gid1000, CapEff0, NoNewPrivs1, Seccomp2. The existing cgroup2
mount is read-only. A cleared-env strict bwrap probe with private user/PID/net/IPC/UTS
namespaces and original /usr/bin/true refused exit1:
`bwrap: setting up uid map: Read-only file system`.
No payload ran. No software/security/network setting change, Docker fallback,
capability relaxation or alternate transport was attempted. Setup must provide
qualified containment support before positive OS tests; installation is not proof.

## Process contract and qualification prerequisites

Capacity is charged before launch and never released merely because a timeout
fired or direct child exited. Awaited reap, readiness-reader join and empty
namespace verification precede release. Unknown namespace, unreadable/disappearing
proc records, kill/reap/verification failure or lost ownership permanently poison
this process's domain and retain the slot. New pools share four slots and the same
permanent shutdown/poison latch. No arbitrary PID/Child signaling/adoption exists.

The supervisor's absolute maximum12s is a cooperative termination trigger.
Synchronous validation, spawn, proc reads, writes, kill, wait and join can block;
the watcher begins after spawn. The last pre-GO expiry check can race expiry or
cancel before write. This candidate alone cannot prove completed lifetime<=12s.
An independent watchdog/capacity domain must exist BEFORE launcher/native/keygen,
kill the entire worker/helpers on expiry, await every reap and verify emptiness.
Failure holds capacity and refuses further work; killing only the supervisor is
insufficient. No borrowed/shared production process may host the attempt.
After an initial kill failure, real `Contained::Drop` may retry kill/wait and join
the reader while a surviving child holds stdout open. This conservative custody
fallback may remain blocked until independent watchdog cleanup. Private mocks'
single-call failure completion is not real failed-kill completion evidence.

Require protected immutable original executable, bwrap/prlimit/runtime/loader
hashes and no ambient loader injection or non-CLOEXEC handles; exclusive SIGCHLD/
child ownership; strict user/PID/net/mount capabilities and nested-userns disable;
independently bounded dedicated process/UID/cgroup memory/PID/CPU domain with
outer observer. prlimit AS256MiB/CPU5:6/nofile64 are per-process; nproc32 is real-UID,
not aggregate attempt enforcement. Scratch tmpfs8MiB, core0 and fsize128KiB are fixed. The separate sandbox
root tmpfs is writable and is not covered by the8MiB scratch cap; readonly runtime
binds do not make the sandbox root readonly. Inspect every writable mount,
including private dev/proc, and enforce aggregate writable storage/memory externally.
No setup/security changes are authorized by this handoff.

## Exact positive receiver matrix (pending)

Use a fresh dedicated controller per case (shutdown/poison cannot reset), a
protected linked original dummy, bounded owned roots and an independent observer/
watchdog already active before start. Record executable/tool/runtime hashes,
namespace IDs, PID ownership, mappings, limits, elapsed times and final empty
resource domain; export no secret or body payload. Every case must finish awaited
reap and helper/thread/FD/tmpfs cleanup before capacity release.

1. ImmediateExit: expected Exit/code0, no helpers or scratch residue.
2. Crash: expected Crash/nonzero or signal; observe PID1 abort behavior, no core.
3. Wait: absolute12s deadline with no refresh; Deadline after whole-worker kill
   and awaited reap. Separately observe completed lifetime, never infer it from
   kill-trigger timestamp.
4. IgnoreTerm: test external SIGTERM against PID1 default disposition while
   ownership is live, then supervisor SIGKILL/reap. No installed signal handler
   or SIGTERM injection was tested here.
5. BlockedDescendant: prove spawned helper, blocked thread,16 descriptors and
   private scratch files exist, then deadline/cancel kills and reaps all. This
   is a resolver surrogate, not actual libc DNS/NSS qualification.
6. Cancel during readiness and after GO; owner drop; controlled pool shutdown;
   abrupt controller death both before bootstrap registration and after GO.
   Independent observer must prove parent-death cleanup, including startup races.
7. Four live attempts/fifth refusal before launch; hold capacity through kill,
   direct wait and empty verification; fresh-process failure cases for unsupported
   namespace, malformed/missing receipt and unreadable proc; permanent poison
   prevents new pools from accepting. Qualify actual launch/thread/kill/reap faults
   only using closed original fixtures, never borrowed PID or production handles.

Keep failed receipts. The current source contains no process-matrix driver and
no positive OS-case receipt. Tests of public process-global reuse, real process
startup/kill/cleanup or actual thread-spawn failure are still pending.

## Closed combined fixture plan (pending)

Before any native/HTTP runtime, reviewers must qualify exact new pin and a fresh
combined executable's rustls/AWS-LC features, symbols, mappings, loader behavior,
absence of OpenSSL interposition/earlier native initialization. M70 plus M72
receipts alone do not establish this. Native owner/future stays single-threaded
and !Send/!Sync; guard/capacity/watchdog precede NativeLogin/keygen.

Use only synthetic sessions and a closed receiver-controlled HTTPS fixture.
Configure fixed service hostname mapping and temporary qualified CA externally
before process/client initialization, preserving exact hostname/path/query and
normal TLS verification. The default backend unshares networking with no network
access; outer loopback is not inherited. A fixture peer must be in the same private
network namespace, or a separately reviewed dedicated contained network profile
must be explicitly qualified. No public routing/trust override or evidence minting
seam was added. No live service request may substitute for the missing fixture.
All successful candidates still refuse admission with QualificationIncomplete.

## M75 correction to M74 failure policy

M74 kept the fatal latch after every kill error but could release the slot if a
subsequent poll reaped a concurrent natural exit and verified emptiness. M75
chooses the stricter policy: EVERY kill error permanently retains the charged slot,
even after verified reap, and the added ninth private race test checks that a
second pool sharing the domain refuses before launch. This is no positive OS
failed-kill or completed cleanup evidence. The M74 eight-test receipt remains
historical; the M75 nine-test receipt covers the corrected source.
