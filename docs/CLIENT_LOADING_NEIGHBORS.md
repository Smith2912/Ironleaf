# Initial player-section loading repair

The live f9e4a17 trace acknowledged Configuration and the chunk batch, but never
reported PlayerLoaded or ready. It ended in an opaque transport refusal with no
buffered input, 40 received frames, zero actions, and the last framed packet13
(empty tick end). That last frame is not established as the failing operation.

Finite static inspection of the pinned official26.3 client established a missing
bootstrap prerequisite. The normal Loaded path waits for the camera/player section
to be compiled and visible. Initial uncompiled-section scheduling requires all
eight horizontal neighbor columns, each FULL and light-enabled. The center-only
bootstrap cannot meet that prerequisite. The client also has a30-second readiness
fallback and exceptional outside-height/spectator/dead paths; relying on them would
not repair normal loading within the existing finite server session.

The original repair sends the authoritative center plus eight distinct adjacent
columns in one batch, with finish count9. There are24 bootstrap packets. Neighbor
columns are intentionally empty, dark, display-only space:24 singleton-air/plains
sections, three zero-height maps, no block entities, and explicit empty sky/block
masks for all26 light layers. Client light-data receipt enables such a column even
without positive brightness or arrays. One section template is encoded once and
repeated. These columns create no editor, persistence state, simulation, movement,
edit or authentication authority. The16-block center border and owned world remain.
This is a narrow loading compatibility policy, not normal generated terrain or
physical lighting. The center payload and its projection credits are unchanged.

Using nine copies of the center's26 full sky arrays would exceed the existing
cipher budget. Empty neighbors fit the existing aggregate payload ceiling and the
actual fixed SessionPlan constructor; outgoing planning now derives framing and
per-packet overhead from BOOTSTRAP_PACKETS. Native64 updates/256KiB per direction,
4096 bytes/update, Bootstrap32 incoming updates, Play16 inputs, deadlines, and
shutdown reserves are unchanged. PlayerLoaded, batch receipt and teleport receipt
are still all required before ready/Play. No timeout grants loading.

The transport separately erased all AdmissionError categories to TransportFault.
It now retains the first failure's fixed operation/category in a read-only witness
cloned before poll can close and drop transport. The refusal line also prints
last-observed successful directional cipher update/byte counts from the existing
witness. No raw exception, payload, key, profile, peer, URL or session nonce is
logged. Counts do not include a failed native call and do not alone prove which
phase reservation failed. Expected categories distinguish expired, cancelled,
socket, crypto-cutover and other existing admission failures. Read operations
distinguish check, plaintext receipt and usage refresh. Deeper cutover causes
remain collapsed by the existing AdmissionError boundary.

An original policy mock demonstrates a plausible separate close mechanism:
32 separate two-byte Bootstrap reads exhaust that phase's update reservation,
with zero actions and66 total modeled incoming bytes including a login ACK.
The 33rd Bootstrap read is refused without borrowing Play credit. Actual TCP read
segmentation is unknown from the live40-frame trace. This test does not establish
the live close cause. Incoming reservations and all fixed quota caps are unchanged;
the outgoing Bootstrap reservation is recomputed for the larger packet plan within
the same 47-update cap. No consumed credit is reset or refunded.

Validation includes decoding every neighbor section, height map and light mask;
nine unique positions and exact batch count; loading still false after batch ACK;
unchanged authoritative position/revision; aggregate transactional-failure tests;
actual SessionPlan admission; original driver loading/16-envelope/cleanup tests;
workspace, Railway-feature and Clippy checks; and separate independent review.
The new semantic regression fails against f9e4a17 because it sends one chunk.

A later parent-owned deployment and real client attempt must confirm PlayerLoaded,
teleport receipt, ready and Play. If it still closes, retain the complete new
`Original transport diagnostic` line alongside session diagnostics and the matching
client loading/disconnect error. A crypto-cutover label remains a category rather
than proof of a native provider fault. No game, reference-class, account, native
Windows, deployment or installation execution occurred in this investigation.

## Evidence and exposure

Official client acquisition used the URL already pinned in the local26.3 version
manifest. Size41,483,720; SHA1e877b6a07acd633fb3bb475002175cec036e7b87;
SHA2564508d006323f24fa02876310c192d739af56516eb259000ac50f0909a68c9a2d.
The archive remains outside the product/build/runtime graph.

Independent metadata evidence is retained outside the graph at
`/workspace/IRONLEAF_CLIENT_LOADING_REVIEW_METADATA.json`,
SHA2561f6371686df4b64981db0e2e18bbdc672ed4a01c3390d550ab83d60ed5d5da9a.
Selected LevelLoadTracker/ClientPacketListener, LevelRenderer/LevelExtractor,
SectionUpdateTracker and light-storage metadata answered the finite loading,
neighbor and light-enable questions. Static field/method references, branch targets
and scalar facts were inspected. An initial query exposed additional named
renderer/UI references. No classes ran; no decompiled source, implementation,
archive, asset, generated data or registry dataset was imported or translated.
Prior exposure and notices remain; no clean-room claim is made.
