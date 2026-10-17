# M90 guarded startup source integration

Base source is the exact M89 correction and closed-fixture qualification pin
`f335b2ee4cec1d2539a8eb44cd8c65c0d1dcff18`, tree
`4ceb94a8e7787bd11682206ebc2afef777760647`. Its reviewed four-case manifest is
`fc5152cf15b5f27496c8bc27b77351758046b835c301d78f2929d2900be3bb1d`.
Those receipts qualify the closed synthetic protocol fixture at f335. They do not
themselves grant launch permission or qualify this source revision.

## Narrow admission change

The new `guarded-launch` feature includes `native-http` and replaces the
uninhabited `LaunchPermit` only in that explicit artifact. Default and
`native-http`-only builds still return `QualificationIncomplete` before effects.
No argument, environment setting, UUID, boolean or saved receipt constructs a
permit. Existing CLI parsing continues to reject qualification/budget overrides.

The guarded artifact requires a live supervisor control channel on standard input.
Before reading its arm frame, it directly observes all of these worker properties:

- Linux GNU x86_64; all real/effective/saved/filesystem user and group IDs nonzero;
- zero inherited, permitted, effective, bounding and ambient capabilities,
  `NoNewPrivs: 1`, seccomp-filter mode;
- core-file limit zero and open-file soft/hard limits at most 128;
- cgroup-v2 memory at most 512 MiB, at most 32 PIDs and at most one CPU;
- read-only root and a writable `nosuid,nodev,noexec` `/tmp` mount;
- the exact fixed OpenSSL configuration/module/certificate environment and no
  loader or proxy injection.

Unlimited, absent, malformed or weaker observations fail before world creation,
native initialization, runtime construction or listener binding. The arm frame is
strictly bounded and must bind a nonzero 16-byte challenge obtained through the
operating-system `getrandom` interface inside the child to the exact reviewed M89
manifest identifier. The child also
requires its direct parent executable to be the protected
`/usr/local/bin/ironleaf-playtest-supervisor`, requires that parent to own both
anonymous control pipes, and requires an unambiguous effective root and `/tmp`
mount observation. The manifest identifier is a prerequisite pin, not a success bit.

After arming, a dedicated reader retains the channel while `serve_once` owns the
native/auth/socket/world/runtime path. EOF, malformed input, an unsolicited early
acknowledgement, nonce mismatch, mutex poison or reader failure aborts the worker.
Normal runtime return, including a typed runtime failure, emits a nonce-bound finish
frame and cannot consume `LaunchPermit` until the still-live supervisor acknowledges
that cleanup and capacity custody remain held. Dropping an unfinished permit aborts.

The same package now supplies that fixed Rust supervisor. The protected container
image directly executes it as PID1, without a shell entrypoint; it starts a
35-second absolute watchdog at worker
creation, clears the environment before exec, supplies only the exact fixed native
and certificate paths, validates the child-generated challenge, retains both
control pipes, kills and reaps the worker on protocol failure or deadline, and
waits/reaps on acknowledged completion. Its kill path rechecks and reaps a child
that exits between observation and termination. The child independently observes
its limits and authenticates the direct supervisor executable path before admission.

Both shipped executables are dynamically linked. Their in-process environment
checks occur after the dynamic loader has run and therefore are defense in depth,
not proof of a clean pre-exec loader environment. The qualified outer controller
must construct an exact allowlisted environment before container creation, with
all loader and proxy variables absent, and must prevent entrypoint replacement or
mounts over the executable, loader, native-library, `/dev`, `/proc` or `/sys`
paths. It must verify the final image and executable hashes; pathname checks alone
do not establish binary identity.

The child and inner supervisor cannot prove from inside their cgroup that the outer
controller charged host-global capacity, owns the surrounding container domain or
will later remove it. The outer controller must use the previously qualified
fail-closed Docker control pattern: start its independent watchdog before container
creation, charge capacity before create, verify the exact protected image/binary
hashes and resource settings, retain attach ownership through inner-supervisor exit,
reap/remove the domain, prove absence and only then release capacity. Unknown
cleanup permanently quarantines the slot. Invoking the binary outside that complete
chain is outside this contract and must not be treated as qualified admission.

## Scope and next execution gate

The final source candidate passed Rust 1.99 offline formatting, default workspace
all-target check and Clippy with warnings denied, guarded all-target check and
Clippy with warnings denied, and guarded test-target compilation with `--no-run`.
Both guarded release binaries linked without execution. The local compile artifacts
are evidence for this workspace only: host SHA-256
`cf2f23d8822b927c04f46636774ba4366f017b9e84b5a440138fd15e1ee1eb67`
and supervisor SHA-256
`a610f03212306e718fa8885af432c165b23a5aaf7b70276118722d4e0135496c`.
They embed `/workspace/tooling/openssl-3.5.9/lib` and are not deployable artifacts.
The protected image build must instead embed `/opt/ironleaf/native/openssl-3.5.9/lib`
and produce separately reviewed image and executable hashes.

This milestone is source and compile/link evidence only. Do not run `--serve` at
this pin. The next bounded playtest step is to build a protected exact guarded
host and supervisor binaries plus a new outer-supervisor package from the final
reviewed commit, independently review their hashes and containment policy, then run
a closed startup-failure
matrix before any user client attempt. That matrix must cover absent/malformed/
early/lost control, weakened limits, timeout kill, runtime failure, normal finish,
attach reaping, domain absence and capacity quarantine. Only its exact passing pin
can be considered for a separately authorized loopback-only disposable-world user
playtest.

No listener, native/auth flow, account, world, server, container or startup path is
executed here. No network/account settings, Railway resource, deployment, main or
rewrite branch are changed. This does not establish a client join, gameplay
readiness, public admission, broad Java 26.3 compatibility or durable recovery.
