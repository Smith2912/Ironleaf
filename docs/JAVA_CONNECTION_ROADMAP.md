# Java connection roadmap: explicit evidence and implementation gates

This is a requirements map, not implemented login/configuration/play behavior.
Java 26.3 identity is known; broad target resolution remains disabled. M11 supports
an opt-in uncompressed status candidate; M12 adds a bounded in-memory stream
adapter, without sockets or authentication. No runtime, test execution or new
schema/source retrieval was performed for this roadmap.

## Evidence custody and allowed scope

Use [PACKET_EVIDENCE_LEDGER.md](PACKET_EVIDENCE_LEDGER.md) for exact historical
and candidate-source locators, dates, retrieval results and provenance. Parent
bounded handshake/status facts do not authorize a generated dataset import or
prove the remaining packet inventory. mj41 and the secondary Dallas reference
share bytecode/data derivation, have stale/opaque gaps and are not independent
official specifications. Historical 1.12.2 login facts cannot supply 26.3 fields.

Each new packet needs a bounded permitted pinned excerpt: exact state/direction/
ID, ordered field names and encodings, optional-presence rules, byte/unit/count
limits, full-consumption rule and transition timing. Record contradictions and
unknowns explicitly. Below, packet roles are functional requirements; modern
numeric IDs and uncertain field names are intentionally unfilled. No familiar
historical or incidentally viewed derived detail activates them.

## LOGIN to CONFIGURATION to PLAY requirements

| Stage/role | Direction and sequencing to establish | Required packet/schema contract | Current gate |
| --- | --- | --- | --- |
| Login intention | Client to server, initial handshake | M11 candidate intention 2; intention 3 transfer semantics separate | Both explicitly rejected today; no transfer authentication assumed |
| Login identity start | Client to server after intention | Exact modern ID; username/UUID and any properties/key/session fields, presence rules and caps | Release excerpt required; historical Name alone insufficient |
| Authentication challenge | Server to client before encrypted exchange | Exact ID; server identity, encoded public key/token lengths, authentication-mode flags and malformed handling | Field evidence and crypto/privacy review required |
| Authentication response | Client to server | Exact ID; encrypted material/signature/nonce representation, replay protection and key installation timing | No invented RSA padding/key size/nonce length or AES parameters |
| Session verification | Host to authorized identity service, separate from game packets | Official endpoint/protocol, TLS trust, request/response identity binding, timeout/error and rate-limit rules | Service authorization, privacy and implementation dependency gate |
| Compression negotiation | Server to client at verified login boundary | Exact ID/threshold encoding, disabled/zero behavior, packet ordering and sender/receiver switch boundary | Bounded compression/decompression implementation absent |
| Login completion | Server to client, then client acknowledgement | Exact IDs; current UUID/name/properties/session fields, acknowledgements and transition ordering | Do not transplant historical direct-login-to-play transition |
| Configuration bootstrap | Both directions after login acknowledgement | Exact configuration inventory: settings/features, registries, packs and any cookies/custom payloads; required order and reply conditions | Schema and lawful release-data gate |
| Registry/pack agreement | Both directions | Registry identifiers/entries, known-pack negotiation, tags/resources, feature flags, text/components and failure policy | Provenance plus complete bounded field schemas |
| Configuration completion | Server request then client acknowledgement, verified table switch | Exact IDs, zero/nonzero fields, required prerequisites and direction-specific transition timing | No blanket assumption both tables switch simultaneously |
| Play bootstrap | Server to client, ordered required initial packets | Join/dimension/world/player identity, abilities/position/inventory and chunk-view state; exact fields/IDs | Play schema plus registry/dimension mapping gate |
| Position correction | Server correction then client acknowledgement | Teleport identifiers and complete current position/rotation/relative flags, confirm payload and timing | Parent must supply release schema; point sweep is not prediction |
| Keepalive/liveness | Server request/client echo at verified cadence | Exact IDs/payload/response and timeout policy | No timestamp-unit/cadence guess; bounded host timers required |
| World and actor sync | Server updates/client actions | Chunk/light/block/entity encodings, acknowledgements, action sequencing and client correction | World representation and release mapping absent |
| Return to configuration / disconnect | Both directions at verified boundaries | Exact transition/disconnect IDs/fields; flush versus fatal abort; state cleanup and reconnect rules | Independent release evidence required |

## Security and resource prerequisites

Authentication must use reviewed libraries rather than newly authored crypto.
Before selecting dependencies, pin versions and verify license compatibility,
maintenance/security advisories, transitive/native dependencies, platform support
and safe APIs. Independently review key parsing/validation, exact release-required
RSA operation and padding, AES mode/key/IV/state lifetime, CSPRNG entropy source,
challenge freshness, verification comparison and protocol state transitions.
Parameters remain unset until permitted release evidence and library review.

