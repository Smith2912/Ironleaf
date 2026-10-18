# Independent Player Input repair review

Reviewed branch: `fix/play-player-input-20261018`, base
`984ce7bea564a0cd8ed2cb9399798a8d555eb294`.

No blocking findings in the reviewed source, tests or explanation. The repair
adds only a bounded advisory packet handler; it introduces no gameplay authority.
The allocation-free parser accepts exactly one byte with bits0..6, returns unit,
and retains no input state. Opposite-direction combinations remain valid.
Reserved-bit rejection is explicitly stricter local policy, rather than a claim
that the reference decoder refuses bit7.

The handler runs after the existing post-ready envelope, frame-rate, native-hook
and active-deadline checks. Loading notifications grant no readiness, teleport
acknowledgement, position, world mutation, model-input credit or output. Malformed
notifications fail closed with a static category. Unknown packet IDs remain
unsupported; authentication, cipher, deadlines and quotas are unchanged.

## Independent checks

Finite static registration wiring and codec metadata in the pinned official26.3
server archive independently establish packet ID43 (`0x2b`), one byte, and seven
flag masks1/2/4/8/16/32/64. This inspection used only named references and scalar
format facts; no game/reference class execution or implementation translation.
Metadata remains outside the product graph at
`/workspace/IRONLEAF_PLAYER_INPUT_REVIEW_METADATA.json`, SHA256
`484bb8c13ecdfa8c541834869ed00ee697f794284157e5d96574c2d576a576e6`.
The independently checked archive pins agree with `PLAY_PLAYER_INPUT.md`.

Independent offline commands, each with `CARGO_BUILD_JOBS=1`:

```sh
cargo test --offline --locked -p ironleaf-java --test play_player_input
cargo test --offline --locked -p ironleaf-host player_input
```

All seven selected tests passed: two codec tests exhaust all256 byte values and
length failures; three driver tests cover fragmentation, loading nonprogress,
malformed close-once behavior and the original16-envelope cap; two Railway60
unit tests cover the synthetic54-controls reproducer plus following movement and
unchanged rate200/envelope8192 refusal. The envelope boundary test seeds the
counter and is not an8192-frame duration qualification. Reviewed the saved
baseline log showing `UnknownPacketId(43)` before the handler; no baseline test
rerun was needed. `git diff --check` also passed.

Final documentation review also covers the source-validation paragraph,
`PLAY_PLAYER_INPUT_PR.md` and the provenance append. Their claims preserve the
unknown live byte, stricter reserved-bit policy and pending client gate. Reviewed
parent-retained logs report scoped383/0/1ignored, workspace910/0/1ignored and
Railway39/0/0ignored; the Clippy log ends successfully. These broader results are
parent-run evidence, distinct from this reviewer's seven independently rerun
tests. No functional bytes changed after those independent runs; the existing
long wall-clock fixture was not repeated for this repair.

## Remaining gate

The real-client trace identifies ID and payload length but not the payload byte.
These original fixtures do not reconstruct that byte or establish live client
acceptance. Actual repaired-client acceptance and sustained gameplay remain
parent-owned deployment/observation gates. Other unsupported packets can still
close the finite session. This review ran no image, game/reference, native helper,
account or network activity and performed no commit, push, merge or deployment.

## Reviewed snapshot

SHA256 hashes below bind the reviewed bytes; they are identity evidence rather
than an additional runtime assurance.

| File | Bytes | SHA256 |
| --- | ---: | --- |
| `crates/ironleaf-java/src/lib.rs` | 1144 | `8bf49ea78e49d42e3fca32c5ed0b32912cf32db5104ddbd22da0a1111638d1ea` |
| `crates/ironleaf-java/src/play_player_input.rs` | 818 | `2b6e49bfdb5a34e4ce65e461c437cd44f4116131815031fd515cca1a9cef06ff` |
| `crates/ironleaf-java/tests/play_player_input.rs` | 761 | `8f506e329a18eec3af2e397c64722ef90bfad466bde0f9fdcd671a06697542c5` |
| `crates/ironleaf-host/src/diagnostic_connection.rs` | 40960 | `7b6a72fbaecd2325baecb98dc45777735fd85821c9d2882cda5ca8a2786d45c7` |
| `crates/ironleaf-host/src/railway60_tests.rs` | 30029 | `d30d61ea491a049644a8139241f5104740dee000bfc18b89576bf76b0444f572` |
| `crates/ironleaf-host/tests/diagnostic_connection.rs` | 66558 | `1085e6f258fd2cbc662b36f704a5cda49b429ca0be98c524dab629c7d11ee384` |
| `docs/PLAY_PLAYER_INPUT.md` | 5250 | `ad96571c6d40b2c58502f2d99f55b04666b86d2b516e1844df9d67a6c9f2eadb` |
| `docs/PLAY_PLAYER_INPUT_PR.md` | 854 | `fd7e8b28a56f68c477f199ed031efd94512297e5811e94beb486ced4e2d9d53c` |
| `docs/PROVENANCE.md` | 47781 | `7ad1a191cb00fcca46b2a9cf64ef3cbe76ea42681eab32af8bf7ac7155d0d43e` |
