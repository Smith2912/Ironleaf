# Independent client loading neighbors review

Reviewed `fix/loading-transport-refusal-20261018` against base
`f9e4a179a0d01fb8b7b8dec31f1ac08cba34df3f` on 2026-10-18. A separate reviewer
agent reviewed every changed source/test path, the implementation and PR documents,
and the provenance append. No blocking functional finding was identified. Actual
client loading and the precise earlier transport refusal remain unverified.

## Independent prerequisite findings

Verified the acquired client archive's 41,483,720-byte size and SHA256
`4508d006323f24fa02876310c192d739af56516eb259000ac50f0909a68c9a2d`
before inspection. The parent confirmed that these matched its acquisition pin.
The relevant 26.3 classes are LevelLoadTracker and LevelLoadingScreen, rather
than the older suggested class names.

Finite static metadata establishes the normal chain from compiled/visible player
section, through LevelLoadTracker readiness, to ClientPacketListener's actual
PlayerLoaded notification. The tracker also has a 30-second fallback and exceptional
outside-height/spectator/dead predicates. The existing loading GameEvent is already
present; a chunk-batch receipt alone does not grant the normal readiness state.

The decisive missing prerequisite is initial uncompiled-section scheduling:
LevelExtractor checks SectionUpdateTracker.hasAllNeighbors before adding a compile
update for an UNCOMPILED section. All eight horizontal neighbors are required:
the four cardinal directions and four diagonals. Each neighbor must have a FULL
chunk present and its light column enabled. For the existing player in the center
chunk, a center-only bootstrap cannot meet this gate.

The named light receipt path processes present/empty section masks, creates an
empty DataLayer for explicit empty bits, then enables the column independently
of positive brightness or transmitted arrays. The underlying enabled-column
membership is what the neighbor gate queries. Thus all-air, explicitly dark
neighbors can satisfy this prerequisite without pretending that light values are
positive or granting Loaded on the server.

Evidence: `/workspace/IRONLEAF_CLIENT_LOADING_REVIEW_METADATA.json`, SHA256
`1f6371686df4b64981db0e2e18bbdc672ed4a01c3390d550ab83d60ed5d5da9a`.
The queries record selected class hashes, field/method references, relevant branch
targets and scalars. Initial queries also exposed additional named renderer/UI
references. No reference class executed, decompiled source or method implementation
was imported/translated, and no archive/asset/dataset entered the product graph.

## Source and policy review

The renderer emits eight distinct surrounding columns from one authored singleton
air/plains section template repeated across 24 sections, three zero height maps,
no block entities, and empty sky/block masks across all 26 light layers. It sends
no sky/block light arrays. Coordinates and their block-coordinate extent use
checked arithmetic; payload size is bounded before each final allocation.

The center remains the same owned editor and projection. The neighbor renderer
creates no editor, stored world, simulation or action capability. Existing movement
and edit validation retain the authoritative center boundary. The air/dark halo
is an explicit original display policy, not a vanilla terrain/lighting claim.
Its section codec work is fixed and separate from owned-center projection credits.

The bootstrap now contains 24 packets and a single nine-chunk batch ending in
count9. Neighbor payloads participate in the existing aggregate byte checks, and
caller projection credits commit only after all output construction succeeds.
Center rendering validates the supplied chunk limits before the private neighbor
helper is reached. Existing error/ownership and transactionality paths remain.
The added helper boundary regression covers a valid center extent whose neighbor
would overflow block coordinates, and an insufficient output limit.

Outgoing plan calculations now derive per-packet/framing overhead from the actual
bootstrap packet count. The outgoing Bootstrap reservation grows to cover the
larger plan within the existing 47-update planning ceiling. Incoming reservations,
64-update/256-KiB directional ceilings, 4096-byte updates, 16 Play envelopes,
deadlines and shutdown reserves remain unchanged. No consumed credit is reset,
refunded or borrowed across stages. The documentation's initially broad claim that
no reservation increased was corrected to distinguish these facts; the budget
test was correspondingly renamed to refer to existing caps.

The first transport failure witness retains only an operation enum and existing
AdmissionError enum; readers obtain fixed category labels. Clones made before
poll survive transport close/drop. Existing native usage is labeled last-observed
and may precede a failing operation. No new native calls, payload/identity logging,
authority or cleanup decision is added. Deeper cutover causes remain erased, so
the crypto-cutover category cannot prove a particular provider or phase failure.

The independent policy audit confirms that 32 tiny Bootstrap reads can exhaust
that stage's update count with zero actions and few bytes. The pure mock reproduces
this without consuming Play credit or claiming actual live TCP segmentation.
The new geometry addresses a confirmed loading prerequisite, but does not itself
establish the old transport refusal's exact cause.

