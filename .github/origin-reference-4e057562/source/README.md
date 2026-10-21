# Origin capture worker source preparation

This packet is original, source-only capture preparation. `run_worker.py` is the
explicit candidate entry; the existing capture owner must review and admit the
complete frozen worker before invoking it. No archive, JAR, Docker command or
JVM has been fetched or executed by these sources.

The actual V3 installed-Java ancestry refusal is preserved. This source neither
reads that path nor changes its modes. It uses a separately downloaded official
Java25 JRE under an already-owned, empty0700 root with safe ancestry. Official
release metadata selected25.0.4.1+1,61718288 bytes and SHA256
`1731a34baadec5479258ea0202e4d5d865d2efeee60cb0c7d7eb056fe96ca219`.
The selected official Mojang JAR remains62294556 bytes and SHA256
`d052f14d7a173734fba553711e5b570162e2f2a313267ee31a21b975a679be64`.

The source enforces exact file bytes/hashes, bounded official redirects, no
environment proxy/authentication, exclusive creation, Linux owner/mode checks,
one shared absolute deadline, bounded two-pass TAR parsing and no tar extraction
API. It rejects extended headers, hard links, devices, absent parents, link chains
and escaping links. Such a refusal is evidence, not permission to relax a guard.
It permits only internal symlinks to declared ordinary files/directories, created
after ordinary files. File contents are hashed in both passes. Failure preserves
partial files; no cleanup/retry/repair is implicit.

Proposed512MiB partition: archive64, runtime192, MojangJAR64, world/bundler112,
native/tmp16, container export16, host TAR16, run log8, control8, reserve16.
All copies count. Runtime declared payload is capped188MiB with a192MiB allocated
tree check. Actual archive layout/expanded size, a safe worker root and external
quota enforcement remain unproved. The host must provide real storage limits;
post-write allocated-byte checks alone do not establish a hard peak guarantee.
Archive retention still occupies its64MiB slot. No reserve reuse is claimed.

The worker uses one original empty TAR image, whose exact DiffID, labels, ID and
bounded actual Size must pass inspection. It pulls no image. Host Python uses one
fully inventoried root-owned standard-library directory mounted read-only and
finite individually qualified executable/OS-library file binds. Both containers
verify their actual destination identities, complete library-tree membership and
read-only mount view. Official JRE inventory is rechecked before/after Java.

One original300s clock includes a single absolute60s host-collection phase.
Python inspection, artifact streaming, JRE-library augmentation and post-bind
bookends share its ledger and cutoff. Stage/capture overlap sums to2CPU/2304MiB/
64PIDs. Capture retains its1792MiB memory cap after the helper exits;512MiB stays
reserved for possible retained charges in the offline stage memory cgroup. Read-only
mounts do not establish charge transfer. The artifact helper must exit, be reaped,
removed and proved absent before capture receives2CPU/64PIDs and the source-bound
ADMIT frame. Its memory cap is not raised. No Java runs while the helper is alive.
The original eight console commands, JVM options, online
authentication, clean shutdown and whole-writer quiescence remain required.
The512MiB reserve replaces the live idle-stage allowance after its exit, rather
than adding it twice. This is the configured container memory-domain envelope;
host controller/CLI, Docker daemon and global physical RAM are not measured by it.
The unchanged1536MiB JVM heap leaves256MiB nominal room inside capture for other
charged memory. Its sufficiency is unknown; an OOM is a strict failed attempt.

The control8MiB slot charges actual owned files/image/SizeRw plus ROOT's finite
configuration, mountpoint, volume and IPC reservations. Reserve16MiB is separate.
The bounded export retains whole selected files and refuses over-cap data; it
never truncates a region to obtain a comparison. Runtime/provider provenance,
dynamic-loader behavior and successful capture remain unproved by source/tests.

No schema/test of the strict existing comparison adapter is changed. The separate
Rust diagnostic producer honestly labels its current custom-column generator.
Genuine comparisons remain0; block mismatch counts remain unknown.

ROOT actually ran the frozen91 component models in the separate qualification
packet:91 passed, no failures/skips, stopped Job and preserved source/environment.
These models use synthetic data and explicit HTTP/signal/POSIX mocks. Later
controller/provider/capsule amendments are separately pending qualification.
