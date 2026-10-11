# Ironleaf developer status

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

M46 computes original bounded block light under explicit host emission/attenuation and historical boundary inputs. No light nibble/mask encoding or Minecraft parity follows. Next concrete source work is bounded output delivery and complete-frame correlation custody. See REMAINING_CAPABILITIES.md for actual executable-server gaps; these infrastructure slices do not establish a playable path.

M47 owns bounded complete-frame allocations with private tokens and checked front offsets. Retained Vec capacity is released only at whole completion; terminal discard reports local byte totals. M48 schedules borrowed output owners/transports under finite shared write budgets and fair rotation. M49 hands whole-completion receipts to caller buffers and exposes bounded queued/partial progress under opaque owner generations. These are local reports, not peer-processing proof. Stateful keepalive/teleport correlation remains next, separate from authentication and phase activation; executable integration is absent.

Compiler evidence covers ten workspace crates with offline all-target checking,
fixture linking using --no-run and Clippy warnings denied through M49's 533 authored
fixture bodies, 532 Windows-enabled and one retained Unix-only source body.
Eight new M49 scripted source bodies compiled and linked without execution.
Current M49 evidence is recorded in M49_INTEGRATION.md, including the ordinarily rebuilt unrun 325120-byte status artifact SHA256 E59807BAE303FD7C24B45DD6EE60B948F23FF545E966FE841C2716ED117A4131. This is not reproducibility or byte-preservation evidence. No fixture, helper,
geometry, filesystem scenario, executable, server/client/oracle or network ran.
Compilation and source review establish no runtime acceptance or speed/parity.

The rewrite remains unplayable. Move/transfer and resident-admission assertions
are source/compile evidence and cannot replace user in-game acceptance. Next
development work is evidence-backed bootstrap and compatible play/chunk
output alongside secure login. Registry contents/omission, sequencing, component
validity and authentication remain unresolved. No client join is enabled.

The separate Pumpkin baseline, main/review branches, old local edits and Railway
remain preserved. No merge, release, deployment, new credential or dependency.
