# Opt-in disposable service deadline

Deployment control only, additive to DB7. The original gameplay source, Cargo
files, authentication, entrypoint and normal image ENTRYPOINT remain unchanged.
Only a separately approved NEW disposable service may override its start command
to `/usr/local/bin/ironleaf-disposable-expiry`. Never install this control on the
existing service. It explicitly rejects that service ID and any root other than
fresh `/app` under `legacy8`.

The operator must first bind the newly allocated service ID in
`IRONLEAF_DISPOSABLE_SERVICE_ID`, and issue exactly one canonical pair of
10-digit Unix seconds in `IRONLEAF_DISPOSABLE_ISSUED_UNIX` and
`IRONLEAF_DISPOSABLE_EXPIRES_UNIX`. Expiry must equal issue+1800. Preserve both
values and the operator receipt across source/config/TCP-proxy redeployments.
No silent replacement of the pair. Missing, malformed, future-issued, expired
or unreasonable grants refuse before execution. The immutable pair is operator
configuration, not tamper-proof billing authority; an operator able to replace
it can issue a new window, which requires a new explicit decision.

The original Rust control reads only those variables, exact Railway context,
fresh-root policy and the clock. It does not touch files, saves, credentials,
authentication or networking. It computes remaining1..1800 seconds and on Unix
execs the fixed `/usr/bin/timeout --signal=TERM --kill-after=2s <remaining>s`
with the original entrypoint. There is no shell/eval, own child supervisor,
retry or deadline refresh. GNU timeout's process-group behavior and the original
entrypoint's TERM forwarding provide the intended Unix shutdown chain. Actual
Linux image signaling/child cleanup and provider resource retirement still need
one approved affected-runtime validation; Windows contract tests do not prove
them. Windows main refuses instead of launching any substitute runtime.

GNU timeout normally preserves an early child exit; deadline expiry ordinarily
returns124, forced kill137, and utility invocation errors have their own codes.
The control preserves those statuses through exec; only a failed exec returns70
and control refusals return78 (unexpected arguments64). These Unix statuses and
signal effects are not claimed runtime-proved by the local contract tests.

Fresh epoch does not discover/rewrite an existing save. The original native
store still refuses unexpected files or a nonfresh checkpoint; no reset/refill
is introduced. No current world or protectedG7 is mounted, read or transferred.
The original supplied server-list image and notices remain in the normal build.

Tests target the actual platform-independent planning functions: canonical
input, exact window, decreasing remaining time across process/redeploy start
times, final second, stale/future/malformed refusal, service/root protection and
the exact production exec argument vector. Standalone `rustc --test` on Windows
can exercise those without a gameplay build. Do not rerun DB7 qualification.
Test/runtime status is recorded in the coordination handoff, not inferred here.

This deadline is NOT a dollar/egress cap. Runtime startup and2-second kill grace,
provider accounting and retained resources are distinct. No per-test outgoing
byte cap or service-only financial ceiling is implemented. Current Railway
credit/plan/current usage/existing limit must be verified. Service builds are
free under the current official pricing; runtime/network is separate. Never
alter an account/workspace compute hard limit: it can stop the original server
and other projects. Even an approved$1 budget is not enforceable by this
timer. No provisioning, paid fallback, deployment or financial authority is
created by the code or local tests.
