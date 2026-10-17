# M23 executable status path review

## Scope and evidence

Independent source review covers `ironleaf-status-host` config, main, library,
transport and runtime; connected use of the existing candidate/stream/driver/
ConnectionManager contracts; and [M23_STATUS_HOST.md](M23_STATUS_HOST.md).
Eight prospective fixture bodies were authored and source-reviewed: three config,
two synthetic I/O mapping and three scripted status-manager scenarios. World and
lead independently reviewed these bodies without a required correction. No socket,
executable, callback, provider, filesystem fixture, test or compiler was invoked
by this worker. Lead owns separate compile/link evidence.

This supplies an executable source path, not observed TCP or exact-client acceptance.
The existing finite candidate facts and protocol777 literal originate in the
previously documented parent-pinned evidence; no new schema values, external source,
implementation or game data were researched/imported. Narrow derived-source schema
custody and original strict framing/order/echo policies remain as documented in M11.
Authentication, login/transfer, gameplay, world/entity and Bedrock support are absent.

## Launch, admission and work bounds

No-argument and exact help launch return usage before any socket API. A privately
constructed config requires explicit status-only opt-in and literal loopback
SocketAddr with nonzero port; no DNS, wildcard/public bind or implicit listener.
Arguments have independent six-token and 64-byte limits; duplicate, unknown,
missing and malformed options fail. Duration is1..300 seconds with default60.
Both UTF-8 argument validation and all parser rejection precede runtime invocation.
Small bounded owned String argument copies retain ordinary infallible allocation/
process-OOM limits; this is not a physical memory quota.

Runtime reserves fixed manager/bookkeeping/event capacity before binding. Eight
slots retain connection owners, with frame4096, status1024, input4099, output8198,
two output frames and scratch1024 per owner. Checked manager aggregate reservations
are32792 input,65584 output,8192 scratch and16 frames; separate8192 transient
allowance covers the candidate's bounded single-driver construction buffers.
Allocator overhead/over-reservation, descriptors and OS socket buffers are excluded.
At most eight accept attempts and bounded shared/per-driver read/write/frame work
occur per poll; Pending does not spin on a syscall. There is no observed fairness,
throughput or hard wall-clock guarantee.

TcpTransport sets nonblocking before admission and performs one syscall per trait
call. Read0 maps to EOF; WouldBlock/Interrupted map to Pending, other errors to
TransportFault. Write counts are preserved, including zero for driver-fatal detection.
Driver span clamps and actual-byte acknowledgement preserve partial output offsets.
Rejected transport is returned by manager admission and explicitly closed/dropped;
failed nonblocking configuration drops its owned socket. Shutdown error still drops
the transport and is counted, without claiming peer receipt.

## Lifecycle and failure review

Absolute connection age is five seconds without activity renewal. Timed shutdown
stops acceptance, gives existing connections a one-second grace under the driver,
then cancels pending state and retires/closes custody. During grace the full driver
can still read/process existing connections; it is not an output-only drain.
Checks occur between bounded operations; scheduling/syscall/sleep delay is outside
an exact deadline guarantee. Ctrl+C/forced termination is OS process termination,
not this explicit cleanup path.

Completed streams retire only after output queue drain. Expiry and final cleanup
explicitly cancel owned buffers before retirement; counters distinguish cancellation,
transport faults, acknowledged byte/work use and shutdown failures. Counters saturate
with a flag rather than wrapping. Runtime errors stop admission and perform bounded
best-effort cleanup; invariant failure leaves any residual socket in bounded manager
Drop custody. A returned runtime error is not an assertion that earlier external
bytes/effects were rolled back. No status request activates login, authentication,
compression, encryption or actor/world operations.

## Fixture scope and findings

Three config bodies cover disabled/help versus reordered explicit IPv4/IPv6 launch,
duration boundaries, missing opt-in/bind, unsafe/hostname/zero-port addresses,
independent count/byte limits, duplicate/unknown/missing options and numeric errors.
Two mapping bodies use synthetic io::Result values only to distinguish EOF, Pending,
fault and actual write counts. No TcpStream or TcpListener appears in these fixtures.

Three connected bodies use an independently owned scripted CandidateTransport and
the real host configuration budgets. Existing literal handshake/status/signed-min
ping passes through manager/driver/stream/candidate; seven-byte partial writes are
reassembled and bounded-decoded into experimental zero-player status and exact pong
with no duplicate bytes. Login/transfer selectors close with explicit unsupported
reasons and no fabricated response/authentication output. Capacity8 rejects a ninth
transport with returned custody; cancellation discards queued status output and
returns each transport once. These are prospective assertions, never executed here.

The earlier runtime getter/import mismatch was corrected by its owner before this
final source review. No pending required production or fixture correction remains.
Pure classification/scripts do not qualify OS sockets, firewall/port behavior,
timers, crash shutdown or Java26.3 interoperability. Future runtime acceptance
belongs to the owner and must identify this exact published candidate and bounded
scenario. Current work adds no dependencies, credentials, service calls or deployment.
