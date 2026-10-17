# M76 socket and closed configuration/model wiring

This source checkpoint implements independent bounded connection custody without
opening external listeners, LoginGate, authentication, configuration or gameplay
admission. No native/HTTP/TCP/reference/game/account/container execution occurred.
No bwrap/security change or backend was added. Main and Railway stay unchanged.

## Concrete code now present

In EXISTING scratch/auth-admission-candidate, optional ConnectionAdmissionOwner
consumes one TcpStream privately beside actual native cutover/service/lifecycle.
It removes detached receive/KEY/raw-output/write-count and reconnect APIs. The
only socket pump uses a private generic core shared with original mock tests,
not an injectable public provider. At most one write/read4096 per pass; successful
validated syscall counts alone advance output. Pending/interrupted retain bytes;
zero/EOF/fault/count/budget/crypto failures close socket and both cipher directions.
Refusal only drains fixed already-encrypted output; retained plaintext stops reads.
AttemptGuard/Evidence/owner drop transfer/close socket, cancellation and cipher
custody together. The actual hash/service result remains derived inside that owner;
no borrowed UUID/hash or copied SocketStep can confer admission.

The private state reconnect methods are test-only historical counter exercises;
the actual socket owner has no reconnect/replacement. Existing field-construction
compile-fail test remains, and combined-feature exclusive borrow docs need receiver
checks. Native owner/future retains its existing !Send/!Sync restrictions.

In EXISTING ironleaf-host, DiagnosticConnection permanently owns one caller
CandidateTransport, ConfigurationExchange, CandidateBootstrap and actual model.
Its constructor requires pristine output offset as well as phase/counter state;
a partially consumed offer cannot attach to a new transport. It exposes no
transport/extraction or caller-written-count API. One poll performs at most one
write OR one read/one frame; output wins and only validated returned count advances
configuration or retained framed bootstrap. It buffers complete bounded input and
stages each popped bootstrap frame privately across partial writes.

Same input stream accepts known packs only after offer drain, then Finish ACK only
after data/Finish drain; only that ACK unlocks sixteen original bootstrap frames.
Coalesced trailing bytes crossing either new-output boundary are strictly refused
as EarlyInput, rather than deferred into a later phase. This original stricter
policy may reject clients which pipeline optional settings. Model input waits for
actual bootstrap output drain and existing batch/loading/teleport gates. The
scripted full path changes the actual model position to[8.5,1,8] and schedules its
existing loaded health tick. network_input ALWAYS AuthenticationUnavailable; no
identity/service evidence, actual socket or online route is minted by diagnostics.

Diagnostic caps: monotonic constructor deadline future<=10s,4096 poll/tick calls,
320 accepted frames,2MiB transferred bytes,4101 reserved input and262154 reserved
output bytes. One callback sees at most4096 bytes. Callbacks must be nonblocking;
checks are cooperative and cannot preempt a blocking callback. Caps are logical,
not aggregate RSS/CPU/storage limits. Underlying existing bootstrap/model/config
quotas remain separate. Only internal wire dependency and test-only NBT dependency
were added to the host manifest/root lock; ten production crates/no registry blocks
remain. Auth candidate manifest/lock/dependency graph did not change.

## Evidence split

Installed: source Rust/Cargo1.99.0, existing tools only. No installation.

Compiled/linked here: default auth candidate fmt/offline locked all-target check,
Rust no-run linking and Clippy with warnings denied; whole production workspace
fmt/check/all-target Rust no-run linking/Clippy. Two compiler jobs, incremental0,
finite owned target roots and shell timeouts. No native/HTTP feature was compiled
at M76 because this checkout has no qualified OpenSSL3.5.9 prefix; no fake prefix,
system3.5.7 or provider fallback was used.

