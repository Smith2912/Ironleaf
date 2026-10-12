# M86 bounded terminal byte custody, source contract still gated

Base M85:f8ee41f466a8733fe8794397cb132649da14cef8. Admission remains closed.
No native/TLS/client/listener/worker runtime qualification or deployment.

Output-only quiesce is terminal: no input dispatch/read, ticks or new KeepAlive.
Existing configuration/model/control output retains its exact source across
partial writes; shared original poll/byte/cipher limits and absolute whole deadline
remain active. Observed Quiesced means eligible retained output drained, never
protocol disconnect, peer receipt, save or cleanup. Tick/poll cannot resume gameplay.
Runtime allows at most1s inside the existing terminal3s window, leaves at least2s
before whole deadline for teardown/save, and reports unconfirmed drain separately.
Blocking teardown/I/O is still unqualified; reservation is not timing proof.

New bounded final-frame byte interface requires actual Play plus observed
quiescence, one canonical single uncompressed frame<=512 bytes, and same retained
frame on retries. It stages once, charges existing polls/bytes, writes only its
remaining suffix, preserves the last actual count across intentional transport
close, and closes on errors/deadline. Native bridge uses existing reserved
stage_shutdown_output and same socket/ciphers/cumulative ledger. It deliberately
does not recheck closed session after the successful final native write count.
These bytes/metadata provide no authentication or packet-meaning authority.

Recorded finite Play facts/codec STILL lack a disconnect ID/component encoding.
A fact request is pending. No layout is guessed and the normal launcher emits NO
final Play frame; reserved final credit bridge is compiled only pending that
reviewed contract. Synthetic0x7fff final-frame test claims byte custody only,
not Minecraft disconnect compatibility. Transport close is not protocol success.

Missing KeepAlive host regression now passes: scripted transport with a bounded
local5.05s cadence wait, partial outgoing writes and then coalesced refused
movement/correlated response/deferred movement during correction. Exactly3 Play
envelopes charged, controller acceptance independent of model, pending correction/
position/flags preserved. No socket/native/auth execution or clock bypass.

Unconfirmed CLI terminal-world failure now retains its ALREADY owned writer marker
on drop/exit. This requires no new write/overwrite/retry. Existing target/temp
artifacts are preserved, and both future fresh/resume opens refuse the marker
until explicit reconciliation. Actual owner/editor/store custody remains in the
API failure while alive. The fence is NOT recovered unsaved bytes or durability:
process exit can still lose in-memory edits. Robust recoverable storage/operator
workflow requires a separate bounded I/O policy and actual containment/storage
qualification. No automatic stale marker deletion or legacy-data operation.

Rust1.99.0,max2 jobs:854 default workspace tests, format/check, workspace/native-
HTTP all-target Clippy-Dwarnings, native test linking--no-run and release build
passed. Additional pure/synthetic checks cover quiesce read/tick refusal, partial
final suffix/stage-once/final count and persisted reconciliation-marker refusal.
Logs /tmp/ironleaf-m86-{workspace-tests,workspace-check,workspace-clippy,
native-clippy,native-no-run,native-release,fmt}.log. No registry/lock changes.

Remaining implementation/fact gates: reviewed Play disconnect packet contract and
actual launcher final-frame call; robust bounded recoverable-unsaved-data policy.
Remaining platform gates unchanged: M77 must not be recreated/rerouted; native/
TCP/TLS/same-session behavior, residual dispatcher/runtime and whole-worker/I/O
cleanup/capacity/watchdog/host qualification, user client joining. Image/native/
notice/registry inputs unresolved; no M86 image. Main/Railway/legacy world unchanged.
