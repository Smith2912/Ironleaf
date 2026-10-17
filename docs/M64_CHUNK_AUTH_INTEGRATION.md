# M64 bounded candidate chunk and admission assertion correction

Historical M64 receipt. [M65](M65_HOST_ASSEMBLY.md) subsequently supplies Join,
teleport and trusted coordinate actions; authenticated network admission remains closed.

The candidate chunk bridge renders a complete24-section,26-light-layer CB2e
payload from one immutable original editor, selected core-pack scoped dimension
and biome IDs, and explicit default/fill mappings. It retains coherent metadata
and stages before committing caller projection credits. No authenticated network,
FinishConfiguration, Join, frame delivery, service call or game launch is enabled.

## Section and chunk contracts

The [M62 finite field relay](M62_SPAWN_CHUNK_FACTS_RELAY.md) supplies the layouts.
section_wire separates opaque structural palettes from narrow air0/stone1,
zero-fluid section semantics. Blocks4096 use x+16*z+256*y; biomes64 use
quartX+4*quartZ+16*quartY. Singleton bits0/globalID has no words; indirect block
bits4..8/biome1..3 have count/IDs then mathematically exact BEu64 words, without
a word-count field. Low lanes first, no crossing words. Unknown direct widths
remain unsupported. Decode is allocation-free and verifies canonical VarInts,
distinct nonnegative IDs, indices, padding, counts and full consumption. Narrow
counts derive from actual air/stone cells. Structural IDs alone prove no registry.
Hard section ceilings:8192 retained bytes,4160 cells and1049088 comparisons.

chunk_semantics accepts aligned16..384-height geometry with checked endpoint.
Heightmap kinds1/4/5 normalize first-availableY minus minY into0..height;256 columns
use x+16*z, ceil(log2(height+1)) bits, noncrossing BEwords. The heightmap map DOES
carry a VarInt word count. Height384 uses9 bits/37 words. Types duplicate/refused,
range/word count/high padding validated; at most three maps/fixed37 words each.

Four light masks are sky-present,block-present,sky-empty,block-empty. Their
VarInt prefix counts BYTES, little-index bits; bit0 is minSectionY-1. Canonical
minimal byte lengths, range<=sections+2 and no present/empty overlap within one
kind are original policies. Sky/block may independently occupy the same index.
Array list populations exactly match present-mask popcounts; arrays are2048 bytes,
ascending indices, low nibble for even cell/high for odd. Decode borrows validated
arrays, consumes the full body and adds no TrustEdges boolean. Hard semantic
retained-byte limit128KiB covers up to52 arrays, with finite mask/map loops.

The host binds dimension/biome IDs through CandidateCoreProfile and requires the
actual selected omitted core overworld minY-64/height384; arbitrary smaller
dimensions would contradict that resource. Internal state default maps to air0,
distinct explicit fill maps to stone1, biome is the selected plains ordinal0.
These dynamic IDs come from the profile, separately from global block-state IDs.
All24 sections Y-4..19 render in order, including empty ones;26 light indices
cover Y-5..20. Three heightmap types agree for this narrow air/stone model.

Before projection the source capture is fallible and capped at4096 sparse entries;
all stored states and dimension bounds are checked. Out-of-volume cells are
refused rather than silently omitted. The new readonly ChunkEditor capture seam
adds no mutation. Per-render projections visit98304 cells/two-entry-map comparisons
196608; all caller credits remain unchanged on any returned error. Fixed source,
palette and heightmap/light work is separately bounded, not charged as projection
credits. Stored generation metadata never certifies dirty current cells as durable.

Uniform sky15 in every boundary/interior layer, block-light empty/zero, is an
explicit ORIGINAL candidate policy, including beneath stone. It is not physical
lighting, client rendering acceptance or the logical SectionLight algorithm.
Retained payload<=128KiB; fixed minimum-size preflight precedes projection and
exact final-size validation precedes output reservation. Private section/light/
snapshot/projection buffers coexist, so the retained cap does not bound RSS.
Any staged failure returns no partial payload. The older opaque outer parser/
builder stays general; no stronger semantic claim is made about arbitrary inputs.

## Authentication and coordinate boundaries

[The exact Authlib facts](M64_AUTHLIB_FACTS_RELAY.md) replace the historical
UUID-equality and fixed-endpoint assumptions. Pure response correlation now keeps
requested username and provider-returned UUID; no claimed UUID equality or
canonical returned name is required. CheckedProviderClaim remains an assertion,
without a LoginGate consumer. Discovery destination validation and bounded form
query construction are dependency-independent helpers; they do not parse/authenticate
a discovery document, verify an account, qualify TLS or create admission custody.

[Checked packed positions](M64_PACKED_TELEPORT_FACTS_RELAY.md) resolve signed
coordinate layout and reject representation overflow. Host action routes and
teleport processing are not activated by that codec. Full CB32 enclosing Join
fields and optional GlobalPos remain missing; teleport flags are factually supplied
but their codec/pending movement integration remains work. Crypto/HTTP and exact
encrypted/compressed owner transitions remain separate gates. Optional broad
consumer proof is not a blanket blocker; these concrete unfinished routes are.

## Validation receipt

Installed Rust/Cargo1.99.0, x86_64-unknown-linux-gnu. Format, locked offline workspace
all-target check, no-run linking and warnings-denied all-target Clippy passed.
All720 original tests passed across120 nonempty binaries, zero failed/ignored.
Twenty-six new bodies: section5, semantics6, packed4, destination5, host5 and
returned-UUID1. All helpers/complete new production and affected auth/editor
source/fixture bodies, exports and docs were reviewed through all four teams.
The first Clippy pass flagged a fixture's tuple-return type complexity; a named
alias preserves behavior, and the complete second pipeline passed. No production
correction or new external dependency was required.

Jobs2, incremental off. Format/check/Clippy/test limits60/180/180/180 seconds;
linking240 seconds, kill grace5 seconds. Serial tests used fresh owned TMPDIR,
2GiB per-process virtual-address,128MiB file and256 descriptor limits. The root
was empty afterward. Logs: /tmp/ironleaf-{fmt,check,link,clippy,tests}-m64.log.
Original fixtures actually execute the pure codecs, coherent editor projection
and bounded artifacts. No native/provider/HTTP/account/reference/client/server
execution occurred; no new binary diagnostic, MSRV1.85/other-target or production
containment qualification follows. No manifest/lockfile, main/review/default
branch, Railway or public artifact change.
