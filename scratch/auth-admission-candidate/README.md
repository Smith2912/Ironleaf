# Private connection admission composition (M76)

Original isolated library with unsafe forbidden, four security Clippy denies and
publication disabled. Production has no dependency/startup edge to this package.
Every AdmissionCandidate still returns QualificationIncomplete. Default Evidence
is privately uninhabited: no public mock crypto/service/receipt/hash/UUID factory
can construct it. There is no Login Success, actor grant or admission API.

Under native-http, ConnectionAdmissionOwner::new now CONSUMES one TcpStream and
actual NativeLogin with bounded requested name, absolute budget and cancellation.
The socket is permanently private/nonblocking beside the same native cutover,
service and lifecycle. No Clone/socket getter/extraction/replacement/reconnect,
public byte feed, raw output or caller-supplied write-consume method remains.
A new socket requires a fresh owner. Native key generation still precedes this
constructor, so an independent supervisor must cover it before any native work.
Same-socket handshake/Login Hello parsing is NOT implemented: requested name is
still a bounded caller claim. Preexisting cloned/inherited socket descriptors
cannot be detected here; exclusive ambient custody is a host prerequisite.

poll_io invokes the PRIVATE shared syscall-custody core: at most one4096-byte
write and read, output first, exact successful returned write counts advance
request/ciphertext custody. WouldBlock/Interrupted retain bytes; zero write, EOF,
invalid count, IO/crypto/budget faults close socket and both native directions.
Observed budget checks occur before and after syscalls/transforms; a syscall can
outlive the cooperative deadline. Counts prove OS acceptance, not peer receipt.
KEY may buffer while the plaintext request drains; processing begins only after
actual request drain and happens once. Coalesced raw encrypted tail retains the
same cipher offsets, including outer prefixes. Pending plaintext blocks further
reads BEFORE the syscall; local plaintext consume remains trusted bounded input
processing, not auth/write authority. Refusal suppresses reads and drains fixed
already-encrypted Disconnect once before closing the socket.

Only the owner's actual live native pair yields the hash for its own sealed
service request with immutable requested name. First admitted future poll burns
one strict composition attempt before await; pre-refusal and unpolled future drop
burn nothing. Private AttemptGuard transfers socket/cipher/cancellation/lifecycle
custody together into the borrowed actual result. Error after begin, future drop,
result discard/drop or owner drop cancels service and closes BOTH socket and cipher.
Getters recheck socket-open state, hash, service/lifecycle generation/attempt,
deadline and retained sealed bodies. Numeric metadata/UUID/name/hash copies carry
no freshness or permission. No public successful candidate can be manufactured
from a SocketStep or a mock diagnostic. Readonly escaped slices have no continuing
freshness after a deadline crossing.

The exclusive suspended service future/result prevents concurrent poll_io. Peer
EOF is therefore observed only on an actual later read, not promptly during await
or retained plaintext/result. Deadline/cancel/drop cleanup is separate. No async
peer-death monitor, physical socket alias proof, optimizer-resistant erasure,
actual CFB8/TLS/service/worker test or native interruption follows from source.

Required DNS policy remains externally supervised fresh attempt work with12s
termination trigger, starting BEFORE native/DNS calls, budget<=10s, whole-domain
termination and awaited reap/verified emptiness before capacity release. The trigger
is not a completed lifetime guarantee. Per-attempt isolation and descendant cleanup
are not established by ordinary child processes or by Railway container existence.
No backend/security setting or network permission changed in M76.

Default tests: six private lifecycle plus eight private shared socket-pump mock
bodies; one compile-fail doc prevents candidate field construction. The mocks use
original scripted IO/cipher controls, no TcpStream, native or service execution,
and never mint AdmissionCandidate. Budget cancellation is mocked before/during IO;
expiry follows source-reviewed shared checks, not a new timed socket experiment.
The wrapper/native-http feature is source-reviewed but NOT typechecked/linked/run
at M76 in this source environment. Parent's M73 combined compilation applies only
to that earlier immutable pin. Receiver must compile/check borrows/!Send/!Sync and
qualify actual TCP/native/HTTP against the new pin.

The existing host DiagnosticConnection separately joins actual configuration
write/ACK custody and bootstrap/model code using scripted transports. It is
explicitly diagnostic and not attached to this owner yet. Exact absent wiring and
host requirements are in [M76 handoff](../../docs/M76_SOCKET_STATE_HANDOFF.md).
