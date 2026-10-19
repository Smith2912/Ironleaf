# Controlled inventory and terminal session custody

The original controlled player model has 36 storage slots: hotbar 0 through 8,
then storage 9 through 35. Player menu slots 36 through 44 map to the hotbar;
menu slots 9 through 35 map to storage. Crafting, equipment, offhand, drop,
creative item creation and arbitrary component patches remain unsupported.

Inventory/cursor actions stage a bounded complete candidate under exclusive
ownership. The host encodes and admits the preview output before the infallible
commit publishes inventory, cursor, actor revision and action allowance together.
Dropping a preview after encoding or output admission failure changes none of
those live fields. Accepted no-ops advance the menu sequence. The cursor followup
distinguishes replay from a legitimate pipelined click sent before the preceding
snapshot arrived. A current-state click starts a bounded window; an older state
must have been issued within that uninterrupted window. Its complete changed-slot
set and carried item/count must match a candidate calculated from current owned
inventory. Nonempty component patches cannot qualify this restricted profile.
Predictions verify a candidate; they never create items or select owned counts.
Sixteen inline full semantic operation/result records (at most8KiB) detect replay
even after a complete pickup/place cycle returns to the same state. Refusal,
intervening inventory-state publication, a new current-state window, or history
exhaustion ends old-state admission. Unknown, future, mismatched and replayed
requests resynchronize without changing items. Selected-slot placement debits the same
authoritative Inventory. Closing returns carried items to compatible storage;
if capacity is unavailable, the cursor and every live slot remain owned.

A close deferred by movement correction is now settled before any reopened-menu
click can run. The old click receives the authoritative post-close snapshot and
can be retried with its new state; a later tick cannot return a newly picked-up
stack by applying that older close. Encoding failure preserves close intent and
item custody. Native diagnostics expose only a bounded refusal count and static
reason labels; at most eight refusal progress lines are emitted per connection.

Native terminal handback now carries the actual world editor, actor Inventory
and cursor owner together. The production identity comes only from sealed
session-service evidence after UUID allowlist admission. A saved record, claimed
Hello UUID/name or configuration value does not authenticate a reconnect.
Saved inventory is projected into the actual connection only after the saved
identity matches that sealed UUID. Bootstrap packets, sizes and work bounds are
rebuilt before any Play output, within reservations declared before native work.
Private staging for reservation sizing establishes no login grant.

Persistent sessions reuse the existing single-file PlayableRecord and writer
lock. One actor and its UUID association share the exact world epoch. Its first
36 stored slots contain player storage; a private 37th slot contains the cursor
and is never presented as equipment, offhand or another player storage slot.
The controlled item identity and combined count of zero through eight are
validated. Resume preserves exhaustion and never creates a starter refill.
Saving a resumed session also rejects identity changes or increases in total
items. Missing, corrupt, unsupported or wrong-epoch resume data fails closed.

For an explicitly authorized local test, provision a dedicated empty absolute
root and set both `IRONLEAF_SESSION_ROOT` and `IRONLEAF_SESSION_EPOCH=fresh`.
After a confirmed checkpoint, resume with the same root and its exact reported
nonzero epoch. No default path, directory creation, epoch guessing, automatic
repair, file cleanup or deployment configuration is provided. Guarded launch
uses its already explicit fresh/resume root and epoch with the same coherent
session owner. Older world-only records remain readable by legacy world APIs;
they are not silently promoted into persistent player sessions.

Default development/Railway mode still has no persistent session root. It
returns typed, redacted SessionCustody at the library boundary and reports that
process exit discards memory. It does not satisfy reconnect persistence. The
opt-in durable path is necessary for that acceptance scenario. The source-owned
Railway entrypoint now forwards only the explicitly paired root/epoch alongside
its fixed environment and allowed UUID. After a worker confirms the exact next
generation under the existing durable barrier, it exits with the dedicated code2;
the parent obtains its checked successor from the pure `--advance-session-epoch`
command before starting another independently authenticated worker. Idle/status
requests and refused logins leave the epoch unchanged. Client packets and log
text cannot select an epoch or manufacture the confirmed-save process outcome.

The parent never probes storage for an epoch, creates a directory, or uses the
existing `/pumpkin` volume. A partial/invalid pair, storage failure, uncertain
terminal handback or epoch overflow stops the service instead of restarting from
old state. Uncertain handback preserves the writer reconciliation marker. Process
startup also refuses the terminal u64 epoch before native initialization or any
gameplay, since it cannot admit a later durable save. A last representable save
is preserved without allowing another mutation-capable session. Process
or service restart begins from the operator's configured epoch; if that has
become stale, exact resume fails closed. The operator must supply the last
confirmed exact epoch rather than automatically discovering one. Hard process
termination before a confirmed save is not a durability guarantee. A marker or
retained in-memory failure is not proof that unsaved edits reached storage.

Owned writable persistent storage must be explicitly approved and provisioned
before enabling the opt-in. For f8050228 the human approved the existing service's
owned `/app` directory with the explicit fresh epoch; the exact staged patch was
applied by the human and verified live. Actual authenticated sessions confirmed
generations1/2, and the human reports a placed block and the inventory total
persisted. This covers worker replacement within that container. Container
replacement loses `/app`; no persistent volume, `/pumpkin` access or durable
service-replacement guarantee was introduced. The cursor followup still needs
its own Linux checks and approved client retest; f805 has a reported snap-back bug.

Checkpoint failure, deadline expiry or uncertain directory sync returns the
owned writer fence and complete new session custody. The reconciliation marker
prevents automatic reopening. Only actual file-and-directory synchronization is
a confirmed save; closing, output drain, a generation number or process exit is
not durability. Saving stays inside the original whole-session deadline.

Original offline tests cover per-item conservation, bounded split/merge/move and
hotbar traces, stale/replay and staging failure, selected placement, terminal
ownership, existing-format roundtrip, exhausted reconnect projection, strict
shape/identity coherence, save refusal and deadline refusal. Linux-only tests
exercise the real coherent save/load barrier and exact epoch. These tests do
not manufacture sealed service evidence. The separate f805 runtime and human
observations above establish only their specifically reported reconnect scenario.
Windows directory synchronization does not establish the Linux durability gate.
Actual client acceptance of the cursor followup and its supported Linux native
build remain separate validation gates.