Runtime here: auth default14 tests (six lifecycle/eight IO-control mocks) plus one
compile-fail document; host44 authored tests, including four new connection bodies:
partial writes/config ACK custody, configuration→sixteen bootstrap→loading/teleport/
actual movement, invalid count/pending/early-ACK refusal, and partly drained offer
reattachment refusal before callbacks. No actual socket, crypto or HTTP runs.
The owned host runtime temporary root was empty after completion. Logs are
/tmp/ironleaf-admission-*-m76.log, /tmp/ironleaf-workspace-*-m76.log and
/tmp/ironleaf-host-tests-m76.log; target root pointer /tmp/ironleaf-m76-checks-root.txt.
All reported results include the final fresh-offer constructor correction.

Parent receipts remain pinned: M70 seven-worker/key runtime3.809s under60s outer
limit is NOT a12s policy qualification; M72 HTTP loopback and M73 feature/Clippy/docs/
link-probe compilation belong only to their respective immutable commits. None is
shifted to this new native/socket source. See M75 decision for exact old pins.

## Exact wiring still absent

1. Same-socket handshake/Login Hello parser and requested-name derivation; constructor
   caller name is still only bounded input. Exclusive preexisting FD custody cannot
   be proven by consuming TcpStream. No prompt EOF monitor during suspended service
   future/result or retained plaintext, and no peer ACK follows from syscall counts.
2. M76 combined feature type/link/borrow/!Send/!Sync and actual socket/native/TLS
   qualification at the NEW source pin. Closed synthetic receiver fixtures must
   cover partial request/KEY/tail, refusal writes, EOF/fault each phase, service
   cancellation/result abandonment, native startup/mappings/interposition/ERR cleanup
   and full aggregate cleanup. No public mock evidence/URL/trust override may substitute.
3. Actual admission-owner cipher/plaintext handoff INTO the diagnostic configuration/
   bootstrap path. These existing pieces are not yet one runnable socket server.
   AdmissionCandidate still only QualificationIncomplete and result drop closes
   everything; no consume-to-LoginSuccess transition exists. Define bounded successful
   auth-to-play lifetime without stale evidence or unreaped DNS/helper work.
4. Actual Login Success write/ack, reconciled one-core-pack omitted-value configuration
   and Finish transcript (current diagnostic uses existing empty-pack/all-value
   exchange), compression disabled-policy qualification or implementation, then SAME
   connection/bootstrap/model dispatch. Account for native64-update/256KiB direction
   quotas across the entire config/bootstrap/limited play transcript before testing.
5. One coherent bounded private server executable/closed synthetic end-to-end receiver,
   followed by separately authorized client acceptance. Existing status listener
   still rejects login; no binary/listener or runtime activation changed here.

## Concrete host requirements and current access gap

Parent reports official Railway research: ordinary child processes and exec
ENTRYPOINT/CMD are supported; non-privileged service containers do not support
Docker-in-Docker. Therefore no nested-Docker Railway backend should be built.
These reports do not establish per-attempt cgroups/namespaces, hostile-descendant
isolation, PID1 parent-death behavior, signal/reap or aggregate emptiness.

Parent's intended-runtime inspection was blocked by absence of existing SSH
identity/agent, Railway CLI and connector exec. No remote command occurred. That
is an ACCESS GAP, not proof those runtime capabilities are absent. Parent owns
any already-authorized PC read-only inspection; no credentials copied/created here.
Oldfork remains online unchanged at one replica/1CPU/2GB/restartNEVER per parent.

A deployable supervisor must own exact children/capacity BEFORE launch/native work,
survive controller death as qualified PID1/outer owner, enforce finite global CPU/
memory/PID/FD/storage limits, terminate actual workers/helpers, await reap and verify
empty domain before release.12s is trigger, not guaranteed completed lifetime.
Ordinary child ownership alone cannot establish hostile descendant containment.
Inspect actual writable mounts and all inherited descriptors/proxy/loader/env inputs;
8MiB bwrap scratch does not cover its writable root. Unknown cleanup permanently
quarantines/refuses. Backend choice awaits actual host evidence; M74 bwrap remains
blocked by read-only UID-map failure and no weakening/fallback was attempted.

## Proposed fixed-host closed TLS fixture controls (no source seam)

