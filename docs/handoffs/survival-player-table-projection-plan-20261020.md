# Borrowed player/table projection plan

Status: TYPED PUBLICATION/VIEW CONTENT STAGING CHECKS PASSED; successor review pending.
Base `6a0e0dba11b448c3c0676586a7a58a7d8357ec7e`; Rust source checkpoint
`d35243cf910a0802f13f2da4c89b2949fc128499`. New staging verifies the supplied
private stamp against its live publication guard and semantic menu-kind agreement.
It returns body bytes only and commits neither guard. Network/semantic-owner
attachment, replay admission, complete output and native activation remain separate.
Compiler allocation returns to ZERO at handoff.

The integration owner reported zero blockers for82792b7d, verifying remote head,
two-path scope, test hash and original unchanged prefix without rerunning tests.

## Current typed-publication/semantic-view staging composition

Integration reported6a0e0dba reviewed0blockers before this allocation. Conflict
preflight verified a clean isolated branch, exact6a0e0dba local/remote head and
absent new test path. Changes are limited to survival_projection.rs, new
controlled_bound_menu_content.rs tests and this note. Publication/replay/custody,
codec, controller, live/release and persistence owners remain unchanged.

Reference first: reused the existing guidance index/manifest and prior exact
container/table facts. An authenticated pinned read reconfirmed
`reference/26.3/src/net/minecraft/network/protocol/game/ClientboundContainerSetContentPacket.java:11..17`,
blob `a7973e538450a4fd254793cc3262006cf0dd2ab8`, at
70d6596173e53d4191e0b815ccc6f1af45bda098. Field order remains container ID, state,
optional stack list and separate cursor. No new numeric native binding, source
import, duplicate mining audit, decompilation or runtime was introduced.

### Checked staged-body API

New `stage_bound_current_menu_content` and `stage_bound_prepared_menu_content`
require the actual typed `PreparedMenuPublication`, a private-field
`ControlledMenuPublication` stamp and the actual current/prepared semantic view.
They compare the supplied stamp to the guard's EXACT candidate publication,
including private binding-origin/lifecycle identity and proposed state. The guard
itself can only be constructed through the checked binding prepares, and its
exclusive mutable binding borrow prevents publication/closure changing underneath
it. A proposed stamp must be checked against this guard, not against the previous
published state: it intentionally is not published yet.

After stamp validation, existing owner-backed projection derives the current or
post-action result, grid, inventory and cursor. Projection kind must match the
checked publication kind. Otherwise `PublicationStamp` or `PublicationKind` is
returned. Existing profile/context/codec errors remain explicit. Encoding reuses
the reviewed separate container-content encoder and the guard's container/state
values; raw caller integers are not accepted by these NEW checked entry points.
The prior unbound finite staging helpers remain unchanged, with their documented
raw-metadata scope; no production call site was rewired.

This check covers STAMP-TO-GUARD IDENTITY plus SEMANTIC KIND, not actual
semantic-owner-to-network-connection attachment. Both same-kind objects still
need to be attached by the trusted connection composer. It also grants no old
client click/replay admission: the existing history owner retains that decision.
A metadata kind match alone grants no table access, result taking, lifecycle/send
permission or complete reservation. Retained context still refuses and unreachable
active table result remains empty under the semantic owner rules.

Each method borrows both applicable candidates and returns ONLY staged BODY
bytes. It calls no commit, sends/queues nothing, advances no state/history and
reserves no other transaction outputs. Complete model/history/publication/output
admission and coordinated commits must be separately designed and reviewed.
No independent commit or complete-output claim is added by this composition.

### Literal and two-guard refusal/discard tests

Seven tests cover full literal player/table bodies and role values, separate
cursor, table45/hotbar8 versus player offhand40, and legacy byte preservation.
Player metadata is0/state1; table metadata is1/state1, directly from checked
publication guards. Expected bytes/positions remain independent literal fixtures.

Both Player and Table run candidate recipe creation, remaining-input result and
exhausted-input resultNone despite consumed matched(). Real quota1 refusal is
followed by successful staging/repeated identical bytes from the SAME live guards.
Both guards are then discarded and complete observed model state AND previous
published metadata remain unchanged. Re-preparing both with the same expectations
stages identical bytes again; neither staged guard is committed by these tests.
Trusted fixture arrangement uses existing semantic actions before this staging
scope and makes no native/earned-gameplay/complete-output claim.

Mismatches cover current and post-action semantic kind, including proposed table
open and semantic close. A matching table transition stages data but both owners
remain at their original states after discard. Foreign private stamps with
IDENTICAL numeric container/state/kind fields, stale published stamps, closed
foreign stamps, profile mismatch, invalid limit513 and quota1 all refuse without
changing either guard/owner. A closed binding cannot prepare a typed guard.
Retained table/current and partial-withdrawal candidates refuse active-menu staging;
unreachable table inputs/cursor remain present with no derived result or new take
permission. These are staged-data invariants, not a native transaction acceptance.

Final results:7focused passed in debug/release; host327passed,0failed,
1pre-existing ignored; reviewed codec regressions5passed. The focused seven are
included in327, not additional distinct tests. The ignored bounded60-second
host diagnostic qualification stays separately gated. Strict host all-target
clippy (`-D warnings`), all-target check (per-command `RUSTFLAGS=-D warnings`),
final scoped fmt and diff passed. No check failed and no corrective semantic edit
was needed. Final source hashes remained constant across all check bookends.

| Check | PID | Exit | Seconds |
|---|---:|---:|---:|
| `01-format` | 37031 | 0 | 0.032 |
| `02-focused-debug` | 37033 | 0 | 1.368 |
| `03-focused-release` | 37376 | 0 | 4.237 |
| `04-host-regressions` | 37473 | 0 | 51.767 |
| `05-codec-regressions` | 40558 | 0 | 0.064 |
| `06-strict-clippy` | 40569 | 0 | 3.179 |
| `07-strict-check` | 40667 | 0 | 2.538 |
| `08-final-fmt` | 40790 | 0 | 0.032 |

`09-preservation.json` confirms byte-identical existing binding, gameplay replay
owner, reviewed Java content codec, integration owner and legacy encoder suffix.
Only new wrappers/errors/imports and the new tests were added.
Checks ran sequentially with explicit existing stable Rust/Cargo1.99.0,
`--locked --offline -j1`, one test thread,1200-second per-check bound,
`RUSTUP_AUTO_INSTALL=0` and per-command stable selection. Owned cache
`/workspace/tooling/cargo`, target `/workspace/c3d-validation-20261020/target`,
temp/receipts `/workspace/c3d-bound-menu-content-validation-20261020/` were used.
No install/fetch, settings/toolchain changes, runtime, live/save/release action,
merge or deployment occurred. All owned checks are terminal; ONE Rust slot is
explicitly released at the final immutable handoff.

Rust source checkpoint: `d35243cf910a0802f13f2da4c89b2949fc128499`.

| Source | Bytes | SHA256 | Git blob |
|---|---:|---|---|
| `crates/ironleaf-host/src/survival_projection.rs` | 19048 | `77a45014842062a7cce2d3156687f218139f238a37a677262bcacf465e3531e9` | `4529206e0a434f048f5d35ac5e4fc7e61245a98e` |
| `crates/ironleaf-host/tests/controlled_bound_menu_content.rs` | 31178 | `9cf849557c5d0feac5a067576f1d22d466394b6880f37931b648467a589bae9e` | `aee765a39827265778ebedd82ea5a66fa4f3da66` |

Raw receipt manifest:
`/workspace/c3d-bound-menu-content-validation-20261020/raw-receipt-manifest.json`,
3498 bytes, SHA256 `905e29fe6311a39ad4476468047d94bf7948488613a32e763887a64b80b781e8`.

