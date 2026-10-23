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
fresh-root policy, clock and TEST-ONLY admission files. It never opens saves,
credentials, authentication or networking. It computes remaining1..1800 seconds
and on Unix execs fixed `/usr/bin/timeout --signal=TERM --kill-after=2s
<remaining>s` with the new disposable entrypoint. The normal entrypoint is not
modified. The new entrypoint retains its original TERM forwarding and worker
resource limits and adds a permit reservation before every worker fork. There
is no eval, refreshed deadline or automatic retry. Actual
Linux image signaling/child cleanup and provider resource retirement still need
one approved affected-runtime validation; Windows contract tests do not prove
them. Windows main refuses instead of launching any substitute runtime.

GNU timeout normally preserves an early child exit; deadline expiry ordinarily
returns124, forced kill137, and utility invocation errors have their own codes.
The control preserves those statuses through exec; only a failed exec returns70
and control refusals return78 (unexpected arguments64). These Unix statuses and
signal effects are not claimed runtime-proved by the local contract tests.

## One admitted replica,32 attempts, no reset

The final selected deployment/replica must receive one operator-published grant
in `/tmp/ironleaf-disposable-control/grant`. The private directory must be owned
by image UID2626/mode700; grant and markers are UID2626/mode600/single-link.
The exact ASCII grant is `ironleaf-disposable-v1`, service UUID, deployment UUID,
replica UUID, issue Unix seconds, expiry Unix seconds and `32`, one field per
line including the final newline. No extra fields or peer policy selection.
It must match the actual provider context and immutable window. Neither this
directory, grant nor any markers is built into the image, mounted as a volume or
automatically created/reissued by the control. No current-world/G7 data is used.

Before publishing the grant, ROOT must exclusively reserve a single local
issuance receipt for the approved window, bind the exact source/service/
deployment/replica, and retain it outside the disposable provider container.
Never issue a second instance grant for that same approved window. Configure
the final endpoint/deployment before issuing it; another redeploy has no grant
and cannot quietly get another budget. This operator issuance/state contract
and provider identity/ephemeral-filesystem behavior need validation before
claiming a global cross-provider bound; the local tests do not prove them.

Unadmitted containers hold only until the original expiry, without workers.
Admission exclusively creates and syncs `window-consumed` before exec. It is
never removed or refunded; a control-process restart refuses. Before each
worker, `--reserve-attempt` atomically creates one of32 exact marker names,
syncs it, and returns a permit. Status-only requests, idle waits, failed auth,
successful checkpoints and failed launches all consume a slot. Markers retain
the grant lineage; different/corrupt state refuses. Exhaustion returns90 to
the test-only parent, which ends normally. No save/epoch outcome resets quota.
The original native epoch advancement remains authoritative.32 attempts can
end the window early if repeated status requests consume them; this is intended.

After durable window or slot reservation, the control re-samples the SAME
expiry before exec or returning a successful permit. A late/expired/backwards
clock refuses; consumed markers remain spent. The exec duration is shortened
from the fresh post-I/O sample. Subsecond rounding/time-to-exec/Linux signal and
provider timing remain separate runtime/accounting limits.

A new provider container has no grant; the operator ledger prevents reissue.
An existing container keeps its consumed marker. Unexpected filesystem restore,
identity reuse or provider overlap is not claimed safe without provider proof.
No account-wide limit, credential distribution or general scheduler is added.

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

This deadline and attempt cap are NOT a dollar/egress cap. Runtime startup,
subsecond clock rounding, time-to-exec and2-second kill grace, provider
accounting/overlap and retained resources are distinct. No provider-wire byte
cap or service-only financial ceiling is implemented. Current Railway
credit/plan/current usage/existing limit must be verified. Service builds are
free under the current official pricing; runtime/network is separate. Never
alter an account/workspace compute hard limit: it can stop the original server
and other projects. Even an approved$1 budget is not enforceable by this
timer. No provisioning, paid fallback, deployment or financial authority is
created by the code or local tests.
