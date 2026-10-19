# Independent action-custody review

Reviewed branch: `fix/play-action-custody-20261019`, base
`b620bec221b62d2373c144732026fa3bc603aa6c`.

No blocking findings in the reviewed runtime change, selected tests and evidence
boundaries. The repair distinguishes unsequenced client controls from ordered
predicted effects; it does not relax the existing gameplay model or admission.

## Evidence and custody boundary

Independent finite inspection of the pinned26.3 packet constructor shows that
its three-argument overload supplies literal sequence0. Named client call-site
references use that overload for direction1, abort2 and item controls4..8, while
predicted START0/STOP3 lambdas call the explicit-sequence overload. These facts
establish the compatibility defect without identifying the real trace's
undisclosed action or sequence. The outside-graph audit is
`/workspace/IRONLEAF_ACTION_CUSTODY_REVIEW_METADATA.json`, SHA256
`371d1e462a5dd2728f6a6febe28b893080d343b4b96153fd65599d7f0b78a3da`.
No reference class execution, decompilation or implementation translation occurred.

PreparedControl can change only the current attempt. It cannot write the
prediction high-water or pending ACK. Direction controls with sequence0 retain only a
matching target and actor/world revisions. Matching abort can clear stale custody
without granting a world effect; absent/mismatched control preserves custody and
returns refusal/correction. No zero control can create, retarget or finish a
break. Zero item controls remain unsupported operations with preencoded full
server inventory correction; they neither mint items nor produce a new ACK0.

Positive prediction ordering and the existing START/STOP, placement and UseItem
paths remain intact. Replayed zero START/STOP after a positive watermark still
fail closed. Malformed/noncanonical/negative/trailing bodies remain rejected.
The driver routes Action29 correction controls only after Play has already begun
and readiness subsequently becomes false. The driver-only bootstrap method also
requires loaded+batch, a pending teleport and empty output queues. Initial
bootstrap admission is fully unchanged, even after loaded+batch but before the
first position ACK. This avoids generating new inventory correction output under
the fixed Bootstrap reservation: later controls spend existing Play-phase/native
charges and reservations, with no phase borrowing or extra credits. Gameplay
exempts only fully decoded zero controls1/2/4..8 from the pending position gate. They cannot clear the correction or establish readiness. Movement
stays deferred; new predictions, placement and item use remain blocked until the
exact correction ACK. Output-drain gates and post-start envelope/rate/native
charges still apply even while readiness is false. The second saved baseline,
`/workspace/action-correction-before.log`, confirms ordinary zero ABORT previously
closed while correction was pending; it does not identify the live subaction.

Existing readiness/teleport authority, frame/envelope/native-hook charges,
rate/IO/poll/deadline limits and one-time cleanup are unchanged. New correction
output remains within the existing conservative outgoing budget; no quota or
authentication/cipher policy is widened.

## Diagnostics and privacy

Fatal errors gain closed static sequence/payload/pending-position categories.
Movement corrections retain only an enum label such as ground-height or step-limit;
no coordinate, payload, identity or error debug dump is logged. This is a sticky
historical last movement refusal, which can survive later successful movement;
it does not prove the current frame or terminal error's cause. Movement remains
ground-only and bounded; the witness grants no jump/sprint authority.

## Independent validation

Each command used the installed toolchain, `--offline --locked` and
`CARGO_BUILD_JOBS=1` within the two-job aggregate limit:

```sh
cargo test --offline --locked -p ironleaf-integration --test action_sequence
cargo test --offline --locked -p ironleaf-host --lib action_custody_tests
cargo test --offline --locked -p ironleaf-playtest-host --lib session_diagnostics
```

All26 distinct selected tests passed:7 custody tests,17 actual bounded-driver regressions
and2 safe-formatter tests. Cases preserve pending positive receipts through all
zero controls, prove same-target cancellation/direction and mismatched-target
noncancellation, retain strict replay rejection, exercise correction/ACK before
continued digging, cover coalesced ABORT+ACK at50 splits, preserve cancellation
after ACK, reject wrong ACK and predictions before ACK, retain initial loaded/batch
gates, test every frame split and fragmented STOP, and reject malformed
controls without partial model/receipt effects. The movement witness tests retain
the existing correction and no gameplay effect. These are original scripted/mock
source tests; no account/socket/native/game/reference execution is implied.

## Consolidated goal boundaries

The inventory and worldgen next-step audits are reviewable plans, not completed
runtime features. Inventory pickup/split/merge/swap requires the proposed shared
cursor/storage transaction, state/revision checks, conservation and preencoded
atomic commit; current clicks still refuse and resync. Vanilla same-seed parity
requires frozen authoritative settings/mappings, a separately authorized reviewed
exporter/golden corpus, release-specific original generation and capacity review.
The current comparison harness and synthetic slab do not supply those inputs.
Their documentation correctly distinguishes audit completion from functionality.

## Separate artwork and remaining gates

