# Independent controlled-chunk flow review

Reviewed branch: `feat/controlled-chunk-flow-20261018`, based on
`17db1db409203ecc49968a55bad183eeacaa0d11`.

No blocking findings in the integrated source and selected tests. This milestone
connects the approved finite ground-only flow and explicit authoritative refusals;
it does not establish general Minecraft gameplay or generation parity.

## Contracts and bounds

The immutable entity ID comes from the same BootstrapSpec as the Join packet.
Sprint commands bind to that ID; default-menu close, ground abilities, empty
Punch and recipe preferences remain bounded advisory operations. They pass
through existing post-ready envelope/rate/native-hook/deadline admission and grant
no movement, item, readiness or authentication authority. Loading and coalesced
control gates remain unchanged. Other packet/action families retain explicit
scope refusal.

UseItem and ContainerClick follow the gameplay bridge rather than an advisory
ignore path. Item IDs, counts, prediction hashes and state IDs never become model
authority. Refusals send a complete46-slot server snapshot with empty cursor and
offhand. Inventory versions advance with every correction; output encoding and
counter-overflow checks precede receipt/version commits. Malformed, stale and
backpressured requests cannot partially change the world, inventory or sequence.
Drop/release/swap/stab requests preserve explicit unsupported model semantics and
receive receipt plus reconciliation. Direction-change1 retains only a matching
live dig attempt with exact target and actor/world revisions; the existing
start0/abort2/finish3 sequence remains authoritative.

The bounded click parser fully consumes at most4096 payload bytes,46 unique
slot predictions and256 additions/removals per hashed stack, with fixed storage,
canonical VarInts and strict local scalar policies. Hash bytes are opaque and
never verified as item authority. The connection's existing frame cap also
applies. New refusal output is at most two fixed512-byte outbox packets plus a
deferred ACK; the existing conservative8-update/4096-byte outgoing headroom
remains sufficient. No quota, deadline, authentication, cipher or resource-policy
increase appears in the reviewed diff.

The Play matrix was independently reconciled against all69 actual pinned
registration entries: exact IDs and names, no missing/duplicate rows. Its
Configuration10 disposition and source reuse explanation make unsupported
capabilities explicit. The worldgen inventory correctly states that same-seed
vanilla26.3 parity is unimplemented and unqualified; this is a separate remaining
goal, not a consequence of the controlled chunk loading successfully.

## Independent validation

Each command used the installed Rust toolchain, `--offline --locked` and
`CARGO_BUILD_JOBS=1`, respecting the two-worker aggregate compiler limit:

```sh
cargo test --offline --locked -p ironleaf-java --test play_controls --test playtest_interactions -p ironleaf-host --test playtest_interactions -p ironleaf-integration --test action_sequence
cargo test --offline --locked -p ironleaf-host --lib playtest_flow_tests
cargo test --offline --locked -p ironleaf-playtest-host --test original_session
```

All28 selected tests passed:19 codec/gameplay/sequence,7 integrated bounded-flow,
and2 actual production-assembly tests using default and Railway60 profiles.
The original scripted flow covers Configuration/loading/teleport, movement,
selection, placement/break lifecycle, advisory controls, prediction refusals,
seven full inventory snapshots with versions2..8, keepalive and terminal cleanup.
Every-byte fragmentation, frame splits, malformed controls and fragmented
malformed UseItem preserve the expected state or fail closed. The production
assembly tests exercise actual core configuration and bootstrap routing; neither
they nor the scripted fixture establish authentication or socket/native behavior.

Reviewed finite reference metadata remains outside the product/build/runtime
graph. No reference classes, game, account, socket, native helper or image ran in
this independent review. No implementation translation, game archive/data import,
commit, push, merge or deployment was performed.

## Comparator review and final closure

The separate offline worldgen comparison candidate makes only admitted-fixture
equality claims. It bounds reads before parsing, rejects duplicates/incomplete
coordinate coverage/unknown identities, checks each declared semantic domain and
reports mismatch or refusal; it neither supplies nor authenticates a vanilla
oracle. Full-height coverage, exporter semantics, generator/settings identity and
reference goldens remain independent admission requirements. Its metadata schema
is an original candidate contract, not proof of complete vanilla normalization.

Two review findings were resolved before sealing: Python bool/int equality could
falsely equate metadata types, and oversized decimal integers could escape the
normalized JSON refusal path. The final code uses recursive strict type equality
at success and first-difference traversal, and normalizes decoder ValueError to
Refused. Added regressions cover nested1/True and0/False mismatches and long
integer input. All six final Python comparator tests passed independently.
Three existing Docker integrity tests also passed independently; this exercises
staged strict checks and tamper refusal, not an image build.

Reviewed final narrative/PR/results, provenance and deployment README additions.
All seven retained log byte/hash identities in CONTROLLED_CHUNK_FLOW_RESULTS.json
match the actual files. Independently summed the parent-run logs: workspace932
passed/0 failed/1 ignored and Railway40/0; Clippy ends successfully. The final
five-interaction rerun passed after an equivalent test-only matches-to-is_err
change. These broader logs are parent-run evidence, distinct from this reviewer's
28 selected Rust tests. No additional60-second fixture, native/game/reference,
account or network execution was performed by this reviewer.

## Remaining qualification

