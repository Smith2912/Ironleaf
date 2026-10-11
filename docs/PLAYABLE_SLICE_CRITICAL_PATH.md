# Smallest secure playable slice: dependency path, 2026-10-11

There is no evidence-backed completion date. Several days from the current tree
is not a reliable estimate: authentication inputs, release facts/data and user
acceptance have unknown external durations. A several-day source sub-slice after
its facts and approved dependencies arrive is different from an authenticated,
visible, reconnectable instance. Compilation cannot measure that distinction.
No complete conditional effort range is supportable before those gates close.

The first target is one authenticated Java26.3 player in one tiny, original flat
world, with visible blocks, movement, place/break, clean disconnect/reconnect and
clean-checkpoint persistence. A second chunk is needed only if the accepted
scenario crosses its boundary. This is a functional acceptance slice, not full
vanilla worldgen, physics, inventory or storage parity. Every deliberate local
policy and unresolved behavior must be recorded. No offline authentication bypass.

| Order | Known original source available / next source work | Missing evidence or external prerequisite |
| --- | --- | --- |
| 1. Authenticate and own one connection | Login/configuration codecs and fail-closed LoginGate exist. Implement a reviewed bounded crypto/HTTPS adapter, generation-owned encrypted input/output, challenge/session identity binding and explicit byte-boundary state transitions. M50 handles local reply eligibility only. | Approved pinned native OpenSSL headers/libraries and TLS provider build inputs; resolved licenses/advisories; complete modern challenge/key/response/service/error and cipher activation facts. Native/application side-channel review remains mandatory. Compression omission is permitted only if release evidence allows it; otherwise bounded compression and switch timing are required. |
| 2. Configure and bootstrap | Use bounded configuration codecs; add actual ordered phase/finish state, then join/spawn/abilities/inventory/view/position bootstrap into the active connection owner. | Lawful minimal registry/dimension/biome/block/item contents, exact IDs/components and required known-pack/registry sequence; complete join/bootstrap fields including unresolved previous-game-mode optional encoding. Scalar codecs do not provide those semantics. |
| 3. Show a tiny original flat world | Sparse resident state, original projection/light policy and typed chunk outer builder exist. M51 adds the bounded caller-mapped fixed-fill ChunkSnapshot initializer; the separate random-column generator remains unchanged. Implement actual section/biome/heightmap/light packing from reviewed exact facts and map explicit lawful state IDs. | Spatial order, count semantics, palette/global widths, registry association, biome/dimension/heightmap rules and light mask/Y/nibble/array requirements. M43 packing is original; M45 sections remain opaque; M46 supplies no wire-light or skylight semantics. |
| 4. Move and place/break | Resident actor/body/inventory/edit/revision ownership and bounded action queues exist. Add authenticated Java action mapping, fractional-position bridge, finite-value/reach/rate policy and outbound authoritative block/inventory/correction/ack updates. | Exact inbound IDs/fields, sequencing and acknowledgements plus outgoing updates. Integer BlockPos/cell MotionDelta and original internal envelope IDs are not Java motion/action formats. Original policies need explicit compatibility limits. |
| 5. Reconnect and persist | Actor/world records and checkpoint/restore custody exist. M51 adds paired trusted-host identity/actor snapshots and fresh reload handles. Add authenticated identity integration and a coherent durable file checkpoint/load path. | Identity/record association contract and real host integration. Current actor slots/inventory/revisions do not persist authenticated player ownership. Windows DirectoryUnconfirmed checkpoints retain dirty custody; clean restart needs an explicit uncertain-save/load refusal policy or stronger verified durability capability. Partial saves and uncertain records must fail closed; crash recovery remains Unsupported. |
| 6. User acceptance | Assemble a bounded real host for the above exact slice; compile/link and source-review first, then provide owner-run instructions and limitations. | User performs interactive acceptance: authenticated join, visible world, movement, place/break, disconnect/reconnect preserving world/inventory, and clean restart. Wrong-response, timeout, partial-save and restart refusal behavior also need separately authorized observation. |

The protocol team can acquire bounded permitted release facts and document
contradictions; the world team can establish lawful minimal data/section-light
contracts; the simulation team can specify the authenticated fractional-position
action bridge and persistence association. Root owns native/dependency assessment,
connection integration, bounded original validation and publication. Research and
independent source work can overlap, but phase activation depends on approved
authentication and exact inputs. A blocked fact is not permission to invent one.

Defer Bedrock, the mod API, vanilla terrain/biomes/structures, mobs/AI, broad
physics/entity support, scaling and crash recovery. Defer optional protocol
features only after evidence confirms that omission is valid for this slice.
Do not add unrelated infrastructure milestones ahead of join/world/action gaps.

