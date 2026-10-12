# M85 explicit bounded world-only resume

Base M84:6d7b697abbce3bde9a95f87376b44df403d14951.
Normal source now supports `--resume-world ROOT --epoch N` separately from
`--fresh-world ROOT`. Modes cannot mix; fresh+epoch, missing resume epoch,
zero/terminal/invalid epochs fail. Nine bounded arguments maximum, literal root
policy unchanged. Fixed world namespace is explicit `IRONLEAF-WORLD01`, not
account identity. Wrapper uses explicit fresh/resume config and expected epoch;
no mount, service, credential or deployment changes were made.

Resume preflights known regular checkpoint only, acquires writer, compares
content-only probe to trusted expected namespace/epoch and then strictly loads
with a NEW actual sync barrier. Nonempty actor/identity tables are rejected by
zero allowances before staging, not discarded on load. No guessed epoch, missing
file fallback, regenerated slab, unknown-file cleanup or Anvil conversion.

While the actual loaded owner and lock remain exclusive, assembly stages an
inactive bounded canonical preview. Saved default2/fill9 mapping, chunk0 and
-64..319 vertical context are checked. Supported y1 spawn checks center then
row-major256 cells for fill support and empty feet/head. No height/chunk search
or block mutation. Missing support/unsupported mapping returns the full original
confirmed owner. On success, exact prepared snapshot/revision/epoch witness is
compared; the equivalent preview becomes the single live world representation.
Original owner is consumed, original store/epoch transferred, and terminal save
uses that loaded epoch. Player inventory8/pose/counters are recreated disposable;
world bytes stay unchanged by staging. Saved player progression is NOT promised.
Fresh remains new-root-only. Real namespace/epoch sync receipts, not close or
matching metadata, establish storage confirmation.

Two M84 review defects corrected: terminal reclaim rejects wrong chunk BEFORE
publication and returns editor/store custody; gameplay stops at second27,
reserving3 seconds INSIDE unchanged whole30 budget for teardown/save. Auth<=10,
16 complete Play envelopes and cumulative cipher budgets remain unchanged.
Checks before/after save remain cooperative, not I/O preemption. File/directory
sync and whole-worker/watchdog timing must still be qualified on target host.
CLI world failure exits74, reports actual sync-confirmation state, refuses further
play and preserves disk artifacts; it explicitly says dropping failed custody/
process exit can lose unsaved memory. No retry, cleanup, false durability or
crash-recovery guarantee is introduced. Robust unsaved-data/operator recovery
remains a separate implementation/host acceptance requirement.

Rust1.99.0,max2 jobs:850 original default workspace tests, format/check,
workspace/native-http all-target Clippy-Dwarnings, native test linking--no-run
and release build passed. Synthetic tests exercise edited old spawn preserved
with new spawn, exact world witness, disposable starter inventory, epoch advancement,
no-support/unknown mapping custody, wrong chunk no publication, explicit CLI modes
and unchanged deadline reservation. Existing session-bearing load refusal tests
remain green. Logs /tmp/ironleaf-m85-{workspace-tests,workspace-check,
workspace-clippy,native-clippy,native-no-run,native-release,fmt}.log.

Admission stays uninhabited/closed. Native/TLS/client/listener/worker runtime and
M85 image remain UNRUN. Shutdown remains abrupt: supported Play codec lacks the
needed disconnect packet contract, so reserved shutdown credit is not spent and
no layout is guessed. Solicited KeepAlive host/coalescing/correction regression
still pending. Platform M77 must not be recreated; native/TCP/TLS, whole-worker/I/O
cleanup/capacity/watchdog, host and client gates remain unresolved. Image/native/
notice/registry inputs and legacy backup/rollback decisions remain unchanged.
