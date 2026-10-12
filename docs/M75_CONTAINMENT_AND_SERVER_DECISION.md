# M75 architecture decision and finite server path

M74 was accepted as source/compile/mock evidence only. It is fixed to
/usr/bin/prlimit plus /usr/bin/bwrap on Linux x86_64 GNU: no Docker implementation,
backend selector, or runtime fallback exists. This checkout's uid-map refusal
prevents positive qualification of that backend. No namespace/security/settings
change, weaker isolation, native execution or network admission is authorized.

## Decision before new backend work

Do not add a Docker backend now. The smallest currently supported NEXT TEST PATH
is the parent's separately reviewed external Docker network-none fixture around
this same protected immutable original dummy. That establishes only the Docker
fixture route. It must neither execute the unchanged bwrap launcher as if success
were possible here, nor relabel Docker evidence as bwrap qualification. No daemon
socket, privileged mode, host namespaces, capability additions, host writable
mounts or security relaxation inside workers. This source turn runs only private
std/mock tests, not Docker or actual payloads.

The candidate deployable structure is one exclusive accepted socket, cipher and
auth/service owner in one dedicated worker, with one independent outer supervisor
which owns capacity and survives that worker/controller's death. The native owner
stays beside a worker-owned listener which accepts its sole socket directly; no
raw-descriptor or process handoff is assumed. The native owner
and HTTP future stay on one thread (!Send/!Sync); socket input, KEY/tail cutover and
all actual output writes stay in that same owner. Do not create another detached
transport/receipt/admission layer. Railway's required supervisor, aggregate resource
control and observable termination capabilities have NOT been established; parent
owns Railway. Therefore this is a design decision, not a Railway support claim or
instruction to install/configure a host. No new backend should be built until the
parent selects a concrete host with those capabilities.

For the first coherent closed-fixture executable, keep the entire one-connection
worker within the same maximum12s window and terminate/reap it at the outer trigger;
no Login Success or active play admission. A later longer-lived private playtest
cannot silently disarm that watchdog or carry a stale candidate beyond its borrowed
deadline. It requires an explicit reviewed lifetime transition: complete/reap every
auth/DNS helper before play, establish fresh bounded play custody and maintain the
same cipher/socket owner. Whether that is achievable in one worker or requires an
owned service-only helper is a concrete unresolved implementation gate. Moving a
!Send native owner to another process, exporting keys, or treating JSON alone as
provenance is not a solution. No additional scratch layer is authorized here.

## Exact external dummy test path, pending parent execution

Before create/start, outer supervisor owns a dedicated observable resource domain,
four charged slots and immutable artifact/image/tool/runtime pins. Record a stopped
container's daemon-issued exact ID from its own create response and confirm that
same ID/image/config, not just labels/names. If create response is lost, an already
owned dedicated resource domain must still make cleanup possible; a shared daemon
with only guessed discovery is insufficient. Keep restart off and retain terminal
receipt before removal. Docker CLI Child exit/kill is not container cleanup.