The observed command trace identifies packet42 and payload length3, not the
undisclosed action bytes. Synthetic tests are original regression cases and make
no claim to reconstruct those bytes. Real-client acceptance and visible behavior
on the eventual exact candidate remain parent-owned observation gates. Jumping,
flying, combat, mutable inventory/crafting, general item effects, world travel,
persistence and same-seed generation parity remain explicit gaps. No additional
authority follows from successfully parsing their packet framing.

## Final reviewed snapshot

These SHA256 entries bind every changed/new deliverable except this review itself.
Hashes establish byte identity, not runtime compatibility or generation parity.

| Path | Bytes | SHA256 |
| --- | ---: | --- |
| `crates/ironleaf-host/src/candidate_bootstrap.rs` | 20114 | `cdb9932b35b5f78a45455b22dc7e7842d220469d2df2fcf8f939528921a654e6` |
| `crates/ironleaf-host/src/diagnostic_connection.rs` | 41804 | `b2c64ea789f6fc98db5f4bfe5c0830db144254a793f27c54e9769421c86824a3` |
| `crates/ironleaf-host/src/gameplay_slice.rs` | 31623 | `ec24034abe58695b7b9e0e6608b4e4b0a805a7f30ba4706b8562a286132741cf` |
| `crates/ironleaf-host/src/playtest_flow_tests.rs` | 13385 | `89bf9fbd55fc5d2319d567fecd7a5b7bb3c55c9edb5f8dc1c1d2e9a8f11db0bd` |
| `crates/ironleaf-host/src/railway60_tests.rs` | 30090 | `34b81b7e9bb9401b36b698e1d112c628bf263ef5070c6d6b49f72506692d0e82` |
| `crates/ironleaf-host/tests/playtest_interactions.rs` | 10088 | `b0da964c082b62e114641045dc00d586b0c0a722a17b082510658d8fc98730d0` |
| `crates/ironleaf-integration/src/action_sequence.rs` | 6584 | `c3a4e140b9aee6f26378134f307d161a7f9e45872828c26ad13294598b3c6de0` |
| `crates/ironleaf-integration/tests/action_sequence.rs` | 8032 | `80fa6a5703779cc408d693bc6a9de87f59e9e12cbdd4aa372c9948237e72b2a0` |
| `crates/ironleaf-java/src/gameplay.rs` | 14682 | `50a4241235323e76d306e23e55f0fc8272c32e72ce5575fcc9c6d9d21e5df71a` |
| `crates/ironleaf-java/src/lib.rs` | 1199 | `665b5c5cb5b7e396cb2382c4aff96c81fe92cdf970b4fa0642d002dbf38f3484` |
| `crates/ironleaf-java/src/play_controls.rs` | 4659 | `fbefaedcb050ecda5aa69ef7f262cf29accb04fa49a4b247cbac6d996366c67f` |
| `crates/ironleaf-java/src/play_inventory_request.rs` | 5234 | `824a047820735b42bed340da269e15606b776a62b865839997ef0a7ce670b98e` |
| `crates/ironleaf-java/tests/play_controls.rs` | 2920 | `6ac53846477b00236a7258c512c84c22d3e568c59a06f02ee4a2c1a8c8383ecb` |
| `crates/ironleaf-java/tests/playtest_interactions.rs` | 5792 | `174413b1a30df2c845dcb58ac94a65921189cdcc802e7ff2bd6f50db334f1f39` |
| `crates/ironleaf-playtest-host/tests/original_session.rs` | 10646 | `24655a24d00a4b0df57e8686804c6b40f5aec503a5392cb12c2c94fbca129ba5` |
| `deploy/railway-original/README.md` | 12471 | `ac383ab3e3fdb43efed5dea3e6f030cbbbe57944df1e38588b8b8a155ac2767e` |
| `docs/CONTROLLED_CHUNK_FLOW.md` | 6476 | `ce77460170e3cf48002acb15114fe221a99d955db7586ffee78f8f4e1c418edc` |
| `docs/CONTROLLED_CHUNK_FLOW_PR.md` | 1256 | `7cd3b1be81fde783eece0acf1bd1beca173bfb50a0b04bfb96ed5232a15ac31e` |
| `docs/CONTROLLED_CHUNK_FLOW_RESULTS.json` | 2731 | `cac29f0a072f74fae7adc201a01737e4a9211bf954e1dee74be3c63320c3a9c2` |
| `docs/PLAYTEST_FLOW_REUSE.md` | 4390 | `6687e8c01c2a83dd5f41478dad0a8ba4f3b6673213de461b3ad25c1fb77692ca` |
| `docs/PLAYTEST_PACKET_COVERAGE.md` | 13850 | `1f6c7b7c47106ae3285714a8f9e090f2979929a0f3c6cb83e7ba8ab943828b96` |
| `docs/PROVENANCE.md` | 48785 | `11b3030622b8b283e9db22a8b256a5285888012bc6e3e5478ff829f3b39dbb05` |
| `docs/WORLDGEN_PARITY_INVENTORY.md` | 15638 | `c5121abed762406ec694cb4e066a66f9501617fab5a3ecc879461e44fe3d27ab` |
| `scratch/worldgen-parity-plan/compare_fixtures.py` | 9912 | `11223c07309db9e41c153b1f29b36181324659d67b15400d3eb5744523b577ee` |
| `scratch/worldgen-parity-plan/test_compare_fixtures.py` | 7099 | `e01b196f4df00aea8d299ab2a4fb04eeb515669058c0d2c75c2181c8c52c82c8` |
