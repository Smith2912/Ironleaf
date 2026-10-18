## Change

The worker flattened every connection-poll error into bounded connection closed
or exhausted, hiding why the current one-second plain disconnect occurs. Add
safe static stage/reason logging with readonly phase/loading/Play flags, bounded
counters and numeric last-framed packet metadata retained after cleanup. Distinguish
the local16-envelope cap from sealed-hook refusal, unsupported packets, incomplete
loading, early coalesced input, EOF, transport refusal and other existing paths.

Packet acceptance, error returns, authentication, resource limits, deadlines and
cleanup remain unchanged. No normal-packet ignore rule or quota increase is added.
The existing16-envelope cap also counts tick-end/settings/keepalive controls; inert
tests prove this can terminate control traffic, but the live cause is still unknown.

## Validation

883 workspace tests,36 Railway-feature tests,30 driver tests and two formatter
tests passed offline/locked. The separate reviewer independently passed all32
focused tests and found no blocking issue. Workspace/all-target Railway-feature
Clippy passed with warnings denied. Exact source review and log hashes are in
SESSION_TERMINATION_DIAGNOSTICS_REVIEW.md and the results JSON.

The latest parent-read client excerpt shows about one-second plain disconnects,
without a current exception. The older redstone exception is stale. Full-log
retrieval returned no bytes, so no additional cause is inferred from that link.
A fresh authorized run with this diagnostic is needed to identify the refusal;
configuration acknowledgement alone would not prove world visibility or spawn.
No main update or deployment is included.

## Provenance and license scope

Original source diagnostics and inert fixtures derived from this repository's
existing bounded worker contracts and the parent-read client excerpt. No reference
archive/data, external implementation, assets or new dependency enters the graph.
No identity/payload/raw-error logging. Existing licenses and notices are preserved.

## Attribution

Prepared with Codex assistance; separately reviewed by /root/independent_review.
Human owns PR creation; parent owns merge/deployment and client validation.
