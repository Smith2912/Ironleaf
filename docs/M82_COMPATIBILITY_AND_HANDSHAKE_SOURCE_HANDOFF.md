# M82 bounded compatibility and handshake source fixes

Base: private M81 `6e246f871810c91d7557fc8557293feb86b5b7b6`.
Source changes address concrete defects; admission remains closed before effects.
Read M81 launcher handoff and root AGENTS. No runtime receipt transfers to this pin.

## Corrected source behavior

The normal launcher now polls its actual retained `ConnectionAdmissionOwner`
before calling the service/session bridge. `poll_io` must report `cipher_ready`
after the actual challenge write and response processing. Previously the bridge
required a cipher pair that this source path had never progressed. A finite
4096-poll scheduler checks original auth deadline/cancellation before each poll;
actual owner checks retain socket/cipher quotas. Expiry, closed transport and
refusal fault/cancel the owner. Only actual readiness proceeds; pure mock
scheduling tests manufacture no cipher, identity or authenticated receipt.

Configuration ClientInformation and existing codec-bounded CustomPayload are
accepted as optional, nonprogress events during all four active configuration
phases. CustomPayload is borrowed opaque data, including a bounded brand message;
no channel semantics, registry mutation or permission follows from accepting it.
Malformed identifiers/payloads remain refused. Every accepted frame spends the
existing cumulative maximum64 allowance; completion refuses further config input.
KnownPacks selection and Finish ACK retain exact output-drain/phase requirements.

Retained configuration tails are classified before newly scheduled output drains.
A fragmented retained frame holds output while completing in its original phase.
Legal settings/payload tails therefore survive tested every-byte splits. Early
Finish ACK tails, including fragments, are rejected before output can legalize
them. Post-Finish coalesced Play tails still fail the strict bootstrap boundary.
Input/bytes/polls/deadlines remain bounded; no counter resets or credit refunds.

Structurally valid movement during loading or awaiting correction is consumed
without applying or queuing position/rotation/flags/model effects. Correction
custody, world/actor revisions, inventory and action receipts remain unchanged.
Malformed/nonfinite movement and nonmovement phase violations remain refused.
Deferrals spend existing host input allowance; after Play starts they also spend
the same sixteen complete-envelope allowance. Regression verifies exhaustion
while correction remains pending. Sixteen envelopes/whole<=30s is not ordinary
play readiness and has not been enlarged.

Before run-directory creation, the existing empty parent and ancestors are now
validated for symlinks/legacy markers/overlap. The created root is revalidated.
This stricter first-run check is not a concurrent reservation, restart persistence
or automatic stale-file cleanup. Scheduler sleeps now cap by next wake, remaining
original whole deadline and existing10ms pause; catch-up remains at most one.

## Validation and packaging

Rust1.99.0, max2 jobs: format/check,816 default workspace tests, workspace and
normal native-http all-target Clippy `-D warnings`, native test linking with
`--no-run`, and native-feature release build passed. Explicit supplied OpenSSL3.5.9
prefix/vendoring disabled; no stack install/substitution. Native-feature tests,
application/native/TLS/client/worker runtime remain UNRUN. Optimized closed-gate
release still lacks native DT_NEEDED entries; this is not loader qualification.
Logs `/tmp/ironleaf-m82-{workspace-tests,workspace-check,workspace-clippy,
native-clippy,native-no-run,native-release,fmt,driver-tests,notice-tests}.log`.

Image source now requires exact offline dependency/distribution notice inputs,
verifies copied bytes and root lock binding, and retains root notices, license
inventory, provenance and third-party bundle. Final collector synthetic checks
cover hashes/byte preservation/code exclusion and refusal of tamper/traversal/
overwrite. Full161-package lock scan finds five absent license texts, including
other-platform packages; this conservative inventory does not imply all enter the
Linux binary. Exact supplemental sources and pinned Rust/libgcc/CA/base-OS notice
inputs remain missing. No legal completeness or clearance claim follows.

Separate exact-M81 build-only attempts passed pinned base pulls,148 native hashes
and source copy, then failed Cargo registry DNS before compilation. No final image
or digest exists. Root's duplicate attempt was stopped when external reviewer
became sole build owner. No network/security fallback or blocked runtime reroute.
M82 notice recipe itself is unbuilt. GitHub checkout lacks ignored native-input
and notice-input; it needs a prepared approved private input/context and supported
registry/dependency access. Root repository is required build context; wrapper
accepts no argument override and refuses legacy `/pumpkin` mount.

## Deferred source defects versus platform evidence

Independent source tasks still needed: sealed-owner restricted membership before
staging Finished; KeepAlive correlation tied to actual full-frame DeliveryOwner
receipt, with explicit cadence/timeout/loading policy; bounded shutdown output;
world-editor handback/checkpoint/resume and supported spawn selection. Runtime
currently closes abruptly; its reserved shutdown segment is unused. Fixed fresh
run name fails reuse/restart by design. Storage support `ac1dc168154d1be140754c5d2aecfc4c0606e59a`
was delivered separately, not integrated here; it supplies only bounded root/probe
prerequisites, not durable gameplay or saved player progression. Proposed world-only
resume disposes session state; do not silently promise saved inventory/position.

Platform/supported-access resolution still required: blocked M77 qualification,
actual native/TCP/TLS same-session behavior, residual dispatcher/runtime teardown,
whole-worker cleanup/capacity/watchdog containment, target host capabilities,
registry acquisition and complete build inputs. User handles interactive client
joining. Do not recreate M77, open admission, infer host capability or mutate
Railway/legacy world. Existing deployment, rollback and backup decisions remain
unchanged; `/pumpkin` cannot supply the new root or be casually remounted.

The external acceptance patch866d9e remains unavailable after its separately
reported publication/access blocks; no indirect transfer/publication attempted.
These regression tests were authored independently in this workspace.