Immediate next work is a finite authentication adapter/input contract and native
build-readiness decision alongside the minimum lawful bootstrap/section fact
set. AUTH_ADAPTER_FEASIBILITY.md records the current native blocker. No software
installation, dependency change, credential, endpoint execution or new active
phase is authorized by this plan. The owner's subsequent 2026-10-11 cloud
continuation approval permits inspected, bounded isolated original tests, offline
with owned fixture roots. Reference execution awaits the parent's environment and
execution handoff; interactive user acceptance remains a separate gate. Main,
old fork and Railway remain intact.

M51 implements the bounded caller-mapped fixed-fill initializer and paired
stable host identity/actor snapshot custody described above. These are tested
original primitives, not completed rows 3 or 5: compatible sections/bootstrap and
a single coherent durable identity/actor file owner still need implementation and
evidence. Two separately saved files would not establish a coherent restart.

M54 now implements the bounded one-chunk identity-file owner: world, actors and
complete trusted identity mapping share one replacement/epoch, with uncertainty
freeze and explicit current sync-barrier reload. This removes the independent
record publication gap for that slice. Dynamic identity admission, multi-chunk
combined persistence and crash recovery remain absent; existing grants require
host revocation. [Evidence and limits](M54_COHERENT_IDENTITY_PERSISTENCE.md).

M55 supplies actual typed registry/tag payload construction and an isolated finite
configuration exchange with partial-output/Finish-ack custody. Required26.3 ordering,
semantic data and authenticated/bootstrap activation remain unverified. The next
concrete wire handoff is the complete JoinGame0x32 layout including previous-mode
absence/presence. [Finite fact contract](MINIMAL_JOIN_FACT_CONTRACT.md) lists exact
data, bootstrap, section/light and cipher gates. Workspace-local OpenSSL3.5.9 is
approved but acquisition is denied by managed official-host egress; no native or
crypto adapter qualification follows yet.

M56 connects the coherent editor to a bounded immutable4096-cell projection and
shared original logical palette. All624 original tests/102 nonempty binaries
passed, including confirmed filesystem save/reload paths; four-team source review
and offline build checks passed. [Evidence](M56_EDITOR_SECTION_PROJECTION.md).
The [finite fact acquisition plan](PROTOCOL_FACT_ACQUISITION_PLAN.md) starts with
synthetic offline Login feasibility in the parent's separate contained executor,
then bounded configuration-order metadata and complete small Join vectors if
reachable. No real account, reference launch, guessed game data or play activation
occurred here. OpenSSL acquisition remains paused pending permission confirmation.

M57 rejects mutations/checkpoints before effects when the coherent saved epoch is
u64::MAX, preserving the confirmed snapshot as read-only and allowing the final
MAX-1 publication. All626 original tests/103 nonempty binaries and offline build
checks passed, including two populated owned-filesystem regression paths and
four-team review. [Evidence](M57_TERMINAL_PLAYABLE_EPOCH.md). Parent reports the
reference executor blocked before launch by missing external-network/DNS
containment; no new wire facts exist. OpenSSL retry remains paused pending setup
permission confirmation. No auth, movement validation or client join is enabled.

M59 follows the parent's later contained offline configuration observation with
an explicit caller-declared brand/Features preamble before the known-pack offer
and a 64-caller-packet cap. The original offer-first constructor remains available.
This admits the observed packet-count/order shape using fictional regression data;
it does not establish mandatory order or supply actual semantic registries/tags.
[Evidence and limits](M59_CONFIGURATION_PREAMBLE.md). The parent's separate
bootstrap/mode experiment remains the source of pending facts; previous-mode
ambiguity and authenticated live activation are still unresolved.

M60 supplies [the concrete authenticated adapter plan](M60_AUTH_ADAPTER_IMPLEMENTATION_PLAN.md)
and bounded original response-byte staging. It leaves native/provider/API,
application implicit-rejection composition, HTTPS graph/service identity and
exact cipher/compression cutovers as separate gates. No live LoginGate consumer,
cryptographic operation or session-validation request is introduced.

M61 connects a concrete one-chunk/eight-item starter to original fractional
ground movement and atomic placement/debit, no-drop breaking and boundary
correction reports. A bounded trusted-operator host seam exercises actual model
mutations; a finite executable assembly check runs with network gameplay always
refused. Only established position acceptance/correction layouts gain finite
typed adapters. Movement/action and block/ack/inventory wire facts still need
targeted relay, independently of auth and lawful bootstrap/chunk data. All654
original tests passed; this is neither client acceptance nor durable behavior.
[Contracts and exact execution evidence](M61_INTEGRATION.md).

