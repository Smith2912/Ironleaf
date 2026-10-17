# M84 terminal world handback and strict storage resume APIs

Base M83:69212a02459bb756b4fb301203abaaabb0dc6f40. Reviewed source supports
ac1dc168154d1be140754c5d2aecfc4c0606e59a and9440c71f272757aa47d020538e16740de4309830
are integrated as b29ef82 andcdc371c. No native/TLS/client/runtime qualification.
Admission remains closed before effects; no Railway/world/deployment action.

A live BoundedConnection refuses consuming world handback and returns itself.
After close, consumption transfers the actual nested editor through bootstrap,
gameplay, SliceHost and FractionalSurvival. Pending output, actors, inventory,
position, profile and identity state are discarded, not persisted. Synthetic
scripted placement verifies the changed editor survives; close is not a save or
worker-cleanup receipt.

The normal fresh-only launcher acquires its writer in the already validated new
root before native setup. At terminal exit it closes/cancels the connection,
consumes the editor, drops auth owner/runtime, then attempts world-only checkpoint
under the ORIGINAL whole deadline. Explicit original namespace is16 bytes
`IRONLEAF-WORLD01`, expected epochNone for this fresh-only path. Namespace is not
account identity. Missing/expired/failed admission before a connection exists
saves nothing; no model edits can occur in that pre-session path.

WorldCheckpointOwner reclaim compares editor persisted epoch, validates canonical
world and clears confirmation. A subsequent actual commit/sync receipt is required
before finish. Actor/identity tables and their limits are zero. Storage errors
freeze mutation/save/finish; failed admission, deadline, save and finish retain
editor/store/lock custody in typed failures. LaunchError now owns boxed terminal
failure rather than replacing it with a static error. Caller dropping a failure
or CLI process exit is NOT recovery or preservation of unsaved in-memory edits.
On-disk temp/uncertain artifacts are never cleared or retried automatically.

Fresh API requires an existing empty safe root. Resume API requires exactly one
regular playable.ilpf and refuses unknown files, old formats, markers, temps,
symlinks, legacy paths and overlaps without changing them. After writer acquisition,
content-only probe is compared to explicit trusted namespace/epoch. Strict load
revalidates and obtains NEW file/directory sync before returning owner. Probe,
visible epoch and matching metadata never fabricate a durability receipt. Original
ILPF/ILPR interpretation is retained; no separate manifest or Anvil importer.

Deadline checks occur before and after terminal publication. Blocking filesystem
operations are still cooperative, not preemptible containment; a late actual sync
receipt stays recorded in the returned owner but does not extend session budget.
All16-envelope/30s/cumulative cipher quotas remain unchanged. The externally owned
worker/permit must cover residual dispatchers, runtime drop AND bounded storage I/O;
none of that host qualification is provided by these source changes.

Validation: Rust1.99.0,max2 jobs;844 default workspace tests, format/check,
workspace/native-http all-target Clippy-Dwarnings, native test linking--no-run and
release build passed. Owned synthetic filesystem tests exercise real local sync
barriers, namespace/epoch refusal, world-only records, frozen temp failures and
expired-save custody. These are not target-host crash/durability or native evidence.
Logs /tmp/ironleaf-m84-{workspace-tests,workspace-check,workspace-clippy,
native-clippy,native-no-run,native-release,fmt}.log. No registry/lock changes.

Implementation next: CLI/runtime resume mode, semantic mapping validation and
bounded supported-spawn selection for saved edits; returning resumed editor into
model assembly without losing custody on staging failure; bounded shutdown drain;
solicited KeepAlive host/coalescing/correction regression. Current CLI explicitly
fresh-only and fixed run name refuses reuse/restart; storage resume API alone is
not resumed gameplay or saved player progression.
Access: executor disconnect notification was followed by successful capability,
file/Git reads and all checks in SAME checkout; no migration/duplicate writer.
Image/native/notice/dependency-registry inputs remain unresolved; no M84 image.
Qualification: blocked M77 must not be recreated; actual native/TCP/TLS/session,
whole-worker cleanup/capacity/watchdog, host and user client joining remain unrun.
Legacy service, volume, rollback and backup decisions remain unchanged.