| Receipt | Bytes | SHA256 |
|---|---:|---|
| `00-custody.json` | 455 | `fb231f6bd8bbc977d09457e8379b1aa8e9889b967bdc688025fd1a121b62c3dd` |
| `01-format.json` | 932 | `111c65c4a1373c61828b7f89fe43450083348615f5924ea02243c080e73b167a` |
| `01-format.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `02-focused-debug.json` | 951 | `40204c30513bdb8d31d7b7f7f89c4f29c4a9b20422b5cd34809b521308661f29` |
| `02-focused-debug.log` | 1015 | `751946f1c06925de3c80b46ba4af6cabe7e2325d025555ecef99689cc58a1e6e` |
| `03-focused-release.json` | 968 | `96e8d1bcadbda053613c5c07b6b2ca755c024402f94b9071aa5db553f5a04c62` |
| `03-focused-release.log` | 1006 | `f11066885eaaec2f9303b8bce5fbfad6b473a34fe64b1b08efc6f58c9ff8d9d4` |
| `04-host-regressions.json` | 901 | `c8703a336a52ed81987f083cf5f0f87d1d991a7abab5cc3d9b1b9555be9fc498` |
| `04-host-regressions.log` | 44503 | `b454a9714b23066df833a17a0ff45e503882e4eb2b003e8feb3d1a0ef146e331` |
| `05-codec-regressions.json` | 948 | `f93b2d58e5cf4b8e6a50dcc200faea8658cacb027073aa3a8f76ee95dbd593bc` |
| `05-codec-regressions.log` | 722 | `7fa8d7774ee7f2ab38def9612a4c80db1b3a1a039c8384fd9c60c94b6fc0044d` |
| `06-strict-clippy.json` | 925 | `378d8ba809f3933d29c1b7177b8a1f7c1195e54b52f6845ce77701544b6b5b2e` |
| `06-strict-clippy.log` | 158 | `a738745f676a07ac0ead2fe415a001144ff4042f6ae7f2d6f1a69a639e39f05f` |
| `07-strict-check.json` | 888 | `65c7b75f93e28a5fca2d854c3423eb535a6e1c696ee3474556b354909f88db39` |
| `07-strict-check.log` | 158 | `041a39edb8d8ce7c01cfcbbff89b06491d79cb76c11232d68e7bc984baf94052` |
| `08-final-fmt.json` | 947 | `bb43e17a991a9434a130f9771e742367495fb1dac6d192c1226f0ec9a18e5ca8` |
| `08-final-fmt.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `09-preservation.json` | 289 | `0801991ea2bbc4de2b732680bd4edc488cd848c7a46673b9ea9555a6fe4dfeb7` |
| `10-host-counts.json` | 51 | `cc709d3b2aa1ebb3f8b65c3838a1e8428a5cb1dda158dc915cd25d42d7312324` |
| `11-diff-check.json` | 31 | `f412e9039b4d7597cc7ae0df5edb156c56f7701f7a57c9344704e31341e49fd4` |
| `11-diff-check.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `run_check.py` | 1810 | `e25e3a37d62a6a9eac6aa1833cd2f2b14ec9cf24546cd7aaad801385466870a5` |

Remaining gates: successor review; trusted connection attachment of the semantic
owner, binding and existing replay owner; complete output/history reservations
and coordinated commit; native bindings/OpenScreen/controller activation; C5
durability and separately approved actual-client acceptance. No earlier live
failure or live-save custody boundary is superseded by these staged bodies.

## Prior inactive connection/publication metadata implementation

Integration reported3eec80e6 reviewed0blockers before allocation. New scope is
`crates/ironleaf-host/src/controlled_menu_binding.rs`, its new integration test,
one `pub mod controlled_menu_binding` export in host lib.rs, and this note.
All existing replay/custody, projection, codec and live/qualifier paths remain
unchanged. No reset, deployment, save access or newer-live-state change occurred.

### Existing owners and reference-first findings

Existing `GameplaySlice::inventory_state` already advances checked publication
state, while its private `InventoryClickHistory` tracks complete semantic click
keys/history. Its `transact_click` preencodes/stages history before committing and
publishing. The new module stores no click keys, hashes, actions, sequences,
predictions, inventory or clock, and never clears/replaces that history.
The owner-level controlled request/custody kernel likewise remains untouched.
Existing modules were checked before adding this separately inactive metadata API.

Read the existing guidance index/manifest and retained facts first. Authenticated
pinned read at70d6596173e53d4191e0b815ccc6f1af45bda098:
`reference/26.3/src/net/minecraft/world/inventory/AbstractContainerMenu.java:960..988`,
blob `70762a6a857c34470b08ba621932a0bb0696bec5`. The relevant
`incrementStateId` method at983..986 wraps via mask32767. This implementation
uses an ORIGINAL FAIL-BEFORE-WRAP policy, with maximum state at most32767. It does
not claim the native wrap/reuse algorithm is integrated, nor that the new
monotonic table allocator reproduces the native container-counter lifecycle.
No further native allocation/handler study, imported source body, new download,
decompilation or reference/runtime execution occurred.

### Private identity, lifecycle and publication contract

`ControlledMenuBinding` is a non-Clone metadata owner constructed ONCE per trusted
connection; no restore/reset/per-packet reinitialization API exists. A private
process-local monotonic binding key distinguishes instances/reconnects, including
otherwise identical player0/state0 values. It is not an account/authentication
identity, semantic-owner replacement, clock or replay log. Allocation refuses
u64 exhaustion rather than wrapping/reusing an instance key.

`ControlledContainerIdentity` has private binding/lifecycle/container/kind fields.
`ControlledMenuPublication` has private identity/state fields and read-only getters.
Neither has a raw-field constructor, deserializer or public mutation. Copies are
observational codec metadata, not send/crafting/authentication capabilities.
`ControlledMenuKind` is reused from the reviewed semantic projection module.

Initial metadata is Player/container0/state0. `prepare_publication` stages checked
state+1 within the same identity. `prepare_open_table` requires current Player,
stages a fresh positive local table ID, a new private lifecycle generation and
checked state+1. `prepare_close_table` requires Table and stages Player/container0
with a NEW private lifecycle generation and checked state+1. Thus returning to
numeric0 does not revive a previous player identity. Table IDs are never reused
within this finite metadata lifetime. All counters are checked against their
configured bounds; error changes none of them. These are bounded original
publication policies, not native lifecycle-equivalence claims.

`check_publication` validates this binding origin, active identity and EXACT
current publication state. Wrong-instance, stale identity, stale expectation,
wrong menu operation, closed owner and counter exhaustion refuse explicitly.
This is a compare-and-publish expectation, NOT a rule rejecting old CLIENT clicks:
the existing click-history owner may admit an older client base under its policy,
then the composer must obtain the fresh server publication stamp here. There is
no second client replay/custody kernel in this module.

Each prepare returns one borrowing `PreparedMenuPublication`. It exposes candidate
metadata for existing staging APIs and consumes itself on commit. Merely viewing
or encoding a proposed stamp publishes nothing; an uncommitted stamp fails
current-publication validation. Dropping the guard leaves all metadata unchanged,
and retry proposes the same state/identity. A successful commit updates only the
metadata owner, exactly once; a duplicate old expectation then fails. Rust's
exclusive mutable borrow prevents another publication/teardown while a guard is
live. Terminal `close_connection` is infallible/idempotent and remains possible
after exhaustion; the closed metadata cannot reopen. It does not close/discard
actual model custody or perform a network operation.

Future connection integration must jointly validate semantic menu context,
existing replay admission, actual owner request, all required output/history
reservations and metadata before composing model/history/publication commits.
Committing this metadata guard alone is NOT such a complete admission or a send
permit. Metadata Table does not grant the semantic owner Table permission; a
regression explicitly proves the actual owner stays Player and unchanged.

### Tests, warning correction and final results

Six external tests cover foreign connection instances with identical numeric
values; stale/future unpublished expectations; closed/previous identities;
wrong menu operations; discard/retry/commit-once; returning to player0; distinct
reopened table IDs; configured table/state/lifecycle exhaustion; terminal teardown
after exhaustion; and actual advancement through32767 refusing wrap to0.
They also use an actual controlled owner and reviewed content staging to prove
that proposed/committed publication metadata changes no inventory/cursor/table,
request, resource, world, ground, action count or semantic context.
A private unit test exercises real u64 identity-allocation exhaustion and actual
u64 lifecycle/i32 container arithmetic overflow without exposing production
counter-seeding/reset interfaces or mutating the shared global allocator.

The first focused run passed6tests but emitted a Rust1.99 deprecation warning
for AtomicU64::fetch_update. The exact output and warning-source snapshot are
retained. That call was replaced with a checked compare-exchange loop using the
older stable API, retaining the workspace's Rust1.85 compatibility rather than
requiring the newly renamed method. No lint suppression or test assertion changed.
Final focused tests were rerun after this actual warning fix.

Final6focused tests pass in debug/release. Full host:320passed,0failed,
1pre-existing ignored. The six external and one private new tests are included
in320, not additional distinct tests. The ignored bounded60-second diagnostic
qualification remains separate. Strict host all-target clippy (`-D warnings`),
check (per-command `RUSTFLAGS=-D warnings`), final scoped fmt and diff pass.
Every check reached terminal exit0; the initial warning receipt is not omitted.
Final module/test source hashes stayed constant across the post-fix checks.
`10-preservation.json` proves only one lib export and byte-identical existing
GameplaySlice replay code and projection implementation.

| Check | PID | Exit | Seconds |
|---|---:|---:|---:|
| `01-format` | 32863 | 0 | 0.032 |
| `02-focused-debug` | 32865 | 0 | 1.775 |
| `03-format` | 33206 | 0 | 0.032 |
| `04-focused-debug` | 33209 | 0 | 0.868 |
| `05-focused-release` | 33539 | 0 | 3.727 |
| `06-host-regressions` | 33616 | 0 | 53.957 |
| `07-strict-clippy` | 36583 | 0 | 5.69 |
| `08-strict-check` | 36678 | 0 | 4.698 |
| `09-final-fmt` | 36797 | 0 | 0.016 |

Sequential checks used installed explicit stable Rust/Cargo1.99.0, one compiler
job, one test thread, `--locked --offline -j1`,1200-second per-check bound,
`RUSTUP_AUTO_INSTALL=0` and explicit per-command stable selection. Owned cache
`/workspace/tooling/cargo`, target `/workspace/c3d-validation-20261020/target`,
new temp/receipts `/workspace/c3d-menu-binding-validation-20261020/` were used.
No install/fetch, settings/component change or rollback occurred. No Java/game/
reference runtime, native activation, send, live/save/release or deployment work
occurred. All owned processes are terminal and ONE Rust slot is released at handoff.

Rust source checkpoint: `02f946dfa55385d73cab5af8e6556071701582b5`.

| Source | Bytes | SHA256 | Git blob |
|---|---:|---|---|
| `crates/ironleaf-host/src/controlled_menu_binding.rs` | 10586 | `e596c2792cc86d9f8c465cd64adaa1b6449082e1d8762d88a72ef700879f0812` | `01fb75e799b1fcddec30fe749c0ee572944b3e40` |
| `crates/ironleaf-host/tests/controlled_menu_binding.rs` | 13315 | `bd94eb717128e0654e2194da6969314088a0f4c06951cd11e9be6464a719c3cb` | `03f03c279e8eb35c24c2e46ea9db7e8e2bba4289` |
| `crates/ironleaf-host/src/lib.rs` | 2220 | `4f5dc07af1c054811a461da5ef9e2dcb81c55552b69c6991d8500fa2b9d3ea19` | `dcc22b472bc981873cf55e2b8990022f04e321ed` |

Raw receipt manifest:
`/workspace/c3d-menu-binding-validation-20261020/raw-receipt-manifest.json`,
3938 bytes, SHA256 `a1022a3271939ec76a3ccb7c9782f9328ef1356d9a3287c84e71e46085bc1462`.

| Receipt | Bytes | SHA256 |
|---|---:|---|
| `00-custody.json` | 406 | `5972e6ac5b589626178b4cd398ff930042d5d5ee801f3a3829f84a56a95983a7` |
| `01-format.json` | 926 | `8676a0287b0dbdbde0490dc4fe0e6930d1a912cba1890ad2aec6aeb94fa2147b` |
| `01-format.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `02-focused-debug.json` | 941 | `a7105e78b945b8ad1c2e5b6b9fcfadd4a068eacd84281eac2668cb2f7d2fced0` |
| `02-focused-debug.log` | 1599 | `28d8d9c1596bae6d1d63e8ec432665ae4efad03aa4dccb9eafd65c81f6c7c725` |
| `02-warning-source.rs` | 10390 | `92807db8416816783108058451101d21dc17f888e045f33823dd39da328bfbbc` |
| `03-format.json` | 926 | `681fdbd2dc5effce38dd9fe9f30e77bbd0fc363dc180b09d1fe695355f21d637` |
| `03-format.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `04-focused-debug.json` | 941 | `89aadc7afea5d30059f42f72c4b32e8619267a11f5c5b49de4e6013f51a49bba` |
| `04-focused-debug.log` | 932 | `a31c8fc64c440117ce01b028c5c873f26ef5efcb506c8b2184be245694003e1b` |
| `05-focused-release.json` | 958 | `7ee040c46424fdc2ca4025be1963fb1be4f1816f3bb17780bb974e16fc8dc2cd` |
| `05-focused-release.log` | 923 | `8cf1e79fd256903c2356585aa16c88e4d567c3fb766c77b1287a22045f114dc9` |
| `06-host-regressions.json` | 897 | `cd1cfba2b7844d2162ec2a409dbf57f475d22e393def06838ef0a85e5054348b` |
| `06-host-regressions.log` | 43648 | `eeae01471f6e5be6bdc386a8688e6371dfdb287b9fe86d675a14c9f64c10a359` |
| `07-strict-clippy.json` | 920 | `23a6c64b0274b7ddfefa34f0b655797adb5a2ff528a680da48d7d933f52d48e8` |
| `07-strict-clippy.log` | 158 | `57455f01b00674fcd88ea6effe8e8d536df7a3bc54884fc7e6424e9c6ad1fe60` |
| `08-strict-check.json` | 884 | `050c5061b6e32d2731ae1c5a78aaf625ff422ffe07c6b3ae5f3e342c03352cb8` |
| `08-strict-check.log` | 158 | `6a6a0c50ea62a4cca83b3123dd16497af6a9908243df863000643de153ccde2e` |
| `09-final-fmt.json` | 941 | `97d669d66f7e9039f2318deb6923822326b07ed7f162b2639b9f206f6924418e` |
| `09-final-fmt.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `10-preservation.json` | 134 | `b1ad3add901d1d87c34e3b727534ac3ba5ea20decfc9470e368e730700919545` |
| `11-host-counts.json` | 51 | `59acd714faf4e6f8a52f63f8655ebc260429f8a937930c0a5658eb7ba5f4c39b` |
| `12-diff-check.json` | 31 | `3a5f76758fcdf64e8e08968732aadd6047bc05ecb08b42be1d398e4b3332b89b` |
| `12-diff-check.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `run_check.py` | 1800 | `3e85bdd83594f2cee2ffbce7a2b274b23e8bf05195fcfbd965149e55b2d967e3` |

Remaining gates: independent successor review; actual connection/semantic-context
attachment and existing replay-owner composition; complete model/history/output
reservation admission; native OpenScreen/registry/item/packet binding; controller
activation; C5 durability and separately approved real-client acceptance. New
metadata and staged content do not complete those gates or supersede live-state
custody and prior acceptance failures.

## Prior owner-view content staging implementation and validation

Integration reported6a7ca915 independently reviewed0static blockers, exact hashes,
three-path scope and legacy-prefix preservation. Before this new slice, conflict
preflight verified a clean isolated continuation worktree, exact local/remote
6a7ca915 head and an absent new test path. The saved/default worktree stayed at
5c30cbe7. This slice changes only `survival_projection.rs`, new
`controlled_menu_content.rs` tests and this note. No release branch, qualifier
path, controller, lifecycle, persistence or live/save path was touched.

Reference first: reread the existing guidance index/manifest and current finite
facts. Authenticated pinned reads at70d6596173e53d4191e0b815ccc6f1af45bda098 reconfirmed
`ClientboundContainerSetContentPacket.java:11..17`, blob
`a7973e538450a4fd254793cc3262006cf0dd2ab8`, and
`FriendlyByteBuf.java:584..594`, blob
`583f45cc536636cd0b7b95a099b44e48758e1867`. Content remains container/state/list/cursor;
container uses the retained VarInt helper. Table order reuses the verified helper
study below. No new binding was inferred, no mining audit duplicated, and no
reference body was persisted/imported or executed.

### Composition API and limits

New `FiniteSurvivalBindings::stage_current_menu_content` borrows the current
snapshot; `stage_prepared_menu_content` borrows the original prepared guard.
Both obtain their owner-backed projection, then build the reviewed separate
`ContainerContentEnvelope` and return only its bounded encoded BODY bytes.
Derived result0 is the current/post-action recipe preview, never `matched()`;
all46 positions and separate cursor come directly from that projection. Table45
therefore stays hotbar8 and never projects the separately retained offhand40.

Container/state arguments are RAW CALLER-SUPPLIED CODEC METADATA, not verified
active-container capabilities. The existing codec enforces finite scalar/size
bounds; this API does not acquire an identity, advance a published state, choose
packet framing/IDs, authorize menu opening, send, queue output, mutate history,
reserve a whole transaction or commit the guard. Future integration must bind
these values to actual connection/menu/replay authority and reserve every required
output before committing. A successful content body alone is insufficient for
that admission. No body send or native controller route exists in this slice.

Quota, invalid metadata, profile and retained-context failures return errors with
the original guard still available. Callers may retry staging from that SAME
candidate or discard it. On success, bytes remain staged until the caller's
separately admitted transaction. Current observation of an unreachable table can
retain its inputs with no result; retained-table custody still refuses active-menu
staging and gains no take/reopen permission.

`09-preservation.json` proves the original legacy player-encoder source suffix
is byte-identical. The reviewed content codec SHA256 remains
`d091338bffc430edebc712deda8cd2f55a06ff335440c895ae5cdbeb70a983be`;
integration source remains
`5540efc0c443587521be3d52b0b5235e61a41ab45530cc8c6329e7c8e8a62116`.
No accessor or codec change was needed. The legacy player result remains empty;
the new staged result is deliberately separate and does not change old bytes.

### Tests and actual terminal receipts

Five new tests cover complete literal210-byte player and196-byte table bodies,
all46 literal role positions, explicit VarInt identity/state headers, result versus
cursor separation and table45 versus retained offhand. Expected stack bytes are
built only from literal item-byte pairs/role arrays, without production encoding
or mapping helpers. Legacy bytes are checked before/after staging, with only the
new derived result replacing legacy empty slot0 in the separate new body.

For both Player and Table, tests stage candidate grid creation, remaining-input
recipe result, and exhausted-input resultNone despite a consumed matched recipe.
Real payload limit1 refusal, negative container/state and profile refusals preserve
the same candidate. Repeated stage calls return identical bytes. Discard leaves
complete live inventory/menu/table/world/resource/revision/action state unchanged;
retry uses the same semantic request; only explicit caller commit changes custody
once. Stale requests still refuse afterward. Retained/unreachable table cases keep
their existing authority restrictions. No assertion or prior test was weakened.

Fixtures reuse original trusted typed recovery custody, not an earned-gameplay or
native-client claim: player rich budget wood1359/stone5, table rich budget
wood1305/stone5, basic recipe fixture wood27. Derived display is never counted as
another owned resource. Tests exercise only staged content and inventory actions;
they do not prove complete block/entity/motion/ACK/output reservation.

Results:5focused passed in debug AND release; full host313passed,0failed,
1pre-existing ignored; reviewed content-codec regressions5passed. The new focused
five are included in313, not additional distinct tests. The ignored bounded60-
second host diagnostic qualification remains separately gated. Strict host
all-target clippy (`-D warnings`), all-target check (per-command
`RUSTFLAGS=-D warnings`), final scoped fmt and diff passed. All checks reached
exit0, with no failed receipt or corrective semantic edit in this milestone.
Final source hashes stayed constant through all check bookends.

| Check | PID | Exit | Seconds |
|---|---:|---:|---:|
| `01-format` | 29155 | 0 | 0.064 |
| `02-focused-debug` | 29157 | 0 | 1.724 |
| `03-focused-release` | 29496 | 0 | 4.433 |
| `04-host-regressions` | 29583 | 0 | 50.139 |
| `05-codec-regressions` | 32428 | 0 | 0.064 |
| `06-strict-clippy` | 32439 | 0 | 2.826 |
| `07-strict-check` | 32531 | 0 | 2.224 |
| `08-final-fmt` | 32646 | 0 | 0.032 |

Checks ran sequentially with installed explicit stable Rust/Cargo1.99.0,
`--locked --offline -j1`, one test thread,1200-second per-check timeout,
`RUSTUP_AUTO_INSTALL=0` and explicit per-command stable selection/CARGO/RUSTC/
RUSTDOC. Cache `/workspace/tooling/cargo`; owned target
`/workspace/c3d-validation-20261020/target`; owned temp/receipts
`/workspace/c3d-menu-content-validation-20261020/`. No install/fetch, toolchain or
settings changes occurred. No Java/game/reference runtime, merge, deployment or
live-data access occurred. All owned checks are terminal; ONE Rust slot is
explicitly released at the final immutable handoff.

Rust source checkpoint: `ce24e3b4f0d8614f9d6ba8cc583a60e5e0100c08`.

| Source | Bytes | SHA256 | Git blob |
|---|---:|---|---|
| `crates/ironleaf-host/src/survival_projection.rs` | 16947 | `6064cb6af29258e47d4b5b79f6663e8e44172db8c735b413635bc3ef839ddac8` | `4bc8dc7c9603cab7301d0c9633a73c3d227dc007` |
| `crates/ironleaf-host/tests/controlled_menu_content.rs` | 26750 | `2e654067efdb788631a61de036325d90582d67e22c07975ce91d07f762289081` | `9996b0896c7b52ba21f6be77e85488a6a04fb1d5` |

Raw receipt manifest:
`/workspace/c3d-menu-content-validation-20261020/raw-receipt-manifest.json`,
3496 bytes, SHA256 `56e8b4efe7b983123e7abf672628e573d0fb30af7cf814915052730898051af9`.

| Receipt | Bytes | SHA256 |
|---|---:|---|
| `00-custody.json` | 428 | `6c29b5956a570358e0df37eea658e0c9532812e3ac6cb5e7e74cbd297939a061` |
| `01-format.json` | 914 | `79f7ed9887b06d89883588f8f442265c8caf821cefdeb31dea585a8e46c69025` |
| `01-format.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `02-focused-debug.json` | 933 | `59dd4df58ac10c12a7e9708289cdc91c1485482484130bb427dc4f119c7ae2f6` |
| `02-focused-debug.log` | 877 | `f13938b22c2fabf11ceb14a33d268b6ad63f88722652c2c9ea89cc023623541a` |
| `03-focused-release.json` | 950 | `2795a139ad4ef83bc106894965169d920708e81ace74d77e50b38a8f16d081ce` |
| `03-focused-release.log` | 868 | `67c0d55df035b55cc83f42b72b78ed076b49ecfa1c8f637b96092234c4ca4b47` |
| `04-host-regressions.json` | 889 | `3775991cd6386e316555fa33f4bf845028fa66f777f15988fee4bd4194abe45d` |
| `04-host-regressions.log` | 42766 | `793d67e04c60e79cc8393c698a687c5611173266b3b39706eb9d8d3a05fd62f6` |
| `05-codec-regressions.json` | 936 | `66be24ebab4884825db83f3c4894ddf8b43e489ebf34a51b376e62a5e78259e6` |
| `05-codec-regressions.log` | 722 | `7fa8d7774ee7f2ab38def9612a4c80db1b3a1a039c8384fd9c60c94b6fc0044d` |
| `06-strict-clippy.json` | 913 | `3292df4cf42fb95253682d3aff6ee49cee0411343443f7d2fef0a52ca903c3be` |
| `06-strict-clippy.log` | 158 | `107aacad36785866cca04a4cef5f50ce10384d83a24b3545314007ff62da51b4` |
| `07-strict-check.json` | 876 | `b421fa582a5eec77792cc38c6dd90ffd4043c477603f44e32573bbd2efef1534` |
| `07-strict-check.log` | 158 | `9586c579399d7960cce3a3863d08458b7826841d382344fd9e07e4f2bcf1b83e` |
| `08-final-fmt.json` | 929 | `7a4c2b811bf5847ff1334c4a70a47fc0426dca0e813b7018c7794f54a73881f1` |
| `08-final-fmt.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `09-preservation.json` | 127 | `d577d7be9b55f37d3f96f190edb01e6fc76af75afef6daf7911e58e5c993b051` |
| `10-host-counts.json` | 51 | `81c73a991fb1705d921d5168f282a2cc74cf208573107f82cda8a839cd408b08` |
| `11-diff-check.json` | 31 | `ab3815710fa756148660793c032aac3dce3515bd94a14c81813ae4d981da4f00` |
| `11-diff-check.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `run_check.py` | 1792 | `1b26626c064c85a29d813a8262295215e253a6b8c342d6d63b02a05e0abe3869` |