M62 adds strict finite gameplay/inventory codecs, independent staged receipt policy
and a trusted movement/selection payload bridge to the actual fractional model.
Initial container/selected payloads have bounded owned output custody. CB14 has a
bounded slot-update codec; air0/stone item/state IDs1 are source-derived candidates. All682
original tests and the finite fictional wire/model diagnostic passed. Packed
coordinates, absolute correction semantics and typed component fields still require
exact relay; coordinate wire actions refuse before effects. Authentication, lawful
game data and active-client acceptance remain separate gates. This is partial wire
integration, not a playable-server completion or supported playtest date.
[Evidence and remaining factual gates](M62_GAMEPLAY_INTEGRATION.md).
The [spawn/chunk follow-up](M62_SPAWN_CHUNK_FACTS_RELAY.md) records the full relayed
serialization facts and existing logical-palette/light compatibility gaps before
wire conversion. All19 synthetic envelopes are checked,17 typed/two unsupported.

M63 builds an immutable45-entry/32-family selected core-pack candidate with scoped
dynamic IDs, seven declared dependencies and three concrete timeline/static tags.
The exact one-core-pack semantic echo gates a complete33-frame omitted-value
preview; no FinishConfiguration or active adapter follows. The static infiniburn
membership is narrowly resolved;14 empty families and broader/client-only consumers
are acceptance limits, not exhaustive optional-consumer prerequisites. All694
original tests passed. [Artifact contracts and execution evidence](M63_CORE_PROFILE_INTEGRATION.md).
[Grounded authentication facts and remaining implementation gaps](M63_AUTH_TRANSITION_FACTS_RELAY.md)
keep the actual auth/wire/Join/chunk gates distinct from this candidate profile.

M64 adds explicit checked packed coordinates and a coherent one-editor CB2e
candidate covering the selected overworld's24 sections and26 light layers, with
separate section palette/heightmap/light validation. Uniform lighting is an
original policy, not physical/client acceptance. Provider correlation retains
returned UUID/requested username; exact discovered destination selection and
bounded form-query staging remain pure helpers. LoginGate stays closed. Full
Join/GlobalPos, teleport processing, coordinate actions and actual qualified
crypto/HTTP/transport remain concrete gates. [Contracts and validation receipt](M64_CHUNK_AUTH_INTEGRATION.md).

M65 implements enclosing Join/GlobalPos and connects checked teleport/action
payloads to the actual authoritative host, with staged corrections, block updates,
inventory and receipt ACKs. Its eight-role candidate consumes one coherent chunk
and host; actions require drained bootstrap, loading controls and model-accepted
teleport. Exact abilities/cache-center/radius/health layouts and mandatory ordering
remain factual dependencies; the candidate is explicitly partial. All748 original
tests passed. Authenticated network, qualified native/HTTP/cipher ownership and
active-client acceptance remain closed. [Assembly receipt](M65_HOST_ASSEMBLY.md).

M67 adds finite abilities/cache/health scalar codecs and a ten-role initial
assembly tied to the actual chunk and authoritative position. Initial view radius
stays in Join; radius-change61 is not sent initially. One preencoded health
baseline is published on the first explicitly loaded trusted tick, without
adding damage/hunger mechanics or a loading timeout fallback. All757 original
tests passed. Known difficulty/world-border/clocks/default-spawn/tick-rate roles
and omission/active-client evidence remain concrete bootstrap work, alongside
closed authentication/native/HTTP/cipher/transport gates.
[Integration and validation receipt](M67_BOOTSTRAP_STATE_INTEGRATION.md).


## M68 level setup checkpoint

The coherent candidate now stages16 initial roles including difficulty, stationary
one-chunk border, all selected profile clock holders with a paused baseline,
checked model-cell default spawn and tick controls. Held health remains separate.
See [finite facts](M68_LEVEL_SETUP_FACTS_RELAY.md) and
[assembly/validation](M68_LEVEL_SETUP_INTEGRATION.md). All766 original tests pass;
this does not prove active configuration or client bootstrap acceptance.

The [unchanged HTTP qualification relay](M68_HTTP_QUALIFICATION_RELAY.md) records
parent-only runtime fixtures and unresolved DNS/NSS termination, head allocation
and cooperative cancellation semantics. Actual JSON/identity binding, native
startup/query/RNG/cipher qualification and admission remain separate gates.
The new native and JSON work is isolated source outside the production graph.


## M69 isolated auth and native source checkpoint

The standalone bounded JSON/private-request candidate and std-only native FFI
custody candidate are now separately reviewed and source-validated;
[handoff and exact evidence](M69_ISOLATED_AUTH_NATIVE_HANDOFF.md). Ten original
JSON tests/two compiler-negative borrow docs and six native mock tests pass.
Native-feature Rust metadata passes, but no OpenSSL calls/linkage ran; absent
qualified3.5.9 prefix correctly refuses the native Cargo build. Production
forbid/ten-crate graph and M68's766-test receipt remain intact. Public RSA DER,
signed SHA1 hash, actual connection/HTTP provenance, cipher cutovers, native
startup/provider/RNG/oracle qualification and online admission remain gates.
