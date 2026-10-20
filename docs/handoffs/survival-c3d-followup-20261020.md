# C3d conservation and typed-handback follow-up

## Immutable source and ownership

Base: `7415fce12fb428ceac252780538e0fd96583289b`.
Test source: `85db565c8951adb785ff067d65bdfa247ab6d878`.
Only this note and `crates/ironleaf-host/tests/controlled_actions.rs` change.
The previous four tests and all their helpers remain a byte-identical prefix
of the final file; recorded preservation proof is in the receipt manifest.
No production, qualifier repair, menu/controller, store/session or live path changed.

Final test blob: `dadb0a488b7a75be84cfec858f212fa39d678e33`, 55362 bytes,
SHA256 `1458c46f130e92b68d30208fd13bf4262476e8c436e0b2810bdce54ca553bd02`.
Unchanged `slice.rs` blob: `98af93e4c0e2854e0405931921d52a236ad26414`.
Unchanged lock SHA256:
`0ca57ca7411d152f91746b5b10df0336a0c0329fc4e7041d027b36b4205cf532`.

ROOT reported independent review0blockers for the earlier08b..0774 component and
7415 validation note, receipt1480 bytes SHA256
`ed71e25ca86ef65686efae0a714718027ed5a729a3ba3342c97ecf282d70755b`.
That acceptance does not cover this new follow-up; independent review remains due.

## New regressions and literal conservation

Four tests were appended; the focused file now contains eight tests.

- Six placement faces, each with main and offhand, are twelve distinct earned
  scenarios in chunk(-1,-1). Cardinal targets include local x/z0 and15. Each
  starts empty, harvests two logs, discards an output-refused placement guard,
  then retries the same sequence. The expected complete world is constructed
  from literal support/target cases, independently of production face mapping.
  Commit adds exactly one target, retains support, debits exactly one of two
  logs, increments actor/world/actions once, and conserves the wood16 budget.
  The spare log makes replay at another valid empty target reach the sequence
  guard: it must refuse as Sequence, without a second block or debit. Stale
  request and repeated occupied-target attempts also retain complete state.
- Full capacity is earned from20 initial log cells, all harvested/picked up via
  the same forwards. A synthetic stack limit4 permits a bounded capacity fixture.
  One earned table is crafted/placed; the remaining wood is crafted into144 sticks
  in36 full storage slots, four cursor sticks, and two table-input planks.
  Source budget is literal wood160, stone0; destroyed and tool budgets remain0.
  An independent test-side sum uses literal stick1/plank2 weights and asserts
  custody152 plus the placed table8 equals160. No refill, injected inventory,
  replacement resource ledger, tool grant or production balance routine is used.
  Result take refuses OutputCapacity; quick result refuses CountCapacity;
  closure with cursor refuses CursorReturnCapacity; moving cursor to offhand
  then closing refuses CraftingReturnCapacity. Repeated refusals preserve inputs,
  cursor, world, counts and all request revisions. Discarding a now-valid result
  candidate preserves state, retry consumes the two inputs once, and stale result
  retry is refused without minting a second output.
- Nonempty typed handback/reopen preserves full storage, two table inputs, cursor,
  resources, ground, world and motion. The new connection invalidates the old
  request; retained table custody grants neither result permission nor reopening.
  Unsafe close retains everything. Cancellation cleanup may be prepared without
  an active attempt; discard preserves tracker history and committed sequence
  replay refuses. This is explicitly IN-MEMORY typed restoration, not a codec,
  store transaction, process restart or durable reconnect result.
- A harvest output-quota refusal credits neither item, clock nor sequence.
  Discarded cancellation preserves the attempt; committed cancellation consumes
  the unused failed-harvest sequence. A fresh start/harvest/pickup then earns one
  log, one world change and next ground ID2. Repeated completion cannot duplicate it.

These are direct semantic host tests. Complete block/entity/motion/menu transport
reservation and actual native activation remain outside their evidence.

## Failed receipts and corrections

All failed outputs remain hash-bound below; no test was ignored to obtain green.
Initial fixture runs used cells outside the centered actor's reach, then outside
its distinct two-unit spherical pickup limit. Fixtures were redesigned around
20 nearby logs and stick crafting, without changing either production reach rule
or source/custody authority. Initial12-face capacity used one log; final cases
use two so an alternate-target replay can specifically prove sequence refusal.

The next RED was a new test assumption that cancelling with no active attempt
must refuse. Existing cancellation supports sequenced cleanup in that state.
The corrected test explicitly asserts discarded cleanup retains history and
committed cleanup refuses replay. The failed version is retained as
`05-failed-source.rs`; no previously accepted assertion was edited.

Strict clippy then rejected four redundant i32 conversions and a constant-only
budget assertion. The conversions were removed; the constant assertion was
replaced with an observed custody sum checked against literal152/160. That failed
source and output are retained. Final focused and complete host checks ran after
these corrections. No production bug or required path extension was found.

## Final checks and process custody