Remaining gates: independent successor review; real container/state lifecycle and
replay binding; OpenScreen/native item/menu/packet bindings; complete output/history
reservation; controller activation; C5 durable reconnect and approved real-client
acceptance. These staged bodies are not a deployed/native survival completion.

## Prior container-aware content body implementation and validation

Integration reported39531dd5 independently reviewed0blockers. This subsequent
slice changes only `crates/ironleaf-java/src/gameplay_inventory.rs`, new
`crates/ironleaf-java/tests/container_content_identity.rs` and this note.
No role-projection, integration, gameplay release, controller, save or live path
changes. The source-only primitive gap described historically below is closed
for this finite content envelope by the following retained evidence.

### Reference-first container primitive and field order

Read the existing index/manifest and prior finite facts before implementation.
Authenticated read route: private Smith2912/minecraft-server-reference, exact
commit70d6596173e53d4191e0b815ccc6f1af45bda098, source prefix
`reference/26.3/src/`, Minecraft26.3/protocol777/world5023/Java25.

| File under prefix | Projected span | Git blob |
|---|---|---|
| `net/minecraft/network/protocol/game/ClientboundContainerSetContentPacket.java` |11..23|`a7973e538450a4fd254793cc3262006cf0dd2ab8`|
| `net/minecraft/network/codec/ByteBufCodecs.java` |111..119,220..236|`fe6d82fa48f23ecb6997228cc2b752de16298cd8`|
| `net/minecraft/network/FriendlyByteBuf.java` |584..598|`583f45cc536636cd0b7b95a099b44e48758e1867`|