Use a read-only root and read-only necessary mounts, explicit bounded tmpfs for ALL
writable locations, aggregate memory/PID/CPU/storage controls, dropped capabilities,
no-new-privileges, private namespaces and existing restrictive security profile.
No Docker socket/secrets/proxies/loader settings in payload environment; no public
network, no exposed listener. Independently inspect every effective writable mount
and resource controller, including dev/shm and runtime-generated mounts. These are
required evidence inputs, not automatically satisfied by a Docker option string.
Docker documents read-only roots, tmpfs, PID/memory/CPU limits and private namespace
options in [container run](https://docs.docker.com/reference/cli/docker/container/run/).

Run fresh finite cases: exit, abort, stall deadline, default-PID1 signal behavior,
blocked thread+descendant+open files, cancellation before/after GO, controlled and
abrupt controller death before/after bootstrap, four attempts/fifth refusal,
malformed/missing receipt, resource exhaustion and create/start/daemon/kill/wait/
inspection ambiguity. Use only owned original fixtures and retain failed receipts.
Observe actual init/descendants/resource membership before GO. Absolute12s is a
termination trigger; separately record completed cleanup time. Surviving outer
supervisor kills whole domain, awaits owned exit, verifies domain emptiness and
removal/readers/mount cleanup BEFORE capacity release. Any ambiguous/failing cleanup
permanently poisons/quarantines; no numeric foreign PID/container adoption.
The actual backend, if later selected, must implement these operations explicitly;
fixture receipts alone do not implement the Worker contract.

## Socket/cipher association design (not implemented)

Extend the EXISTING auth-admission ConnectionAdmissionOwner in actual.rs, rather
than adding a new package: consume TcpStream at construction, establish nonblocking
mode, and keep stream private beside the private cutover/service/lifecycle owner.
No Clone, socket getter, into_parts, setter, replacement or public reconnect; a new
socket requires a fresh owner/attempt. Preexisting try_clone/inherited descriptor
aliases cannot be detected by safe ownership alone: exclusive ambient socket
custody is a deployment prerequisite, not an API-generated proof.

Replace caller-supplied receive/output-consume authority with one bounded poll_io:
at most one nonblocking write and read per call, fixed4096-byte staging, output
first; partial write consumes EXACT successful OS count, pending/interrupted
consumes nothing, zero write/EOF/fault/invalid count/expiry closes socket, cancels
service and drops both native cipher directions. Actual request bytes must drain
before KEY; preserve coalesced encrypted tail without plaintext framing/re-encryption.
Name/login inputs must derive from bounded handshake/Login Hello parsed from this
same socket, not detached trusted strings. AttemptGuard and Evidence must retain
that exclusive socket custody so future/result abandonment closes BOTH socket and
crypto. No copied numeric connection handle can replace this relationship.

Existing private cutover negative regressions exercise separated request drainage,
independent close/expiry and retained outputs without real sockets or native crypto.
They do not prove actual TCP association. Before implementing this design, require
exact combined native-http feature type/link checks in the qualified native prefix,
then original closed transport fixtures for partial reads/writes/WouldBlock/EOF/
fault, stale-owner/result/cancel and attempted alias/swap. Keep admission closed.

## Finite remaining critical path to one bounded private playtest instance

1. Qualify one CONCRETE contained host/fixture route and its surviving supervisor:
   startup/controller death, aggregate mounts/resources, kill/wait/empty/removal,
   DNS/NSS lifetime and syscall-blocking uncertainty. Stop building backend variants.
2. Assemble one existing-native + existing-service + owned-socket executable.
   Qualify exact combined dependencies/symbols/mappings/no OpenSSL interposition,
   initialization/RNG/ERR cleanup and closed synthetic TLS service. Prove actual
   KEY/hash/profile/socket correspondence and refusal/cancel/partial-write cleanup.
3. Implement the socket-bound handshake/Login Hello/key/auth ordering and exact
   profile/Login Success acknowledgment; define the successful attempt-to-play
   lifetime transition and consume nonforgeable fresh evidence only in that owner.
   No detached receipt/public mock factory, keys or copied handles may open LoginGate.
   Compression is absent: qualify an explicit disabled policy or implement its
   actual framed/cipher cutover before claiming client compatibility.
4. Connect existing configuration/core-pack echo and M68 coherent sixteen-role
   bootstrap/chunk/authoritative one-editor assembly to that SAME connection.
   Current ConfigurationExchange uses empty packs/all values, while the core-pack
   preview is an omitted-value artifact without Finish: reconcile one real exact
   echo/registry/Finish acknowledgment transcript. Resolve
   omitted-value registry/client acceptance and required ordering with bounded
   original data; FinishConfiguration/loading/teleport gates must drive real phases.
5. Exercise one closed, time/connection/action-bounded synthetic server end to end,
   then parent-authorized private client acceptance: join, loading/teleport, movement,
   selection, place/break and corrections against the existing model. Keep unrelated
   protocol/gameplay/persistence extensions out until this works.

Existing status host is status-only and explicitly refuses login; M68 model/bootstrap
is not an active network play server. M70 native, M72 HTTP and M73 composition
receipts remain separately pinned. The above has not been runtime validated and
establishes neither production completeness nor a playable date.

## Newly relayed qualification, kept at original pins

Parent at00:12 UTC reports exact M70
`c020dd2d9f5ab3b563bf230c5cf28614866e0b6c` reviewed seven-worker/seven-key
harness passed all cases in3.809s with actual qualified OpenSSL3.5.9 mappings,
children reaped/container removed, unchanged hashes and byte-identical rebuild.
The actual outer limit was60s, NOT the M74 twelve-second policy. This augments
M70 only; it proves no bwrap/combined-M75/server result.

Parent also reports exact M73
`76f9c5d38cb9bac82743c75b75abb159e9c0cb75` combined feature/Clippy/doctests
and retained-code nativeHTTP link-probe compilation passed. Runtime linkage
inspection and the retained negative execution plan remain pending. The source
owner did not execute these checks or native calls here. M75 design prerequisites
for future code remain, while M73 compilation is now independently parent-reported.