One allocated Rust slot; global allocation stayed qualifier1 + this1.
Every Cargo check used `--locked --offline -j1`, test execution one thread, with
1200-second check timeout. Explicit existing binaries:
`/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/`.
Per-command `RUSTUP_TOOLCHAIN=stable-x86_64-unknown-linux-gnu`,
`RUSTUP_AUTO_INSTALL=0`, explicit CARGO/RUSTC/RUSTDOC and that bin first in PATH.
Cargo cache `/workspace/tooling/cargo`; target reused from this lane only at
`/workspace/c3d-validation-20261020/target`; owned temp
`/workspace/c3d-followup-20261020/tmp`. No install, component update, fetch,
persistent setting change or toolchain deletion occurred in this milestone.
The previous auto-install incident and both retained toolchain directories remain
as documented by the prior handoff; this receipt does not erase that incident.

Final focused run:8 passed,0 failed,0 ignored. Strict host all-target clippy with
`-D warnings`:exit0. Final full host suite:303 passed,0 failed,1 pre-existing
ignored; the eight focused tests are included, not311 distinct tests.
The ignored bounded60-second diagnostic test remains separately gated.
Final fmt check and diff check passed. Source hash is identical across final
focused/clippy/full-host receipts; the latter names immutable85db565c as its base.

| Check receipt | PID | Exit | Seconds |
|---|---:|---:|---:|
| `02-followup-red-or-green` | 5256 | 101 | 0.716 |
| `03-reachable-fixture-tests` | 5410 | 101 | 0.468 |
| `05-earned-fixture-tests` | 5601 | 101 | 0.77 |
| `07-expanded-tests` | 5750 | 0 | 0.617 |
| `08-host-tests` | 5895 | 0 | 44.502 |
| `10-host-clippy` | 6258 | 101 | 0.265 |
| `13-final-focused` | 6289 | 0 | 0.668 |
| `14-final-clippy` | 6435 | 0 | 0.265 |
| `15-final-host` | 6472 | 0 | 44.221 |
| `16-final-fmt-check` | 6531 | 0 | 0.032 |

All compiler/test checks are terminal. This lane releases its ONE compiler slot
at handoff. No Java/reference/game runtime, main merge, deployment, live-save,
authentication or security-setting action occurred.

## Proposed distinct player/table projection contract — not implemented

Reference-first index/manifest at guidance
`a64776d7e8f4728d1198a2a8e3000746be4b1ebe` and existing original finite packet
`native-menu-finite-facts-70d65961-20261020.json` were consulted. Reference pin:
`70d6596173e53d4191e0b815ccc6f1af45bda098`, Minecraft26.3/protocol777/world5023/Java25.
No duplicate mining protocol audit, new source body projection or foreign import.

A future pure projection should borrow the existing complete prepared owner,
with distinct player and table variants plus explicit verified container/state
identity. It must never create a second result stack/custody owner.

| Role | Player menu | Table menu |
|---|---|---|
| Derived result |0|0|
| Craft inputs |1..4,2x2|1..9,3x3|
| Ordinary storage |9..35|10..36|
| Hotbar |36..44|37..45|
| Offhand |45|absent|
| Cursor |separate field|separate field|

**Table45 is hotbar, never offhand.** Logical player41 + table9 custody is not
native50-slot content. The finite facts leave the inherited standard helper's
exact backing-index order unqualified; do not silently claim it is newly proved.
Result display must derive from the same server recipe preview, with atomic
input consumption/output credit on take. Container/menu/state/cursor claims and
prediction hashes must bind the current connection's authority and replay state.
Full output preflight must reserve all affected inventory, block, entity and
motion/correction outputs before the single commit. Failure preserves cursor,
inputs, revisions and sequence. Table closure/full capacity must retain custody.

No numeric native menu or packet ID is claimed here. OpenScreen primitive
container encoding, registry binding, trusted title encoding, hashed-stack/input
codec details and numeric bindings need separately approved existing reference
facts before implementation. Original synthetic test IDs confer no native authority.
Future regressions should prove separate role mapping, authoritative result
changes, table45 routing, container/state replay refusal, cursor separation,
complete output refusal and nonempty close/reconnect recovery.

## Next real gaps

Independent review of this tests-only milestone is pending. Native player/table
projection and controller wiring require their separate owner/path allocation;
C5 owns store/session durability and must test nonempty serialized restart and
write-refusal retention. Single-chunk edge cells here do not prove cross-chunk
placement. The previous real-client movement/mining failure is not superseded by
these source tests or by this branch. ROOT retains release/live-save custody.

## Raw receipts

External original receipts remain at `/workspace/c3d-followup-20261020/`.
No cache, compiler output, proprietary reference body, credential or save is in
this committed note. Raw manifest: `raw-receipt-manifest.json`, 6133 bytes,
SHA256 `5053ed81221b44646105cf2b6b7410298c1e4a3a32ee078172cb67b538764821`.
The individual files it binds are:

| File | Bytes | SHA256 |
|---|---:|---|
| `01-format.json` | 408 | `75a743e85016705e39741c7a840de19f52fe51b76f0b0fad3e18a485812c2aae` |
| `01-format.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `02-followup-red-or-green.json` | 499 | `ecf25d5b2ba3bcc47f4ecab371add941f7cf914d865192b5a0cea9ab28ce639e` |
| `02-followup-red-or-green.log` | 1807 | `9888118da5c626f8218fe2ca2b25b307da93419a35a722db86d13d1a73153564` |
| `03-reachable-fixture-tests.json` | 406 | `3843d491b666403c695645e09228314e1bd35eba066f27982c6e62d111670bb6` |
| `03-reachable-fixture-tests.log` | 1572 | `1a93f12eeed075bf2aa131405fea53422ca3ce62c04a2ba5554517d15182ccd3` |
| `04-format.json` | 384 | `678e138fcf078c67670eb5f7edc23e6c9130fdc6c2cd4e263ca063ad436e6feb` |
| `04-format.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `05-earned-fixture-tests.json` | 459 | `f449f28fe0a32daab817735519f2fbaa87c88816605a47468b45b0c105e40d6d` |
| `05-earned-fixture-tests.log` | 1685 | `e182d2794929661713401a00020f31439f6b73f004c9c62926851b121517262d` |
| `05-failed-source.rs` | 50531 | `fe7b022f40ad0949971fff1ce6532d8f3197c86b132ec7d8259ac90a7473229f` |
| `06-format.json` | 384 | `f473f0e47464e8863b52c2148b14f5967e43f71689cbcde1affa4ebeba230d5c` |
| `06-format.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `07-expanded-tests.json` | 458 | `a604640392cb79aa5ac8148093cc0b35e951a7a41aee0d1dc9dcb6b61ff44ffd` |
| `07-expanded-tests.log` | 1149 | `10c963eb00091ce3f70c69d7ebd24bc456e5a8f65492de97355b4cf334ca75cd` |
| `08-host-tests.json` | 419 | `c69a782e5d71690e01d43797ed2d5c8257ba978932715eaeab7df868ffb06d07` |
| `08-host-tests.log` | 41257 | `b67f175c2e93a8a3ae865216059b0f740ac6418a51c27b5c99fd0b4729926d25` |
| `09-original-preservation.json` | 251 | `1accdabc09f8829a71a32334a0be556f178e18cbbe0579e8046e8c6b9f475202` |
| `10-host-clippy.json` | 445 | `6da305e6e41e4455c10c9443fffa2a8e492bbc99edff571f8c388409809808e5` |
| `10-host-clippy.log` | 2602 | `014681fec9f021190a8304ad93436fd9313113ab232f2826478b536f48826e11` |
| `10-lint-failed-source.rs` | 54820 | `3cb7baa042ba63e31a4501d5990b2354dc0c3048219cdccc1f25fe4cfdc6174d` |
| `11-fmt-check.json` | 399 | `0690df442c86850ae8e6c312891eb371378d447a7d58399214bd4f1055e28ca4` |
| `11-fmt-check.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `12-final-format.json` | 384 | `6b6c915c7385c7e00a34c58cf2e71e75ad060080d4dc026fbdb63f366d65a29a` |
| `12-final-format.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `13-final-focused.json` | 458 | `95f1b6a5b05f7ec3b2b99616c77b48e9293e4d003230cb0793652f10addfcd5d` |
| `13-final-focused.log` | 1149 | `81b88c7850319420e8c4fe8c9041278066984fb61743ced2ef5bd589fb4d03dc` |
| `14-final-clippy.json` | 443 | `c318427afbfeb8eaf2b78dc71ad041bd7ef65975baaf3f2f3360efb7747ea9d6` |
| `14-final-clippy.log` | 158 | `120f3114f78390c2d76cb258969da6c08b15bd39e49b644972840ba82875901b` |
| `15-final-host.json` | 419 | `8bd2d7b2eda466b90816d21924cb6045a3faaff066c05f0b1ea869401a76b3d8` |
| `15-final-host.log` | 41257 | `ef19708e98f9b1997755583ac5bb0a810ab017c9442c8f711f7ab926f1ef3fb4` |
| `16-final-fmt-check.json` | 399 | `3dd5b01087b19ce64b5121e9f48f656bf397d09997153f7c7a80cc38598b3252` |
| `16-final-fmt-check.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `17-final-source-custody.json` | 590 | `d5273e9717e4d9b0b9805405b07ed21fd3c6e1a7f57a41729f4d7b281533a26b` |
| `17-final-source.rs` | 55362 | `1458c46f130e92b68d30208fd13bf4262476e8c436e0b2810bdce54ca553bd02` |
| `18-diff-check.json` | 30 | `a94be43445519aec351e9646ee9c8330c642d23fe31d011d330049b6e662ebe6` |
| `18-diff-check.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `run_check.py` | 1477 | `db9ffeb435fa10b22fa657745fb8da0577c975311f50e7c998765ee63b97180d` |
