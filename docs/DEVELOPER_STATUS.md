# Ironleaf developer status

M80 implements reviewed success-only completion, consuming same-socket/cipher
session transfer, session profile/budget, whole expiry and16 pre-mutation action
credit under closed public admission. See
[current source handoff](M80_BOUNDED_SESSION_SOURCE_HANDOFF.md). The
[completion contract proposal](M80_COMPLETED_ATTEMPT_CONTRACT_PROPOSAL.md) traces
successful awaited resolver completion, distinguishes remaining HTTP1 dispatchers
and failed-worker cleanup, and preserves the reviewed privately owned contract.
Real-client and whole-worker cleanup verification remain unrun; the separate
M77 qualification task was platform-blocked. Earlier entries below are historical.

Historical source checkpoint: [M79 policy and local release](M79_SOURCE_POLICY_AND_LOCAL_RELEASE.md).
The workspace passes775 original tests. Planned cutover enforces actual cumulative
auth/shutdown reservations, and sealed profile transfer releases local Rust service
bodies while retaining original freshness. Native-http check/link/Clippy passed;
native/TCP/TLS runtime was UNRUN there. At M79, auth-to-play was blocked pending
the helper contract subsequently reviewed and implemented in M80. A complete
playtest instance still requires runtime/host qualification. Earlier milestone
descriptions below retain historical context.

Latest M53 cloud validation passes576 isolated original tests, offline all-target
checking, fixture linkage, formatting and warnings-denied Clippy. The opt-in26.3
candidate uses bounded status version independence and exact ping-first echo,
informed by finite parent-supplied observations; generic sessions and nonstatus
login/authentication guards remain strict. M53_STATUS_VERSION_AND_EARLY_PING.md
separates local regressions from the reported matrix and the broader original
policy. Updated-candidate reference comparison remains pending.

Ironleaf's original Rust implementation is a connected, bounded foundation, not
a playable Minecraft server. Java26.3 behavioral compatibility remains the first
goal, followed by shared Bedrock simulation and an original mod API. Milestone
numbers measure delivered slices, not percent completeness or verified parity.

Authored subsystems include bounded byte/frame parsing and profile boundaries;
NBT/modified UTF text and original record codecs; sparse resident chunks,
original terrain generation and staged jobs; inventory, actor ownership, revocable
host bindings and revision guards; world editing/checkpoint/lifecycle contracts;
exact host-selected shapes, block selection, item placement and actor occupancy;
whole-body world/actor sweeps and serial collision/mixed actor-intent queues.
Queues preserve earlier successes, retain failed motion proposals and share
finite batch work budgets. Their integer movement/contact rules are original
host policies, not verified Minecraft physics or inventory behavior.

Java work includes an opt-in handshake/status candidate, stream/connection
ownership and socket-free driver contracts, bounded login and configuration
payload codecs and an unrun status-only executable. M39/M41 cover nine serverbound
and eighteen clientbound configuration roles as pinned reference candidates;
component disconnect and disputed dialog/custom-click/server-link roles remain
unsupported. Nested registry/tag/pack/report parsing uses shared entry/text/NBT
byte/node/work caps, explicit Boolean presence and borrowed structural NBT. A
pure first-frame helper supplies no negotiation or phase-switch permission. Login
stays fail closed: codecs and host-issued bindings do not authenticate players.
Configuration/play transitions, compatible
registries/chunk streaming, full entities/worldgen/lighting and gameplay are not
supported. Bedrock transport and the mod API remain planned. Crash recovery and
loading authority remain blocked; persistent partial acknowledgements are explicit.

M40 couples trusted host actor/inventory admission to resident world clearance
and all existing actor bodies. A prechecked guard and fallibly staged catalog
ensure every recoverable refusal returns incoming inventory before live changes.
Successful admission installs one actor and its body mapping together under
exclusive borrows. It creates no binding, authentication or Minecraft entity ID.

M42 exports bounded readonly resident-section projection with explicit caller-supplied opaque IDs. Its immutable session/map borrows prevent replacement during projection custody; counters supply no later send freshness token. No wire palette, registry data or chunk packet is inferred.

M43 adds an original borrowed palette container over those logical cells, with first-occurrence opaque IDs and bounded non-crossing index words. Its format is independent of Minecraft wire sections. Manual section evidence remains insufficient for a compatible encoder.

M44 adds pure candidate keepalive/position and opaque chunk-with-light outer payloads plus bounded frame construction. It preserves float bits and optional compound NBT structure; no correction or light semantics follow. M45 now constructs typed outer payloads and candidate frames directly from explicit host fields. Sections remain opaque. Join previous-mode sentinel and compatible section encoding remain unresolved.

M46 computes original bounded block light under explicit host emission/attenuation and historical boundary inputs. No light nibble/mask encoding or Minecraft parity follows. At M46 the next source work was bounded output delivery and complete-frame correlation custody; M47 through M50 now deliver those local contracts. Current priorities are the secure playable gates in PLAYABLE_SLICE_CRITICAL_PATH.md. See REMAINING_CAPABILITIES.md for actual executable-server gaps; these infrastructure slices do not establish a playable path.

M47 owns bounded complete-frame allocations with private tokens and checked front offsets. Retained Vec capacity is released only at whole completion; terminal discard reports local byte totals. M48 schedules borrowed output owners/transports under finite shared write budgets and fair rotation. M49 hands whole-completion receipts to caller buffers and exposes bounded queued/partial progress under opaque owner generations. These are local reports, not peer-processing proof. M50 now adds exact two-record keepalive/teleport correlation with permanent generation claims and explicit cancellation/expiry/closure. Its clock/ID policy is original; executable integration is absent. Authentication and phase activation remain closed.