Define secret ownership/zeroization feasibility, redacted logging, identity/token
retention, capture consent, credentials/keys isolation and server/service trust.
Bound asynchronous verification concurrency, cancellation, retries, deadlines,
response bytes and failure disposition. Authentication-disabled original policy
must be labeled explicitly; it cannot stand in for verified online authentication.
No real accounts, keys, player identifiers or session-service calls are authorized
by this requirements document.

Compression must independently cap outer bytes, claimed inflated bytes, actual
decoded bytes, allocations and work per call. Specify threshold enforcement,
truncated/corrupt/multiple-stream behavior, exact payload consumption and expansion
failure policy. A ratio cap alone is insufficient; zero-length claims and
decompression bombs require explicit absolute/work budgets. Negotiate state changes
only at validated packet boundaries so coalesced bytes use the correct codec.

Transport needs bounded accept/read/write queues and concurrent connection count,
per-phase timeouts, half-close/EOF and backpressure ownership. Partial-write credit
must reflect retained memory. Fatal errors must not replay/commit staged packets.
Connection failure must not erase caller-owned world/session state or claim disk
rollback after a visible checkpoint. M12's no-I/O stream and M13's bounded
caller-callback driver provide an integration seam. Next, a bounded connection
manager should define admission, fair shared work credits, per-phase deadlines
and drain/fault retirement; a separately authorized nonblocking listener/socket
adapter can then map host outcomes without hidden retries or unbounded queues.
Neither current seam is a completed TCP/TLS/encrypted connection implementation.

## Lawful exact-release data and world prerequisites

Every admitted registry/dimension/item/block/chunk/light source needs creator,
exact URL/revision/release, retrieval date/hash, license/permission, extraction or
derivation path and intended redistribution/use review. A repository license or
public visibility does not grant underlying generated-content rights. No whole
dataset or game asset admission is authorized here.

Specify registry ID lifetimes and references; dimension height/section/biome
mapping; item/component/container semantics; block-state and collision meaning;
chunk palettes/heightmaps/block entities; lighting arrays/masks and neighbor order.
Current opaque u32 IDs, arbitrary signed y, two sparse resident chunks and original
ILCF records supply none of these release facts. Terrain/noise/structure generation
needs the separate [WORLDGEN_REQUIREMENTS.md](WORLDGEN_REQUIREMENTS.md) evidence
map. A flat original world can be useful authored behavior but is not vanilla parity.

## Parallel work and completion criteria

Transport can proceed against the bounded stream seam while evidence workers
prepare finite login/configuration/play packet excerpts, security reviewers vet
dependencies/authentication contracts, and data reviewers resolve exact-release
registry/dimension/chunk rights and schemas. These are parallel prerequisites,
not permission to fetch implementations, import datasets or run services.

Integrate only one documented vertical stage at a time. Require authored bounded
fixtures, source/provenance review and separate compile evidence; keep unsupported
states explicit. Before any compatibility claim, obtain separately authorized
owner observations for the exact supported connection/identity/configuration/
bootstrap scenario and boundary behavior. Compilation, candidate schema agreement
or a status success cannot establish login/play/security/world parity.

## M15 implemented boundary and remaining work

M15 implements the finite parent-relayed LOGIN payload layouts as bounded pure
codecs, separately from the still-status-only stream/driver/connection manager.
LoginGate accepts a decoded claimed hello then stops at AuthenticationBlocked.
No host can mark verification complete through this gate, and no security or
configuration transition is supplied. See M15_LOGIN_EVIDENCE and M15_LOGIN_GATE.

Security integration still needs evidenced RSA/key/challenge/digest/service and
identity binding, reviewed dependency/licence/advisory/platform contracts, and
exact compression/encryption flush/switch order. The parent prose candidates are
recorded, not defaults. Idle/drain deadlines, OS transport and user-run acceptance
remain additional transport gates. Pure codec compilation is not authenticated
login, full Java26.3 support or permission to use an offline security shortcut.

## Additional parent auth evidence received 2026-10-11

Parent reports metadata-only first-party discovery of production session.verify
and session.join endpoints from discovery.minecraftservices.com/minecraft/client.
This establishes locators, not HTTP methods/schemas/error behavior, verified
identity binding, credentials or authorization for an authentication request.
M15_LOGIN_EVIDENCE records the exact endpoints and custody without a desktop fetch.

Historical authored encryption/login references and general Oracle BigInteger/
RFC8017 mechanics add evidence candidates for SPKI, RSAES-PKCS1-v1_5, CFB8 streams
and signed digest formatting. They do not establish Java26.3 cryptographic sizes,
challenge rules, service validation, transfer/shouldAuthenticate=false handling
or partial-write negotiation activation order. Old1.12.2 UUID-string success and
direct-play transitions are deliberately excluded. Keep the gate blocked while
security dependencies and host/transport verification are unresolved; no custom
crypto or security claim follows from primitive library calls.

## Current M39 progress and unresolved playable path