ByteBufCodecs.CONTAINER_ID delegates to FriendlyByteBuf's container helpers;
those helpers delegate to VarInt read/write. The state field uses VAR_INT, which
also delegates to VarInt. Content declaration field order is container ID, state
ID, optional ItemStack list, separate optional carried ItemStack. This verifies
the container primitive and field order, not client/server handler authority.

The two primitive/helper files were transiently retrieved in the tool isolate to
locate their exact methods (33480/40905 returned text characters), then the listed
spans were projected. Blob identities bind those retained files; no new raw
full-file SHA256 is claimed. No source bodies were stored on disk or copied into
Rust; no new upstream download, decompilation, import, Java/reference runtime or
mining audit occurred. This new bounded study does not enlarge the old six-file
certificate or claim full optional-ItemStack codec/handler qualification.

### Separate finite envelope; legacy code untouched

New `ContainerContentEnvelope { container_id, content: ContainerContent }` and
`encode_container_content`/`decode_container_content` form a separate body API.
They reuse the existing canonical VarInt and finite stack/component helpers.
Exact46 inline positions cover the supported player/table shapes; the carried
cursor remains a separate final field. There is no packet/framing ID, menu kind,
OpenScreen encoding, active-container token, send permission or mutation authority.
The caller must still qualify role layout, identity lifecycle, native bindings,
state/replay policy and complete transaction output reservation.

Admission bounds are ORIGINAL NARROW POLICY: container/state IDs0..i32::MAX,
canonical VarInts, exactly46 positions, existing stack count1..64, existing plain/
default or singular finite damage-component schema, and payload limit at most512.
The native primitive itself is signed; rejecting negative/special container
sentinels is an explicit bounded policy, not a claimed native primitive rule.
Other menu sizes/components/sentinels remain unsupported. Numeric examples in
tests are literal payload values, not native registry/menu assignments.

Decoder checks payload bounds, canonical IDs/count, every stack/cursor, truncation
and trailing bytes with no list allocation. Encoder validates all scalars/stacks
and the entire bounded size before one fallible reservation. Fixed46 positions
and finite stack/VarInt widths bound its arithmetic independently of attacker
length declarations; the512-byte limit can reject dense otherwise-valid bodies.
No partly encoded message or state mutation is published on refusal.

ALL10352 bytes of the previous gameplay_inventory.rs remain a byte-identical
prefix (`09-legacy-preservation.json`). Legacy container0 bytes and nonzero refusal
are preserved. New nonzero content is not admitted through the legacy decoder;
it must be explicitly selected by a future separately reviewed integration.
No existing call site was rewired.

### Literal validation and receipts

Five new tests cover container IDs0/1/127/128/255/256/16383/16384/i32::MAX and
state-width boundaries; literal populated66-byte body/header ordering; last slot
versus separate cursor; legacy zero-byte identity and nonzero refusal; every
truncated populated prefix; trailing/noncanonical/negative/overlong headers;
wrong slot counts; exact66 versus short65 payload limit; max-limit policy;
invalid scalar/stack/component/cursor values; and dense-size refusal. Golden
expected bytes are literal and do not call the encoder under test.

Five focused tests passed in debug and release. Full ironleaf-java Rust suite:
320passed,0failed,0ignored. Full host suite:308passed,0failed,1pre-existing ignored.
The focused five are included in320, not extra distinct tests. The ignored host
bounded60-second diagnostic qualification remains separately gated. Strict
all-target clippy/check covered both ironleaf-java and ironleaf-host, with
`-D warnings` and per-command `RUSTFLAGS=-D warnings` respectively. Final scoped
fmt and diff passed. Every check reached exit0; no failed check or corrective
source edit occurred during this slice. Final source hashes were constant across
all debug/release/regression/lint/check bookends.

| Check | PID | Exit | Seconds |
|---|---:|---:|---:|
| `01-format` | 21538 | 0 | 0.032 |
| `02-focused-debug` | 21540 | 0 | 1.421 |
| `03-focused-release` | 21778 | 0 | 4.739 |
| `04-java-regressions` | 21859 | 0 | 15.88 |
| `05-host-regressions` | 25375 | 0 | 58.813 |
| `06-strict-clippy` | 28422 | 0 | 10.265 |
| `07-strict-check` | 28669 | 0 | 9.367 |
| `08-final-fmt` | 28976 | 0 | 0.016 |

Existing explicit stable Rust/Cargo1.99.0 binaries, one compiler job, sequential
checks,1200-second check timeout, `--locked --offline -j1`, one test thread,
`RUSTUP_AUTO_INSTALL=0`, explicit per-command toolchain/CARGO/RUSTC/RUSTDOC and
selected bin first in PATH were used. Cache `/workspace/tooling/cargo`; owned
reused target `/workspace/c3d-validation-20261020/target`; temp/receipts at
`/workspace/c3d-container-content-validation-20261020/`. No install/fetch,
component update, settings change or rollback occurred. No Java/JVM/game/server
runtime, merge, deployment, live save or isolated gameplay release action occurred.

Rust source checkpoint: `36e609d2b5d98e00b6bcd93426fc931a95f53a32`.

| Source | Bytes | SHA256 | Git blob |
|---|---:|---|---|
| `crates/ironleaf-java/src/gameplay_inventory.rs` | 13758 | `d091338bffc430edebc712deda8cd2f55a06ff335440c895ae5cdbeb70a983be` | `6f6998ece5df88b4c1bca1785d1ac76e5ec5d7d3` |
| `crates/ironleaf-java/tests/container_content_identity.rs` | 10781 | `30a4d4cc5b247f6071e5a23002716bcc9245be794d49e05e7d4a3b76e5d08d8d` | `9374c6065b57f0cad27eb4b87f028d1b28295831` |

All owned check processes are terminal; ONE Rust slot is explicitly released at
final handoff. Raw receipt manifest:
`/workspace/c3d-container-content-validation-20261020/raw-receipt-manifest.json`,
3656 bytes, SHA256 `6e9f1e6d565b935e26793fcf0e6f2d77ad814d8f037b2f54363afa089d857940`.

