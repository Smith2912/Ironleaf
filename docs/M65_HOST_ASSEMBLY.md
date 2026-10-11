# M65 bounded trusted bootstrap and actions

Historical M65 receipt. [M67](M67_BOOTSTRAP_STATE_INTEGRATION.md) subsequently
adds abilities/cache center, corrects selected-role ordering and stages later
health without an initial radius packet. Authentication stays closed.

Join, teleport, pending custody and coordinate actions now connect to one owned
original host through CandidateBootstrap. Network admission stays closed. This
is a partial trusted payload assembly, not a complete playable bootstrap.

The [Join relay](M65_JOIN_FACTS_RELAY.md) and
[packed/teleport relay](M64_PACKED_TELEPORT_FACTS_RELAY.md) are finite source
facts. Original teleport encode/decode uses fixed80-byte storage, canonical
nonnegative IDs, finite scalars, flags restricted to0x1ff and exact consumption.
Relative arithmetic checks finite results, clamps pitch and leaves yaw unwrapped;
authored trigonometry is not claimed bit-identical to reference arithmetic.
Pending IDs start1, never wrap, and stage before commit. ID, actor revision and
world revision correlate acknowledgments; actual model movement validation
decides their coordinates. Wrong IDs have no effects; refused matching movement
preserves authority and produces a fresh absolute correction. Pending custody
blocks other gameplay, and expiry/delivery evidence remains unimplemented.

Gameplay preencodes bounded corrections and output before model effects. START
requires a mapped loaded target in context and within original L-infinity3 reach;
STOP requires matching attempt/revisions and the existing model break checks.
Valid ABORT clears the attempt regardless of its target. Successful break removes
fill without drops. Main-hand selected-slot0 placement against mapped stone uses
checked adjacent faces, model boundary/body-exclusion/reach validation and joint world
change plus one-item debit. Replaceable-target placement semantics remain omitted.
CB08 reports known actual state on refusal; CB14 reports inventory after success.
CB04 on tick acknowledges the maximum received sequence, never action success.
Negative/stale sequences and backpressure refuse before effects or input charge.
Recorded parsed policy/model refusals consume one of256 lifetime inputs; malformed and
pending/wrong-ID refusals do not. Inventory state IDs never wrap under this
original policy. No fallible returned step follows a successful model mutation.

CandidateBootstrap consumes one host/mapping, derives selected core overworld
and plains IDs, renders all24 chunk sections/26 light layers from that same
editor, stages Join and the actual initial inventory/slot/correction, and commits
projection credits only after the whole construction succeeds. Original context
must lie within selected overworld[-64,319]; state/item mappings are air0/stone1.
Join policy uses one dimension, survival, no previous/death, flat true, radii1,
maxPlayers1, online true and secureChat false. No account is thereby verified.

Its eight known output roles are Join32, Position49, Loading27(event13/zero),
BatchStart0c, Chunk2e, BatchFinish0b(size1), Content12 and Selected6b. Retained
initial payload sum is capped at256KiB, with component caps and fallible staging.
Output consumption is ownership transfer, not socket delivery. Gameplay output
stays inline512 bytes to avoid allocation after effects; the narrowly documented
large-enum lint exception changes no unsafe or security lint. Batch-received0b
requires one finite positive rate<=64, loaded2c requires one empty payload; both,
initial output drain and accepted pending teleport are required before actions.
These are original bounded policies, not a stock full-bootstrap order claim.

Concrete remaining factual bootstrap dependency: exact abilities/cache-center/
cache-radius/health fields, IDs and mandatory ordering relative to these roles.
No omission is declared safe without that relay. Active configuration completion,
qualified crypto/HTTP/cipher ownership, transport and client acceptance are
separate execution gates. Uniform lighting remains an original policy.

Format, locked offline all-target check, no-run linking and warnings-denied
all-target Clippy passed on installed Rust/Cargo1.99.0. All748 original tests
passed across125 nonempty binaries, zero failures/ignored:28 new bodies
(Join5,teleport6,pending6,actions7,bootstrap4), plus affected old gameplay bodies.
Four teams reviewed complete changed production, helpers, fixture bodies and
documentation. Jobs2/incremental off; deadlines60/180/240/180/180 seconds,
five-second kill grace. Serial offline tests used an owned empty-afterward TMPDIR,
2GiB virtual-address/128MiB file/256-descriptor per-process bounds. Logs:
/tmp/ironleaf-{fmt,check,link,clippy,tests}-m65.log. These are synthetic original
tests; no game/reference/account/native runtime or server was launched.

The [native decision](M65_NATIVE_BOUNDARY_DECISION.md) recommends a narrowly
isolated original typed adapter after separate scoped approval. No unsafe
implementation, lint weakening, external dependency or lock mutation is included.
