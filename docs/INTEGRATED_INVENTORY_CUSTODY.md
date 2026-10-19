# Controlled inventory and terminal session custody

The original controlled player model has 36 storage slots: hotbar 0 through 8,
then storage 9 through 35. Player menu slots 36 through 44 map to the hotbar;
menu slots 9 through 35 map to storage. Crafting, equipment, offhand, drop,
creative item creation and arbitrary component patches remain unsupported.

Inventory/cursor actions stage a bounded complete candidate under exclusive
ownership. The host encodes and admits the preview output before the infallible
commit publishes inventory, cursor, actor revision and action allowance together.
Dropping a preview after encoding or output admission failure changes none of
those live fields. Accepted no-ops advance the menu sequence; stale or replayed
sequences reject without mutation. Selected-slot placement debits the same
authoritative Inventory. Closing returns carried items to compatible storage;
if capacity is unavailable, the cursor and every live slot remain owned.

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
opt-in durable path is necessary for that acceptance scenario; Railway storage
provisioning and live deployment remain separate, unfinished work.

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
not manufacture sealed service evidence or prove a real authenticated reconnect.
Windows directory synchronization does not establish the Linux durability gate.
Actual client gameplay, supported Linux native builds and authenticated
disconnect/reconnect execution remain separate validation gates.
