# Bounded protocol fact acquisition plan

This plan requests a parent execution handoff; it does not launch a reference,
change authentication, install software or authorize execution in this checkout.
The target is the pinned official Java26.3 reference, protocol777/data version5023,
already identified by the parent's separate reference work. Ironleaf's LoginGate
and configuration/play activation remain fail-closed. Native OpenSSL acquisition
is independently blocked as recorded in OPENSSL_WORKSPACE_INSTALL_PLAN.md.

## Public authored evidence and its limits

Read-only public prose lookup on2026-10-11 checked the
[official26.3 release notes](https://www.minecraft.net/en-us/article/minecraft-java-edition-26-3)
and [official Java server page](https://www.minecraft.net/en-us/download/server).
The release notes say world defaults use defaultgamemode, player-specific modes
use gamemode, and white-list now defaults to true. These facts identify possible
controlled reference inputs and an admission obstacle. They provide no ordered
Join payload, previous-mode sentinel, offline-login guarantee or configuration
bootstrap schema. The server page is a publisher locator, not protocol evidence.
No download link or game endpoint was followed here.

M44_PLAY_FACTS_RELAY.md already records the finite authored BungeeCord/NeoForged
prose corroborating current-mode VarInt and optional previous mode. It does not
establish the optional wire discriminator. The derived schema disagreement remains
optional VarInt with proposed zero/value-plus-one versus byte. This worker does
not inspect implementation snippets, linked decompiled diffs or generated schemas
to resolve it. No authoritative public prose found in this lookup establishes
that the official26.3 offline-mode server will admit the proposed synthetic client
through configuration into play. That is an **unconfirmed feasibility hypothesis**.

## Exact current facts and missing handoffs

Existing candidate layouts are documented in M39_CONFIGURATION_EVIDENCE.md,
M41_CONFIG_FACTS_RELAY.md and M44_PLAY_FACTS_RELAY.md. M55 constructs bounded
registry/tag bytes and an isolated empty-pack transcript; it establishes no real
client acceptance. The full semantic request is MINIMAL_JOIN_FACT_CONTRACT.md.

| Priority | Finite fact required | What a reference observation can establish |
| --- | --- | --- |
| 1 | Whether a synthetic offline Hello reaches Login Finished, configuration and Join without an account or encryption exchange | One bounded success/refusal path under recorded reference settings; no authenticated identity |
| 2 | Complete Join CB0x32 ordered fields, including previous-mode absence and at least two present values | Exact nonsecret payloads, offsets and controlled differences; an unresolved branch stays unresolved |
| 3 | First-login/configuration/bootstrap sequence and finish/ack boundaries | Observed direction, phase, IDs, lengths and order for one selected scenario; not every mandatory/omissible packet |
| 4 | Spawn/abilities/view/inventory/position roles and full scalar layouts | Selected small payloads and response/EOF timing; no inferred IDs from packet names |
| 5 | Sections/biomes/counts/heightmaps/light spatial and packing semantics | Later separately authorized one-variable experiments; one raw chunk cannot establish these semantics |

Actual registry membership, numeric assignment, mandatory NBT/component schemas,
dependency closure and omission rules remain separate gates. A hash or count of a
registry packet supplies none of its semantic schema. Observing that the official
server sends a packet does not prove an original server may omit it.

## Parent handoff needed before any reference run

The user has authorized bounded isolated reference behavior comparisons. The
parent must supply the operational execution handoff: separate disposable
executor, exact official artifact/hash, already usable Java runtime, finite
offline-mode properties and console commands, and an original reviewed probe
with the already established Hello/ack framing. No additional generic user
approval is requested; this worker awaits the concrete execution inputs. Keep binaries, worlds,
libraries, transient captures and original probe files outside this repository.
No implementation reading, class inspection, decompilation, asset extraction,
generated registry dump or source import is part of the handoff.

Require parent-provided containment that permits only the selected loopback
reference connection and denies external traffic, including DNS. Offline-mode
configuration alone is not proof of containment or absence of external requests.
If isolation cannot be established, stop before launch. Use no real account,
Microsoft/Mojang authentication, client credential cache, session-service call,
skin lookup or external resource-pack fetch. Stop and report any required external
operation; do not replace it with a mock authenticated verdict or proxy bypass.
The user's EULA acceptance is already recorded; this plan does not accept another
agreement. No global network/security setting is changed by the worker.

Use a fresh owned reference root with a fictional name and synthetic UUID, loopback
bind, one-player limit, minimum supported view/simulation distances and a bounded
disposable world. Parent must specify exact property values in the execution handoff, including proposed
online-mode=false and any whitelist handling, before launching. Do not resolve a
fictional identity through an account endpoint. Record which proposed properties
the reference accepts; stop on an unsupported setting rather than guessing.

## Smallest first experiment

1. Start one isolated official reference using the parent-pinned artifact. Send
   only original protocol777/login-intention handshake and the already established
   Login Hello with fictional values. Record Login packet IDs/lengths and selected
   nonsecret scalar payloads. On challenge/encryption, unsupported compression,
   unknown acknowledgement requirement or refusal, stop. Do not implement private
   crypto, fetch credentials or infer a missing login field to continue.
2. If Login Finished occurs without authentication, use only the established login
   acknowledgement. Record configuration role/length/order metadata. Respond to
   Known Packs with the explicit empty list and, if needed and already established,
   fictional ClientInformation. Send Finish acknowledgement only after receiving
   a complete configuration Finish. Unknown mandatory requests stop the experiment.
   Do not feed reference registry values into Ironleaf or import the transcript as
   a registry dataset. Large registry/tag bodies may be length/hash summarized and
   discarded by the bounded original probe after transport accounting.
3. If play is reached, retain only the small Join payload and selected scalar
   bootstrap packets. Report complete ordered packet metadata through the first
   position correction, then close cleanly or at the deadline. Use an established
   teleport acceptance only if its required fields/flags are understood; otherwise
   stop with that missing fact. Account-free observation is not a client rendering
   test, proof of mandatory bootstrap completeness or authenticated join evidence.

Compression is a separate byte-boundary gate. A reference-only compression-off
setting may be proposed in the parent's configuration handoff; acceptance must be
observed. Do not change Ironleaf's compression policy, guess its setting semantics,
or implement an unreviewed decoder merely to reach Join. If compressed output is
unavoidable, request a separately reviewed bounded probe amendment before rerun.

## Previous-mode discriminator experiment, conditional on reaching Join

Begin with a genuinely fresh fictional player/world and retain the complete Join
payload. Fresh-player previous-mode absence is a hypothesis, not an established
label. Ask the reference to change that connected fictional player's game mode
using a parent-approved console gamemode command, then disconnect/reconnect and
retain the next Join. Repeat once with a distinct mode, for at most three login
connections total. Record exact commands, replies, save/reconnect boundaries,
current-mode changes and every differing byte span; use no account lookup or
playerdata/NBT editing. Console help may establish accepted syntax without reading
implementation, but only within the explicit console handoff.

Changing mode and reconnecting may not cause Join to expose a present previous
mode. A mode-change play notification or Respawn is not Join evidence. If the
three captures do not independently identify absent and two present branches,
report the unobserved branch. Do not label zero as absence, infer an offset from
one byte, or promise that this experiment resolves the discrepancy. No dimension
transfer, respawn or additional console command is added without another bounded
parent handoff. Even successful differences need a full-consumption field table;
plausible parsing alone does not establish every nested/suffix field.

## Hard bounds, custody and cleanup

Finite limits for the parent execution handoff: one reference JVM, at most three
sequential connections, no parallel clients, two CPU cores and2GiB JVM heap within
a4GiB process limit. Startup deadline180s, each connection30s, entire experiment
300s with5s kill grace. Each connection permits at most256 inbound and16 outbound
frames, at most2MiB per complete transport frame and16MiB total transport input;
stop on the first exceeded bound. Any approved decompression has separate2MiB
expanded-frame and16MiB aggregate caps. No truncation is reported as a valid frame.
These are original experiment limits, not protocol maxima; a refusal is useful
evidence and not permission to raise them automatically.

Keep packet bodies in transient bounded probe memory; do not persist bulk registry,
tag, recipe, chunk or asset payloads. Select at most16 nonsecret wire vectors of
at most4KiB each, and at most64KiB authored prose/field tables for parent transfer.
Record other packets only by direction/phase/ID/length/hash/order. A vector too
large is reported as unavailable under the agreed cap, not silently cut down.
Reference logs are bounded to1MiB and private world/probe artifacts to256MiB;
disk-cap exhaustion stops the run. Never transfer credentials, shared secrets,
private keys, player caches, whole registries, game binaries or generated reports.

After recording selected evidence, stop the JVM, wait within the kill grace,
close sockets, confirm no remaining reference processes/listeners and remove only
the owned disposable roots. Keep the parent's bounded nonsecret evidence receipt
in its separate executor. Report abnormal shutdown and incomplete cleanup explicitly.
Only reviewed finite facts/vectors, with collection time, artifact hash, runtime,
properties, commands, bounds and hypothesis labels, may be transferred to this
tree under the parent's publication custody. No reference run occurred here.

## Evidence boundary and next decision

Offline reference success would resolve some plaintext release-layout observations
while native authentication is blocked. It cannot establish real UUID ownership,
session-service response validation, encrypted login boundaries, replay rejection,
application side-channel behavior or permission to activate an insecure path in
Ironleaf. A synthetic host assertion or mocked service is original test evidence,
never successful official identity verification. Once finite Join branches and
ordered fields are reviewed, the next source slice may be its pure bounded codec;
active configuration/play still requires the independent authentication, lawful
semantic-data, compression and bootstrap gates.

## Parent-reported execution prerequisite failure (2026-10-11)

The separate reference worker stopped before launch: loopback-only external-network
and DNS containment was unavailable. Parent reports network namespace creation
returned Operation not permitted, user-namespace/bubblewrap UID mapping was
read-only, and capabilities were zero. These are parent-reported executor facts,
not checks performed in this source workspace. No new packets or oracle run were
observed. Offline-mode configuration alone was correctly treated as insufficient
containment. Parent owns prerequisite repair; no privilege/security bypass or
guessed bootstrap follows. All proposed observations above remain unexecuted.