| Receipt | Bytes | SHA256 |
|---|---:|---|
| `00-custody.json` | 449 | `30e70bde7e97ac897f7dfa69be876d4e4a6595c0973d206088b9cb7f31bce393` |
| `01-format.json` | 920 | `2d8b2c3bbc084aaf425e1b77bbde57f68a50dc6d790a43a79d912e950fd6312e` |
| `01-format.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `02-focused-debug.json` | 940 | `95c0e13cea560ad03b16b5976abd91e52ee29ee11d6fe26349f6438a84179852` |
| `02-focused-debug.log` | 808 | `91ba9aca3a25b62791d5695c94e930a52485595f4da224aea234ee089a33fea8` |
| `03-focused-release.json` | 957 | `480773307fc5ac7122c9e2d00edb835cee57630cbe123bb8783da1fcc8e7e61f` |
| `03-focused-release.log` | 799 | `61bf0b6ee9091eb8855c851a941cc513920afb545152e40025dc4abe9d14f4dc` |
| `04-java-regressions.json` | 892 | `50b39d2aef1fff5fa1f03904bd7e9fbba291b8769a7122f69dcf74699d718602` |
| `04-java-regressions.log` | 37244 | `8e7b4fddcf01eeaa3fa7215111f0f435e7eeca242abd322c230158a5f9a2788c` |
| `05-host-regressions.json` | 893 | `a598e3765b5f9fe7f800f43cae07d654151b49333fc85b39f37cda39c4dda877` |
| `05-host-regressions.log` | 42049 | `c8c580815c49cf869b157e5fe911e5557fa9f15b2a744bf2537d51eb1f0b77a6` |
| `06-strict-clippy.json` | 949 | `dee66b890d79c75e232c3c27cf2f903899712a13cc7e4e843bd3933e4e3185eb` |
| `06-strict-clippy.log` | 245 | `e4d4dc52f5e279304e11c51ed38e432c474c8bdb6a520bd25f0210f583b41f7a` |
| `07-strict-check.json` | 911 | `e556f717b2a9fb65d4f58a248b7d15c0ace855fe53c2c6124a148bb0be6fc456` |
| `07-strict-check.log` | 244 | `1a0d26e9ff0c7a28a64a3a90a805d24e1996473bf6d38c73460fc78f1a55313f` |
| `08-final-fmt.json` | 935 | `0e439f1f3ca8fecd102cb82761a59c8f19e6fa8c6166ea859d6924bb889d3229` |
| `08-final-fmt.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `09-legacy-preservation.json` | 88 | `fd0f26a5f0c7852e2a5f6999a9ea1059786fc62017210a58b0e97052359d662f` |
| `10-java-counts.json` | 51 | `79f9fcbaff3a486e04ec44b0280e422aa8deb5f2f34c9465140d25b23a4d6c7c` |
| `11-final-counts.json` | 335 | `86febb762de5996c8bd37fa539bef4db6787205eefbb6509055ad4aebebeb213` |
| `12-diff-check.json` | 31 | `3228976e69f668b783c2c6dae0ee55ae1689a9891114b53d56ac883743f66f8b` |
| `12-diff-check.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `run_check.py` | 1801 | `d10da9f8a680c94172486b3fc205bc81223755a4e49cabf080e72a9fb1ea461b` |

Remaining gates: immutable successor review; OpenScreen menu-registry/title and
native packet/item bindings; connection-owned container/state lifecycle and
replay; complete output/history reservation; native controller activation; C5
durable reconnect; separately approved real-client acceptance. This is a finite
body codec component, not the complete survival/native/release loop.

## Prior pure role-projection implementation and validation

Only `crates/ironleaf-host/src/survival_projection.rs`, the new
`crates/ironleaf-host/tests/controlled_menu_projection.rs` and this note change.
No integration edit was needed: the existing immutable
`PreparedControlledInventory::resource_snapshot().profile` supplies the rendering
profile. The entire `survival_transactions.rs` SHA256 remains
`5540efc0c443587521be3d52b0b5235e61a41ab45530cc8c6329e7c8e8a62116`.
Its complete policy/custody authority stays inside the original guard.
Integration reported successor review0blockers for44ffc486 before this allocation.
Independent review of this new role-projection successor remains pending.

### Newly verified retained backing order

Read the existing reference index/manifest and prior finite facts before this
implementation. Authenticated pinned reads used only the existing private
reference commit70d6596173e53d4191e0b815ccc6f1af45bda098:

| Source under `reference/26.3/src/` | Projected span | Git blob |
|---|---|---|
| `net/minecraft/world/inventory/CraftingMenu.java` |21..46|`7e369923719a91a07dcad4daedcc202c4d4e21c0`|
| `net/minecraft/world/inventory/AbstractContainerMenu.java` |85..107|`70762a6a857c34470b08ba621932a0bb0696bec5`|
| `net/minecraft/world/inventory/AbstractCraftingMenu.java` |31..40|`656a92dd3177c4f9b8abbcaf2a08d1ef5de04796`|

To locate exact methods, the two helper files were retrieved transiently in the
tool isolate (39258 and3880 returned text characters). Only marker line numbers
and the selected spans were displayed. No source body was stored on disk,
cloned, imported into Rust, or used in a runtime. Blob identities bind the retained
files; no freshly computed raw full-file SHA256 is claimed. This is a new bounded
helper study, not an expansion of the historical six-file certificate's scope.

Original finite facts from those spans: table appends its result, square3x3 grid,
then standard inventory helper. That helper appends player backing indices9..35
in row-major order, then0..8 for hotbar. The square crafting helper maps its grid
cells row-major. Therefore table menu inputs1..9 map to table cells0..8; menu10..36
map to player backing9..35; menu37..45 map to backing0..8. The selected constructors
add no table offhand. Player menu45 remains logical offhand40. This closes the
backing-order gap for these two square menus, not arbitrary rectangular grids or
numeric native registry/packet/container encoding. The historical baseline table
and gap list below should be read with this explicit updated fact.

### Implemented pure interface

`FiniteSurvivalBindings::project_current(&ControlledSnapshot)` and
`project_prepared(&PreparedControlledInventory)` borrow the actual current or
post-action owner view. Result0 comes only from its `recipe_preview()`, never the
consumed `matched()` report or caller-supplied inputs/context. Binding profile
must equal the owner's rendering profile before conversion. Existing item/wear
conversion is reused. Shape, profile, preview or retained-context failure returns
an explicit projection error without committing anything.

`ControlledMenuProjection` privately holds layout kind,46 immutable projected
positions, and a SEPARATE cursor; it exposes read-only `kind`, `slots`, `cursor`
and `role` accessors. Its fields cannot be retagged by callers. Roles distinguish
PlayerInput/TableInput, unsupported player armor, ordinary backing storage,
hotbar and offhand. Unsupported role indices return None. There is no new native
container/state/packet/menu identifier, encoder conversion, send permission,
replay owner, inventory mutation, clock or custody owner.

Player maps its existing41 custody positions and adds derived result0; unsupported
armor remains empty. Table maps table9 cells, storage and hotbar in the newly
verified order. It refuses nonempty hidden player inputs instead of silently
omitting them. Table offhand stays in the owner and is absent from the projection.
Table45 is backing hotbar8; it must never map to player offhand40. RetainedTable
refuses projection as an active menu. An active but unreachable table can be
projected for observation with inputs retained and result0 empty; that projection
confers no result-taking/reopening permission.

The existing `player_content`, `encode_player_content`, `block_update` and
`entity_stack` source suffix is BYTE-IDENTICAL to44ffc486, as recorded by
`10-legacy-preservation.json`. In particular, legacy player result0 remains empty
and its encoder still writes its existing container0 behavior. The new projection
cannot be passed directly into that encoder. Complete native envelope/codec and
output reservation integration remain separately allocated work.

### Literal tests, failures and results

Five new tests check all46 role/value positions using complete literal arrays;
player result/grid/armor/storage/hotbar/offhand/cursor separation; all table
row-major grid positions and backing storage/hotbar order; table45 versus offhand;
current/prepared profile refusal; retained-context refusal; unreachable result
suppression; candidate recipe creation, remaining/exhausted input results,
discard/retry/stale claims; and unchanged legacy encoding/owner custody.

Rich fixtures are explicitly trusted already-owned typed recovery snapshots,
validated by the existing resource/admission owner. They are not earned-gameplay
evidence or a new production grant path. Player source is wood1359/stone5
(storage666planks*2 + log2*8 + offhand3 + worldtable8); table fixture source is
wood1305/stone5 (647planks*2 + offhand3 + worldtable8, cobble5 separately).
Basic result fixtures retain two logs, three sticks and the world table: wood27.
No projection consumes or credits the derived display as another owned stack.

First compile succeeded; focused tests initially had4pass/1fail because the
legacy-codec comparison fixture requested unsupported `maximum_payload_bytes=2048`.
The real result was `Inventory(InvalidLimits)`. Only that fixture limit changed
to the existing supported512; every role/result/cursor/count assertion remained.
Failed log, source snapshot and source hashes are preserved. No production fix
was needed after the first compilation.

Final results:5focused passed in debug and release; full host308passed,0failed,
1pre-existing ignored; focused integration preview regressions5passed. The new
five are included in308, not extra distinct tests. The unchanged integration
source's earlier453-suite result remains historical; it was not substituted for
these new actual host/preview runs. Strict host all-target clippy (`-D warnings`),
strict all-target check (per-command `RUSTFLAGS=-D warnings`), final scoped fmt
and diff checks passed. All terminal bookends name constant final Rust hashes.

| Check | PID | Exit | Seconds |
|---|---:|---:|---:|
| `01-format` | 17805 | 0 | 0.032 |
| `02-focused-debug` | 17807 | 101 | 1.723 |
| `03-focused-debug` | 18148 | 0 | 0.365 |
| `04-focused-release` | 18273 | 0 | 7.543 |
| `05-host-regressions` | 18388 | 0 | 52.923 |
| `06-preview-regressions` | 21113 | 0 | 0.064 |
| `07-strict-clippy` | 21124 | 0 | 5.037 |
| `08-strict-check` | 21213 | 0 | 4.19 |
| `09-final-fmt` | 21324 | 0 | 0.032 |

Explicit existing Rust/Cargo1.99.0 stable directory, one compiler job, sequential
checks,1200-second per-check limit, `--locked --offline -j1`, one test thread,
`RUSTUP_AUTO_INSTALL=0` and explicit per-command stable selection were used.
Cargo cache `/workspace/tooling/cargo`; owned target
`/workspace/c3d-validation-20261020/target`; temp/receipts
`/workspace/c3d-menu-projection-validation-20261020/`. No install/fetch, component
update, settings change or rollback occurred. No qualifier/release/runtime/live,
codec/controller/persistence path was edited or activated.

Rust source checkpoint: `dc3d58a37338d29df95857dd899cb282d443b400`.

| Source | Bytes | SHA256 | Git blob |
|---|---:|---|---|
| `crates/ironleaf-host/src/survival_projection.rs` | 15043 | `8d125122e1a878429310c2e80bc97ab1a1e1777addcba9f3bd66c8dded40258f` | `18601c8feef081da771a2517f82274167620c90d` |
| `crates/ironleaf-host/tests/controlled_menu_projection.rs` | 23118 | `022f875c8b9da5b7f48e289574d44073a34eacc38fd96eefd228cc07f8c31c1f` | `dcfcd5ddf8cce5d8c9e71434e7c71de82bfec5ef` |

All owned check processes are terminal; ONE Rust slot is released at final
handoff. Raw receipt manifest at
`/workspace/c3d-menu-projection-validation-20261020/raw-receipt-manifest.json`:
3974 bytes, SHA256 `99096cdd9f735a4243230a7655a709da81c0f8bd2a3194c3054c78944013b0ba`.

| Receipt | Bytes | SHA256 |
|---|---:|---|
| `00-custody.json` | 442 | `5595bda1e65df2517614b2c542d9c08bc00429a92e5fe034100772fb897d10ea` |
| `01-format.json` | 923 | `16f446f0f47eda6f7489068aff172988d4b781166ab33743bfbd4e4862d4f595` |
| `01-format.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `02-failed-source.rs` | 23119 | `3d23e2ad9bd923d45428b5b7257bcdc36384a922c7b528eaa030b4bca9619cd7` |
| `02-focused-debug.json` | 944 | `bd5923974321c69193dad2170a20c35977f5c60f524c46b27fe4646f0156262d` |
| `02-focused-debug.log` | 1196 | `f7f5968a8c952c166c582330645c9e4f5a19a029d5eb7efe914c990bf5a00cbd` |
| `03-focused-debug.json` | 942 | `98140e50f7c08e12b17a0c3a511d0a37431243ee1c5fc99c0a05fd7afef73081` |
| `03-focused-debug.log` | 864 | `ea2cbadd6d88da5baf3f998af30352b0ba0e3492ae50ca3daa396068f3d82c0d` |
| `04-focused-release.json` | 959 | `e557c0af123e51239f183f5f6624ee5fe70888437379618df914513b6efd391d` |
| `04-focused-release.log` | 941 | `6365d2b254f0015ce41f87161b0e24c49bd562cc13348f331b27287e5d84b8a9` |
| `05-host-regressions.json` | 895 | `4612dc910a4f36a10859244111710a0ed244fd38644e5a788b31e53962278ef5` |
| `05-host-regressions.log` | 42048 | `7e612803f73659e03b08966b966f39caa0b6567f7f92067f7e1a5810d0c4135a` |
| `06-preview-regressions.json` | 946 | `0be17bac55f24c58c84247d1d76ee3c122bc638b79d68120cf85692ebce226c3` |
| `06-preview-regressions.log` | 749 | `79d4c7c52453acbd384ce2d9301a0d532c776b852f3260d32c8a93b97c0b76ae` |
| `07-strict-clippy.json` | 919 | `127da71ac3bd4d705d798af4f3f590a226b921c8ad03571eb875efe80a480dfa` |
| `07-strict-clippy.log` | 158 | `fca2159eafa3641a7d6ceaded71cd91a55b50a207e0554be7323d5c2908404f2` |
| `08-strict-check.json` | 881 | `205adf0361dbb704c68bc7d86da7d063cb30c3f754304c65cc571154e837d621` |
| `08-strict-check.log` | 158 | `3c2cdf3291937b3894147077e801dd674326bace1fc71f9a467f97edf5f86d69` |
| `09-final-fmt.json` | 938 | `b106181ed42d5fd4e269ba9197c5f774eed925e723974de4f2589f3522e29655` |
| `09-final-fmt.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `10-legacy-preservation.json` | 109 | `f041feab9371d7d67951ef2d51369356b3fa19a1b51ce68513cbb04eddd86806` |
| `11-final-counts.json` | 336 | `96a57806cfd9a0885dce619bad4e773ba73d4a9c7b099d39668b6f0729ae9e82` |
| `12-diff-check.json` | 31 | `c994a5f8f6d1938f71c4556685fbce52b200b1afbdf48b85ba394bb6a507422d` |
| `12-diff-check.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `run_check.py` | 1801 | `6abe5c16eda9acd44aa41d14795b4444ce0bfd9931a94ff9d1e0f5fab6ad2238` |