Use a fresh receiver-controlled external container/namespace with network-none and
no external route. Place the HTTPS fixture in the SAME namespace as the combined
worker, listening only on127.0.0.1:443. Port443 binding must be supported by already
qualified runtime capabilities; no added capability, security/sysctl adjustment or
alternate port/URL bypass is proposed. Observe that precondition before execution.
No public/external listener or port publication. This is not the bwrap backend:
its unshared network/cleared environment does not inherit outer loopback or these
trust inputs. No backend/network changes occur in source.

Before either CLIENT OnceLock/provider/native initialization, mount a read-only
fixture hosts file with both exact entries:

```text
127.0.0.1 discovery.minecraftservices.com
127.0.0.1 sessionserver.mojang.com
```

Keep normal https hostname/SNI and443 verification. The server certificate must
have exact DNS SANs for those two names, serverAuth usage, a valid time interval
and a chain signed by the fixture-only ephemeral CA. Keep the fixture server's
private key outside the worker mount; worker gets ONLY CA public PEM read-only.
Worker environment is an explicit clean test environment: SSL_CERT_FILE points to
that PEM and SSL_CERT_DIR to a read-only EMPTY fixture directory. Set before exec,
never mutate process-global environment after rustls/reqwest client creation.
No inherited proxy/loader/credential variables. Assert actual loaded root/leaf
hashes, hostname rejection and absent external routing in independent controls.

This proposal is supported by read-only inspection of the EXISTING locked local
sources: reqwest0.13.5 rustls builds rustls-platform-verifier0.7.1's default verifier
when no extra roots are supplied; its Linux path uses rustls-native-certs0.8.4,
whose loader reads SSL_CERT_FILE/SSL_CERT_DIR before platform defaults. These are
source facts, not a M76 runtime trust receipt. Exact receiver mapping/root loading
must still be verified; if unavailable, stop. No public Client/URL/resolve/trust or
accept-invalid-certificate/hostname seam is added to production/candidate APIs.

Serve ONLY GET /minecraft/client with no query at the discovery host, then ONLY
GET /session/minecraft/hasJoined with the existing exact form query at the session
host. Assert username=Fixture76 and serverId equals the digest independently
derived from that worker's native public request/secret; optional ip is absent
(current ServiceOwner passes None). Preserve percent encoding, negative digest
sign, normal Host/SNI/TLS verification, no redirects/retries/proxy/decompression.
Return existing original synthetic discovery fixture selecting the EXACT fixed
verify URI, then a synthetic profile for Fixture76 with compact/canonical original
UUID, empty properties/actions. No real account or service request.
Responses use explicit bounded Content-Length, uncompressed JSON and connection
closure. Worker/service hash and UUID provenance still derive through its sealed
actual fetch/parser, never from the fixture controller's asserted receipt.

Finite reviewed cases: valid pair then blocked diagnostic result/drop; delayed
second response with cancellation/absolute deadline; post-begin future drop;
returned-name/UUID/body malformation; wrong SAN, unknown CA and redirect refusal.
Each fresh worker retains exact native/source mappings and independent watchdog/
resource-domain observations, bounded fixture bytes/requests, closed stream cleanup
and all process reap/removal evidence. Do not execute until parent reviews the
fixture, permits exact combined runtime at its pin and qualifies resource controls.
No successful result here opens production authority.

## Parent qualification update at00:34 UTC (M73 only)

Parent reports exact `76f9c5d38cb9bac82743c75b75abb159e9c0cb75` combined
compile/type/link, Clippy/doctests,30 default tests and eight compiler-negative
probes passed; rustls/AWS-LC selected and qualified OpenSSL3.5.9 linked. No static
collisions were found among5,882 exports and51 source hashes remained unchanged.
The retained seven-case runtime negative-only probe is UNRUN, awaiting independent
review of Library artifact libfile_9b4980404c548191aeb0b1afc2c17474, SHA256
6c761c2bb1728fe4bfeb8031c1ea2a1e8f9f6db360f6fe9613d719bb0b6210bd.
Post-begin/drop and successful composition still need the reviewed closed fixture.
These parent-only receipts do not cover M76's changed socket-native source/API.
