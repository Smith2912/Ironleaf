# M23 experimental opt-in status host

`ironleaf-status-host` supplies an executable source path from std nonblocking
TCP through the existing ConnectionManager, TransportDriver, CandidateStream
and Java26_3StatusCandidate. The candidate reuses the pinned release metadata
and narrow factual layouts already recorded in M11; no packet values are invented
and no additional release implementation or game data is imported.

No arguments and `--help` print usage and return before any socket API. Listening
requires `--status-only` and `--bind` with a literal loopback SocketAddr and nonzero
port. Hostnames, public/wildcard addresses, duplicate/unknown options and invalid
durations are rejected. There are at most six arguments of at most 64 bytes each.
`--run-for-seconds` defaults to 60 and accepts only 1..300 integer seconds.
These are original conservative host policies, not release-defined restrictions.

Status identifies **Experimental Ironleaf**, states that gameplay/authentication
are unavailable, and reports zero online/maximum players. Login and transfer are
recognized only to close/reject them using the existing candidate policy. This
path provides no authentication, gameplay, entity/world, Bedrock or mod handlers.
Rejection is transport close, without a fabricated login disconnect packet.

At most eight live connections are held. Per connection: 4096 frame body bytes,
1024 status JSON bytes, 4099 buffered input bytes, 8198 buffered output bytes,
two queued output frames and 1024 scratch bytes. Manager reservations are 32792
input, 65584 output, 8192 scratch, 16 output frames and 8192 transient bytes.
These are logical requested capacities, not a physical memory ceiling; allocator
over-reservation, descriptors and OS TCP buffers remain outside those counters.

Per polling sweep the manager visits at most eight slots; per connection it
allows two read and two write calls, 2048 bytes each, three frames and 8198 frame
bytes. Shared caps are sixteen read/write calls each, 16384 read/write bytes each,
24 frames and 65584 frame bytes. Accept attempts are also bounded. WouldBlock and
Interrupted become Pending rather than an unbounded retry. Polls pause ten
milliseconds. Logical budgets do not prove fairness, throughput or scheduling.

Each connection has an absolute five-second lifetime, independent of byte
activity. Timed host shutdown stops acceptance, allows at most a one-second drain
window and then explicitly cancels pending state and retires/drops transport
custody. A deadline is checked between bounded operations. The grace window
permits both input processing and output on existing connections,
without admitting new connections. OS scheduling and
individual system calls are not a hard wall-clock guarantee. There is no portable
std Ctrl+C handler. Ctrl+C/forced process termination do not establish graceful
cancellation. Error cleanup and TCP shutdown acknowledgements likewise do not
prove that a peer received queued output.

Future user-run command from the rewrite workspace (not executed by agents):

```powershell
cargo run --offline -p ironleaf-status-host -- --status-only --bind 127.0.0.1:25565 --run-for-seconds 60
```

An independently launched exact Java26.3 client could later list `127.0.0.1:25565`
for status observation. Required acceptance evidence is the experimental label,
status/pong observation, rejected login/transfer, bounded connection expiry and
automatic shutdown, tied to the exact published commit. User owns all runtime
checks. Port availability/firewall/TCP behavior have never been exercised here;
no server/client, socket, callback or fixture was launched. Source review,
compilation and fixture linking are the only current evidence. This binary is
an experimental candidate and establishes no supported gameplay compatibility.