The Living Iron favicon is still blocked. The selected Library metadata and
sanitized retry receipt identify the same authorized asset, helper exit1 and
generic download-failed error with no exposed HTTP status. No original bytes were
installed; the preparation remains outside the repository/build graph. Its stated
SHA256 matches the retained preparation. No substitute art or status runtime
change appears in this branch. Successful authorized asset materialization and
actual decoded64x64 image/status validation remain separate requirements.

Actual client acceptance on the exact eventual candidate remains unverified.
The live trace establishes packet41/payload11 but not its subaction/sequence;
this deterministic regression must not be presented as proof of that exact live
cause. Broader survival/physics/item/inventory/worldgen gaps remain as documented.
This reviewer performed no commit, push, merge, image build or deployment.

## Final combined checkpoint and evidence seal

Reviewed the final integration narrative, reproduction, PR/results, provenance,
consolidated goals and inventory/worldgen/favicon next-step documents. The combined
checklist distinguishes the source/mock repair from unfinished real inventory,
branding and parity. Actual `/goal` activation is not claimed: no supported worker
goal setter is exposed in the available tool catalog and the documented existing
control socket is absent. This review performed no goal-control mutation or
replacement daemon launch.

All seven saved evidence logs match the Results JSON's exact size/SHA256 entries.
Independently summed the parent-run final logs:950 workspace passed/0 failed/1
ignored,40 Railway passed/0 failed and17 custody regressions passed/0 failed.
The final Clippy log ends successfully; the integrity log records3 passing tests.
These broader results are parent-run evidence, separate from the26 independently
selected Rust tests above. Cargo.lock matches its recorded unchanged SHA256.
`git diff --check` passes. No actual client, image-build, favicon installation,
inventory rearrangement or generation-parity success follows from these checks.

The following table binds every changed/new deliverable except this review itself.
Hashes establish identity; they are not a substitute for the remaining live,
asset and reference qualification gates.

| Path | Bytes | SHA256 |
| --- | ---: | --- |
| `crates/ironleaf-host/src/action_custody_tests.rs` | 21479 | `9d1b98264453cb4f5adbdfc14bf94f14213a415aef9207b71640b339759f8baa` |
| `crates/ironleaf-host/src/candidate_bootstrap.rs` | 21059 | `f116d75536902a6bafcc4b0ba1a7d0f40ebf8b6ff862bdc19bdeaf8f1bd2da93` |
| `crates/ironleaf-host/src/diagnostic_connection.rs` | 43207 | `f008d323d5596322a45a763b1d27b751a15837fe2f902eee71f289185c2b6d1d` |
| `crates/ironleaf-host/src/gameplay_slice.rs` | 36166 | `15753efe96bd778294afe11a7046aeec500dcc48319de243e6434559c36fe7b4` |
| `crates/ironleaf-host/src/railway60_tests.rs` | 30153 | `de46f4befceb4181f08e0ba5308fccd7f9f0f97df3c87bf4ad5b54aea99b8847` |
| `crates/ironleaf-integration/src/action_sequence.rs` | 8303 | `b2791ad72109bb73b8c916399dbc1e6f5bdf15ddb4b58d5673310bddd06831e9` |
| `crates/ironleaf-integration/tests/action_sequence.rs` | 9891 | `b9aea4e490a54e064835e8165a6993605b89a3d7310a4da9cafa9bf5c1045549` |
| `crates/ironleaf-playtest-host/src/session_diagnostics.rs` | 5764 | `9393402b31fb5753ab40a40882180e77703c43c2f03dac4d0b871a8e240b5087` |
| `docs/ACTION_CUSTODY_INTEGRATION.md` | 5341 | `da5fb47f6d9697383a57be14b2fe5c55f8c4126ebb0f0064c6e8bec29c340eac` |
| `docs/ACTION_CUSTODY_PR.md` | 1412 | `a0677c5709808b523479423b3a27dd3c30b43719d7e8801a4432030b1c0d2635` |
| `docs/ACTION_CUSTODY_REPRODUCTION.md` | 2312 | `ace1f1e4cc740fa699d9a37c109821019ef4068a6f6dc730f6de0b3ff7415623` |
| `docs/ACTION_CUSTODY_RESULTS.json` | 3191 | `1be0c9b289a09e6af874be11e447e403cd2b38e307037e0a7acf4317574244c6` |
| `docs/CONTROLLED_CHUNK_GOALS.md` | 5543 | `eefa46413c1544f8e78b3f080168f1d7f496f124bdb8a72cb10c17dbd642c966` |
| `docs/CONTROLLED_CHUNK_INVENTORY_NEXT.md` | 17132 | `5a197a9d5bbb5058f868913777ba7a29e2203060ed6d7e0dc2aeaf84d2187a53` |
| `docs/LIVING_IRON_FAVICON.md` | 6058 | `ab26238471141d9d5ebc65f2d851c70905d6298f4100583bebbff6c9e6b0aee1` |
| `docs/PROVENANCE.md` | 49556 | `c43cbc365e61b9501f9677f6f24c4c7e33b87a72b41cd9b6ea6323981fec47a9` |
| `docs/WORLDGEN_PARITY_NEXT.md` | 11558 | `213475d5cfeacf4b086ae1ee3e393f85ebc574ab4cfef14e1b17ab3153d7b752` |
