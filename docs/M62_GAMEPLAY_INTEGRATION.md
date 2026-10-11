# M62 finite gameplay payload integration

Trusted original payloads now reach actual fractional movement and selected-slot
state. Construction stages a container0/46-slot snapshot with the eight original
starter items in menu slot36, empty cursor and selected index0. Network admission
remains unconditionally AuthenticationUnavailable. This is partial wire/model
integration, not authenticated client acceptance or a playable server.

## Facts and original policies

[The finite parent relay](M62_GAMEPLAY_FACTS_RELAY.md) records candidate Java26.3/
protocol777 field interpretations and provenance. This writer did not read the
private reference bodies, import implementations, JARs or registry datasets, or
execute reference requests. The relay is not runtime validation. The three later
status matrix inputs exactly match existing java26_3_candidate regression literals;
no additional response, split-boundary or nonminimal-encoding evidence follows.

gameplay supplies all relayed SB movement/action/use-on/selection and CB ack/block
update codecs. Core payloads have private fixed64-byte storage, caller caps1..64,
canonical VarInts, complete consumption, finite floats, exact Boolean bytes and
enum/sequence/state ranges. Relative hit0..1 is an original admission policy.
Packed positions remain opaque signed64-bit values: signed axis widths alone do
not establish shifts/masks. No guessed coordinate decoder is introduced.

gameplay_inventory supports container0, exactly46-slot content with empty cursor,
CB14 signed menu slot0..45 updates and selected indices0..8. Nonempty counts1..8
and canonical/nonnegative raw IDs are original
restrictions. It emits/adopts only empty added/removed component patches, preserving
caller-declared defaults without inventing them. Decoding uses a fixed inline
array; encoding validates full scalar/size bounds before one fallible reservation.
Maximum admitted wire payload376 bytes; inline enum size is separately bounded640
bytes with a narrow large_enum_variant allowance to keep allocation-free decoding.
Unknown component values remain closed. CB14's complete field order comes from the
subsequent parent relay; its signed menu-slot range is an original restriction.

action_sequence separately provides a fixed exclusive staged receipt policy,
START/ABORT/STOP target/revision checks and tick consumption of the maximum pending
receipt. Increasing sequence admission and supported actions are original policy.
Receipt is not mutation success. Placement invalidates a pending break only after
actual world revision change. This tracker is tested independently; the current
host creates no action receipt while the coordinate-layout gate is closed.

GameplaySlice validates mappings against the actual controller's default/fill/item
policy. The follow-up independently qualifies air global state0 and stone raw
item/global-state IDs1 as source-derived candidates; defaults and other actual
item mappings stay closed.
Other fictional registry numbers remain caller-bound and unqualified for game
data. Initial outputs are preencoded before owner publication. Selection output is
preencoded before selected state changes. A private fixed4x512-byte outbox refuses
new input while output is pending; popping transfers owned payload custody, not
framing, authenticated send authority, delivery or peer receipt.

Missing movement fields retain prior state. Successful position input reaches the
real fractional controller and actor revision. A refused combined move preserves
rotation/flags and reports the accepted scalar correction; no CB49 flags/deltas are
guessed. Rotation/status-only input changes metadata without model revision.
Flags convey no movement authority. At most256 parsed movement/selection inputs
are handled, including model-refused movements; malformed input, backpressure and
coordinate-gate refusals consume none. This lifetime allowance is separate from the
controller's256 successful actions and is not a time-based rate limit.

Valid Action/UseItemOn payloads return PackedLayoutUnavailable after complete codec
validation and before model, inventory, sequence, input-counter or output effects.
No placement/debit, break or ack path is claimed for wire actions yet. Existing
trusted operator actions remain available through their original separate owner.

## Executed evidence

Installed Rust/Cargo1.99.0, x86_64-unknown-linux-gnu. Format, locked offline workspace
all-target check, no-run linking and warnings-denied all-target Clippy passed.
All682 original tests passed across113 nonempty binaries, zero failed/ignored.
Twenty-eight new bodies cover gameplay8, inventory7, action sequence5, host5 and
relay vectors3. All19 supplied frame envelopes roundtrip:17 have supported typed
payloads and two retain explicitly unknown CB6e/CB62 roles. Complete transport
prefixes and extra-frame versus extra-payload boundaries are tested separately.
Four teams reviewed complete changed production, fixtures/helpers, entrypoint,
exports and internal dependency edge. Cargo.lock adds only existing ironleaf-java
to ironleaf-host; no registry/native dependency or installation.

Compiler jobs2, incremental off. Format/check/Clippy/test limits60/180/180/180
seconds; linking240 seconds; kill grace5 seconds. Serial tests used fresh owned
TMPDIR,2GiB virtual-address,128MiB file and256 descriptor limits. Its root was empty
afterward. These per-process bounds do not establish production containment or RSS.
Logs: /tmp/ironleaf-{fmt,check,link,clippy,tests}-m62.log.

The separately built locked/offline host --slice-check ran under15 seconds with
the same resource limits and a fresh owned empty temporary root. It staged/popped
CB12 and CB6b, encoded/decoded a fictional SB1f movement and verified actual model
position[8.5,1,8.25] and closed network admission. It uses the bounded stone ID1
candidate with external air0/stone state1. No socket, game/reference artifact or dataset import, native crypto,
live account/service request or disk checkpoint operation.
Binary SHA256:
1b650820a2cb5b2f8495857eff6651da4255db32bda9a52489ed73d2b1a1cd11.
Logs: /tmp/ironleaf-host-{build,check}-m62.log. Other targets, MSRV1.85 and binary
reproducibility remain unestablished.

## Remaining gates

The exact packed-position offsets/sign extraction order must be relayed before
coordinate action/update assembly. CB49 absolute/relative flag and delta semantics
must precede encoded correction policy; typed component values remain absent.
Air0/stone1 are only source-derived candidates, with actual defaults and lawful
bootstrap/chunk data still unqualified. Previous-mode optional ID+1 now has a finite
relay. The19 synthetic frames and [spawn/chunk follow-up](M62_SPAWN_CHUNK_FACTS_RELAY.md)
are recorded; the full enclosing JoinGame and nested GlobalPos contract remain
incomplete. Logical-palette conversion and semantic chunk/light validation remain
separate implementation gaps. Auth/native/provider/session/cipher qualification, an
active connection lifecycle and client acceptance remain separate work. No playtest
date, deployment, durable behavior or main/default-branch change follows.
