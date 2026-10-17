# M91 bounded closed startup-failure plan — UNRUN

This plan requests no execution. It defines the later approval boundary for the
exact reviewed M91 package and protected image. All identities, TLS peers, UUIDs,
worlds, controller roots, container names and receipts must be fresh synthetic
fixtures. No live account, Mojang request, public listener, retained world, Railway
resource, Docker setting change or host security change is permitted.

## Fixed ceilings and custody

- One controller capacity slot and one container per case; no parallel cases.
- Outer controller service: 256 MiB memory, 64 PIDs, one CPU, nofile at most 128,
  core zero, no effective/permitted/inherited/ambient capabilities and
  no-new-privileges. The watchdog observes these before image inspection/create.
- Capacity is held before create and through attach, kill/wait/remove and verified
  absence. Any unknown cleanup stops the whole matrix and permanently quarantines
  the slot pending separate operator investigation.
- Product: 10-second auth, 30-second whole diagnostic, 64 updates per direction,
  256 KiB per direction, 4096-byte update and no compression.
- Inner supervisor: absolute 35 seconds from worker spawn.
- Outer watchdog: absolute 45 seconds from capacity-held/pre-create state.
- Each Docker CLI child: five seconds and 64 KiB per stdout/stderr stream.
- Cleanup after the outer trigger: separately bounded to 15 seconds; this is not an
  extension of product runtime and cannot turn a late product result into success.
- Container: 512 MiB memory, swap total 512 MiB, 32 PIDs, one CPU, `nofile=128`,
  core zero, shm 8 MiB, `/tmp` 16 MiB, disposable world tmpfs 64 MiB.
- Root read-only; both tmpfs mounts `nosuid,nodev,noexec`; all capabilities absent;
  no-new-privileges and reviewed seccomp; private IPC/cgroup namespaces; network
  none; no ports, bind mounts, image volumes, devices, persistent log driver,
  secrets, loader/proxy variables or restart.

Every case records exact source/tree, package-provenance hash, image ID, extracted
host/supervisor hashes, controller hash, Docker client/daemon versions, effective
inspect fields, cgroup files, mountinfo, process/session ownership, timestamps,
bounded command output hashes, terminal status, kill/wait/remove results, both
absence observations and capacity state. Never retain private keys, UUID values,
decoded secrets, environment dumps, world contents or credentials.

## Required sealed fixtures before execution approval

Source/build review must first seal two test-only packages which are not production
authority: (1) a bounded Docker-command fault proxy able to return exact success,
failure, timeout, truncated create-ID and daemon-loss states while recording calls;
and (2) a synthetic PID1/worker pair able to emit absent, malformed, early,
mismatched, lost and correct nonce control sequences, finite descendants, file
descriptors and output. Their images must have distinct `artifact-kind=fixture`
labels and the production controller must reject them. A separately compiled test
driver may accept only their exact reviewed hashes. No test hook, fixture feature or
alternate entrypoint may enter the protected product image or production controller.

## Matrix

### A. Pre-create and capacity refusal

1. Wrong image ID, package label, product pin, guard manifest, entrypoint, command,
   environment, user or workdir: refuse before capacity/create.
2. Existing capacity slot: refuse before any Docker operation; never auto-adopt or
   delete it.
3. Missing/writable Docker or hashing tool, nonempty Docker config, wrong controller
   path, root controller identity or non-session-leader watchdog: refuse pre-create.
4. Create definite failure before daemon acceptance: retain an exact failure receipt;
   release only when the sealed proxy proves no domain was created.
5. Truncated/lost create response or daemon timeout: quarantine capacity, do not
   discover or remove by guessed name/label, and stop the matrix.

### B. Effective containment refusal

6. Individually weaken memory, swap, PID, CPU, nofile, core, shm, root-readonly,
   either tmpfs size/options, capabilities, no-new-privileges, cgroup mode,
   network, port, mount, device, restart, user, environment, command or entrypoint.
   The production controller must refuse before start and clean only its exact
   create-response ID. Default seccomp is qualified separately as an exact daemon
   prerequisite and by the inner pre-effect observation because the stopped
   container inspection does not prove application of the daemon default.
7. Replace either stopped-container binary while keeping labels: extracted hash
   mismatch refuses start and performs exact cleanup.
8. Make extraction a symlink, empty, over 128 MiB, unreadable or command-timeout:
   refuse start; ambiguity quarantines.

### C. Outer custody with synthetic fixture package

9. Synthetic exit zero and nonzero, abort, stall, blocked thread, 31 descendants,
   128 open files and bounded output: attach remains owned; outer trigger kills the
   whole domain when needed; wait/remove/absence precede capacity release.
10. Front-end death before and after create/start: the independent `setsid` watchdog
    continues, cleans and records; killing the watchdog itself retains quarantine
    and stops the matrix for operator inspection.
11. Docker CLI attach disconnect while the domain lives: inspect/kill/wait/remove;
    never treat CLI exit as container cleanup.
12. Kill, wait, remove, filtered-list, exact-inspect and receipt-write failures one
    at a time: no capacity release; repeated launch refuses the retained slot.
13. Four serial clean attempts followed by one deliberately retained quarantine:
    the fifth is refused. There is no four-slot claim; this checks serial reuse and
    quarantine, not concurrency.

### D. Guard protocol and exact product package

14. Sealed synthetic child/supervisor cases: absent ARM, malformed/oversize ARM,
    wrong manifest, zero/wrong/replayed nonce, early ACK, EOF after ARM, malformed
    FINISH, lost ACK and deadline. Each must terminate and be reaped; no normal
    completion or capacity release precedes proven domain absence.
15. Correct nonce-bound ARM/FINISH/ACK synthetic case: FINISH is flushed before ACK,
    ACK occurs while inner custody remains live, then child and PID1 exit and outer
    cleanup completes.
16. Exact product image with network none and no peer: use a fresh synthetic UUID and
    disposable tmpfs. Expect only the reviewed bounded no-client/runtime-failure or
    timeout path. Record whether the guarded worker rejects any observed containment
    mismatch before effects. This is not an auth, join or gameplay success case.
17. Exact product image with each observable containment field weakened in a sealed
    negative image/driver: the worker must refuse before world/native/listener effects;
    outer cleanup must still complete. Any field that cannot be changed without a
    host security mutation remains UNRUN rather than weakened by another method.

## Case success and matrix stop conditions

A case passes only when its exact expected refusal/terminal state occurs, every
owned process and Docker CLI child is reaped, the exact container is absent by both
checks, extracted files are removed, the cleanup receipt is durable and the slot is
released exactly once. Expected quarantine cases pass their failure assertion only;
they intentionally stop the matrix and require a new disposable controller root for
later cases after independent review of the retained evidence. They never count as
clean reusable-capacity passes.

Stop immediately on an unexpected listener, network namespace other than none,
native/account request, private data, resource overage, unknown process/container,
daemon ambiguity, receipt mismatch, missing reap, surviving domain, cleanup beyond
15 seconds, capacity reuse before absence, source/image/hash drift or any need to
change daemon/host security. Preserve evidence without retrying the same slot.

Passing this matrix would qualify only its exact package/image/host/daemon pins for
closed startup custody. It would not authorize a client. A bounded user playtest
still requires the source, runtime and launch prerequisites listed in the M91
handoff, followed by a new explicit user execution approval.