Remaining gates: successor review; native container/primitive/item/registry
bindings and codecs; complete output/history reservation; controller activation;
C5 durable reconnect; separately approved real-client acceptance. This pure data
projection does not resolve the prior live movement/mining acceptance failure or
authorize changes to the isolated gameplay release.

## Prior preview-component validation receipt

Integration reported independent source review0blockers on exactcec9970a; that
review did not run checks. Under the subsequent one-slot allocation, all requested
checks below reached terminal exit0. No semantic failure or fix occurred.
Both Rust files equal the exact output of installed rustfmt edition2024 applied
to the reviewedcec9970a bytes (`09-format-equivalence.json`). The same two source
SHA256 values remained constant across debug/release, regression, lint and check
bookends. New immutable formatted source successor is
`e92efc38f63e31a652bf22a4bf4d04c55a94f979`.

| Rust file | SHA256 | Git blob |
|---|---|---|
| `survival_transactions.rs` |`5540efc0c443587521be3d52b0b5235e61a41ab45530cc8c6329e7c8e8a62116`|`58fddd2663a6dabc91d78edbcfbecbe9bd2df5a5`|
| `controlled_menu_preview.rs` |`4e85fb9461fa8ccb596173372888b8fa6bad15d2f57019c0075d11130b28cb79`|`7ddbeca646d299078494a76e2c837e97da80f2c0`|

Results: five focused tests pass in debug AND release; integration suite453 passed,
0failed,0ignored; host suite303 passed,0failed,1pre-existing ignored. The focused
five are included in the integration suite, not extra distinct tests. The ignored
host test is the separately gated bounded60-second diagnostic qualification.
Strict all-target clippy and check covered both ironleaf-integration and
ironleaf-host. Clippy used `-- -D warnings`; check used per-command
`RUSTFLAGS=-D warnings`. Final scoped fmt and diff checks passed.
No failed check output exists for this milestone; all raw outputs are preserved.

All Cargo commands used `--locked --offline -j1`; tests used
`-- --test-threads=1`; release additionally used `--release`. Each check had a
1200-second timeout and ran sequentially. Explicit existing Rust/Cargo1.99.0
binaries came from
`/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/`.
Per-command selection: `RUSTUP_TOOLCHAIN=stable-x86_64-unknown-linux-gnu`,
`RUSTUP_AUTO_INSTALL=0`, explicit CARGO/RUSTC/RUSTDOC, selected bin first in PATH.
Verified binary paths/lengths/hashes are retained in `00-custody.json`.
Cache: `/workspace/tooling/cargo`; owned reused target:
`/workspace/c3d-validation-20261020/target`; owned temp/receipts:
`/workspace/c3d-menu-preview-validation-20261020/`.
No install, fetch, component update, settings change or toolchain rollback occurred.

| Check | Real PID | Exit | Seconds |
|---|---:|---:|---:|
| `01-format` | 7394 | 0 | 0.064 |
| `02-focused-debug` | 7396 | 0 | 2.68 |
| `03-focused-release` | 7715 | 0 | 12.548 |
| `04-integration-regressions` | 7877 | 0 | 30.476 |
| `05-host-regressions` | 13951 | 0 | 51.949 |
| `06-strict-clippy` | 16880 | 0 | 12.531 |
| `07-strict-check` | 17182 | 0 | 15.901 |
| `08-final-fmt` | 17619 | 0 | 0.064 |

The initial authored-source comment in the test file and initial unrun statuses
below describe creation atcec9970a. These current receipts supersede those statuses;
no earlier303-test pass was substituted for the actual regression run on this delta.
All owned check processes are stopped, and the allocated ONE Rust slot is
explicitly released. The final push/release receipt will bind the final note head.

These checks qualify the original Rust preview component only. Native table
backing order, container/codec/numeric bindings, composed output reservation,
controller activation, C5 durability and real client acceptance are still absent.
No reference/Java/game runtime, qualifier-path edit, merge, deployment or live-save
access occurred. Independent review of the final successor remains required.

Raw receipt manifest: `/workspace/c3d-menu-preview-validation-20261020/raw-receipt-manifest.json`,
3693 bytes, SHA256 `ec44bbb671a4787b69ecbba34004e72822845e1bb5aaf9992073b1ecd3d4b8cc`.
Individual source-bookend/process/output receipt hashes:

| Receipt | Bytes | SHA256 |
|---|---:|---|
| `00-custody.json` | 1764 | `bc79dc4249ccf4684373e0197869c01a450384556b25ed31999ae83a2573069d` |
| `01-format.json` | 961 | `f70829669f2e9c6d9347ccae7f0c17d93b9e454e474197b17e6bab6c5b9381d2` |
| `01-format.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `02-focused-debug.json` | 970 | `f97ca09a7286af7e251bed26f87155557ad4d1dff068ef6e3eeecc4b615ac878` |
| `02-focused-debug.log` | 849 | `3c4852e9423aadf4eef14dde7f2865338abaa12cf6289dee1efbe71b9b6a5adf` |
| `03-focused-release.json` | 989 | `9b12379693f332776c05ecfec6c44f276f23501699e4890fe56c34142697478f` |
| `03-focused-release.log` | 1469 | `e0814782b123e34211100b160bf522e3308dfd58b6420ce6bafd9d0cd9e587b7` |
| `04-integration-regressions.json` | 927 | `8c2b74b6f45e2c19f2c992e41e13494e2d8cd2dfbfe4ea1e9bc0654da6b4d5f5` |
| `04-integration-regressions.log` | 55839 | `f18a519d3176c8ada54e409cb296e5aec8944b3b9c324563e0256aea0f3a16ec` |
| `05-host-regressions.json` | 921 | `5378917c4c838af9fd35f5ac46a9af020dbead6ef0913ceb2421eeae34004925` |
| `05-host-regressions.log` | 41343 | `999dc62bd48b7e40396daf8ba43f74a4d67d7c994671a16df309b50ec53171f4` |
| `06-strict-clippy.json` | 984 | `4c8ecd8c0d6df8905c3da93038372243d71862da1c43ab1e50ad5bc077f48a85` |
| `06-strict-clippy.log` | 259 | `526db115ba509ef4ba4b64cc2e7e00b5a0d497de7c84419843f9810a867c0d75` |
| `07-strict-check.json` | 947 | `1437955fbddb80d2096bb667df8b9e4b14fc6f7d4b8f8e6ca8638b1e49efb601` |
| `07-strict-check.log` | 973 | `db53529f2cedf758d6da5844017b32eb368d6b921b6c67bedb1f021cd2307c58` |
| `08-final-fmt.json` | 977 | `ee497bd3e2328afa79154c7f7a4c1a18ac352a02cd99801d6aff069b9fc29741` |
| `08-final-fmt.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `09-format-equivalence.json` | 559 | `ea568536e73180baefb808d89c3346d0e60a2713d6e6347fc41fdb758309791a` |
| `10-integration-counts.json` | 74 | `90637e1455597995ee7d197dfc68f1141a97f9492e924ab7a59535e7970555e8` |
| `11-final-validation.json` | 671 | `054240af0a6f5b0cdebb4345071b7928da17a6bae472ac411cdaf83fa23fc4b6` |
| `12-diff-check.json` | 31 | `36ac9792d3cfad075c1abe4af160c641cce0f80491e4bd2e56176885914af1f5` |
| `12-diff-check.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `run_check.py` | 1824 | `9440cc0b74a4e44ecfd81c646d75f0c936c3a82e0f897dd4410bcb28611833a7` |

## Initial source checkpoint status — historical, superseded by validation above

Original Rust/test source checkpoint:
`28e44b76adb26173164dff56042a679f41cab652`, based exactly on42dfa4d5.
Only the three allocated paths change. Native IDs, wire/container codecs,
controllers, persistence, qualifier paths, clocks and custody owners do not change.
The existing matcher and table boundary/block/reach test are reused.

New public accessors are `ControlledSnapshot::context()`,
`ControlledSnapshot::recipe_preview()` and
`PreparedControlledInventory::recipe_preview()`. The existing owner-level
`controlled_recipe_preview()` delegates to the shared borrowed preview path.
The prepared guard keeps its existing `context()` and consumed-recipe `matched()`;
that consumed report is explicitly not used as the next displayed result.

A private shared helper matches the actual player2x2 or table3x3 input under the
same rules as the earlier live preview. RetainedTable and unreachable/missing
Table return no preview. Prepared table eligibility is captured under the same
owner borrow from the candidate world and reconciled position, not the old world
or a caller-provided context. A prepared harvest removing the table therefore
has no result preview even while its candidate table inputs remain unchanged.
This boolean is projection eligibility only; it grants no mutation/result-take
permission, and all existing prepare authority and commit guards remain intact.
Preview only borrows and returns immutable derived data; it publishes no state.

Five authored tests cover player candidate recipe creation/removal, consumed versus
remaining/exhausted inputs, discard/retry/stale claims, player/table shape
separation with a3x3 wooden pick, retained-table withdrawal without permission,
unreachable current/candidate suppression, and candidate-world table removal.
Fixtures start with empty inventory, acquire the two original logs through the
existing same-owner mining/pickup API, and retain the original wood24 source
(two logs plus the authored table). Expected result quantities, wear and consumed
cells are literal. Typed handback is in-memory only.

Reference-first reread: existing guidance index/manifest and finite facts as above.
An authenticated pinned read of existing `CraftingMenu.java:49..70` returned blob
`7e369923719a91a07dcad4daedcc202c4d4e21c0` (same pin as the table above), reconfirming
server matching/assembly and slot0 result update. No full handler/codecs/imports
were followed. Original Rust retains its own finite matcher; source bodies were
neither persisted nor copied into this implementation or note.

| Source | Bytes | SHA256 | Git blob |
|---|---:|---|---|
| `crates/ironleaf-integration/src/survival_transactions.rs` | 62365 | `97db576f1f840d21e9c541a6a712c48da7cbf1a3a99bd679f222cd2a0f28c27a` | `944cffe05e621926c1208a1ba7ee697064a952e7` |
| `crates/ironleaf-integration/tests/controlled_menu_preview.rs` | 18117 | `3ba67350033a0f251a3ae6981ec583f24e39595e8404c4e1fa269a235758b996` | `7ca2ef90cd17e1fdaba11efe5ce9b645fcbd4bb0` |

Static file/diff inspection and `git diff --cached --check` were performed.
Formatting, compilation, all five new tests, regression suites and lint are
EXPLICITLY UNRUN. No pass from the earlier303 host tests applies to this new
production delta. All borrow/type/behavior hypotheses need allocated validation;
independent review is pending. No denied/uncertain action occurred: compiler work
was not attempted because no slot is allocated. Next step is integration review,
then bounded format/compile/focused tests and affected regressions when allocated.

The design table and proposed interfaces below describe the42dfa4d5 baseline;
its current/candidate context-preview gaps are addressed in source by this narrow
checkpoint, pending compilation/review. All broader native/binding/output/durable
gaps remain open. This is not native menu activation or a deployment checkpoint.

## Reference checked first and evidence boundary

Read the existing reference index and manifest from guidance
`a64776d7e8f4728d1198a2a8e3000746be4b1ebe` and the committed original facts packet
`native-menu-finite-facts-70d65961-20261020.json` (13734 bytes; SHA256
`d4eb27f2a8243a1ea43277ab58f400c93d0709736bb166acf027a83f1210bd69`).
Reference is Minecraft26.3/protocol777/world5023/Java25 at private
`Smith2912/minecraft-server-reference`, pinned commit
`70d6596173e53d4191e0b815ccc6f1af45bda098`, prefix `reference/26.3/src/`.

Authenticated pinned-file reads succeeded for the following existing spans:

| File under source prefix | Lines | Returned Git blob | Retained raw SHA256 from prior finite packet |
|---|---|---|---|
| `net/minecraft/world/inventory/InventoryMenu.java` |20..34|`9d0501f3b85e4e3fe982a50ada3370638d389fb3`|`1985b0ee4d4a01fdea9f3bb13c5ec4c22adcd33a7cfe97254c1019a9cd814520`|
| `net/minecraft/world/inventory/CraftingMenu.java` |21..35|`7e369923719a91a07dcad4daedcc202c4d4e21c0`|`28eb57129344b4672b2967424df97d4514f1802dca24c779a824a368db367294`|

Returned blob identities match the finite packet. Only those spans were newly
projected; raw full-file SHA256 values are inherited evidence, not newly computed
from partial responses. The spans reconfirm player/table role ranges below.
Remaining recipe, content, cursor and open-screen facts reuse the prior six-file
finite study and retain its limits. No imports/dependencies were followed, no new
mining audit, clone, decompilation, source-body persistence or runtime occurred.
The plan contains original facts/design only; preserve existing licenses,
notices and exposure records. This is no clean-room/legal-clearance claim.

## Existing components to retain

| Existing source | Actual available contract | Limit for this plan |
|---|---|---|
| `ironleaf-host/src/slice.rs` | Same-owner snapshot, request, recipe-preview and prepare forwards | No native menu controller or table projection is activated |
| `ironleaf-integration/src/survival_transactions.rs:180` | `ControlledSnapshot` borrows actual inventory, menu/cursor, table, world, ground and complete config | No snapshot menu-context or derived-result accessor |
| Same file:255 | `PreparedControlledInventory` exposes candidate inventory/cursor/table/context, resource snapshot, block event, ground and reconciled motion | No accessor for next candidate-grid result; `matched()` is the consumed recipe report |
| Same file:759 | `controlled_recipe_preview()` derives from current input/context/reach; retained table has no result permission | Current live preview cannot stand in for the next grid while a mutable prepared guard is held |
| `ironleaf-host/src/survival_projection.rs:175` | Player41-custody to46-menu-slot projection, caller-bound item/state conversion | Derived result remains empty; no table content/nonzero container codec |
| `ironleaf-sim/src/inventory.rs:367` | Existing player menu/backing conversion; semantic table custody remains separate | Do not reuse player slot45 conversion for a table |
| `ironleaf-host/src/gameplay_slice.rs:1130` | Existing staged inventory output/history-before-commit pattern | This path does not call the controlled survival transaction API |
| Same file:761 | Private `install` assumes empty queue and a preflighted bounded plan | Reuse these invariants; do not expose it as an unrestricted new queue |
| `ironleaf-host/src/resource_gameplay.rs:327` | Existing block/entity/inventory/motion planning components | Reuse components under their owner; not proof of a composed controlled-menu transaction |

Clarification of the older validation note: player projection already includes
2x2 input slots through `player_custody_menu_index(36..39) ->1..4`. It is inaccurate
to say that all player crafting-grid cells are left empty. Missing pieces are the
derived result and distinct table view/routing. This document corrects that
phrase without changing the reviewed historical receipt.

## Proposed borrowing interfaces

Names here are design placeholders, not claims of exported/compiled Rust APIs.
The smallest production extension should be selected and reviewed by integration
before editing any module.

1. **Owner-produced current view.** Introduce a narrow borrowed menu view from the
   same controlled owner. It holds immutable references to inventory41, cursor,
   table9, config and a checked context/result descriptor. Add a checked context
   accessor to the existing snapshot, or construct this view inside the owner;
   a caller-supplied Player/Table enum must not grant table permission. Derive
   result from the existing matcher and the existing reach/context policy. Reuse
   `controlled_context()` internally rather than introducing another authority.
2. **Prepared candidate view.** Borrow from one `PreparedControlledInventory`
   through encoding and output admission. Derive the next result from the
   candidate inventory/table and the same recipe/context policy. A narrow owner
   accessor can share the existing pure preview logic. Do not call the current
   host preview while the guard holds its mutable borrow, clone/restore an owner,
   or use `matched().output` as the next display: a take can exhaust a recipe,
   while a grid edit can create a result without any consumed-recipe report.
3. **Distinct semantic role views.** An enum distinguishes PlayerView and
   TableView. Both borrow custody; neither owns an authoritative result stack.
   A result display may copy an immutable Stack value for encoding, but that
   value is not added to resource totals, saved, transferred or taken directly.
   Projection is pure/fallible and cannot advance requests, sequences or clocks.
4. **Connection-owned verified binding.** A separate descriptor ties connection
   identity, current container lifecycle, menu kind and published state to the
   existing authority/replay owner. Native packet/menu IDs, item/component codecs
   and container encoding come only from independently verified evidence. A
   client number or matching layout cannot construct a verified binding. The
   descriptor stores protocol publication metadata, not inventory or a second
   crafting/mining/custody kernel.
5. **Borrowed output plan.** Build an encoded, bounded complete plan while the
   prepared candidate remains alive. Its admitted publication token owns only
   reserved output/history capacity. Commit consumes the original guard exactly
   once, then publishes already admitted bytes and protocol metadata through an
   infallible reserved path. If such a token cannot be supported by the existing
   transport, stop and request that owner's minimal interface extension.

Current/pending result derivation and menu context need narrow integration-owner
extensions. Variable-container content/OpenScreen/input codecs need the wire
owner. This plan requests none of those edits under the current allocation.

## Distinct roles and proposed routing

Ranges are inclusive. Both studied menus have46 positions but different roles;
there is no native50-slot inventory obtained by concatenating logical custody.

| Role | Player | Table | Routing rule |
|---|---|---|---|
| Result |0|0|Derived display; take calls existing controlled recipe transaction |
| Grid |1..4|1..9|Player2x2 borrows inventory36..39; table3x3 borrows table9 cells |
| Armor |5..8|Absent|Player armor is unsupported by this41-slot model; empty/refuse writes |
| Main storage |9..35|10..36|Borrow existing storage; qualify exact table backing order before activation |
| Hotbar |36..44|37..45|Reuse selected-slot authority; table backing order requires evidence |
| Offhand |45|Absent|Player maps to logical40; table must not serialize offhand |
| Cursor |Separate|Separate|Never append it to the slot list or treat predictions as custody |

**Table45 is the final hotbar position, not offhand.** Player slot45 maps to
logical40; applying that conversion in a table is an error. A future table route
must not hide or destroy the separately retained offhand just because it has no
table wire slot. Offhand swaps, if supported, need their own verified action
contract rather than an invented table slot.

The prior finite study did not follow the standard inventory helper; do not claim
its backing order is newly proved by these role ranges. Player's existing backing
mapping is an Ironleaf contract already in code; table mapping still needs a
bounded read of the existing helper. Result takes, unsupported armor/actions,
outside-slot sentinels and close require typed actions, not array-index fallback.

On OpenTable, use the existing close/input-return transaction and capacity refusal
before changing context. RetainedTable after typed restoration holds actual
inputs but grants no result/reopen permission. Recovery must obey the existing
withdrawal/close policy; projection must not manufacture permission from custody.

## Binding gaps that block native activation (baseline; table order now closed above)

- Numeric crafting-menu registry ID and OpenScreen packet ID are unproved by the
  finite packet. Never infer registry IDs from declaration order.
- Container-ID primitive representation, title component codec, input enum values,
  HashedStack details, actual native item/block bindings and table backing order
  need exact retained evidence. The prior click declaration's changed-map cap128
  is a source fact, not a complete parser/handler qualification.
- Existing `gameplay_inventory::ContainerContent` has fixed46 slots and no
  container-ID field; its encoder writes container0. A distinct container-aware
  envelope/codec is necessary. Reusing its current encoder for a table would send
  the wrong identity even though both layouts have46 positions.
- Server content uses authoritative optional ItemStacks plus separate cursor;
  click predictions use hashes. Exact prediction validation/resync behavior and
  native primitive details require their own bounded evidence and wire review.
- StateId/publication history and semantic actor/menu/resource revisions have
  different roles. Preserve overflow/stale refusal and existing replay history;
  do not use a client stateId to replace a `ControlledRequest` or reset history.

No native numeric values or additional source study beyond the two recorded
spans are claimed by this plan. Bindings remain disabled until those gaps close.

## Complete output reservation and failure order

1. Under the existing transport's input/frame/envelope budgets, parse and bind the
   request to the active connection/container/menu lifecycle. Reject malformed,
   future/unknown or unsupported claims according to the existing owner's policy.
2. Obtain a fresh owner request and one prepared transaction. Capture candidate
   result/context from that guard and stage protocol state/history separately.
   Preserve the same original mining tracker and prepared control guards.
3. Encode every required output: menu result/grid/storage/cursor, open/close
   response when applicable, block event, ground-item spawn/update/despawn,
   tool wear/selected state, any reconciled motion/correction and mining ACK.
   Plan only actually required effects but never omit one to fit a quota.
4. Reserve the complete packet count, encoded bytes, outbox space, correction/
   outstanding-ACK capacity, visible-entity IDs and replay/publication history.
   Bound staging and counters before mutation. Neither encoding nor allocation
   may remain fallible after the model commit. A bundle is not a substitute for
   server-side atomic admission and makes no claim of atomic client receipt.
5. On any failure, drop all prepared guards, candidate view and reservations.
   Do not consume items, tool wear, sequence/ACK, resource/material credit, clock,
   context revision, published state/history or entity IDs. Existing input charges
   already spent for a received frame remain spent; this is not a budget refund.
   Authoritative resync also needs its own bounded output admission.
6. Once all admission succeeds, consume the one guard and publish the reserved
   bytes/state/history exactly once. Repeated/stale/result clicks must pass the
   existing replay policy rather than mint another prepared output from a stale
   client snapshot. A socket failure after commit retains committed custody and
   queued-output progress; it must not roll back only the world or only inventory.

No new scheduler, mining implementation or correction clock is part of this plan.
Table opening must not bypass correction/loading/authentication gates maintained
by the existing connection owner.

## Refusal/replay regression matrix for future allocations

These tests are proposed unless explicitly marked existing below. Expected wire
roles/counts/material budgets must be literal independent assertions. No grants,
ignored failures, native-ID guesses or replay resets to obtain green.

| Area | Required cases | Invariant / oracle |
|---|---|---|
| Pure roles | Every player/table role; endpoints0,4/9,35/36,44/45; unsupported armor/outside values | Literal menu-specific positions; table45 never offhand; cursor separate; no50-slot output |
| Binding | Wrong connection, wrong container, Player/Table mismatch, reused/closed ID, missing native bindings | No encoding/send authority, custody or revision change; no guessed fallback |
| Candidate result | Grid edit creates/removes recipe; take exhausts inputs; quantity leaves another recipe; invalid pattern | Preview follows post-candidate grid, not `matched()` or prior display; result not owned twice |
| Recipe forms |2x2/3x3, valid offset/shift, mismatch, tool wear, full cursor, partial/full storage | Exact input consumption/output count/material/tool budget; unsupported forms refuse |
| Atomic output | Fail each required encoding/reservation; aggregate bytes/packet/history/entity/correction quota | All candidate effects discarded; independent complete state + sequence/history equality |
| Retry/replay | Same request after discarded output, duplicate result after commit, stale/future state, full-cycle inventory replay | First successful commit once; same candidate retry after discard; no duplicate output/credit |
| Menu lifecycle | Open/close failure, partial table inputs, cursor held, offhand retained, unreachable/missing table, retained-table restore | No lost custody or new result permission; no half-published container transition |
| Inputs | Malformed hash/map/enum, declared-cap edges127/128/129, oversized payload; partial/coalesced frames | Strict finite parsing; predictions never replace owned stacks; existing frame charges/gates |
| Transport | Queue full, partial delivery, failure after some bytes, disconnect with pending outputs | Precommit failure unchanged; postcommit failure retains complete committed state and output progress |
| Restore | Nonempty cursor/grid + save refusal, durable reload, stale old connection/menu claims | C5-owned serialization and write transaction; all custody exact, old authority invalid |
| Client | Authenticated26.3 earned wood/craft/mine/pickup/build/reconnect | Separate integration/client approval; no test-only item grants or live-save reset |

Cap-edge tests refer only to the retained declaration. Exact acceptance/error and
resync expectations must be completed by the wire/controller owner after codec
and handler facts are qualified; this table is not a native handler specification.

## What is tested and what remains unimplemented

Existing evidence at82792b7d/source85db565c: eight focused tests passed; host303
passed,0failed,1existing ignored; strict clippy/fmt/diff passed. The original four
and helpers remain unchanged. Follow-up covers twelve direct semantic placement
cases (six faces/both hands, supported negative chunk-edge targets), real C1
inventory-output quota discard/retry, earned capacity/result/close refusal,
nonempty IN-MEMORY typed handback, stale requests and cancellation/replay.
Those results were inherited by the initial source-only plan allocation. The
later allocated preview-component checks are recorded in the current validation
section above; no earlier result alone validates the production accessor delta.

Not tested/implemented here: distinct native table codec/OpenScreen, candidate
result view, verified native menu routing, complete combined output reservation,
real framed controlled-menu transactions, C5 durable serialization/reconnect,
cross-chunk placement, or actual client acceptance. Prior real-client movement/
mining failure is not superseded. Reference source observations are not runtime
qualification. ROOT retains Railway, live saves, release and deployment custody.

Suggested sequencing: integration chooses narrow owner/view API and allocation;
wire owner closes binding gaps using the existing retained reference; implement
pure role projection with literal tests; connection owner composes output/replay
admission; C5 provides durable integration; independent review and separately
allocated client gates follow. No production authorization is granted by this plan.
