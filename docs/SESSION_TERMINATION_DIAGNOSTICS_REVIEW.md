# Independent session termination diagnostics review

Reviewed branch `fix/session-termination-diagnostics-20261018` against base
`97b88ac46935270a46beafe5aaf1a8c1001df41b` on 2026-10-18. A separate reviewer
agent reviewed the two host source changes, connection tests, frontend module
registration, new formatter and implementation document. No blocking functional
finding was identified. The live disconnect cause remains unknown.

## Source and privacy findings

The change preserves packet decisions, error variants, phase transitions, hook
calls, native/session accounting and cleanup. The 16 post-ready Play envelopes,
4096 driver polls, 320 accepted frames, 2 MiB driver IO, 4101-byte input buffer
and 4096-byte frame body limits remain unchanged. Authentication, whole-session,
keepalive and native cipher budgets are unchanged. This patch provides no quota
increase, control-frame exemption, unsupported-packet ignore or safety bypass.

Budget labels are assigned only at existing refusal branches. They distinguish
the local 16-envelope cap from an erased sealed-session hook refusal without
claiming the latter's underlying cause. Ordinary transport refusal remains
distinct and does not establish native cipher exhaustion.

The passive configuration framing peek is bounded and does not allocate or
change validation results; the original receive parser retains authority over
payload validity, phase and limits. Play metadata uses the existing decoded
frame. Metadata retains only numeric packet ID, payload length and protocol
phase. The close path records the first actual retained input count, clears
input/output as before and drops the transport once; repeated close preserves
the original count. The last framed packet can precede a later EOF, malformed
frame, deadline or IO failure and is not necessarily its cause.

The private formatter uses fixed event literals, closed static error/budget/phase
labels, booleans and integer counts. It does not format nested errors or expose
peer identity, addresses, channels, plaintext/ciphertext payloads or secrets.
Numeric metadata does not confer transport or admission authority. Progress
selection excludes ordinary packet/counter changes. All diagnostic emission
remains within the existing finite session/driver bounds.

Reviewed existing termination paths include unsupported loading/gameplay
packets, EarlyInput after configuration ACK with queued bootstrap output,
keepalive failures, peer EOF, transport refusal and the intentional envelope cap.
Source and tests establish possible paths, not which occurred in the deployed
client attempt. No acceptance change is justified by the current evidence.

## Document review

The implementation document distinguishes the current plain disconnect from the
older redstone exception, lists existing limits, labels illustrative diagnostics
as hypothetical and retains the last-frame causality caveat. Reported public-log
access failures and the absence of further routes are attributed to the parent;
the reviewer did not repeat network acquisition. These failures are not evidence
of the application's disconnect cause.

Two wording corrections were requested and verified resolved: readiness can change after authoritative
teleport corrections, so finite logging must not rely on all readiness states
being monotonic; `last_payload_bytes` measures packet payload length, not the
full body including packet ID. The document now describes finite logging under
existing limits and accurately names the payload length. No source change was
needed.

## Independent tests

Using the installed toolchain, offline locked dependencies and one build job:

```text
cargo test --offline --locked -j 1 -p ironleaf-host --test diagnostic_connection
cargo test --offline --locked -j 1 -p ironleaf-playtest-host --lib session_diagnostics
```

All 32 focused tests passed: 30 connection tests and two formatter tests.
The connection suite completed in 6.67 seconds. Coverage includes the unchanged
16-envelope refusal, native-hook refusal, unknown/loading packet categories,
EOF, the exact 4096-poll cap, input-count retention, payload exclusion, one-time
drop and selective progress formatting. Formatter tests ran without native
features. No game/reference/native-helper execution, account/network request,
merge, push or deployment was performed by this review. Root workspace,
Railway-feature and Clippy results are separate verification evidence.

## Reviewed SHA256 values

| File | SHA256 |
| --- | --- |
| crates/ironleaf-host/src/diagnostic_connection.rs | ae9bb07820904cea4b7e3b9141d1d043ed563ec75634be96271a6986bca8c69a |
| crates/ironleaf-host/tests/diagnostic_connection.rs | 04e6f33974f5d9340386f055ac224318c49614e7ec84b2542839e410f10c2fb0 |
| crates/ironleaf-playtest-host/src/session_diagnostics.rs | ea5b623015605d6eaf32c41f70378ab0ded9ff305d6d059e02d338f012c53df0 |
| crates/ironleaf-playtest-host/src/session_loop.rs | cd70078f322c8548d1de2f9d99635a81d1c1f5cef2ae3d804d9ec97718b32e18 |
| crates/ironleaf-playtest-host/src/lib.rs | 01a175608203b2a3244bcec319c4773fcbbce7bf9bd6b0cb71d95375d3d05615 |
| docs/SESSION_TERMINATION_DIAGNOSTICS.md | bed0c494bcaacaed04a22fc0f01c692bc3c84e89ef0e9a08f9570ec29bd19457 |

## Remaining gate

A fresh authorized client attempt must produce the new server diagnostic before
the live termination cause can be identified. Configuration acknowledgement or
loading flags alone do not prove world rendering, spawn visibility or supported
gameplay. This review grants no merge, deployment or policy-expansion authority.
