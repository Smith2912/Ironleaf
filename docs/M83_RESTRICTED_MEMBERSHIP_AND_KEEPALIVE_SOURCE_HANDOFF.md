# M83 restricted membership and bounded KeepAlive source

Base M82:87a134f34baa832c6760b59a2694eea83920f482. Normal source only;
launch qualification gate remains uninhabited. No listener, account/native/TLS,
client or worker-runtime qualification. Existing policy is unchanged.

One explicitly configured UUID is eligible for private membership; absent policy
denies all. --allow-uuid accepts exactly one36-character nonnil hyphenated UUID,
not names, lists, wildcards or claimed Hello identity. Config debug is redacted.
The fixed wrapper requires IRONLEAF_ALLOWED_UUID and passes that bounded argument.
Configuration grants no authentication or launch authority. Actual production
run_bounded first obtains/checks its retained BoundedSessionOwner, reads ONLY its
sealed service UUID, and tests membership BEFORE reading other profile fields or
encoding/staging Finished. Denial drops that same owner: its existing Drop cancels,
closes retained socket/cutover and releases local session/profile custody. No
second/replacement owner or public AuthenticatedProfile factory is introduced.
Raw UUID bytes and pure policy tests are not authentication evidence.

KeepAlive uses the existing signed64-bit codec (clientbound0x2d/serverbound0x1c)
and original DeliveryOwner/CorrelationOwner. No Ping/Pong layouts are guessed.
Original finite policy: first request5s after Play begins,10s spacing, at most3
requests,3s queue-to-response deadline capped by remaining immutable whole deadline.
Requests wait for loading/correction readiness, drained model/output and empty
retained input. Existing requests remain correlatable during correction. Queue
and partial-write stalls expire within the same timeout; policy never extends
whole<=30s. This cadence is an original choice, not observed client compatibility.

The connection owns its one-row64-byte delivery queue and correlation generation.
Only validated nonzero actual transport write counts acknowledge its retained
front. Only the produced whole-frame receipt invokes correlation completion;
empty output vectors or missing tokens never imply delivery. Pending control
frames block model ticks/output staging so partial CFB segments keep the same
plaintext source. Native transport still maps retained plaintext counts to actual
OS ciphertext counts, once per segment; its runtime behavior remains UNRUN.

Complete0x1c envelopes route at the connection layer ahead of gameplay mutation,
after the existing per-envelope hook. Wrong, duplicate, unsolicited, malformed,
undelivered or expired responses refuse/close. Control acceptance changes no
model/inventory/position/flags or action receipts. Responses spend the same16
Play-envelope cap; outgoing requests share existing16 Play cipher-update reserve,
64 cumulative updates/256KiB direction caps. No extra quota, reset or refund.

Validation: Rust1.99.0,max2 compiler jobs;822 original default workspace tests,
format/check, workspace/native-http all-target Clippy -Dwarnings, native test
linking --no-run and release build passed. Existing internal NBT dependency moves
from host dev-only to normal dependency for the existing Play codec limits; no
new registry version or Cargo.lock change. Pure tests cover membership syntax/
empty denial/closed gate, partial vs full reported write counts, wrong/duplicate/
malformed response, loading/output hold, max3 requests, expiry/close, and connection
layer unsolicited response charged before refusal without model mutation.
These are synthetic caller-reported counts, not actual native/socket/auth evidence.
Logs /tmp/ironleaf-m83-{workspace-tests,workspace-check,workspace-clippy,
native-clippy,native-no-run,native-release,fmt}.log. Entry wrapper syntax passed.

M82 scheduler wait cap and validation-before-directory-creation remain unchanged.
Next source slice: bounded shutdown drain (currently abrupt close/unused reserve),
world editor handback/checkpoint/resume/spawn selection. Delivered storage modules
ac1dc168154d1be140754c5d2aecfc4c0606e59a and9440c71f272757aa47d020538e16740de4309830
remain unintegrated; no durable gameplay or saved player progression claim.
Platform M77/native/TCP/TLS/whole-worker cleanup/watchdog/host qualification remains
blocked/unrun and is not recreated here. Image/native/notice/registry input gates
remain unresolved; M83 image not built or run. Main, Railway and legacy world
unchanged. User UUID value must be configured later; none guessed/fetched from a
live account, and configured eligibility never opens the closed gate.
