# Concrete executable-server capability map

The original rewrite is not playable. Milestone count is not completeness, and
compile-only source evidence establishes neither operational acceptance nor
Java26.3 behavior. User-run in-game checks remain the runtime acceptance route.

| Concrete capability | Delivered source | Remaining gate / next useful work |
| --- | --- | --- |
| Accept bounded sockets and answer status | Opt-in status executable, fixed-slot connection owner, bounded stream/partial writes | Executable never run here; user acceptance. Runtime routes only handshake/status/ping and closes login. |
| Authenticate a player and admit a session | Pure login payloads and fail-closed LoginGate; host bindings are separate trusted custody | Approved vetted security dependencies, encryption/session-service implementation and evidence; no custom crypto or inferred identity. |
| Complete configuration and enter play | Bounded configuration payload/frame codecs | Actual authorized registry/dimension contents, required sequence/omissions and finish contract. No active phase switch. |
| Send initial join and spawn state | Candidate position scalar/frame codec; original resident actor admission | Previous-game-mode optional sentinel and complete join/bootstrap agreement; wire entity/registry association; no silent conflicting schema selection. |
| Construct chunk outer packets from typed values | M45 typed bounded constructor and frame helper remove pre-encoded-input dependence | Sections remain opaque; valid dimensions/registry/section/light semantics still required. |
| Encode actual sections/biomes/heightmaps | Original resident projection and independently chosen palette container | Release spatial/section order, count meanings, global-width/registry association, dimensions/biomes and heightmap rules; manual partial evidence is insufficient. |
| Derive world light | M46 computes original bounded block light from explicit emission/attenuation/boundaries | Skylight, actual game properties, external-boundary invalidation, nibble order and masks need separate evidence. |
| Deliver play data and correlate replies | Pure frame construction, status-only driver, M47 bounded complete-frame allocation custody and M48 borrowed output-only scheduling | M49 supplies bounded completion receipts/progress; M50 supplies exact two-record keepalive/teleport correlation under permanently claimed generations. Generation-owned inbound routing and active connection lifecycle remain. Status executable integration is absent. Local offsets/receipts are caller reports, not peer-delivery proof; neither phase permission nor current-world freshness follows from copied bytes. |
| Simulate player/world actions | Original actor/inventory/edit/collision/placement ownership and bounded queues | Java packet action mapping, gameplay rules, physics/numerical parity, entities/ticks and user acceptance. Raw position bits are not action authority. |
| Generate and persist a compatible world | Original terrain policy, resident storage, original snapshots/checkpoint receipts | Compatible worldgen/biomes/structures and release storage data; crash recovery is Unsupported and loading authority blocked. Partial persistent receipts remain explicit. |
| Share simulation with Bedrock / expose mod API | Modular world/simulation boundary | Deferred until Java behavior and authority contracts are established. |

Priority is to remove concrete missing operations under explicit original
contracts while acquiring finite facts for compatibility blockers. No wrapper
count or generic success flag substitutes for authentication, valid data,
stateful delivery or an executable gameplay path. M45 and M46 do not unblock
join/configuration/play by themselves. Parent owns deployment; no Railway,
install, credential, release, PR opening or main merge is authorized here.