Pure candidate payload codecs now cover nineSB/thirteenCB configuration roles
from a bounded pinned fact relay. They establish no negotiation, bootstrap order,
mandatory registry contents or table switch. Consult M39_CONFIGURATION_EVIDENCE
and M39_CONFIGURATION_FACTS_NEEDED for exact implemented roles and missing fields.
M40 resident actor admission connects host state/body geometry to world residency;
it creates no authenticated player or Minecraft entity/chunk output. Move/transfer
or admission fixtures are source evidence, never substitutes for user in-game
acceptance. The next playable-path work needs registry/tag/resource/component
layout facts, secure login implementation/evidence and compatible play output.
## M41 nested payload progress

The additional finite relay now has pure bounded registry/tag/pack/report codecs
and an explicit first-frame helper. They validate structural NBT/text and preserve
duplicate ordering, without installing registries, accepting packs or enabling
finish. Consult M41_REQUIREMENTS/EVIDENCE/INTEGRATION for current limits. Actual
bootstrap contents/order/omission, component meaning, server-link details,
dialog/custom-click disputes, secure login and compatible play remain unresolved.
## M42 original world projection

Readonly logical 16-cube output now connects resident original states to explicit opaque caller IDs under shared cell/comparison credits and immutable owner/map borrows. This supplies no Minecraft palette, registry membership, send freshness after borrows end or configuration/play activation. Finite evidence for actual outbound section/chunk layout and bootstrap contents/order remains the next protocol prerequisite, alongside secure login.

## M44 bounded play candidate codecs

A finite pinned relay supports pure keepalive, position/acceptance and opaque chunk/light outer parsing/encoding plus frame construction. Float bits and ordered data remain explicit. Current game-mode VarInt is corroborated by authored prose; previous-mode sentinel still gates join-game. Typed outer construction, section spatial/order/count evidence, registry/dimension association, light semantics, bootstrap and secure login remain next gates. No phase or client join is enabled. See M44_PLAY_FACTS_RELAY and M44_INTEGRATION.

## M45 typed outer construction

Explicit host fields now construct validated candidate chunk outer payloads and frames without a pre-encoded input. Opaque sections, registry/dimension/light semantics and activation stay gated. The next source operation computes original bounded block light under declared host policies; concrete remaining executable capabilities are in REMAINING_CAPABILITIES.md.

## M46 concrete world-light computation

Original local block light is now derived from explicit host emission/attenuation and historical boundary values, with bounded preallocation/propagation and immutable owner custody. It supplies no modern light masks or packed update bytes. Stateful output delivery remains a concrete network gap; compatible section/light/dimension/registry facts, bootstrap and authenticated admission remain release gates.

## M47 owned output custody

Complete uncompressed frame allocations now have a bounded owner, private process/sequence tokens, checked front offsets and retained-capacity receipts. Admission interprets only frame structure; local acknowledgement is neither peer processing nor phase permission. Terminal discard closes the owner explicitly. Next source work is finite output scheduling against the remaining suffix and stateful keepalive/teleport correlation. Registry/dimension/section/light semantics, configuration/bootstrap and secure login remain separate gates; copied frame bytes carry no world freshness.

## M48 bounded output-only scheduling

Borrowed owners/transports now share finite per-visit and aggregate write pools under rotating visits; Pending is not retried in the same visit and transport faults terminally discard only their owner. No read, active phase or socket integration is added. Exact whole-cycle exhaustion rotates too, preventing repeated16/1 resource skew. The next original correlation owner requires explicit bounded whole-frame completion receipts; removal/stale tokens alone also occur on abort and prove nothing. Correlation would use host-selected exact IDs and explicit monotonic deadlines without applying raw position bits. Join previous-mode sentinel; section counts/order/registry widths/biomes/heights; light nibble/mask Y/required lengths; configuration registry/known-pack/bootstrap; and approved security/session-service dependency evidence remain independent release gates.

## M49 explicit completion handoff

Caller-buffer receipts now identify whole local frame acknowledgements separately from terminal discard, with preflighted initial-frame capacity and bounded owner-generation progress. Removed tokens alone prove nothing. Stateful keepalive/teleport correlation remains next; all security, configuration, registry, section/light and bootstrap evidence gates above remain unchanged.

## M50 exact local echo correlation

A permanently bound two-record owner now connects candidate keepalive/teleport
frame admission to exact whole-write receipts and matching decoded responses.
Generation, current ID, deadline and eligibility are explicit. Cancellation,
expiry and connection closure cannot become delivery. Raw response coordinates
are not action authority. These original timing/ID policies are not verified
vanilla behavior and remain disconnected from the executable. The next target
is the smallest secure playable slice, with native authentication and exact
bootstrap/section facts ahead of further generic infrastructure. See
PLAYABLE_SLICE_CRITICAL_PATH.md and AUTH_ADAPTER_FEASIBILITY.md.
