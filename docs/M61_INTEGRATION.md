# M61 bounded original survival assembly

The executable assembly check constructs a real original one-chunk world and
actor with eight starter items. Bounded operator commands now reach fractional
movement, staged block edits and inventory debit. Every network input is refused
before decoding. This is original model integration, not authenticated Java
gameplay, durable behavior or client acceptance.

## Contracts and limits

initialize_survival_slice stages existing ChunkEditor/ActorState custody from
explicit opaque host mappings. The diagnostic chooses a one-layer256-cell slab,
264-entry capacity and local spawn8/1/8. It reserves eight placement entries,
validates two-cell headroom and coordinate/context/mapping bounds, and commits
caller credits only after complete staging. Pass-through/support/item meanings
remain caller assertions, not Minecraft registry facts.

FractionalSurvival privately owns the editor and one Actors owner/handle. It
retains fractional coordinates and maps them with checked finite floor conversion.
The original policy fixes ground Y, allows at most one unit per horizontal axis
per command, and checks a conservative enclosing rectangle of at most four point
columns for support and two default body cells. This is not full player-width
collision, jump/gravity or vanilla physics. Accepted same-cell motion also advances
the real actor revision. Each owner permits256 accepted actions total, not a
wall-clock rate limit. Refusals preserve state and return its last accepted position.

Placement checks exact actor/world revisions, original L-infinity reach at most3,
default-to-fill change and current body exclusion. Complete editor/debit staging
precedes both live publications; exactly one item is consumed only on success.
Break changes fill-to-default without drops and protects current support. It
advances world revision while leaving unchanged actor/inventory revision intact.
No coherent persistence/reconnect authority is added. Existing standard BTree
staging allocation can abort on OOM; no allocator-failure or RSS claim follows.

SliceHost parses exactly one ASCII operator command, at most256 bytes, before
effects. Move/Place/Break yield immutable position/revision, actual block-event
and remaining-inventory reports. They are not Java acknowledgement/update packets
or send authority. There is no queue, batch, callback or activation Boolean.
network_input always returns AuthenticationUnavailable, even for operator-shaped
or malformed bytes. Existing status runtime and LoginGate remain unchanged.

action_position uses only established candidate SB00 acceptance and CB49 correction
layouts through existing strict codecs, with finite-value checks. It preserves
signed teleport IDs and opaque flags. Acceptance is exclusively a correlation
claim, never movement authority. Ordinary movement/action/block/inventory/ack
layouts remain closed pending M61_SLICE_FACT_BOUNDARY's finite factual contracts.

## Executed evidence

Rust/Cargo1.99.0, x86_64-unknown-linux-gnu. Format, locked offline workspace
all-target check, no-run linking and warnings-denied all-target Clippy passed.
All654 original tests passed across108 nonempty binaries, zero failed/ignored.
Eighteen new bodies cover position5, starter5, fractional4 and host4; four teams
reviewed complete production, fixtures/helpers, entrypoint, internal dependency
and export changes. A fixture snapshot coordinate-type mismatch was corrected
during review before compilation. No lint relaxation or external dependency.
Cargo adds only the existing internal ironleaf-world edge to ironleaf-host.

Jobs were capped at two, incremental off. Format/check/Clippy/test wall limits:
60/180/180/180 seconds; no-run linking240 seconds, with5-second kill grace.
Serial tests used fresh owned TMPDIR,2GiB virtual address limit,128MiB file limit
and256 descriptors. The owned root was empty afterward. These are per-process
original test bounds, not production containment qualification. Logs:
/tmp/ironleaf-{fmt,check,link,clippy,tests}-m61.log.

The binary was separately built locked/offline and --slice-check executed under
a15-second bound with those resource limits. It reported one chunk/eight items/
position[8,1,8] and network refusal. No listener, service/game data, native crypto,
auth or disk checkpoint operation. SHA256:
b73e371d2ec69e8751caffc26555f09dc60abb5dd3a7ddf69d009a1f8dc59014.
Logs: /tmp/ironleaf-host-{build,check}-m61.log. Reproducibility, other targets and
MSRV1.85 execution remain unestablished.

```sh
source /workspace/tooling/ironleaf-env.sh
export CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2
cargo build --locked --offline -j2 -p ironleaf-host
target/debug/ironleaf-host --slice-check
```

This finite fictional assembly check always refuses network gameplay; it is not
a playable-server launch. Parent retains Railway. Main/review/default branches,
authenticated baseline and licensing remain unchanged. This writer did not read
the separately requested decompiled reference or import implementation/datasets.

Next: finite inbound movement/action/use-item/selected-slot and outbound block/
ack/inventory contracts, then concrete wire/model/outcome integration. Independently
qualified auth, lawful bootstrap/chunk data and a real active connection lifecycle
remain additional gates. No playtest date follows from these original checks.
