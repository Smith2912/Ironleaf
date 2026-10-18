# Identify the bounded session's termination

After the parent deployed 97b88ac4, the client excerpt shows repeated connections
closing in about one second with plain Disconnected and no current exception.
The earlier missing trim_material/redstone stack is from the previous deployment.
Rendering warnings and GPU-buffer activity do not establish configuration or spawn.
The worker currently erases all connection-poll failures into the same message,
so that message alone cannot identify the phase or cause.

## Observed source paths and unchanged limits

The strongest deterministic post-ready candidate is the original finite Play
envelope policy: every complete Play frame spends credit before packet-specific
validation. That includes tick-end, client settings, custom payload and keepalive
responses, not only user gameplay actions. The 17th post-ready frame is rejected
after 16 hook calls. Existing and strengthened original tests prove this bound;
they do not establish that it caused the live disconnect.

Other distinct source paths remain possible:

- Unexpected/malformed configuration input or a mismatched known-pack echo.
- Coalesced input after a valid Finish ACK while initial bootstrap output is
  still queued (EarlyInput). This remains a strict boundary, without a bypass.
- Unsupported packets during loading (LoadingPending), or an unsupported
  gameplay packet after loading (UnknownPacketId).
- Invalid/duplicate loading controls, malformed settings/tick-end/custom input,
  keepalive correlation/timeout, peer EOF or erased transport refusal.
- Existing driver/native-session resource and lifetime limits.

The candidate changes no packet acceptance, authentication, deadline, resource
quota or cleanup decision. Limits remain:

| Scope | Existing bound |
| --- | --- |
| Authentication / whole accepted session | 10 seconds / 30 seconds |
| Terminal save reserve | 3 seconds inside whole session |
| Post-ready Play envelopes | 16, including validated control notifications |
| Native updates / bytes per direction / update bytes | 64 / 256 KiB / 4096 |
| Driver polls / accepted frames / combined IO bytes | 4096 / 320 / 2 MiB |
| Driver retained input / decoded frame body | 4101 / 4096 bytes |
| Keepalive first issue / cadence / response window | 5 / 10 / 3 seconds |

No numerical limit increase is proposed in this patch. If live diagnostics show
the Play envelope cap, changing that intentional finite policy requires a
separate explicit budget proposal; filtering control frames out of its accounting
would also change the policy and is not silently done here.

## Safe evidence emitted

The worker logs entry into the bounded driver, actual phase/loading/Play progress,
poll and unexpected tick refusals, and normal stop/deadline/poll-limit exits.
Progress lines occur only on configuration-phase, loaded/batch, ready or Play
transitions observed during a poll; ordinary polls/packets do not produce a log
line. Readiness may change again during authoritative correction/acknowledgement.
Logging remains bounded by the existing driver, frame, envelope and lifetime
limits; no unconditional per-packet trace is introduced.

Each line contains closed static reason/category labels, local booleans and
bounded numeric counters: configuration phase, Play/ready/loading flags, envelope
count, polls/frames/bytes, input/output/queue counts and the last completely framed
packet ID/payload length/protocol phase. No name, UUID, host, address, channel, chat,
token, ciphertext/plaintext payload or nested Debug error dump is included.

Read-only metadata is preserved after the original close clears input/output and
drops the transport. A separate count records input bytes at first close; repeated
close does not replace it with zero. This retains counts, never input bytes.
Malformed/incomplete framing may leave metadata referring to an earlier frame.
Likewise EOF, timeout or IO failure can follow the last framed packet. The fields
are deliberately named last_packet/last_frame, not failed_packet or root_cause.

Useful log fragments (illustrative, not live observations):

```text
reason=budget budget=play-envelopes
reason=budget budget=session-envelope-refused
reason=play-unsupported-packet
reason=bootstrap-loading-pending
reason=early-coalesced-input
reason=peer-eof
reason=transport-refused
phase=await-finish-ack play_started=false
phase=configuration-acknowledged
```

The local Play cap and the sealed session's before_action refusal have separate
budget labels while retaining the same original Budget error. The sealed hook
and IO APIs erase underlying errors; diagnostics do not pretend a transport fault
proves cryptographic exhaustion or a particular native ledger/deadline failure.
Configuration-acknowledged identifies the server's actual validated ACK state;
it does not prove client world rendering, spawn visibility or playable behavior.

## Implementation and verification boundaries

Added BoundedDiagnostics is readonly data, not a transport/identity capability.
Budget labels are set at existing refusal branches without moving the predicates,
counts, hook calls or returns. Play metadata uses the existing decoded frame.
Configuration metadata uses a bounded passive framing peek; the original receive
parser still owns validation, limits, phase changes and errors. A failed peek
never makes input admissible or alters the original error.

Focused tests distinguish loading refusal, unsupported post-ready packets, EOF,
local poll exhaustion, the unchanged 16-envelope cap and sealed-hook refusal.
They check numeric metadata, payload exclusion, first-close retention and exact
one-time transport drop. Formatter tests distinguish an unacknowledged
configuration from post-ACK state and suppress per-packet/poll log spam.

The parent-read latest.log excerpt is useful evidence. The requested full public
log could not be obtained here: the web reader returned inaccessible and a
read-only raw-log API request returned HTTP 403, with no bytes. No other route was
attempted. No further client upload is needed to prepare this diagnostic source;
the next actual run's server diagnostic is needed to identify its refusal.

No game/reference/helper execution, main update or deployment is part of this
candidate. Logo and paused compiler-helper work remain separate.