Before cloud continuation, desktop compiler evidence covered ten workspace crates
with offline all-target checking,
fixture linking using --no-run and Clippy warnings denied through M50's 545 authored
fixture bodies, 544 Windows-enabled and one retained Unix-only source body.
Twelve new M50 scripted source bodies compiled and linked without execution.
Current M50 evidence is recorded in M50_INTEGRATION.md, including the ordinarily rebuilt unrun 325120-byte status artifact SHA256 DBAFFE79EA627E29457C85758F54C1C2E914B829F0AEF73492A1C63C549DE0FE. This is not reproducibility or byte-preservation evidence. No fixture, helper,
geometry, filesystem scenario, executable, server/client/oracle or network ran.
Compilation and source review establish no runtime acceptance or speed/parity.

M51 cloud continuation executes bounded isolated original tests under the owner's
new approval. The Linux M50/handoff baseline passed all 545 tests, including the
Unix-only fixture. Rust/Cargo1.99 compilation, fixture linkage and Clippy are
separate evidence from test execution; no reference/server/account interaction
occurred. See M51_CLOUD_VALIDATION.md for final counts and exact limits.

M51 adds a bounded original flat slab with explicit caller context/state mappings,
plus private paired stable host identity/actor snapshots and fresh reconnect
handles. Snapshot custody supplies no identity file codec or durable coherent
restart path; that remains a concrete next persistence gate. Mapping declarations
are opaque, not lawful registry membership or compatible section encoding.
Authentication, configuration/play activation and a real playable host remain
closed.

The rewrite remains unplayable. Original move/transfer and resident-admission
fixtures now pass bounded Linux tests but cannot replace user in-game acceptance. Next
development work is evidence-backed bootstrap and compatible play/chunk
output alongside secure login. Registry contents/omission, sequencing, component
validity and authentication remain unresolved. No client join is enabled.

The separate Pumpkin baseline, main/review branches, old local edits and Railway
remain preserved. No merge, release, deployment, new credential or dependency.

M54 adds bounded one-chunk combined world/actor/identity file persistence with
shared epoch acknowledgement and fresh-barrier reload/reconnect guards. All598
original tests passed;22 new bodies, offline check/link/Clippy and four-team source
review passed. This is API sync evidence, not crash safety or verified identity.
See [M54 evidence and remaining gates](M54_COHERENT_IDENTITY_PERSISTENCE.md).
Parent separately reports the15-case M53 status regression passing at392b369;
reference artifacts remain in the separate executor. Native pinned crypto inputs,
authenticated connection/configuration/play and acceptance gates remain closed.

M55 adds typed configuration registry/tag construction, frame encode/serverbound
decode and a finite isolated empty-pack exchange owning partial-output drain and
Finish acknowledgement. All612 original tests/99 nonempty binaries passed;14 new
bodies and offline format/check/link/Clippy plus four-team review passed. This is
local transcript evidence, not authenticated play. See
[M55 configuration evidence](M55_CONFIGURATION_EXCHANGE.md) and the
[finite join inputs](MINIMAL_JOIN_FACT_CONTRACT.md).
Owner-approved native3.5.9 acquisition stopped on managed openssl-library.org
CONNECT403 before downloading; [scoped plan](OPENSSL_WORKSPACE_INSTALL_PLAN.md).
No crypto/dependency/lockfile change or insecure auth activation occurred.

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

M58 applies the owner's private proprietary policy prospectively to original
implementation/tests/docs, with exact third-party/archive exclusions and prior
valid GPL grants preserved. All ten crates use the root license-file and retain
publish=false. Metadata/package listing, offline build checks,626 original tests
and four-team changed-path review passed; no implementation or dependency changed.
[Scope and evidence](M58_PROPRIETARY_SCOPE_TRANSITION.md). Parent now reports a
contained synthetic offline Login/Configuration/Join observation; full field
review remains separate and establishes no online authentication or client parity.
Main/review/default branch, history and Railway remain preserved.

M59 adds an explicit bounded caller brand/Features preamble before the known-pack
offer and raises the combined caller-packet cap to64. The original offer-first
constructor and strict inbound policy remain available. Parent-relayed observed
order/count supports this narrow admission change; no registry/tag bodies,
mandatory order or semantic schemas are inferred. Previous-mode ambiguity and
authenticated activation remain unresolved. All631 original tests/103 nonempty
binaries and offline format/check/no-run linking/Clippy passed; five new authored
regression bodies and complete source received four-team review.
[Scope and evidence](M59_CONFIGURATION_PREAMBLE.md).

M60 adds original bounded opaque response-byte staging with terminal refusal and
consuming completion. Five new negative/regression bodies and all636 original
tests/104 nonempty binaries passed, with offline format/check/no-run linking and
Clippy. Four teams reviewed complete production, fixtures and documentation.
[The native/HTTPS implementation plan](M60_AUTH_ADAPTER_IMPLEMENTATION_PLAN.md)
records context-qualified provider/API, application implicit-rejection behavior,
exact cipher/compression cutover, approved HTTPS graph and service identity gates.
Local3.5.7 metadata is not pinned3.5.9 linkage/runtime evidence. No HTTP/native
operation, dependency/lockfile change, identity verification or activation occurs.