## Independent tests

Using installed tooling, offline locked dependencies and one build job per active
review command, the reviewer independently passed:

- The new halo semantic integration test: one passed, six filtered. It decodes
  all eight neighbor columns' sections, height maps and light masks, verifies nine
  unique positions/batch count, unchanged editor position/revision, and no Loaded
  grant after a batch receipt.
- The actual Railway-feature SessionPlan test: one passed, 36 filtered. Its body
  called the production assembly and SessionPlan constructor successfully. It ran
  under its former name `nine_column_bootstrap_fits_unchanged_cipher_reservations`;
  the final rename to `nine_column_bootstrap_fits_existing_cipher_caps` changes
  no test behavior. The feature build linked existing dependencies; the selected
  test made no native crypto, account or network calls.
- The pure policy reproducer
  `loading_small_reads_exhaust_bootstrap_updates_before_bytes_or_actions`: one
  passed, 21 filtered, with native features disabled.

The later helper overflow/output-limit test was source-reviewed and was not
independently rerun; root workspace verification covers it separately. Root full
workspace/Railway/Clippy and historical-baseline regression results are separate
evidence. No game/reference/helper execution, merge, push or deployment occurred
in this review.

Root's default workspace check caught that the new SessionPlan test needed the
same `native-http` feature guard as its production constructor. The reviewed final
test has that guard; it stays enabled for the independently tested Railway feature.
This compilation correction changes no production behavior or selected test body.

Also reviewed the final coordinate-fixture update: its expected packet sequence
now includes all nine chunks, the first remains the owned center, and a unique
3-by-3 coordinate set is checked across existing non-origin, negative and signed
extent cases. Existing spawn/Join/cache/border assertions remain intact. This
test-only correction adds no production change and was not independently rerun.

## Reviewed SHA256 values

| File | SHA256 |
| --- | --- |
| crates/ironleaf-host/src/candidate_bootstrap.rs | 55c5db41be2015ed7d82c83bf7fad218bc6b763c33db1f7cb5fc026ca7b31b53 |
| crates/ironleaf-host/src/candidate_chunk.rs | ec795d1d929c8659a2d74f328001f80bcec75395d68c29521c9d018b7f534bea |
| crates/ironleaf-host/tests/candidate_bootstrap.rs | e3a8a6758467822bc0f3edcf05fb0398e7693e105823276ea8c1e67537f8228d |
| crates/ironleaf-host/tests/candidate_bootstrap_coordinates.rs | 38097fdb5f0523439bb7e0f8f2006193673a73a1c67666adc2cb3127b1a44ebf |
| crates/ironleaf-host/tests/diagnostic_connection.rs | 2f30372a993e9eae866942d1c65a91dd183bebf6e147a497708e2cf1769f03a4 |
| crates/ironleaf-playtest-host/src/assembly.rs | 9ee9e8ddba50725908242bfa6136d5831136f5bf5a5f6e548fe8eac32a7a842f |
| crates/ironleaf-playtest-host/src/session_loop.rs | ff2e49d08f32e0cee1cee30998695842d96be4479da63b1113b85e1d580ceae2 |
| crates/ironleaf-playtest-host/src/session_pipeline.rs | abfa960752351ff146d025181a53612378c76f39f8cff127f422635dc8053b0f |
| crates/ironleaf-playtest-host/tests/original_session.rs | 6aa3813b7175d69c229ed82d3bb8b482714889c22ac1e77a246d6a5fe97f1999 |
| scratch/cipher-cutover-candidate/src/policy.rs | 0652360af04fa4009b1f15fe0f19887785a902b393ae440f7554ff245ae9b039 |
| docs/CLIENT_LOADING_NEIGHBORS.md | f3bf090561a01797d4715e21fec018c4dc54e9623b235c6caaee6a2c1dc92ebf |
| docs/CLIENT_LOADING_NEIGHBORS_PR.md | 620209ce70670b4e324d5b21765a0620254cd79428f078ee9b27481a379984c7 |
| docs/PROVENANCE.md | ae299a610859a146ccf452babd01066fb45af40bf70748e541daaa26c87f98a9 |

## Remaining live gate

No further missing packet was established by this finite loading-neighbor audit;
it is not an exhaustive client compatibility proof. A fresh authorized client
attempt must confirm actual rendering, PlayerLoaded, teleport receipt, readiness
and Play before success is claimed. Other client requirements or the unchanged
finite reservations may still stop the session. Retain the new transport line if
it does. This review grants no merge/deployment or quota-expansion authority and
makes no clean-room or legal-clearance claim.
